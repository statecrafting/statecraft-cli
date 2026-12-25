//! Spec 082 section 3.5: the four review records, and what is in force.
//!
//! Every test folds a chain re-opened from disk, so what it asserts is what
//! the record holds.

use serde_json::json;
use statecraft_review::account;
use statecraft_review::decision::{self, Binding, Disposition};
use statecraft_review::policy::Tamper;
use statecraft_review::verdict::{Finding, Independence, Party, Reason, Severity, Verdict, Word};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::review::{
    self, ACCEPTANCE_SUBJECT, Acceptance, DECISION_SUBJECT, DELIVERY_SUBJECT, Delivery, Effect,
    JUDGE_INTENT_SUBJECT, VERDICT_SUBJECT, VerdictRecord,
};
use statecraft_run::session::{ACCOUNTING_SUBJECT, INTENT_SUBJECT};

const RUN: &str = "082-x";

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
        }
    }

    fn open(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn fold(&self) -> review::Fold {
        review::fold(&self.open(), RUN)
    }

    fn accept(&self, word: &str, candidate: &str) -> review::Recorded<Acceptance> {
        let acceptance = Acceptance {
            word: word.into(),
            reason: None,
            candidate: Some(candidate.into()),
            tree: Some(format!("tree-of-{candidate}")),
            base: "base".into(),
            policy_digest: Some("policy".into()),
            receipt_digest: (word == "accepted").then(|| "receipt".into()),
            authority_paths: Vec::new(),
            contract: json!({"word": "current"}),
            delivery_check: None,
            suite: None,
            scope: None,
        };
        review::append(
            &mut self.open(),
            RUN,
            1,
            ACCEPTANCE_SUBJECT,
            "acceptance",
            &acceptance,
            "t",
        )
        .unwrap()
    }

    fn verdict(
        &self,
        check: &str,
        slot: u8,
        verdict: Verdict,
        candidate: &str,
        acceptance: &str,
    ) -> String {
        let party = |session: &str| Party {
            adapter: "claude-code".into(),
            model: Some("m".into()),
            session: Some(session.into()),
        };
        let record = VerdictRecord {
            check: check.into(),
            slot,
            verdict,
            review_judge: party("judge"),
            builder: party("builder"),
            independence: Some(Independence::SeparateSession),
            cost: None,
            inputs: [("diff".to_string(), "d".to_string())].into(),
            candidate: candidate.into(),
            acceptance: acceptance.into(),
        };
        review::append(
            &mut self.open(),
            RUN,
            1,
            VERDICT_SUBJECT,
            "verdict",
            &record,
            "t",
        )
        .unwrap()
        .id
    }
}

fn no_findings() -> Verdict {
    Verdict {
        verdict: Word::NoFindings,
        reason: None,
        findings: Vec::new(),
        truncated: false,
    }
}

fn findings() -> Verdict {
    Verdict {
        verdict: Word::Findings,
        reason: None,
        findings: vec![Finding {
            id: "aaaaaaaaaaaa".into(),
            path: "a.rs".into(),
            line: Some(3),
            severity: Severity::Medium,
            summary: "wrong".into(),
        }],
        truncated: false,
    }
}

#[test]
fn each_record_is_appended_as_evidence_with_its_own_numbered_identity() {
    let f = Fixture::new();
    let first = f.accept("failed", "c1");
    let second = f.accept("accepted", "c1");
    assert_eq!(first.id, "acceptance-000001");
    assert_eq!(second.id, "acceptance-000002");
    assert_ne!(first.digest, second.digest);
    let id = f.verdict("spec-conformance", 1, no_findings(), "c1", &second.digest);
    assert_eq!(id, "verdict-000001");
    let entries = f.open().entries();
    assert!(entries.iter().all(|e| e.kind == Kind::Evidence));
    assert!(entries.iter().all(|e| e.run_id == RUN && e.attempt == 1));
    // The key a verdict record carries is `reviewJudge`, never a bare `judge`.
    let verdict = &entries[2].detail;
    assert!(verdict.get("reviewJudge").is_some(), "{verdict}");
    assert!(verdict.get("judge").is_none(), "{verdict}");
    // The inputs are a list naming each file, never a map keyed by it; a
    // record that wrote the map reads as the same inputs.
    assert_eq!(verdict["inputs"], json!([{"name": "diff", "digest": "d"}]));
    let mut earlier = verdict.clone();
    earlier["inputs"] = json!({"diff": "d"});
    let read: VerdictRecord = serde_json::from_value(earlier).unwrap();
    let now: VerdictRecord = serde_json::from_value(verdict.clone()).unwrap();
    assert_eq!(read, now);
    // What the fold reads back is what was appended, digest included.
    let fold = f.fold();
    assert_eq!(fold.acceptances[1], second);
    assert_eq!(fold.acceptance(1).unwrap().id, "acceptance-000002");
    // The records of one run are not another run's.
    assert!(review::fold(&f.open(), "other").acceptances.is_empty());
}

