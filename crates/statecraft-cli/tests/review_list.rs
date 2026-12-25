//! Spec 125 sections 3.3 and 3.4 through the binary: `review list` says of
//! every run what `review show` says of one, `run list` carries each
//! attempt's recorded times, and neither changes a byte.
#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::{Fixture, RUN, no_findings};
use serde_json::{Value, json};
use statecraft_run::Identity;
use statecraft_run::record::{Entry, Kind};
use statecraft_run::review::{self, DELIVERY_SUBJECT, Delivery, Effect};
use std::path::{Path, PathBuf};

fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let bytes = (!path.is_dir()).then(|| std::fs::read(&path).unwrap());
            if bytes.is_none() {
                dirs.push(path.clone());
            }
            out.push((path, bytes));
        }
    }
    out.sort();
    out
}

/// A read's answer, asserting that it changed nothing.
fn read(f: &Fixture, args: &[&str]) -> (i32, Value) {
    // Constructing the command prepares the fixture's token first.
    drop(f.command(args));
    let before = (tree(f.home.path()), tree(f.target.path()));
    let answer = f.json(args);
    assert!(
        before == (tree(f.home.path()), tree(f.target.path())),
        "{args:?} changed a file"
    );
    answer
}

fn append(
    f: &Fixture,
    run: &str,
    attempt: u32,
    kind: Kind,
    subject: &str,
    detail: Value,
    at: &str,
) {
    let mut chain = f.chain();
    let id = format!("{run}/{attempt}/{subject}/{}", chain.records().len());
    let entry = Entry {
        kind,
        run_id: run.into(),
        attempt,
        subject: subject.into(),
        idempotency_key: None,
        effect_id: Identity::Absent,
        detail,
    };
    chain.append(&id, at, &entry).unwrap();
}

fn deliver(f: &Fixture, effect: Effect, state: &str, facts: Value, at: &str) {
    let n = f.attempt();
    let delivery = Delivery {
        effect,
        state: state.into(),
        candidate: "c".into(),
        facts: serde_json::from_value(facts).unwrap(),
    };
    let mut chain = f.chain();
    review::append(
        &mut chain,
        RUN,
        n,
        DELIVERY_SUBJECT,
        "delivery",
        &delivery,
        at,
    )
    .unwrap();
}

/// Every row that `review show` answers holds the same members as it.
fn rows_equal_show(f: &Fixture) -> Vec<Value> {
    let root = f.root();
    let (code, listed) = read(f, &["review", "list", &root]);
    assert_eq!(code, 0, "{listed}");
    let rows = listed["runs"].as_array().unwrap().clone();
    for row in rows.iter().filter(|r| r.get("unanswered").is_none()) {
        let run = row["run"].as_str().unwrap();
        let (_, show) = f.json(&["review", "show", &root, run]);
        for member in ["run", "attempt", "next", "nextReason", "attempts"] {
            assert_eq!(row.get(member), show.get(member), "{run} {member}");
        }
        for member in ["state", "pullRequest", "url", "mergeCommit"] {
            assert_eq!(
                row["delivery"][member], show["delivery"][member],
                "{run} {member}"
            );
        }
        for (part, members) in [
            ("acceptance", &["word", "id", "stale", "at"][..]),
            ("decision", &["value", "by", "id", "at"][..]),
        ] {
            if row[part].is_object() {
                assert_eq!(row[part].as_object().unwrap().len(), members.len());
                for member in members {
                    assert!(!row[part][member].is_null(), "{run} {part}.{member}");
                    assert_eq!(row[part][member], show[part][member], "{run} {part}");
                }
            } else {
                assert_eq!(row[part], show[part], "{run} {part}");
            }
        }
    }
    rows
}

