//! Spec 183 section 3.3: `hostState.reviews` over scripted verb answers.

#![cfg(unix)]

use serde_json::{Value, json};
use statecraft_host::reviews::{MAX_BYTES, MAX_FINDINGS, MAX_READ};
use statecraft_host::state::{self, Facts, Reader, Reason};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// Projects by name with their `run list`, and `review show` by run.
#[derive(Default)]
struct Host {
    lists: BTreeMap<&'static str, Result<Value, Reason>>,
    shown: BTreeMap<String, Result<Value, Reason>>,
    /// Every run whose review was read, in order.
    read: RefCell<Vec<String>>,
}

impl Host {
    /// One project, `alpha`, whose runs each have one ended attempt and the
    /// review given.
    fn alpha(runs: Vec<(String, Value)>) -> Host {
        let mut host = Host::default();
        let list = runs.iter().enumerate();
        let list = list.map(|(i, (id, _))| run(id, 1, Some(&started(i))));
        host.lists.insert("alpha", Ok(listed(list.collect())));
        host.shown = runs.into_iter().map(|(id, show)| (id, Ok(show))).collect();
        host
    }

    fn state(&self) -> Value {
        let facts = Facts {
            label: "h",
            version: "0",
            heartbeat_secs: 15,
            applied_generation: None,
            acked: &[],
            update: json!("none"),
            unapplied: json!([]),
            last_input_at: Value::Null,
            push_mode: Value::Null,
        };
        state::host_state(self, "https://cell.example", &facts)
    }

    fn reviews(&self) -> Value {
        self.state()["reviews"].clone()
    }
}