#[test]
fn an_attempt_accepted_before_this_spec_has_no_acceptance_in_force() {
    let f = Fixture::new();
    assert!(f.fold().acceptance(1).is_none());
    assert_eq!(f.fold().binding(1), Binding::default());
}

/// A verdict stops counting when the acceptance is replaced, and a finding
/// survives it (I-1).
#[test]
fn a_new_acceptance_supersedes_a_pass_and_a_finding_still_holds() {
    let f = Fixture::new();
    let first = f.accept("accepted", "c1");
    f.verdict("spec-conformance", 1, no_findings(), "c1", &first.digest);
    f.verdict("coverage", 1, findings(), "c1", &first.digest);
    let standings = f.fold().standings(1);
    assert!(standings.iter().all(|s| s.counts));
    assert!(!standings[0].holds && standings[1].holds);

    // The same bytes, accepted again.
    f.accept("accepted", "c1");
    let standings = f.fold().standings(1);
    assert!(standings.iter().all(|s| !s.counts));
    assert!(
        !standings[0].holds,
        "a pass does not outlive its acceptance"
    );
    assert!(standings[1].holds, "a finding does");
    let checks = ["spec-conformance".to_string(), "coverage".to_string()];
    let owed = f.fold().owed(1, &checks, 1);
    assert_eq!(owed.len(), 1, "{owed:?}");
    assert_eq!(owed[0].check, "spec-conformance");

    // A changed candidate leaves nothing counting and nothing holding.
    f.accept("accepted", "c2");
    let standings = f.fold().standings(1);
    assert!(standings.iter().all(|s| !s.counts && !s.holds));
    assert_eq!(f.fold().owed(1, &checks, 1).len(), 2);
}

#[test]
fn a_no_verdict_slot_is_owed_again_until_three_sessions_and_a_reading_is_never_rerolled() {
    let f = Fixture::new();
    let acceptance = f.accept("accepted", "c1");
    let checks = ["spec-conformance".to_string()];
    assert_eq!(f.fold().owed(1, &checks, 2).len(), 2);
    for sessions in 1..=3 {
        f.verdict(
            "spec-conformance",
            1,
            Verdict::none(Reason::Malformed),
            "c1",
            &acceptance.digest,
        );
        let owed = f.fold().owed(1, &checks, 1);
        assert_eq!(owed[0].sessions, sessions);
        assert_eq!(owed[0].exhausted(), sessions == 3);
    }
    f.verdict(
        "spec-conformance",
        2,
        no_findings(),
        "c1",
        &acceptance.digest,
    );
    let owed = f.fold().owed(1, &checks, 2);
    assert_eq!(owed.len(), 1);
    assert_eq!(owed[0].slot, 1);
}

#[test]
fn the_decision_in_force_is_the_latest_bound_to_the_candidate_and_acceptance_in_force() {
    let f = Fixture::new();
    let acceptance = f.accept("accepted", "c1");
    f.verdict("coverage", 1, findings(), "c1", &acceptance.digest);
    let fold = f.fold();
    let hold = decision::operator_hold(
        "bart",
        "not yet",
        fold.binding(1),
        &fold.standings(1),
        &["aaaaaaaaaaaa".into()],
    )
    .unwrap();
    review::append(
        &mut f.open(),
        RUN,
        1,
        DECISION_SUBJECT,
        "decision",
        &hold,
        "t",
    )
    .unwrap();
    let fold = f.fold();
    let land = decision::operator_land("bart", "read it", fold.binding(1), &fold.standings(1), &[]);
    let recorded = review::append(
        &mut f.open(),
        RUN,
        1,
        DECISION_SUBJECT,
        "decision",
        &land,
        "t",
    )
    .unwrap();
    assert_eq!(recorded.id, "decision-000002");
    let fold = f.fold();
    assert_eq!(fold.decision(1).unwrap().id, "decision-000002");
    assert_eq!(
        fold.decision(1).unwrap().detail.findings[0].disposition,
        Disposition::Waived
    );
    assert_eq!(fold.waived(1), ["aaaaaaaaaaaa"]);

    // A new acceptance leaves the run undecided; the waiver stays with the
    // candidate.
    f.accept("accepted", "c1");
    let fold = f.fold();
    assert!(fold.decision(1).is_none());
    assert_eq!(fold.waived(1), ["aaaaaaaaaaaa"]);
    // A new candidate carries no waiver over.
    f.accept("accepted", "c2");
    assert!(f.fold().waived(1).is_empty());
}

