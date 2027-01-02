//! What the reader supplies for a delegated decision (spec 170 sections 3.3 to
//! 3.6, spec 184 section 3): each case starts from a bundle whose decision
//! meets every condition up to the evidence of independence, and changes one
//! thing: a record of the decision, or the host's records of the run (spec 216).

use serde_json::{Value as Json, json};
use statecraft_envelope::bundle::{AdmissionCheck, verify};

use super::delegated_bundle::PLATFORM;
use super::delegated_setup::{
    AUTHOR, Erased, Line, OTHER, Setup, THIRD, TREE, accepted, built, judged_run, session, verdict,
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
            ("evidence", "authoring-record-unsigned"),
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
    records.push(session(23, "second").second().by(Some(OTHER)));
    records.push(accepted(2, 24, TREE).second().by(Some(OTHER)));
    let mut s = Setup {
        records,
        critical: true,
        ..Setup::default()
    };
    assert_eq!(failed(&s), ("evidence", "judge-from-authoring-host"));
    s.critical = false;
    assert_eq!(failed(&s), ("chain", "no-owner-key-set"));
    // The decision's own block names the first host (spec 222 section 3.2).
    s.decides = Some(("run-7", "2"));
    assert_eq!(failed(&s), ("not-self-made", "authoring-attempt"));
}

const HOLDS: (&str, &str) = ("chain", "no-owner-key-set");
const SAME: (&str, &str) = ("evidence", "same-session");
/// No acceptance is in force.
const NONE: (&str, &str) = ("evidence", "no-acceptance");

/// The run judged in `judge`'s session, with `more` beside it.
fn judged_by(judge: &str, more: Vec<Line>) -> Setup {
    let mut records = judged_run();
    records[2].detail["reviewJudge"]["session"] = json!(judge);
    records.extend(more);
    Setup {
        records,
        ..Setup::default()
    }
}

fn other_tree() -> String {
    "ab".repeat(20)
}

/// An acceptance without a candidate, submitted for the commit its attempt
/// started from.
fn without(id: u32, second: u32) -> Line {
    let mut line = accepted(id, second, TREE);
    line.detail["word"] = json!("no-acceptance");
    line.detail["candidate"] = Json::Null;
    line.detail["tree"] = Json::Null;
    line.submitted = other_tree();
    line
}

/// Spec 222 section 3.7: an attempt whose acceptance of this tree a later one
/// replaced is still an author of it.
#[test]
fn replaced_author_is_still_compared_with_the_judge() {
    let second = || {
        vec![
            session(23, "second").second(),
            accepted(2, 24, TREE).second(),
        ]
    };
    for (name, later) in [
        ("other content", accepted(3, 28, &other_tree())),
        ("no tree", without(3, 28)),
    ] {
        let mut more = second();
        more.push(later.second());
        assert_eq!(failed(&judged_by("second", more.clone())), SAME, "{name}");
        assert_eq!(failed(&judged_by("third", more.clone())), HOLDS, "{name}");
        let mut s = judged_by("third", more.clone());
        s.decides = Some(("run-7", "2"));
        assert_eq!(failed(&s), ("not-self-made", "authoring-attempt"), "{name}");
        // Without its session record, and with its replaced acceptance lost.
        let s = judged_by("third", more[1..].to_vec());
        let none = ("evidence", "authoring-session-unrecorded");
        assert_eq!(failed(&s), none, "{name}");
        let mut s = judged_by("third", more.clone());
        s.gone = vec![4];
        assert_eq!(failed(&s), none, "{name}");
        // A critical kind: the other attempt is another host's, as is the judge.
        let more = more.into_iter().map(|l| l.by(Some(OTHER))).collect();
        let mut s = judged_by("third", more);
        s.critical = true;
        s.records[2].signed = Some(OTHER);
        let host = ("evidence", "judge-from-authoring-host");
        assert_eq!(failed(&s), host, "{name}");
    }
    // It never had one of this tree.
    let mut more = second();
    more[1] = accepted(2, 24, &other_tree()).second();
    assert_eq!(failed(&judged_by("second", more)), HOLDS);
}

/// Spec 222 section 3.3: a replaced acceptance carries no decision.
#[test]
fn replaced_author_rests_no_decision_on_its_acceptance() {
    // The registered attempt was accepted again without a candidate.
    let s = judged_by("judge", vec![without(2, 28)]);
    assert_eq!(failed(&s).0, "evidence");
    assert_ne!(failed(&s), HOLDS);
    // Accepted again, and judged only before.
    let s = judged_by("judge", vec![accepted(2, 28, TREE)]);
    assert_eq!(failed(&s), ("evidence", "no-judge"));
}

