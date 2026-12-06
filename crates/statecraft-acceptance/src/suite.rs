//! Running the suite, and folding one run's account out of the record.
//!
//! Added by spec `006`'s additive `extends` edge on this crate. Spec 006 section
//! 3.11: a binding that needs a library entry point gets it in the library that
//! owns the behavior, and both entry points here are behavior spec `005` owns.
//!
//! # Where the suite comes from
//!
//! Spec 005 section 3.2: "the suite is run by this product, in the prepared
//! workspace, from the instructions read **at the base**." The instructions a
//! spec declares are its `## Verification` block, and the thing that reads them
//! is `spec-spine verify`, which emits a structured verdict. So the suite is
//! asked of spec-spine and its report is read, which is rule 2 of that same
//! section and spec 001 section 3.2's boundary: this product never answers a
//! specification question itself.
//!
//! # The fold
//!
//! [`fold`] reads spec 005 section 3.9's reviewable account out of the run
//! record and **nothing else** (spec 006 section 3.9). Every value carries the
//! record it came from, and a value the record does not carry is one of the
//! three names for absence rather than a default.

use crate::absence::{Absence, Recorded, Statement};
use crate::authority::{CorpusVerdict, Verdict as AuthorityVerdict};
use crate::dimensions::{
    Admission, Dimensions, Integrity, IssuerTrust, RefusalCode, Signature, SubjectBinding,
};
use crate::independence::{Check, SuiteResult};
use crate::judged::NotAttemptedReason;
use crate::outcome::{
    Acceptance, AcceptanceInForce, RecordedAcceptanceInForce, ReviewableOutcome, Sourced,
};
use serde::Deserialize;
use statecraft_run::attempt::Outcome;
use statecraft_run::record::{Entry, Kind};
use std::path::Path;

/// Where the suite result comes from.
///
/// A trait so a test does not need a corpus on disk, and so the one real
/// implementation is the only place a command line is spelled.
pub trait SuiteSource {
    /// Run the declared acceptance for one spec in a prepared workspace.
    fn run_suite(&self, workspace: &Path, spec_id: &str) -> SuiteResult;
}

/// The real source: `spec-spine verify <spec> --json`, in the workspace.
///
/// There is no default: spec 029 section 3.1 requires the executable one
/// resolution selected, so the caller names it.
#[derive(Debug, Clone)]
pub struct SpecSpineVerify {
    /// The binary to run: a resolved path, never a bare name.
    pub binary: String,
}

/// The verdict envelope `verify --json` emits (spec-spine's spec 034).
#[derive(Debug, Clone, Deserialize)]
struct VerifyEnvelope {
    #[serde(rename = "exitCode")]
    exit_code: i32,
    report: VerifyReport,
}

#[derive(Debug, Clone, Deserialize)]
struct VerifyReport {
    #[serde(default)]
    declared: bool,
    outcome: String,
    #[serde(default)]
    ran: u32,
    #[serde(default)]
    total: u32,
}

impl SuiteSource for SpecSpineVerify {
    fn run_suite(&self, workspace: &Path, spec_id: &str) -> SuiteResult {
        let command = format!("spec-spine verify {spec_id} --json");
        let output = std::process::Command::new(&self.binary)
            .args(["verify", spec_id, "--json"])
            .current_dir(workspace)
            .output();

        let Ok(output) = output else {
            // Section 3.2 rule 3: a check that did not run is `unknown`, never
            // a pass, and never a failure either: nothing was judged.
            return SuiteResult::new(
                vec![Check::did_not_run(
                    &command,
                    "spec-spine could not be run in the prepared workspace",
                )],
                None,
            );
        };

        let text = String::from_utf8_lossy(&output.stdout);
        // The envelope is the last JSON object on stdout: the verb prints its
        // human lines first. Parsing from the first `{` of the last line that
        // starts one is how the envelope is found without reading the prose.
        let envelope: Option<VerifyEnvelope> = text
            .lines()
            .rev()
            .find_map(|_| None::<VerifyEnvelope>)
            .or_else(|| {
                let start = text.find("{\n  \"exitCode\"")?;
                serde_json::from_str(&text[start..]).ok()
            });

        let Some(envelope) = envelope else {
            // Section 3.10: a tool that should have emitted a structured report
            // and did not is `unknown` for what the report would have carried.
            // The exit code is retained and does not decide.
            let code = output.status.code().unwrap_or(-1);
            return SuiteResult::new(vec![Check::missing_report(&command, code)], None);
        };

        if !envelope.report.declared {
            return SuiteResult::new(
                vec![Check::did_not_run(
                    &command,
                    &format!("{spec_id} declares no acceptance, so nothing was run"),
                )],
                None,
            );
        }

        // Rule 2: the structured report is what is read. `outcome` is
        // spec-spine's own verdict; the exit code is recorded beside it.
        let structured_pass = Some(envelope.report.outcome == "passed");
        let mut checks = vec![Check::ran(&command, envelope.exit_code, structured_pass)];
        if envelope.report.ran < envelope.report.total {
            checks.push(Check::did_not_run(
                &format!("{command} (the remaining declared commands)"),
                &format!(
                    "{} of {} declared commands ran; the rest are unknown, which is never a pass",
                    envelope.report.ran, envelope.report.total
                ),
            ));
        }
        SuiteResult::new(checks, None)
    }
}