#[test]
fn delivery_is_read_from_its_records_in_order() {
    let f = Fixture::new();
    assert_eq!(f.fold().delivery(1), account::Delivery::None);
    let record = |effect, state: &str| {
        review::append(
            &mut f.open(),
            RUN,
            1,
            DELIVERY_SUBJECT,
            "delivery",
            &Delivery {
                effect,
                state: state.into(),
                candidate: "c1".into(),
                facts: [("commit".to_string(), json!("abc"))].into(),
            },
            "t",
        )
        .unwrap()
    };
    record(Effect::Commit, "intent");
    assert_eq!(f.fold().delivery(1), account::Delivery::Begun);
    record(Effect::Commit, "done");
    record(Effect::Push, "failed");
    assert_eq!(f.fold().delivery(1), account::Delivery::Begun);
    assert_eq!(record(Effect::PullRequest, "done").id, "delivery-000004");
    assert_eq!(f.fold().delivery(1), account::Delivery::Opened);
    assert_eq!(f.fold().delivery(2), account::Delivery::None);
    record(Effect::End, "merged");
    assert_eq!(f.fold().delivery(1), account::Delivery::Merged);
}

#[test]
fn the_review_list_is_only_added_to_and_the_judge_count_only_raised() {
    let f = Fixture::new();
    let intent = |detail| Entry {
        kind: Kind::Intent,
        run_id: RUN.into(),
        attempt: 1,
        subject: INTENT_SUBJECT.into(),
        idempotency_key: None,
        detail,
        effect_id: Identity::Absent,
    };
    f.open()
        .append("i1", "t", &intent(json!({"baseCommit": "b"})))
        .unwrap();
    // An intent that predates the work order asked for what every run owes.
    let asked = review::asked(&f.open(), RUN);
    assert_eq!(
        (asked.review.as_slice(), asked.judges),
        (&["acceptance".to_string()][..], 1)
    );
    f.open()
        .append(
            "i2",
            "t",
            &intent(json!({"baseCommit": "b", "workOrder": {"review": ["acceptance", "coverage"], "judges": 2}})),
        )
        .unwrap();
    // A judge session's intent appends names and may raise the count.
    let request = |key: &str, checks: &[&str], judges: u64| {
        let mut entry = intent(json!({"review": checks, "judges": judges}));
        entry.subject = JUDGE_INTENT_SUBJECT.into();
        f.open().append(key, "t", &entry).unwrap();
    };
    request("j1", &["security", "coverage"], 1);
    let asked = review::asked(&f.open(), RUN);
    assert_eq!(asked.review, ["acceptance", "coverage", "security"]);
    assert_eq!(asked.judges, 2, "a lower count never lowers it");
    request("j2", &[], 9);
    assert_eq!(review::asked(&f.open(), RUN).judges, 3);
}

#[test]
fn tamper_is_clean_only_when_checked_and_empty() {
    let f = Fixture::new();
    assert_eq!(review::tamper(&f.open(), RUN, 1), Tamper::Unchecked);
    let accounting = |attempt, detail| {
        f.open()
            .append(
                &format!("a{attempt}"),
                "t",
                &Entry {
                    kind: Kind::Accounting,
                    run_id: RUN.into(),
                    attempt,
                    subject: ACCOUNTING_SUBJECT.into(),
                    idempotency_key: None,
                    detail,
                    effect_id: Identity::Absent,
                },
            )
            .unwrap();
    };
    let none = json!({"writeRequest": "none-observed", "recordChange": "none-observed"});
    // Written before spec 003 section 3.5.1: no member.
    accounting(1, json!({"count": 0, "sample": []}));
    assert_eq!(review::tamper(&f.open(), RUN, 1), Tamper::Unchecked);
    accounting(
        2,
        json!({"count": 0, "sample": [], "tamperFindings": [], "tamperAnswers": none}),
    );
    assert_eq!(review::tamper(&f.open(), RUN, 2), Tamper::Clean);
    // A kind nobody examined is not clean.
    accounting(
        3,
        json!({"count": 0, "sample": [], "tamperFindings": [],
               "tamperAnswers": {"writeRequest": "none-observed", "recordChange": "unknown"}}),
    );
    assert_eq!(review::tamper(&f.open(), RUN, 3), Tamper::Unchecked);
    accounting(
        4,
        json!({"count": 0, "sample": [], "tamperFindings": [],
               "tamperAnswers": {"writeRequest": "none-observed", "recordChange": "observed"}}),
    );
    assert_eq!(review::tamper(&f.open(), RUN, 4), Tamper::Found);
}

