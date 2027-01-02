//! What the reader supplies for a delegated decision (spec 170 sections 3.3 to
//! 3.6, spec 184 section 3): each case starts from a bundle whose decision
//! meets every condition up to the evidence of independence, and changes one
//! thing: a record of the decision, or the host's records of the run (spec 216).

use serde_json::{Value as Json, json};
use statecraft_envelope::bundle::{AdmissionCheck, verify};

use super::delegated_bundle::PLATFORM;
use super::delegated_setup::{
    Erased, Line, OTHER, Setup, TREE, accepted, built, judged_run, session, verdict,
};

/// The condition the one decision fails, and the reason within it.
fn failed(s: &Setup) -> (&'static str, &'static str) {
    let b = built(s);
    let v = verify(&b.bundle, &b.pinned, PLATFORM, Some(&b.policy));
    assert_eq!(v.divergence, None);
    // A cell that had counted it: the admission is not reproduced.
    assert!(
        matches!(&v.admission, AdmissionCheck::Diverged { recorded, reproduced }
            if recorded == "admit" && reproduced == "refuse"),
        "{:?}",
        v.admission
    );
    assert_eq!(v.delegated_counts.len(), 1);
    let count = v.delegated_counts[&b.decision];
    assert!(!count.counted);
    let why = count.failed.unwrap();
    (why.condition, why.reason)
}

/// With every record the reader reads today, what is missing is the evidence
/// of independence, and nothing before it: conditions 1 to 6 of spec 170
/// section 3.3 are met from the bundle's own records.
#[test]
fn a_whole_delegated_decision_lacks_only_the_evidence_of_independence() {
    assert_eq!(
        failed(&Setup::default()),
        ("evidence", "authoring-session-unrecorded")
    );
}

/// Each record is read and not assumed: without it, or with another in its
/// place, the decision fails that record's own condition.
#[test]
fn each_record_of_a_delegated_decision_is_read_from_the_bundle() {
    type Change = fn(&mut Setup);
    let cases: [(Change, (&str, &str)); 10] = [
        (|s| s.tree = false, ("evidence", "no-candidate")),
        (|s| s.base = false, ("authoring-attempt", "base-not-named")),
        // A person's assurance is no delegate's signature.
        (
            |s| s.confirmed = "passkey",
            ("act", "not-bound-to-registration"),
        ),
        // The act was taken under another chain than `via` names.
        (
            |s| s.chain = Some("00"),
            ("act", "not-bound-to-registration"),
        ),
        (|s| s.recorded = false, ("chain", "no-chain-record")),
        (|s| s.forged = true, ("human-root", "grant-act-absent")),
        (
            |s| s.tenant = "tenant-2",
            ("human-root", "grant-act-absent"),
        ),
        (
            |s| s.grants = "bot-2",
            ("human-root", "grant-names-another-delegate"),
        ),
        (|s| s.ends = 1, ("unexpired-unrevoked", "expired")),
        (|s| s.revoked = true, ("unexpired-unrevoked", "revoked")),
    ];
    for (i, (change, expected)) in cases.into_iter().enumerate() {
        let mut s = Setup::default();
        change(&mut s);
        assert_eq!(failed(&s), expected, "case {i}");
    }
}