/// Section 3.9 item 1, along one run from its acceptance to its merge, beside
/// a refused attempt, a live one, a run with no attempt and one whose
/// candidate reference cannot be read.
#[test]
fn every_row_says_what_review_show_says() {
    let f = Fixture::new(None);
    assert_eq!(rows_equal_show(&f), Vec::<Value>::new());
    f.run();
    assert_eq!(f.accept("true").0, 0);
    let rows = rows_equal_show(&f);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["next"], "judge");
    f.verdict("spec-conformance", no_findings());
    assert_eq!(rows_equal_show(&f)[0]["nextReason"], "mode-operator");
    assert_eq!(
        f.verb(&["review", "land"], &["bart", "it", "is", "right"])
            .0,
        0
    );
    assert_eq!(rows_equal_show(&f)[0]["decision"]["value"], "land");

    let pull = json!({ "number": 7, "url": "https://github.com/o/r/pull/7" });
    let (t1, t2, t3) = (
        "2026-12-23T10:00:00Z",
        "2026-12-23T10:00:05Z",
        "2026-12-23T11:00:00Z",
    );
    deliver(&f, Effect::PullRequest, "intent", json!({}), t1);
    deliver(&f, Effect::PullRequest, "done", pull, t2);
    let row = &rows_equal_show(&f)[0];
    assert_eq!(row["delivery"]["state"], "opened");
    assert_eq!(row["delivery"]["openedAt"], t2);
    assert_eq!(row["delivery"]["endedAt"], Value::Null);
    deliver(&f, Effect::End, "merged", json!({ "mergeCommit": "m" }), t3);

    let base =
        f.json(&["run", "list", &f.root()]).1["runs"][0]["attempts"][0]["baseCommit"].clone();
    let begin = json!({ "baseCommit": base });
    let refused = json!({ "outcome": "refused" });
    let subject = "prepare-workspace";
    append(
        &f,
        "201-refused",
        1,
        Kind::Intent,
        subject,
        begin.clone(),
        t1,
    );
    append(&f, "201-refused", 1, Kind::Outcome, "attempt", refused, t2);
    append(&f, "202-live", 1, Kind::Intent, subject, begin, t1);
    append(
        &f,
        "203-none",
        0,
        Kind::Evidence,
        "loop-step",
        json!({}),
        t1,
    );

    let rows = rows_equal_show(&f);
    let runs: Vec<&str> = rows.iter().map(|r| r["run"].as_str().unwrap()).collect();
    assert_eq!(runs, [RUN, "201-refused", "202-live", "203-none"]);
    assert_eq!(rows[0]["next"], "done");
    assert_eq!(rows[0]["delivery"]["mergeCommit"], "m");
    assert_eq!(rows[0]["delivery"]["endedAt"], t3);
    assert_eq!(rows[1]["nextReason"], "attempt-not-completed");
    assert_eq!(rows[1]["outcome"], "refused");
    assert_eq!(rows[1]["acceptance"], "not-recorded");
    assert_eq!(rows[1]["decision"], Value::Null);
    assert_eq!(rows[2]["outcome"], Value::Null);
    assert_eq!(
        rows[3],
        json!({ "run": "203-none", "attempt": null, "unanswered": "no-attempt" })
    );

    // Where `review show` refuses, the row says so and the others stand.
    let reference = f.target.path().join(".git/refs/statecraft/candidates");
    let mut found = Vec::new();
    for (path, bytes) in tree(&f.target.path().join(".git")) {
        if bytes.is_some() && path.starts_with(&reference) {
            found.push(path);
        }
    }
    if let [path] = &found[..] {
        std::fs::write(path, "not a commit\n").unwrap();
        let (code, show) = f.json(&["review", "show", &f.root(), RUN]);
        assert_eq!((code, &show["reason"]), (2, &json!("candidate-unreadable")));
        let rows = rows_equal_show(&f);
        assert_eq!(rows[0]["unanswered"], "candidate-unreadable");
        assert_eq!(rows.len(), 4);
    } else {
        panic!("the candidate reference is not one loose file: {found:?}");
    }
}