// Spec 087 section 3.2: the fifth subject, and what the fold answers of it.

fn delivered(f: &Fixture, attempt: u32, head: &str) -> String {
    review::append(
        &mut f.open(),
        RUN,
        attempt,
        DELIVERY_SUBJECT,
        "delivery",
        &Delivery {
            effect: Effect::PullRequest,
            state: "done".into(),
            candidate: "c1".into(),
            facts: [
                ("number".to_string(), json!(7)),
                ("head".to_string(), json!(head)),
            ]
            .into(),
        },
        "t",
    )
    .unwrap()
    .id
}

fn result(f: &Fixture, delivery: &str, head: &str, word: &str) -> String {
    let outcome = review::DeliveryResult {
        delivery: delivery.into(),
        head: head.into(),
        pull_request: 7,
        review: "findings".into(),
        check_run: Some(41),
        findings: findings().findings,
        truncated: false,
        failed_checks: vec![decision::FailedCheck {
            name: "ci-gate".into(),
            conclusion: "FAILURE".into(),
        }],
        exception_waiting: true,
        result: word.into(),
    };
    review::append(
        &mut f.open(),
        RUN,
        1,
        review::DELIVERY_RESULT_SUBJECT,
        "delivery-result",
        &outcome,
        "t",
    )
    .unwrap()
    .id
}

#[test]
fn delivery_result_word_is_failed_on_findings_or_a_failed_check_and_unreviewed_on_no_review() {
    let word = review::DeliveryResult::word;
    assert_eq!(word("no-findings", false), "passed");
    assert_eq!(word("findings", false), "failed");
    assert_eq!(word("no-findings", true), "failed");
    assert_eq!(word("skipped:fork", true), "failed");
    assert_eq!(word("skipped:fork", false), "unreviewed");
    assert_eq!(word("absent", false), "unreviewed");
}

#[test]
fn delivery_result_is_folded_for_the_latest_delivery_and_answered_once_by_a_hold() {
    let f = Fixture::new();
    let accepted = f.accept("accepted", "c1");
    assert_eq!(f.fold().outer(1), account::Outer::None);
    let first = delivered(&f, 1, "h1");
    // A result for another head, or another delivery, is not this one's.
    result(&f, &first, "h0", "failed");
    assert_eq!(f.fold().outer(1), account::Outer::None);
    let id = result(&f, &first, "h1", "failed");
    assert_eq!(id, "delivery-result-000002");
    let fold = f.fold();
    let recorded = fold.outer_result(1).unwrap();
    assert_eq!(recorded.detail.failed_checks[0].name, "ci-gate");
    assert!(recorded.detail.exception_waiting);
    assert_eq!(fold.outer(1), account::Outer::Failed { held: None });
    assert_eq!(fold.unanswered_failure(1).unwrap().id, id);
    assert_eq!(fold.delivered().unwrap().head, "h1");

    // A hold recorded on it answers it: none is admitted again.
    let r = &fold.outer_result(1).unwrap().detail;
    let hold = decision::operator_delivery_hold(
        "bart",
        "fix it",
        Binding {
            candidate: Some("c1".into()),
            acceptance: Some(accepted.digest.clone()),
        },
        &decision::Failed {
            result: &id,
            findings: &r.findings,
            failed_checks: &r.failed_checks,
        },
        &[],
    )
    .unwrap();
    review::append(
        &mut f.open(),
        RUN,
        1,
        DECISION_SUBJECT,
        "decision",
        &hold,
        "t",
    )
    .unwrap();
    let fold = f.fold();
    assert_eq!(fold.outer(1), account::Outer::Failed { held: Some(true) });
    assert!(fold.unanswered_failure(1).is_none());
    assert_eq!(
        fold.held_on(1)
            .unwrap()
            .detail
            .delivery
            .as_ref()
            .unwrap()
            .result,
        id
    );

    // A redelivery by attempt 2 is the run's delivery now; attempt 1's
    // result no longer describes it.
    delivered(&f, 2, "h2");
    let fold = f.fold();
    assert_eq!(fold.delivered_attempts(), [1, 2]);
    assert!(fold.outer_result(1).is_none());
    assert_eq!(fold.outer(2), account::Outer::None);
}