/// Fold one run's reviewable account out of the record.
///
/// Reads the chain's entries and nothing else. `run_id` selects; everything else
/// comes from the entries, each value naming the record it was folded from.
pub fn fold(run_id: &str, entries: &[Entry]) -> ReviewableOutcome {
    // Spec 048: an operation's records (its outcome, a lease, a refusal) are
    // neither the attempt's outcome nor its accounting, so they are skipped.
    let mine: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.run_id == run_id && !statecraft_run::operation::is_operation_record(e))
        .collect();
    // Spec 111 section 3.1: the attempt's own outcome record (spec 003
    // section 3.3, subject `attempt`), the first one of the latest attempt
    // that has one, as `session::runs` reads it. A judge session's outcome
    // (spec 082 section 3.3), a preparation's or a witness's is another
    // effect's, never the run's.
    let is_attempt_outcome = |e: &&&Entry| {
        e.kind == Kind::Outcome && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    };
    let outcome_entry = mine
        .iter()
        .rev()
        .find(is_attempt_outcome)
        .map(|latest| latest.attempt)
        .and_then(|n| {
            mine.iter()
                .filter(is_attempt_outcome)
                .find(|e| e.attempt == n)
        })
        .copied();
    let accounting_entry = mine
        .iter()
        .rev()
        .find(|e| e.kind == Kind::Accounting)
        .copied();
    let reconciliation = mine
        .iter()
        .rev()
        .find(|e| e.kind == Kind::Reconciliation)
        .copied();

    let record_name = |e: Option<&Entry>| match e {
        Some(e) => format!("{}#{}/{}", e.subject, e.run_id, e.attempt),
        None => Absence::NotRecorded.word().to_string(),
    };
    let outcome_record = record_name(outcome_entry);

    // Spec 006 section 3.9: an inspection of a run whose intent has no outcome
    // reports the reconciliation state of spec 003 section 3.6, and `unknown`
    // is shown as `unknown`. It is never an inferred outcome.
    let independent = match (outcome_entry, reconciliation) {
        (Some(e), _) => e
            .detail
            .get("outcome")
            .and_then(|v| v.as_str())
            .unwrap_or(Absence::NotRecorded.word())
            .to_string(),
        (None, Some(r)) => format!(
            "no outcome recorded; reconciliation says {}",
            r.detail
                .get("verdict")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
        ),
        (None, None) => format!(
            "no outcome recorded and no reconciliation; {}",
            Absence::Stale.word()
        ),
    };

    let strings = |e: Option<&Entry>, key: &str| -> Vec<String> {
        e.and_then(|e| e.detail.get(key))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };

    // The agent's claim, kept in a field named for a claim and never read as a
    // result (spec 005 section 3.2 rule 1). A narrative is marked as one.
    let claim = match outcome_entry
        .and_then(|e| e.detail.get("agentClaim"))
        .and_then(|v| v.as_str())
    {
        Some(text) => Recorded::Present(Statement::Narrative {
            text: text.to_string(),
        }),
        None => Recorded::Absent(Absence::NotRecorded),
    };

    let acceptance = match outcome_entry
        .and_then(|e| e.detail.get("outcome"))
        .and_then(|v| v.as_str())
        .and_then(word_to_outcome)
    {
        // Acceptance is `accept`'s answer, not `run`'s. An inspection of a run
        // nobody has accepted says exactly that, by name.
        Some(Outcome::Completed) => Acceptance::None {
            reason: crate::judged::NoAcceptance::SuiteDidNotRun { unrun_checks: 0 },
        },
        Some(other) => Acceptance::NotAttempted {
            reason: not_attempted(other),
            refusal_count: accounting_entry
                .and_then(|e| e.detail.get("count"))
                .and_then(|v| v.as_u64())
                .map(|c| c as u32),
        },
        None => Acceptance::None {
            reason: crate::judged::NoAcceptance::CandidateUnidentified {
                detail: "the record carries no outcome for this run".to_string(),
            },
        },
    };

    ReviewableOutcome {
        run_id: run_id.to_string(),
        posture: outcome_entry
            .and_then(|e| e.detail.get("posture"))
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .map(|posture| Recorded::Present(Sourced::new(posture, &outcome_record)))
            .unwrap_or(Recorded::Absent(Absence::NotRecorded)),
        claim,
        independent_result: Sourced::new(independent, &outcome_record),
        requested: Sourced::new(strings(outcome_entry, "requested"), &outcome_record),
        applied: Sourced::new(strings(outcome_entry, "applied"), &outcome_record),
        dimensions: Sourced::new(unrecorded_dimensions(), &record_name(None)),
        admission: Sourced::new(unrecorded_admission(), &record_name(None)),
        authority: Sourced::new(unrecorded_authority(), &record_name(None)),
        acceptance: Sourced::new(acceptance, &outcome_record),
        acceptance_in_force: acceptance_in_force(run_id, &mine, outcome_entry),
        receipt_freshness: Recorded::Absent(Absence::NotRecorded),
        // The accounting record's bounded sample, as spec 003 section 3.5
        // writes it: one object per refusal, each naming its guard.
        refusals: Sourced::new(
            accounting_entry
                .and_then(|e| e.detail.get("sample"))
                .and_then(|v| v.as_array())
                .map(|sample| {
                    sample
                        .iter()
                        .filter_map(|r| r.get("guard").and_then(|g| g.as_str()))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            &record_name(accounting_entry),
        ),
    }
}

/// The acceptance `accept` recorded for the current candidate (spec 111
/// sections 3.2 and 3.3): the latest readable acceptance record of the
/// attempt whose outcome the account reads, `stale` when it names another
/// candidate than the attempt recorded or only an earlier attempt has one,
/// and `not-recorded` when there is none.
fn acceptance_in_force(
    run_id: &str,
    mine: &[&Entry],
    outcome_entry: Option<&Entry>,
) -> RecordedAcceptanceInForce {
    use statecraft_run::review::{ACCEPTANCE_SUBJECT, Acceptance as Recorded082};
    // A record that does not decode counts toward nothing, as in
    // `review::fold`.
    let readable: Vec<(u32, String, Recorded082)> = mine
        .iter()
        .filter(|e| e.kind == Kind::Evidence && e.subject == ACCEPTANCE_SUBJECT)
        .filter_map(|e| {
            let id = e.detail.get("id")?.as_str()?.to_string();
            let detail = serde_json::from_value(e.detail.clone()).ok()?;
            Some((e.attempt, id, detail))
        })
        .collect();
    if readable.is_empty() {
        return Recorded::Absent(Absence::NotRecorded);
    }
    let Some(outcome) = outcome_entry else {
        return Recorded::Absent(Absence::Stale);
    };
    let Some((attempt, id, recorded)) = readable.into_iter().rfind(|(a, ..)| *a == outcome.attempt)
    else {
        return Recorded::Absent(Absence::Stale);
    };
    let current = statecraft_run::candidate::Record::from_detail(&outcome.detail)
        .and_then(|candidate| candidate.commit);
    if current.is_some() && recorded.candidate != current {
        return Recorded::Absent(Absence::Stale);
    }
    Recorded::Present(Sourced::new(
        AcceptanceInForce {
            id: id.clone(),
            attempt,
            acceptance: recorded.word,
            reason: recorded.reason,
            candidate: recorded.candidate,
            receipt_digest: recorded.receipt_digest,
        },
        &format!("{id}#{run_id}/{attempt}"),
    ))
}

fn word_to_outcome(word: &str) -> Option<Outcome> {
    Outcome::all().into_iter().find(|o| o.word() == word)
}

fn not_attempted(outcome: Outcome) -> NotAttemptedReason {
    match crate::judged::eligibility(outcome) {
        Ok(()) => NotAttemptedReason::AttemptFailed,
        Err(reason) => reason,
    }
}

/// The four dimensions as an unaccepted run carries them.
///
/// Each one absent rather than defaulted to a pass: spec 005 section 3.8's whole
/// point is that no name for absence reads as success, and a run that has not
/// been accepted has produced no evidence to judge.
fn unrecorded_dimensions() -> Dimensions {
    Dimensions {
        integrity: Integrity::Unknown,
        signature: Signature::Unknown,
        issuer_trust: IssuerTrust::Unknown,
        subject_binding: SubjectBinding::Unknown,
    }
}

/// Admission for a run nobody has accepted: refused, naming what is missing.
///
/// Spec 005 section 3.8 keeps admission apart from the dimensions, and an
/// unaccepted run has no evidence at all, which `IncompleteEvidence` says by
/// name rather than leaving the field to read as an admission.
fn unrecorded_admission() -> Admission {
    let reason = RefusalCode::IncompleteEvidence {
        missing: vec!["acceptance has not been run for this run".to_string()],
    };
    Admission::Refuse {
        reasons: vec![reason.clone()],
        reason,
    }
}

fn unrecorded_authority() -> AuthorityVerdict {
    AuthorityVerdict {
        repository_members_touched: Vec::new(),
        environment_manifest_touched: false,
        corpus_members: CorpusVerdict::Absent(Absence::NotRecorded),
        corpus_classes: Vec::new(),
        prior_policy_required: Recorded::Absent(Absence::NotRecorded),
        authority_change: false,
        may_accept_on_own_suite: false,
        note: "no acceptance has been run for this run, so no authority-set verdict exists; \
               `accept` is what produces one"
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use statecraft_run::record::Identity;

    fn entry(
        kind: Kind,
        run_id: &str,
        attempt: u32,
        subject: &str,
        detail: serde_json::Value,
    ) -> Entry {
        Entry {
            kind,
            run_id: run_id.to_string(),
            attempt,
            subject: subject.to_string(),
            // Mechanical: spec 003 section 3.3.1 added the field, and this
            // helper's records carry no identity. Nothing 005 requires changes.
            effect_id: Identity::Absent,
            idempotency_key: None,
            detail,
        }
    }

    #[test]
    fn a_completed_run_folds_an_account_that_claims_no_acceptance() {
        let entries = vec![
            entry(
                Kind::Intent,
                "r1",
                1,
                "prepare-workspace",
                json!({"baseCommit": "abc"}),
            ),
            entry(
                Kind::Outcome,
                "r1",
                1,
                "attempt",
                json!({"outcome": "completed", "requested": ["turn-limit"], "applied": ["turn-limit"]}),
            ),
        ];
        let account = fold("r1", &entries);
        assert_eq!(account.independent_result.value, "completed");
        assert_eq!(account.requested.value, ["turn-limit"]);
        assert_eq!(account.posture, Recorded::Absent(Absence::NotRecorded));
        assert_eq!(
            serde_json::to_value(&account).unwrap()["posture"],
            "not-recorded"
        );
        assert!(account.render().contains("posture: not-recorded"));
        // Every value names the record it came from.
        assert!(account.independent_result.from_record.contains("attempt"));
        // And acceptance is absent BY NAME, never implied by a completed run.
        assert_eq!(account.acceptance.value.word(), "no-acceptance");
        assert!(!account.has_receipt());
    }

    #[test]
    fn a_refused_run_folds_not_attempted_with_the_refusal_count() {
        let entries = vec![
            entry(
                Kind::Outcome,
                "r1",
                1,
                "attempt",
                json!({"outcome": "refused"}),
            ),
            entry(
                Kind::Accounting,
                "r1",
                1,
                "refusals",
                json!({"count": 3, "sample": [
                    {"guard": "permission-deny-rule/Bash", "detail": "refused"}
                ]}),
            ),
        ];
        let account = fold("r1", &entries);
        match &account.acceptance.value {
            Acceptance::NotAttempted {
                reason,
                refusal_count,
            } => {
                assert_eq!(reason.word(), "attempt-refused");
                assert_eq!(*refusal_count, Some(3));
            }
            other => panic!("expected not-attempted, got {other:?}"),
        }
        assert_eq!(account.refusals.value, ["permission-deny-rule/Bash"]);
    }

    #[test]
    fn an_operations_records_are_neither_the_attempts_outcome_nor_its_refusal_count() {
        use statecraft_run::operation::{LEASE_SUBJECT, OPERATION_SUBJECT, REFUSED_SUBJECT};
        // Spec 048: a retry's outcome, a lease and a recorded refusal land
        // after the attempt's own records, and the fold must still read the
        // attempt's.
        let entries = vec![
            entry(
                Kind::Outcome,
                "r1",
                1,
                "attempt",
                json!({"outcome": "refused"}),
            ),
            entry(Kind::Accounting, "r1", 1, "refusals", json!({"count": 3})),
            entry(
                Kind::Accounting,
                "r1",
                1,
                LEASE_SUBJECT,
                json!({"state": "acquired", "count": 9}),
            ),
            entry(
                Kind::Accounting,
                "r1",
                1,
                REFUSED_SUBJECT,
                json!({"reason": "stale-version", "count": 9}),
            ),
            entry(
                Kind::Outcome,
                "r1",
                1,
                OPERATION_SUBJECT,
                json!({"outcome": "completed", "result": "launched"}),
            ),
        ];
        let account = fold("r1", &entries);
        match &account.acceptance.value {
            Acceptance::NotAttempted {
                reason,
                refusal_count,
            } => {
                assert_eq!(reason.word(), "attempt-refused");
                assert_eq!(*refusal_count, Some(3));
            }
            other => panic!("expected not-attempted, got {other:?}"),
        }
    }

    #[test]
    fn an_intent_with_no_outcome_shows_the_reconciliation_state_and_never_infers_one() {
        let entries = vec![entry(
            Kind::Intent,
            "r1",
            1,
            "prepare-workspace",
            json!({"baseCommit": "abc"}),
        )];
        let account = fold("r1", &entries);
        assert!(
            account
                .independent_result
                .value
                .contains("no outcome recorded")
        );
        for word in ["completed", "failed", "refused"] {
            assert!(
                !account.independent_result.value.contains(word),
                "no outcome may be inferred, and `{word}` appeared"
            );
        }
    }

    #[test]
    fn a_reconciled_intent_shows_unknown_as_unknown() {
        let entries = vec![
            entry(Kind::Intent, "r1", 1, "prepare-workspace", json!({})),
            entry(
                Kind::Reconciliation,
                "r1",
                1,
                "reconciliation",
                json!({"verdict": "unknown"}),
            ),
        ];
        let account = fold("r1", &entries);
        assert!(account.independent_result.value.contains("unknown"));
    }

    #[test]
    fn the_four_dimensions_of_an_unaccepted_run_are_absent_and_never_a_pass() {
        let entries = vec![entry(
            Kind::Outcome,
            "r1",
            1,
            "attempt",
            json!({"outcome": "completed"}),
        )];
        let account = fold("r1", &entries);
        let d = &account.dimensions.value;
        assert_eq!(d.integrity, Integrity::Unknown);
        assert_eq!(d.signature, Signature::Unknown);
        assert_eq!(d.issuer_trust, IssuerTrust::Unknown);
        assert_eq!(d.subject_binding, SubjectBinding::Unknown);
        assert!(matches!(account.admission.value, Admission::Refuse { .. }));
        // And the authority verdict is `not-recorded`, never a pass.
        assert!(!account.authority.value.may_accept_on_own_suite);
    }

    #[test]
    fn a_fold_ignores_every_other_runs_records() {
        let entries = vec![
            entry(
                Kind::Outcome,
                "r1",
                1,
                "attempt",
                json!({"outcome": "completed"}),
            ),
            entry(
                Kind::Outcome,
                "r2",
                1,
                "attempt",
                json!({"outcome": "failed"}),
            ),
        ];
        assert_eq!(fold("r1", &entries).independent_result.value, "completed");
        assert_eq!(fold("r2", &entries).independent_result.value, "failed");
    }

    // Spec 111: what `accept` appends (spec 082 section 3.5), as an entry.
    fn acceptance(attempt: u32, id: &str, word: &str, candidate: &str) -> Entry {
        entry(
            Kind::Evidence,
            "r1",
            attempt,
            statecraft_run::review::ACCEPTANCE_SUBJECT,
            json!({
                "id": id, "word": word, "candidate": candidate, "tree": "t",
                "base": "b", "policyDigest": "p", "receiptDigest": "d-".to_string() + id,
                "authorityPaths": [], "contract": {}
            }),
        )
    }

    // A judge session's bracket (spec 082 section 3.3), appended after the
    // attempt concluded: its outcome carries the judge's tools and no
    // attempt outcome word.
    fn judge_session(attempt: u32) -> Vec<Entry> {
        let subject = statecraft_run::review::JUDGE_INTENT_SUBJECT;
        vec![
            entry(
                Kind::Intent,
                "r1",
                attempt,
                subject,
                json!({"check": "acceptance", "slot": 1}),
            ),
            entry(
                Kind::Outcome,
                "r1",
                attempt,
                subject,
                json!({"verdict": "verdict-000001", "applied": ["Glob", "Grep", "Read"], "outcome": null}),
            ),
        ]
    }

    fn completed(attempt: u32, candidate: Option<&str>) -> Entry {
        let mut detail = json!({
            "outcome": "completed",
            "requested": ["turn-limit"],
            "applied": ["Bash", "Edit"],
            "agentClaim": "done"
        });
        if let Some(c) = candidate {
            detail["candidate"] =
                json!({"state": "committed", "commit": c, "tree": "t", "parent": "b"});
        }
        entry(Kind::Outcome, "r1", attempt, "attempt", detail)
    }

    #[test]
    fn run_show_reads_the_attempts_outcome_and_never_a_judge_sessions() {
        // R-1: attempt outcome, acceptance, then two judge sessions.
        let mut entries = vec![
            completed(1, Some("c1")),
            acceptance(1, "acceptance-000001", "accepted", "c1"),
        ];
        entries.extend(judge_session(1));
        entries.extend(judge_session(1));
        let account = fold("r1", &entries);
        assert_eq!(account.independent_result.value, "completed");
        assert_eq!(account.independent_result.from_record, "attempt#r1/1");
        assert_eq!(account.applied.value, ["Bash", "Edit"]);
        assert_eq!(account.applied.from_record, "attempt#r1/1");
        assert!(matches!(account.claim, Recorded::Present(_)));
        assert_eq!(account.acceptance.value.word(), "no-acceptance");
        assert_eq!(account.acceptance.from_record, "attempt#r1/1");
        // The attempt record alone still answers no-acceptance by name, and
        // never candidate-unidentified.
        assert!(matches!(
            account.acceptance.value,
            Acceptance::None {
                reason: crate::judged::NoAcceptance::SuiteDidNotRun { .. }
            }
        ));
    }

    #[test]
    fn run_show_reads_the_first_attempt_outcome_of_the_latest_attempt() {
        // R-1: a second outcome for a concluded attempt does not rewrite it,
        // as `session::runs` reads it, and a later attempt's is the one read.
        let refused = entry(
            Kind::Outcome,
            "r1",
            1,
            "attempt",
            json!({"outcome": "refused"}),
        );
        let again = entry(
            Kind::Outcome,
            "r1",
            2,
            "attempt",
            json!({"outcome": "failed"}),
        );
        let entries = vec![refused, completed(2, None), again];
        let account = fold("r1", &entries);
        assert_eq!(account.independent_result.value, "completed");
        assert_eq!(account.independent_result.from_record, "attempt#r1/2");
    }

    #[test]
    fn run_show_shows_the_acceptance_in_force_naming_its_record() {
        // R-2: the latest acceptance of the attempt, named by its identity.
        let mut entries = vec![
            completed(4, Some("c4")),
            acceptance(4, "acceptance-000004", "failed", "c4"),
            acceptance(4, "acceptance-000005", "accepted", "c4"),
        ];
        entries.extend(judge_session(4));
        let account = fold("r1", &entries);
        let Recorded::Present(in_force) = &account.acceptance_in_force else {
            panic!(
                "expected an acceptance in force, got {:?}",
                account.acceptance_in_force
            );
        };
        assert_eq!(in_force.from_record, "acceptance-000005#r1/4");
        assert_eq!(in_force.value.acceptance, "accepted");
        assert_eq!(in_force.value.attempt, 4);
        assert_eq!(in_force.value.candidate.as_deref(), Some("c4"));
        assert_eq!(
            in_force.value.receipt_digest.as_deref(),
            Some("d-acceptance-000005")
        );
        let wire = serde_json::to_value(&account).unwrap();
        assert_eq!(wire["acceptanceInForce"]["value"]["acceptance"], "accepted");
        assert_eq!(
            wire["acceptanceInForce"]["from_record"],
            "acceptance-000005#r1/4"
        );
        assert!(account.render().contains(
            "acceptance in force (acceptance-000005#r1/4): accepted, candidate c4, receipt d-acceptance-000005"
        ));
        assert!(
            account
                .render()
                .contains("independent result (attempt#r1/4): completed")
        );
    }

    #[test]
    fn run_show_carries_the_acceptance_reason_word() {
        // R-2: a reason word recorded by `accept` is shown with its word.
        let mut not = acceptance(1, "acceptance-000001", "no-acceptance", "c1");
        not.detail["reason"] = json!("authority-change");
        let account = fold("r1", &[completed(1, Some("c1")), not]);
        assert!(account.render().contains(
            "acceptance in force (acceptance-000001#r1/1): no-acceptance: authority-change, candidate c1"
        ));
    }

    #[test]
    fn run_show_names_an_acceptance_for_another_candidate_or_attempt_stale() {
        // R-3: another candidate's acceptance is stale.
        let other = fold(
            "r1",
            &[
                completed(1, Some("c1")),
                acceptance(1, "acceptance-000001", "accepted", "c0"),
            ],
        );
        assert_eq!(other.acceptance_in_force, Recorded::Absent(Absence::Stale));
        // An earlier attempt's acceptance is stale for the latest attempt.
        let earlier = fold(
            "r1",
            &[
                completed(1, Some("c1")),
                acceptance(1, "acceptance-000001", "accepted", "c1"),
                completed(2, Some("c2")),
            ],
        );
        assert_eq!(
            earlier.acceptance_in_force,
            Recorded::Absent(Absence::Stale)
        );
        assert!(earlier.render().contains("acceptance in force: stale"));
        // An attempt that recorded no candidate shows the acceptance's own.
        let unrecorded = fold(
            "r1",
            &[
                completed(1, None),
                acceptance(1, "acceptance-000001", "accepted", "c9"),
            ],
        );
        assert!(matches!(
            unrecorded.acceptance_in_force,
            Recorded::Present(_)
        ));
    }

    #[test]
    fn run_show_says_not_recorded_for_a_run_nobody_accepted() {
        // I-1: the honest answers stand.
        let mut entries = vec![completed(1, Some("c1"))];
        entries.extend(judge_session(1));
        let account = fold("r1", &entries);
        assert_eq!(account.acceptance.value.word(), "no-acceptance");
        assert_eq!(
            account.acceptance_in_force,
            Recorded::Absent(Absence::NotRecorded)
        );
        assert!(
            account
                .render()
                .contains("acceptance in force: not-recorded")
        );
        assert_eq!(
            serde_json::to_value(&account).unwrap()["acceptanceInForce"],
            "not-recorded"
        );
        // An unreadable acceptance record counts toward nothing.
        let broken = entry(
            Kind::Evidence,
            "r1",
            1,
            statecraft_run::review::ACCEPTANCE_SUBJECT,
            json!({"id": "acceptance-000001"}),
        );
        let account = fold("r1", &[completed(1, Some("c1")), broken]);
        assert_eq!(
            account.acceptance_in_force,
            Recorded::Absent(Absence::NotRecorded)
        );
    }

    #[test]
    fn an_agent_claim_is_kept_in_a_field_named_for_a_claim() {
        let entries = vec![entry(
            Kind::Outcome,
            "r1",
            1,
            "attempt",
            json!({"outcome": "completed", "agentClaim": "I finished the work"}),
        )];
        let account = fold("r1", &entries);
        match &account.claim {
            Recorded::Present(Statement::Narrative { text }) => {
                assert_eq!(text, "I finished the work");
            }
            other => panic!("a claim is a narrative, not a result: {other:?}"),
        }
        assert!(account.render().contains("not a result"));
    }
}
