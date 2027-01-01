//! Spec 154 section 3.11: a run's spec is read from what its intent records,
//! and never from the run's name.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use serde_json::{Value, json};
use statecraft_environment::time::FixedClock;
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::session::{self, INTENT_SUBJECT, IntentDetail};
use statecraft_run::spec_return as returns;

const SPEC: &str = "107-x";
const FIRST: &str = "107-x.0123456789abcdef0123456789abcdef";
const SECOND: &str = "107-x.fedcba9876543210fedcba9876543210";

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let f = Self {
            target: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        for args in [
            &["init", "--quiet"][..],
            &["config", "user.name", "fixture"],
            &["config", "user.email", "fixture@example.com"],
            &["commit", "--quiet", "--allow-empty", "-m", "base"],
        ] {
            let mut git = hermetic_git::command();
            let done = git.args(args).current_dir(f.target.path()).status();
            assert!(done.unwrap().success());
        }
        f
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }
}

/// One attempt intent, as an earlier launch left it.
fn intent(chain: &mut Chain, run: &str, attempt: u32, detail: Value) {
    let entry = Entry {
        kind: Kind::Intent,
        run_id: run.into(),
        attempt,
        subject: INTENT_SUBJECT.into(),
        idempotency_key: None,
        detail,
        effect_id: Identity::Absent,
    };
    let id = format!("fixture/{}", chain.records().len());
    chain.append(&id, "2026-12-31T00:00:00Z", &entry).unwrap();
}

#[test]
fn run_spec_is_read_from_the_intent_and_from_the_name_only_without_it() {
    let f = Fixture::new();
    let mut chain = f.chain();
    for run in [FIRST, SECOND] {
        intent(&mut chain, run, 1, json!({"spec": SPEC}));
    }
    intent(&mut chain, "108-y", 1, json!({}));
    let revision = returns::run_id("109-z", "return-000001");
    let revise = json!({"return": "return-000001"});
    intent(&mut chain, &revision, 1, json!({"revise": revise}));
    // A delegated revision has the form of every delegated run.
    let delegated = "109-z.0123456789abcdef0123456789abcdef";
    let detail = json!({"spec": "109-z", "revise": revise});
    intent(&mut chain, delegated, 1, detail);
    // A member that is no spec id decides nothing.
    for (run, spec) in [("110-a", json!("")), ("111-b", json!(7))] {
        intent(&mut chain, run, 1, json!({"spec": spec}));
    }

    for (run, spec, is_revision) in [
        (FIRST, SPEC, false),
        (SECOND, SPEC, false),
        ("108-y", "108-y", false),
        (revision.as_str(), "109-z", true),
        (delegated, "109-z", true),
        ("110-a", "110-a", false),
        ("111-b", "111-b", false),
        // No record of it at all, whatever its name looks like.
        (
            "112-c.0123456789abcdef0123456789abcdef",
            "112-c.0123456789abcdef0123456789abcdef",
            false,
        ),
    ] {
        assert_eq!(returns::spec_of_run(&chain, run), spec, "{run}");
        let revises = returns::revision_of_run(&chain, run).is_some();
        assert_eq!(revises, is_revision, "{run}");
    }
}

/// The last run that builds a spec, whatever it is called; a revision of a
/// draft is none.
#[test]
fn run_spec_finds_the_latest_run_that_builds_it() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let latest = |chain: &Chain, spec| returns::latest_build_of(chain, spec);
    assert_eq!(latest(&chain, SPEC), None);
    intent(&mut chain, SPEC, 1, json!({}));
    assert_eq!(latest(&chain, SPEC).as_deref(), Some(SPEC));
    intent(&mut chain, FIRST, 1, json!({"spec": SPEC}));
    intent(&mut chain, "108-y", 1, json!({}));
    assert_eq!(latest(&chain, SPEC).as_deref(), Some(FIRST));
    intent(
        &mut chain,
        SECOND,
        1,
        json!({"spec": SPEC, "revise": {"return": "return-000001"}}),
    );
    assert_eq!(latest(&chain, SPEC).as_deref(), Some(FIRST));
    assert_eq!(latest(&chain, FIRST), None);
}

/// Section 3.1: a number can be left out, and the next attempt takes the one
/// after the highest. A later intent records the spec too.
#[test]
fn run_spec_and_the_next_number_hold_over_a_number_left_out() {
    let f = Fixture::new();
    let mut chain = f.chain();
    intent(&mut chain, FIRST, 1, json!({"spec": SPEC}));
    intent(&mut chain, FIRST, 3, json!({"spec": SPEC}));
    let numbers = |chain: &Chain| {
        let runs = session::runs(chain);
        let run = runs.iter().find(|r| r.id == FIRST).unwrap();
        let held: Vec<u32> = run.attempts.iter().map(|a| a.number).collect();
        (held, run.next_attempt())
    };
    assert_eq!(numbers(&chain), (vec![1, 3], 4));
    for (attempt, subject) in [1, 3].map(|n| (n, session::OUTCOME_SUBJECT)) {
        let entry = Entry {
            kind: Kind::Outcome,
            run_id: FIRST.into(),
            attempt,
            subject: subject.into(),
            idempotency_key: None,
            detail: json!({"outcome": "failed"}),
            effect_id: Identity::Absent,
        };
        let id = format!("outcome/{attempt}");
        chain.append(&id, "2026-12-31T00:00:00Z", &entry).unwrap();
    }
    assert!(returns::records_spec(&chain, FIRST));
    let detail = IntentDetail {
        spec: Some(SPEC),
        ..IntentDetail::default()
    };
    let target = f.target.path();
    let begun =
        session::begin_with(&mut chain, target, FIRST, "HEAD", &FixedClock(0), &detail).unwrap();
    assert_eq!(begun.attempt, 4);
    assert_eq!(numbers(&chain).0, [1, 3, 4]);
    let written = chain
        .entries()
        .into_iter()
        .rfind(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT && e.run_id == FIRST);
    assert_eq!(written.unwrap().detail["spec"], SPEC);
}