/// Specs 170 section 3.4 and 216 section 3.5, from a whole bundle: with the
/// run's own records the evidence holds, and what is missing then is the owner
/// key set. Each row changes one of those records.
#[test]
fn the_runs_records_are_read_from_a_whole_bundle() {
    type Change = fn(&mut Setup);
    let cases: [(&str, Change, (&str, &str)); 13] = [
        ("whole", |_| {}, ("chain", "no-owner-key-set")),
        (
            "no session record",
            |s| drop(s.records.remove(0)),
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "a session record with no session",
            |s| s.records[0].detail["session"] = Json::Null,
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "an unsigned session record",
            |s| s.records[0].signed = None,
            ("evidence", "authoring-record-unsigned"),
        ),
        (
            "no acceptance",
            |s| drop(s.records.remove(1)),
            ("evidence", "no-acceptance"),
        ),
        (
            "an unsigned acceptance",
            |s| s.records[1].signed = None,
            ("evidence", "evidence-unsigned"),
        ),
        (
            "an acceptance of another tree",
            |s| s.records[1] = accepted(1, 21, &"ab".repeat(20)),
            ("evidence", "acceptance-tree-mismatch"),
        ),
        (
            "no judge",
            |s| drop(s.records.remove(2)),
            ("evidence", "no-judge"),
        ),
        (
            "a judge in the author's session",
            |s| s.records[2].detail["reviewJudge"]["session"] = json!("writer"),
            ("evidence", "same-session"),
        ),
        (
            "a judge with findings",
            |s| s.records[2].detail["verdict"] = json!("findings"),
            ("evidence", "judge-findings"),
        ),
        (
            "a critical kind judged on the author's host",
            |s| s.critical = true,
            ("evidence", "judge-from-authoring-host"),
        ),
        (
            "a run record erased",
            |s| s.erased = Erased::Record,
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "an artifact that no longer says what it was",
            |s| s.erased = Erased::Kind,
            ("evidence", "authoring-session-unrecorded"),
        ),
    ];
    for (name, change, expected) in cases {
        let mut s = Setup {
            records: judged_run(),
            ..Setup::default()
        };
        change(&mut s);
        assert_eq!(failed(&s), expected, "{name}");
    }
}

/// The judge's record signed by another enrolled host: for a critical kind too
/// the evidence holds.
#[test]
fn a_judge_on_another_host_serves_a_critical_kind() {
    let mut s = Setup {
        records: judged_run(),
        critical: true,
        ..Setup::default()
    };
    s.records[2].signed = Some(OTHER);
    assert_eq!(failed(&s), ("chain", "no-owner-key-set"));
}