/// Section 3.9 item 2: the times are the recorded strings, `null` while the
/// attempt is live, and an unknown reconciliation leaves it live.
#[test]
fn run_list_carries_the_recorded_times() {
    let f = Fixture::new(None);
    let times = [
        "2026-12-23T10:00:00Z",
        "2026-12-23T10:00:01Z",
        "2026-12-23T10:00:02Z",
        "2026-12-23T10:00:03Z",
        "2026-12-23T10:00:04Z",
    ];
    let begin = || json!({ "baseCommit": "b" });
    let finding = |verdict: &str| {
        json!({
            "verdict": verdict, "basis": "operator-declared", "corroborated": false,
            "operator": "bart", "operatorProvenance": "operator-supplied", "reason": "r",
            "evidence": [], "retryAllowed": false, "idempotentByKey": false,
            "idempotencyKey": null, "at": "another time",
            "observed": {
                "launchState": "unrecorded", "gateReleasedToolCall": false,
                "confirmedPid": null, "pidExists": null, "files": [],
            },
        })
    };
    let subject = "prepare-workspace";
    append(&f, "a", 1, Kind::Intent, subject, begin(), times[0]);
    append(&f, "a", 1, Kind::Intent, subject, begin(), times[1]);
    append(
        &f,
        "a",
        1,
        Kind::Reconciliation,
        subject,
        finding("unknown"),
        times[1],
    );
    let row = |f: &Fixture, attempt: usize| {
        let (code, v) = read(f, &["run", "list", &f.root()]);
        assert_eq!(code, 0, "{v}");
        let a = &v["runs"][0]["attempts"][attempt];
        (
            a["startedAt"].clone(),
            a["endedAt"].clone(),
            a["endedBy"].clone(),
        )
    };
    assert_eq!(row(&f, 0), (json!(times[0]), Value::Null, Value::Null));
    let (_, v) = f.json(&["run", "list", &f.root()]);
    assert_eq!(
        v["runs"][0]["attempts"][0]["reconciliation"]["verdict"], "unknown",
        "{v}"
    );
    append(
        &f,
        "a",
        1,
        Kind::Reconciliation,
        subject,
        finding("absent"),
        times[2],
    );
    append(
        &f,
        "a",
        1,
        Kind::Outcome,
        "attempt",
        json!({ "outcome": "failed" }),
        times[3],
    );
    append(&f, "a", 2, Kind::Intent, subject, begin(), times[3]);
    append(
        &f,
        "a",
        2,
        Kind::Outcome,
        "attempt",
        json!({ "outcome": "failed" }),
        times[4],
    );
    append(
        &f,
        "a",
        2,
        Kind::Outcome,
        "attempt",
        json!({ "outcome": "completed" }),
        times[4],
    );
    assert_eq!(
        row(&f, 0),
        (json!(times[0]), json!(times[2]), json!("reconciliation"))
    );
    assert_eq!(
        row(&f, 1),
        (json!(times[3]), json!(times[4]), json!("outcome"))
    );
}

/// Section 3.2 rule 3, and the usage.
#[test]
fn an_unregistered_path_is_refused_and_one_path_is_taken() {
    let f = Fixture::new(None);
    let elsewhere = tempfile::tempdir().unwrap();
    let at = elsewhere.path().to_str().unwrap();
    assert_eq!(f.cli(&["review", "list", at]).status.code(), Some(2));
    assert_eq!(f.cli(&["review", "list"]).status.code(), Some(3));
    let root = f.root();
    assert_eq!(
        f.cli(&["review", "list", &root, RUN]).status.code(),
        Some(3)
    );
}

/// Spec 183 section 3.1.
#[test]
fn run_list_start_time_is_null_when_not_recorded() {
    let mut run = statecraft_run::Run::new("legacy");
    run.append_attempt("base");
    let answer =
        statecraft_cli::slice::run_list_answer(vec![run], Ok(Default::default()), Vec::new());
    let value = serde_json::to_value(answer.value).unwrap();
    assert_eq!(value["runs"][0]["attempts"][0]["startedAt"], Value::Null);
    assert!(value["runs"][0]["attempts"][0].get("startedAt").is_some());
}