impl Reader for Host {
    fn idle(&self) -> Result<Duration, Reason> {
        panic!("the last input is a fact the test gives")
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        match args {
            ["project", "list"] => Ok(self
                .lists
                .keys()
                .map(|name| json!({ "path": format!("/work/{name}") }))
                .collect()),
            ["run", "list", root] => self.lists[root.strip_prefix("/work/").unwrap()].clone(),
            ["review", "show", _, run] => {
                self.read.borrow_mut().push((*run).to_string());
                self.shown[*run].clone()
            }
            ["loop", "show", _] => Ok(json!({ "invocations": [], "openSteps": [] })),
            _ => panic!("{args:?}"),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        Ok(None)
    }
}

fn listed(runs: Vec<Value>) -> Value {
    json!({ "runs": runs, "halt": { "halted": [], "unreadable": null, "head": null } })
}

fn run(id: &str, attempt: u64, started: Option<&str>) -> Value {
    json!({ "id": id, "attempts": [
        { "number": attempt, "outcome": "completed", "startedAt": started },
    ] })
}

/// A later time for a higher `i`.
fn started(i: usize) -> String {
    format!("2026-12-25T10:{:02}:{:02}Z", i / 60, i % 60)
}

/// The run ids of a list of entries.
fn runs(reviews: &Value) -> Vec<&str> {
    let entries = reviews.as_array().unwrap().iter();
    entries.map(|e| e["run"].as_str().unwrap()).collect()
}

fn finding(n: usize) -> Value {
    json!({
        "id": format!("{n:012x}"), "severity": "high", "path": "crates/secret-name/src/lib.rs",
        "line": 41, "summary": "the judge's own words about secret-name",
    })
}

/// What `review show` answers for an accepted attempt over which a judge
/// returned two verdicts, the first of them superseded.
fn show(findings: usize) -> Value {
    json!({
        "run": "run-1",
        "attempt": 2,
        "acceptance": {
            "id": "acceptance-000003", "attempt": 2, "digest": "a1".repeat(32), "at": "t",
            "word": "accepted", "reason": "a reason in words", "candidate": "c1".repeat(20),
            "authorityPaths": ["specs/001/spec.md", ".github/workflows/ci.yml"], "stale": false,
        },
        "candidate": {
            "identity": "c1".repeat(20), "tree": "7e".repeat(20), "branchHead": "c1".repeat(20),
        },
        "reviewList": [
            { "name": "acceptance", "state": "returned" },
            { "name": "spec-conformance", "state": "returned", "defaulted": false },
        ],
        "verdicts": [
            { "id": "verdict-000001", "check": "spec-conformance", "standing": "superseded",
              "findings": [finding(999)] },
            { "id": "verdict-000002", "check": "spec-conformance", "standing": "counted",
              "findings": (0..findings).map(finding).collect::<Vec<_>>() },
        ],
        "verdictsDigest": "d1".repeat(32),
        "tamper": "clean",
        "decision": {
            "id": "decision-000001", "digest": "de".repeat(32), "value": "hold",
            "by": { "kind": "operator", "name": "rae@example.test" },
            "reason": "the operator's own words",
        },
        "delivery": { "state": "none", "pullRequest": 41, "url": "https://example.test/pull/41" },
        "next": "operator",
        "nextReason": "mode-operator",
    })
}

/// `show` with the value at `pointer` replaced.
fn edited(pointer: &str, value: Value) -> Value {
    let mut show = show(0);
    *show.pointer_mut(pointer).unwrap() = value;
    show
}

/// The one entry sent for a run that answers `show`.
fn sent(show: Value) -> Value {
    let reviews = Host::alpha(vec![("run-1".into(), show)]).reviews();
    assert_eq!(reviews.as_array().map(Vec::len), Some(1), "{reviews}");
    reviews[0].clone()
}

#[test]
fn reviews_carry_closed_words_counts_ids_and_digests_only() {
    let entry = sent(show(2));
    assert_eq!(
        entry,
        json!({
            "project": "alpha",
            "run": "run-1",
            "attempt": 2,
            "next": "operator",
            "nextReason": "mode-operator",
            "acceptance": {
                "id": "acceptance-000003", "digest": "a1".repeat(32), "word": "accepted",
                "stale": false,
            },
            "candidate": {
                "identity": "c1".repeat(20), "tree": "7e".repeat(20), "head": "c1".repeat(20),
            },
            "checks": [
                { "name": "acceptance", "state": "returned" },
                { "name": "spec-conformance", "state": "returned" },
            ],
            "findings": [
                { "id": "000000000000", "severity": "high", "check": "spec-conformance" },
                { "id": "000000000001", "severity": "high", "check": "spec-conformance" },
            ],
            "tamper": "clean",
            "verdictsDigest": "d1".repeat(32),
            "authorityPaths": 2,
            "decision": {
                "digest": "de".repeat(32), "value": "hold",
                "by": { "kind": "operator", "name": "rae@example.test" },
            },
            "delivery": "none",
        })
    );
    let text = entry.to_string();
    for kept in ["words", "secret-name", "workflows", "/pull/", "summary"] {
        assert!(!text.contains(kept), "{kept}: {text}");
    }
}

#[test]
fn reviews_say_none_absent_and_withheld_and_never_guess() {
    let absent = json!({ "absent": "not-reported" });
    let none = json!("none");
    let mut decide = show(0);
    decide["next"] = json!("decide");
    decide.as_object_mut().unwrap().remove("nextReason");
    assert_eq!(sent(decide).get("nextReason"), None);

    let bare = sent(edited("/acceptance", json!("not-recorded")));
    assert_eq!(bare["acceptance"], none);
    assert_eq!(bare["authorityPaths"], absent);
    for pointer in ["/candidate", "/candidate/branchHead"] {
        assert_eq!(sent(edited(pointer, Value::Null))["candidate"], none);
    }
    // `null` says there is none; a member the answer lacks is not guessed.
    let mut unsaid = show(0);
    let candidate = unsaid["candidate"].as_object_mut().unwrap();
    candidate.remove("branchHead");
    let candidate = json!({
        "identity": "c1".repeat(20), "tree": "7e".repeat(20), "head": absent,
    });
    assert_eq!(sent(unsaid)["candidate"], candidate);
    let mut unsaid = show(0);
    unsaid.as_object_mut().unwrap().remove("candidate");
    assert_eq!(sent(unsaid)["candidate"], absent);
    assert_eq!(sent(edited("/decision", Value::Null))["decision"], none);
    assert_eq!(
        sent(edited("/verdictsDigest", none.clone()))["verdictsDigest"],
        none
    );
    assert_eq!(
        sent(edited(
            "/decision/by",
            json!({ "kind": "policy", "layer": "x" })
        ))["decision"]["by"],
        json!({ "kind": "policy" })
    );
    let long = "n".repeat(255);
    for name in ["", "/Users/rae", "~/rae", "ra\u{e9}", "a\nb", &long] {
        let entry = sent(edited("/decision/by/name", json!(name)));
        assert_eq!(entry["decision"]["by"]["name"], "withheld", "{name:?}");
    }
    let entry = sent(edited("/decision/by/name", json!("Rae of the desk")));
    assert_eq!(entry["decision"]["by"]["name"], "Rae of the desk");

    let long = "c".repeat(65);
    for name in ["", "a check in prose", "/etc/x", &long] {
        let mut show = edited("/reviewList/1/name", json!(name));
        show["verdicts"][1]["check"] = json!(name);
        show["verdicts"][1]["findings"] = json!([finding(1)]);
        let entry = sent(show);
        assert_eq!(entry["checks"][1]["name"], "withheld", "{name:?}");
        assert_eq!(entry["findings"][0]["check"], "withheld", "{name:?}");
    }

    // A list one of whose entries does not read is absent whole.
    let twice = || json!([finding(1), { "id": "x" }]);
    for (pointer, value, member) in [
        ("/reviewList", Value::Null, "checks"),
        ("/reviewList/1", json!({ "name": "x" }), "checks"),
        ("/verdicts", Value::Null, "findings"),
        ("/verdicts/1/findings", twice(), "findings"),
        ("/verdicts/1/standing", json!("other"), "findings"),
        ("/tamper", json!("some words"), "tamper"),
        ("/verdictsDigest", json!("D1"), "verdictsDigest"),
        ("/acceptance/authorityPaths", json!(2), "authorityPaths"),
        ("/attempt", Value::Null, "attempt"),
        ("/delivery", Value::Null, "delivery"),
        ("/acceptance", Value::Null, "acceptance"),
        ("/candidate", json!("c1"), "candidate"),
        ("/decision", json!("hold"), "decision"),
        ("/nextReason", json!("two words"), "nextReason"),
    ] {
        assert_eq!(sent(edited(pointer, value))[member], absent, "{pointer}");
    }
}

/// Section 3.3's rule: an entry for each run read that waits for a person,
/// the latest start first, at most 20 reviews read.
#[test]
fn reviews_read_the_twenty_runs_that_started_last() {
    let all = MAX_READ + 5;
    let id = |i: usize| format!("run-{i:02}");
    let host = Host::alpha((0..all).map(|i| (id(i), show(0))).collect());
    let latest: Vec<String> = (5..all).rev().map(id).collect();
    assert_eq!(runs(&host.reviews()), latest);
    assert_eq!(*host.read.borrow(), latest);

    // Every next that waits for no person has no entry, and was read.
    let mut shows = Vec::new();
    for next in ["accept", "review", "deliver", "rework", "done", "decide"] {
        let mut show = show(0);
        show["next"] = json!(next);
        shows.push((format!("run-{next}"), show));
    }
    let host = Host::alpha(shows);
    assert_eq!(runs(&host.reviews()), ["run-decide"]);
    assert_eq!(host.read.borrow().len(), 6);

    // Across projects by start; a run with no recorded start is last, and a
    // run with no attempt has no review.
    let mut host = Host::default();
    let early = run("early", 1, Some("2026-12-24T09:00:00Z"));
    let late = run("late", 1, Some("2026-12-25T09:00:00Z"));
    let unknown = run("unknown", 1, None);
    let unstarted = json!({ "id": "unstarted", "attempts": [] });
    host.lists
        .insert("alpha", Ok(listed(vec![unknown, early, unstarted])));
    host.lists.insert("beta", Ok(listed(vec![late])));
    for id in ["early", "late", "unknown"] {
        host.shown.insert(id.into(), Ok(show(0)));
    }
    let reviews = host.reviews();
    assert_eq!(runs(&reviews), ["late", "early", "unknown"]);
    assert_eq!(reviews[0]["project"], "beta");
}

/// Rule 2: one list that cannot be read leaves `reviews` absent, and one
/// review that cannot be read costs its own entry.
#[test]
fn reviews_are_absent_only_where_a_list_was_not_read() {
    let mut host = Host::default();
    let three = ["one", "two", "three"].map(|id| run(id, 4, Some(&started(1))));
    host.lists.insert("alpha", Ok(listed(three.to_vec())));
    host.shown.insert("one".into(), Ok(show(0)));
    host.shown.insert("two".into(), Err("verb-refused"));
    host.shown
        .insert("three".into(), Ok(json!({ "run": "three" })));
    let reviews = host.reviews();
    assert_eq!(runs(&reviews), ["two", "three", "one"]);
    assert_eq!(
        reviews[0],
        json!({ "project": "alpha", "run": "two", "attempt": 4,
                "next": { "absent": "verb-refused" } })
    );
    assert_eq!(reviews[1]["next"], json!({ "absent": "not-reported" }));

    host.lists.insert("beta", Err("verb-unreadable"));
    host.read.borrow_mut().clear();
    assert_eq!(host.reviews(), json!({ "absent": "verb-unreadable" }));
    assert!(host.read.borrow().is_empty());
    for list in [
        json!({}),
        json!({ "runs": [{ "id": "x" }] }),
        json!({ "runs": [{ "id": "x", "attempts": [{ "outcome": "completed" }] }] }),
    ] {
        host.lists.insert("beta", Ok(list));
        assert_eq!(host.reviews(), json!({ "absent": "not-reported" }));
    }
    assert_eq!(
        Host::default().reviews(),
        json!([]),
        "no project has no review"
    );
}

/// The bytes `reviews` takes as sent.
fn size(reviews: &Value) -> usize {
    serde_json::to_vec(reviews).unwrap().len()
}

/// Rule 3: a list is whole or `too-many`, never cut.
#[test]
fn reviews_never_shorten_a_list() {
    let too_many = json!({ "absent": "too-many" });
    let most = sent(show(MAX_FINDINGS));
    assert_eq!(most["findings"].as_array().unwrap().len(), MAX_FINDINGS);
    assert_eq!(sent(show(MAX_FINDINGS + 1))["findings"], too_many);

    // Findings go from the largest entry down, and no further than needed.
    let counts = [200, 10, 190, 180, 170, 160, 20, 150];
    let host = Host::alpha(
        counts
            .iter()
            .enumerate()
            .map(|(i, n)| (format!("run-{i}"), show(*n)))
            .collect(),
    );
    let reviews = host.reviews();
    assert!(size(&reviews) <= MAX_BYTES);
    assert_eq!(reviews.as_array().unwrap().len(), counts.len());
    let mut given_up = 0;
    for (entry, want) in reviews.as_array().unwrap().iter().zip(counts.iter().rev()) {
        match entry["findings"].as_array() {
            Some(list) => assert_eq!(list.len(), *want),
            None => {
                assert_eq!(entry["findings"], too_many);
                given_up += 1;
                assert!(*want >= 170, "{want} was given up before a larger one");
            }
        }
        assert_eq!(entry["checks"].as_array().unwrap().len(), 2);
    }
    assert!((1..=4).contains(&given_up), "{given_up}");

    // An empty list stays, since it says that nothing was found; checks go
    // next, from the largest entry down.
    let listing = |checks: usize| {
        let list = |i: usize| json!({ "name": format!("check-{i:040}"), "state": "returned" });
        edited("/reviewList", (0..checks).map(list).collect())
    };
    let host = Host::alpha(vec![
        ("small".into(), listing(3)),
        ("large".into(), listing(900)),
        ("medium".into(), listing(400)),
    ]);
    let reviews = host.reviews();
    assert_eq!(runs(&reviews), ["medium", "large", "small"]);
    assert_eq!(reviews[0]["checks"].as_array().unwrap().len(), 400);
    assert_eq!(reviews[1]["checks"], too_many);
    assert_eq!(reviews[2]["checks"].as_array().unwrap().len(), 3);
    for entry in reviews.as_array().unwrap() {
        assert_eq!(entry["findings"], json!([]));
    }

    // With no list left to give up, whole entries go, the earliest first.
    let long = "r".repeat(5_000);
    let id = |i: usize| format!("{long}-{i:02}");
    let host = Host::alpha((0..MAX_READ).map(|i| (id(i), show(1))).collect());
    let reviews = host.reviews();
    assert!(size(&reviews) <= MAX_BYTES);
    let kept = runs(&reviews);
    let latest: Vec<String> = (0..MAX_READ).rev().map(id).take(kept.len()).collect();
    assert_eq!(kept, latest);
    assert!((1..MAX_READ).contains(&kept.len()));
    for entry in reviews.as_array().unwrap() {
        assert_eq!(entry["checks"], too_many);
        assert_eq!(entry["findings"], too_many);
    }
}