/// Spec 222 section 3.2: an attempt is one host's.
#[test]
fn replaced_author_is_one_hosts_attempt() {
    // Another host's run with the same name and number.
    let twin = |tree: &str| {
        vec![
            session(23, "twin").by(Some(OTHER)),
            accepted(2, 24, tree).by(Some(OTHER)),
        ]
    };
    for judge in ["writer", "twin"] {
        assert_eq!(failed(&judged_by(judge, twin(TREE))), SAME, "{judge}");
    }
    assert_eq!(failed(&judged_by("third", twin(TREE))), HOLDS);
    // It wrote other content: it replaces nothing and is no author.
    assert_eq!(failed(&judged_by("writer", twin(&other_tree()))), SAME);
    assert_eq!(failed(&judged_by("twin", twin(&other_tree()))), HOLDS);
    // An unsigned later one replaces nothing either.
    let later = vec![accepted(2, 24, &other_tree()).by(None)];
    assert_eq!(failed(&judged_by("judge", later)), HOLDS);
    // Nor does either take the other attempt's work away.
    for signed in [Some(OTHER), None] {
        let more = vec![
            session(23, "second").second(),
            accepted(2, 24, TREE).second(),
            accepted(3, 25, &other_tree()).second().by(signed),
        ];
        assert_eq!(failed(&judged_by("second", more.clone())), SAME);
        assert_eq!(failed(&judged_by("third", more)), HOLDS);
    }

    // An unsigned one of this content shows no host, so nobody's session.
    let unsigned = ("evidence", "authoring-record-unsigned");
    let mut more = vec![
        session(23, "second").second(),
        accepted(2, 24, TREE).second().by(None),
    ];
    assert_eq!(failed(&judged_by("third", more.clone())), unsigned);
    // Beside a signed one of the same attempt it adds nothing.
    more.push(accepted(3, 25, TREE).second());
    assert_eq!(failed(&judged_by("third", more.clone())), HOLDS);
    assert_eq!(failed(&judged_by("second", more)), SAME);
}

/// Spec 222 section 3.2: a record that two hosts' keys signed is nobody's,
/// whichever line stands first.
#[test]
fn replaced_author_is_not_taken_by_a_second_signature() {
    let unsigned = ("evidence", "authoring-record-unsigned");
    for (first, then) in [(AUTHOR, OTHER), (OTHER, AUTHOR)] {
        let both = |line: Line| line.by_both(first, then);
        let second = |acceptance: Line| {
            vec![
                session(23, "second").second(),
                acceptance.second(),
                // The second host's own records of an attempt of that name.
                session(24, "twin").second().by(Some(OTHER)),
                accepted(3, 25, TREE).second().by(Some(OTHER)),
            ]
        };
        let named = second(both(accepted(2, 24, TREE)));
        assert_eq!(failed(&judged_by("second", named)), unsigned, "{first}");
        let mut none = without(2, 24);
        none.submitted = TREE.into();
        let s = judged_by("second", second(both(none)));
        assert_eq!(failed(&s), unsigned, "{first}");
        // Of other content, it says nothing of this one and replaces nothing.
        let elsewhere = second(both(accepted(2, 24, &other_tree())));
        assert_eq!(failed(&judged_by("third", elsewhere)), HOLDS, "{first}");
        // Later than an acceptance of this content, it takes no author away.
        let stays = vec![
            session(23, "second").second(),
            accepted(2, 24, TREE).second(),
            both(accepted(3, 25, &other_tree())).second(),
        ];
        let s = judged_by("second", stays.clone());
        assert_eq!(failed(&s), SAME, "{first}");
        assert_eq!(failed(&judged_by("third", stays)), HOLDS, "{first}");
        // Later than what the registered attempt stands on, it leaves none in
        // force. Earlier, it says nothing.
        let later = vec![both(accepted(2, 24, &other_tree()))];
        assert_eq!(failed(&judged_by("judge", later)), NONE, "{first}");
        let earlier = vec![both(accepted(0, 24, &other_tree()))];
        assert_eq!(failed(&judged_by("judge", earlier)), HOLDS, "{first}");
        // It takes no author away whose last acceptance names no tree, and
        // neither does one of its own host beside one without a number.
        let mut none = without(3, 24).second();
        none.submitted = TREE.into();
        let writer = |more: Vec<Line>| {
            let mut all = vec![session(23, "second").second(), none.clone()];
            all.extend(more.into_iter().map(Line::second));
            failed(&judged_by("second", all))
        };
        let mut unnumbered = accepted(6, 26, &other_tree());
        unnumbered.detail.as_object_mut().unwrap().remove("id");
        let own = accepted(5, 25, &other_tree());
        assert_eq!(writer(vec![own.clone()]), HOLDS, "{first}");
        assert_eq!(writer(vec![both(own.clone())]), SAME, "{first}");
        for open in [unnumbered.clone(), both(unnumbered)] {
            assert_eq!(writer(vec![own.clone(), open]), SAME, "{first}");
        }
        // The registered attempt's own acceptance, session and judge.
        for (i, expected) in [
            (0, unsigned),
            (1, unsigned),
            (2, ("evidence", "evidence-unsigned")),
        ] {
            let mut s = judged_by("judge", vec![]);
            s.records[i] = both(s.records[i].clone());
            assert_eq!(failed(&s), expected, "{first} {i}");
        }
        let findings = verdict(26, "findings", "strict", &judged_run()[1].digest());
        let s = judged_by("judge", vec![both(findings)]);
        assert_eq!(failed(&s), ("evidence", "judge-findings"), "{first}");
    }
    // Two other hosts say nothing of the registered attempt.
    for (first, then) in [(OTHER, THIRD), (THIRD, OTHER)] {
        let theirs = accepted(2, 24, &other_tree()).by_both(first, then);
        let s = judged_by("judge", vec![theirs]);
        assert_eq!(failed(&s), HOLDS, "{first}");
    }
    // Two lines of one host are that host's.
    let mut s = judged_by("judge", vec![]);
    for line in &mut s.records {
        *line = line.clone().by_both(AUTHOR, AUTHOR);
    }
    assert_eq!(failed(&s), HOLDS);
}