/// Spec 219 section 3.6, the rows whose result is the decision's, from a whole
/// bundle. The run's second attempt is accepted with the same tree, and each
/// row says what else the bundle holds. Where the spec says that the decision
/// counts, what is missing is the owner key set.
#[test]
fn same_tree_authors_and_findings_are_read_from_a_whole_bundle() {
    type Change = fn(&mut Vec<Line>);
    const HOLDS: (&str, &str) = ("chain", "no-owner-key-set");
    const SAME: (&str, &str) = ("evidence", "same-session");
    const FINDINGS: (&str, &str) = ("evidence", "judge-findings");
    let other = || "ab".repeat(20);
    let as_other = |records: &mut Vec<Line>| {
        records[2].detail["reviewJudge"]["session"] = json!("second");
    };
    let case = |name: &str, change: &dyn Fn(&mut Vec<Line>), expected| {
        let mut records = judged_run();
        records.push(session(23, "second").second());
        records.push(accepted(2, 24, TREE).second());
        change(&mut records);
        let s = Setup {
            records,
            ..Setup::default()
        };
        assert_eq!(failed(&s), expected, "{name}");
    };
    case("a judge in a third session", &|_| {}, HOLDS);
    case("the judge in the other author's session", &as_other, SAME);
    case(
        "the same, and the other acceptance reads failed",
        &|r| {
            as_other(r);
            r[4].detail["word"] = json!("failed");
        },
        SAME,
    );
    case(
        "the other author recorded no session",
        &|r| drop(r.remove(3)),
        ("evidence", "authoring-session-unrecorded"),
    );
    case(
        "the other attempt wrote another tree",
        &|r| {
            as_other(r);
            r[4] = accepted(2, 24, &other()).second();
        },
        HOLDS,
    );
    case(
        "its records are not in the bundle",
        &|r| {
            as_other(r);
            r.truncate(3);
        },
        HOLDS,
    );
    let no_tree: Change = |r| r[4].detail["tree"] = Json::Null;
    case(
        "it names no tree, submitted for this one",
        &|r| {
            as_other(r);
            no_tree(r);
        },
        SAME,
    );
    case(
        "it names no tree, submitted for another",
        &|r| {
            as_other(r);
            no_tree(r);
            r[4].submitted = other();
        },
        HOLDS,
    );
    // Findings beside the judge's `no-findings`.
    let on_first = judged_run()[1].digest();
    let found = |acceptance: &str| verdict(25, "findings", "strict", acceptance);
    let unsigned = |mut line: Line| {
        line.signed = None;
        line
    };
    // The first attempt is accepted again, and judged again.
    let again = |r: &mut Vec<Line>, findings: Line| {
        let acceptance = accepted(3, 26, TREE);
        let digest = acceptance.digest();
        r.push(findings);
        r.push(acceptance);
        r.push(verdict(27, "no-findings", "judge", &digest));
    };
    case(
        "judged again without findings",
        &|r| again(r, verdict(25, "no-verdict", "strict", &on_first)),
        HOLDS,
    );
    case(
        "under an earlier acceptance",
        &|r| again(r, found(&on_first)),
        FINDINGS,
    );
    case(
        "the same, unsigned",
        &|r| again(r, unsigned(found(&on_first))),
        FINDINGS,
    );
    case(
        "in the other attempt",
        &|r| r.push(found(&r[4].digest()).second()),
        FINDINGS,
    );
    case(
        "an operator waived it",
        &|r| {
            let findings = found(&on_first);
            let waives = json!({"value": "land", "waived": [findings.digest()]});
            r.push(findings);
            r.push(Line::new("review-decision", 26, waives));
        },
        FINDINGS,
    );
    let absent = "cd".repeat(32);
    let elsewhere = |mut line: Line| {
        line.submitted = other();
        line
    };
    case(
        "on an acceptance that is not in the bundle",
        &|r| r.push(found(&absent)),
        FINDINGS,
    );
    case(
        "the same, submitted for another tree",
        &|r| r.push(elsewhere(found(&absent))),
        HOLDS,
    );
    // A third attempt whose acceptance names no tree; it has a session.
    let third = |r: &mut Vec<Line>, mut acceptance: Line| {
        let mut own = session(28, "third");
        let mut findings = found("");
        for line in [&mut own, &mut acceptance, &mut findings] {
            line.attempt = 3;
        }
        findings.detail["acceptance"] = json!(acceptance.digest());
        findings.submitted.clone_from(&acceptance.submitted);
        r.extend([own, acceptance, findings]);
    };
    let mut none = accepted(4, 29, TREE);
    none.detail["tree"] = Json::Null;
    case(
        "on one that names no tree",
        &|r| third(r, none.clone()),
        FINDINGS,
    );
    case(
        "the same, submitted for another tree, too",
        &|r| third(r, elsewhere(none.clone())),
        HOLDS,
    );
    case(
        "about another tree",
        &|r| third(r, accepted(4, 29, &other())),
        HOLDS,
    );
}

/// The other author's host is an author's host: its judge does not serve a
/// critical kind. The deciding attempt is none of the authors.
#[test]
fn same_tree_author_binds_the_host_and_the_deciding_attempt() {
    let mut records = judged_run();
    records[2].signed = Some(OTHER);
    let mut own = session(23, "second").second();
    own.signed = Some(OTHER);
    records.push(own);
    records.push(accepted(2, 24, TREE).second());
    let mut s = Setup {
        records,
        critical: true,
        ..Setup::default()
    };
    assert_eq!(failed(&s), ("evidence", "judge-from-authoring-host"));
    s.critical = false;
    assert_eq!(failed(&s), ("chain", "no-owner-key-set"));
    s.decides = Some(("run-7", "2"));
    assert_eq!(failed(&s), ("not-self-made", "authoring-attempt"));
}