/// Spec 222 section 3.2: the number alone says which acceptance is last.
#[test]
fn replaced_author_is_read_by_the_number_of_its_acceptance() {
    // The later number, and an earlier time.
    let mut s = judged_by("judge", vec![]);
    s.records.insert(0, accepted(0, 29, &other_tree()));
    assert_eq!(failed(&s), HOLDS);
    // Two with one number that differ.
    let s = judged_by("judge", vec![accepted(1, 29, &other_tree())]);
    assert_ne!(failed(&s), HOLDS);
    assert_eq!(failed(&s).0, "evidence");
    // One without a number, beside the one with it, by one host or by two.
    let bare = |mut line: Line| {
        line.detail.as_object_mut().unwrap().remove("id");
        line
    };
    let beside = bare(accepted(2, 29, &other_tree()));
    for line in [beside.clone(), beside.by_both(AUTHOR, OTHER)] {
        assert_eq!(failed(&judged_by("judge", vec![line])), NONE);
    }
    // And alone, with the judge on it.
    let alone = |by: fn(Line) -> Line| {
        let mut s = judged_by("judge", vec![]);
        s.records[1] = by(bare(s.records[1].clone()));
        s.records[2].detail["acceptance"] = json!(s.records[1].digest());
        failed(&s)
    };
    assert_eq!(alone(|l| l), NONE);
    let both = alone(|l| l.by_both(AUTHOR, OTHER));
    assert_eq!(both, ("evidence", "authoring-record-unsigned"));
    // Two with one number, one of them without a tree, for a revision of this one.
    let second = |id| {
        let mut none = without(id, 25).second();
        none.submitted = TREE.into();
        vec![
            session(23, "second").second(),
            accepted(2, 24, &other_tree()).second(),
            none,
        ]
    };
    assert_eq!(failed(&judged_by("second", second(2))), SAME);
    // Replaced by the one of other content, it makes no author.
    assert_eq!(failed(&judged_by("second", second(1))), HOLDS);
}

/// Spec 222 section 3.4: a lost record that is shown to be a session record.
#[test]
fn replaced_author_lost_session_records() {
    let none = ("evidence", "authoring-session-unrecorded");
    let lost = |line: Line| {
        let mut s = judged_by("judge", vec![line]);
        s.gone = vec![3];
        failed(&s)
    };
    let kind = ["kind", "subject"];
    let whose = ["kind", "subject", "run_id", "attempt"];
    let own = session(24, "again");
    assert_eq!(lost(own.clone().claiming(&kind)), HOLDS);
    assert_eq!(lost(own.clone().second().claiming(&whose)), HOLDS);
    assert_eq!(lost(own.clone().claiming(&whose)), none);
    assert_eq!(lost(own.clone()), none);
    assert_eq!(lost(own.claiming(&["kind"])), none);
    assert_eq!(lost(accepted(2, 24, TREE).claiming(&whose)), none);
    let unkinded = session(24, "again").claiming(&["subject", "run_id"]);
    assert_eq!(lost(unkinded), none);
    // One that is there is read, whatever its claim says.
    let there = session(24, "judge").claiming(&kind);
    assert_eq!(failed(&judged_by("judge", vec![there])), SAME);
    // The author's only one.
    let mut s = judged_by("judge", vec![]);
    s.records[0].claimed = s.records[0].clone().claiming(&kind).claimed;
    s.gone = vec![0];
    assert_eq!(failed(&s), none);
}
