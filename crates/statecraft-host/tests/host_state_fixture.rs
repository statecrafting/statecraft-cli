//! Spec 121 section 3.5: `testdata/host-state-v1.json`, the values the
//! worker sends as `hostState`, for a reader in another repository to pin.
//!
//! Every case is what `state::host_state` builds from scripted verb answers
//! and a temporary host directory, its `update` written by the real updater
//! over a scripted channel. Nothing in the file is typed by hand: after a
//! deliberate change of shape, rewrite it with
//! `cargo test -p statecraft-host --test host_state_fixture -- --ignored`.

#![cfg(unix)]

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::state::{self, Facts, Reader, Reason};
use statecraft_host::update::{
    self, Applying, Approval, Busy, Channel, ChannelError, Hosts, Updater,
};
use std::path::{Path, PathBuf};
use std::time::Duration;
use update_verify::{Refusal, Verified};

const ORIGIN: &str = "https://cell.example";
const HOST: &str = "00000000-0000-4000-8000-000000000001";
/// When the scripted updates are verified and applied, Unix seconds.
const VERIFIED_AT: u64 = 1_790_000_000;
const APPLIED_AT: u64 = 1_790_000_600;
/// A release's `RevisionId`: 64 lowercase hexadecimal digits.
const RELEASE: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const _: () = assert!(RELEASE.len() == 64);

fn file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/host-state-v1.json")
}

/// One project's verb answers.
struct Project {
    name: &'static str,
    repository: String,
    runs: Result<Value, Reason>,
    show: Value,
    /// `review show` of its run.
    review: Result<Value, Reason>,
    loops: Result<Value, Reason>,
}

impl Project {
    /// Registered, never run and never halted.
    fn new(name: &'static str, repository: &str) -> Project {
        Project {
            name,
            repository: repository.repeat(32),
            runs: Ok(json!({
                "runs": [],
                "halt": { "halted": [], "unreadable": null, "head": null, "staleRequests": [] },
            })),
            show: json!({ "openQuestions": [] }),
            review: Ok(json!({ "next": "accept" })),
            loops: Ok(json!({ "invocations": [], "openSteps": [] })),
        }
    }

    fn halt(mut self, halt: Value) -> Project {
        self.runs = Ok(json!({ "runs": [], "halt": halt }));
        self
    }

    /// One live attempt after a finished one.
    fn live(mut self) -> Project {
        self.runs.as_mut().unwrap()["runs"] = json!([{ "id": "run-0001", "attempts": [
            { "number": 1, "outcome": "interrupted" },
            { "number": 2, "outcome": null },
        ] }]);
        self
    }

    /// One ended attempt whose review answers `review`.
    fn reviewed(mut self, review: Result<Value, Reason>) -> Project {
        self.runs.as_mut().unwrap()["runs"] = json!([{ "id": "run-0001", "attempts": [
            { "number": 1, "outcome": "completed", "startedAt": "2026-09-21T10:00:00Z" },
        ] }]);
        self.review = review;
        self
    }

    fn root(&self) -> String {
        format!("/synthetic/{}", self.name)
    }
}

/// The projects, or the reason `project list` could not be read.
struct Host(Result<Vec<Project>, Reason>);

impl Host {
    fn project(&self, root: &str) -> &Project {
        let projects = self.0.as_ref().unwrap();
        projects.iter().find(|p| p.root() == root).unwrap()
    }
}

impl Reader for Host {
    fn idle(&self) -> Result<Duration, Reason> {
        panic!("the last input is a fact the case gives")
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        match args {
            ["project", "list"] => {
                let projects = self.0.as_ref().map_err(|r| *r)?;
                Ok(projects
                    .iter()
                    .map(|p| json!({ "path": p.root() }))
                    .collect())
            }
            ["run", "list", root] => self.project(root).runs.clone(),
            ["run", "show", root, _] => Ok(self.project(root).show.clone()),
            ["review", "show", root, _] => self.project(root).review.clone(),
            ["loop", "show", root] => self.project(root).loops.clone(),
            _ => panic!("{args:?}"),
        }
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        let declaration = json!({
            "schemaVersion": 1,
            "cell": ORIGIN,
            "repository": self.project(root.to_str().unwrap()).repository,
            "clientId": "synthetic-client",
            "scopes": ["hub:host"],
        });
        Ok(Some(serde_json::to_vec(&declaration).unwrap()))
    }
}

/// A channel offering 0.2.0 at `release`.
struct Offer(String);

const ARCHIVE: &[u8] = b"synthetic archive";

impl Channel for Offer {
    fn get(&self, address: &str, _: u64) -> Result<Vec<u8>, ChannelError> {
        Ok(if address == update::MANIFEST_URL {
            let t = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(t.path(), ARCHIVE).unwrap();
            serde_json::to_vec(&json!({
                "version": "0.2.0",
                "release": self.0,
                "archive": update::ARCHIVE_NAME,
                "sha256": update_verify::sha256_file(t.path()).unwrap(),
            }))
            .unwrap()
        } else if address.ends_with(".sig") {
            b"sig".to_vec()
        } else {
            ARCHIVE.to_vec()
        })
    }
}

fn unpack(archive: &Path, _: &str, root: &Path) -> Result<Verified, Refusal> {
    let unpacked = root.join("unpack");
    let bundle = unpacked.join("Statecraft.app");
    std::fs::create_dir_all(&bundle).unwrap();
    Ok(Verified {
        version: "0.2.0".into(),
        sha256: update_verify::sha256_file(archive).unwrap(),
        unpacked,
        bundle,
    })
}

fn bad_signature(_: &Path, _: &str, _: &Path) -> Result<Verified, Refusal> {
    Err(Refusal {
        reason: update_verify::Reason::BadSignature,
        detail: "scripted".into(),
    })
}

/// What the updater did before the heartbeat.
enum Update {
    None,
    Staged(String),
    Refused,
    Applied,
}

/// The `update` member the updater leaves in a host directory of its own.
fn update_of(update: &Update) -> Value {
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join("host"));
    dir.ensure().unwrap();
    let installed = t.path().join("Statecraft.app");
    std::fs::create_dir(&installed).unwrap();
    let release = match update {
        Update::Staged(release) => release.clone(),
        _ => RELEASE.to_string(),
    };
    let channel = Offer(release.clone());
    let refuse = matches!(update, Update::Refused);
    let updater = Updater {
        dir: &dir,
        running_version: "0.1.0",
        channel: &channel,
        verify: if refuse { &bad_signature } else { &unpack },
        installed: Some(installed),
    };
    if !matches!(update, Update::None) {
        updater.check(VERIFIED_AT);
    }
    if matches!(update, Update::Applied) {
        let approval = Approval {
            release,
            version: "0.2.0".into(),
            hosts: Hosts::All,
        };
        let applied = updater.apply(&approval, HOST, Busy::default(), APPLIED_AT);
        assert!(matches!(applied, Applying::Applied(_)), "{applied:?}");
    }
    update::report(&dir)
}

/// When the scripted worker started and when it reads the host, Unix seconds.
const STARTED_AT: u64 = 1_789_999_000;
const READ_AT: u64 = 1_790_000_900;

/// A host a person last touched 30 seconds before it was read.
fn case(name: &str, projects: Result<Vec<Project>, Reason>, update: Update) -> Value {
    touched(name, projects, update, Ok(Duration::from_secs(30)))
}

fn touched(
    name: &str,
    projects: Result<Vec<Project>, Reason>,
    update: Update,
    idle: Result<Duration, Reason>,
) -> Value {
    pushing(name, projects, update, idle, &json!("auto"))
}

fn pushing(
    name: &str,
    projects: Result<Vec<Project>, Reason>,
    update: Update,
    idle: Result<Duration, Reason>,
    push_mode: &Value,
) -> Value {
    let facts = Facts {
        label: "synthetic-host",
        version: "0.1.0",
        heartbeat_secs: state::HEARTBEAT_SECS,
        applied_generation: None,
        acked: &[],
        update: update_of(&update),
        unapplied: json!([]),
        last_input_at: state::last_input_at(idle, READ_AT, STARTED_AT),
        push_mode: push_mode.clone(),
    };
    json!({ "name": name, "hostState": state::host_state(&Host(projects), ORIGIN, &facts) })
}

/// `review show` of an accepted attempt that waits for a person, its one judge
/// having returned `findings`.
fn waiting(findings: Value) -> Value {
    json!({
        "attempt": 1,
        "acceptance": {
            "id": "acceptance-000001", "digest": "a1".repeat(32), "word": "accepted",
            "stale": false, "authorityPaths": [],
        },
        "candidate": {
            "identity": "c1".repeat(20), "tree": "7e".repeat(20), "branchHead": "c1".repeat(20),
        },
        "reviewList": [
            { "name": "acceptance", "state": "returned" },
            { "name": "spec-conformance", "state": "returned", "defaulted": false },
        ],
        "verdicts": [
            { "check": "spec-conformance", "standing": "counted", "findings": findings },
        ],
        "verdictsDigest": "d1".repeat(32),
        "tamper": "clean",
        "decision": null,
        "delivery": { "state": "none" },
        "next": "operator",
        "nextReason": "mode-operator",
    })
}

fn cases() -> Vec<Value> {
    let one = || Project::new("project-one", "11");
    let two = || Project::new("project-two", "22");
    let head = format!("sha256:{}", "cd".repeat(32));
    let scopes =
        json!([{ "scope": "run-admission" }, { "scope": "tool-effects" }, { "scope": "dispatch" }]);
    let halted = json!({ "halted": scopes, "unreadable": null, "head": head, "staleRequests": [] });
    let halted_without_head = json!({ "halted": scopes, "unreadable": null });
    let unreadable = json!({ "halted": [], "unreadable": "halt-state-unreadable", "head": null });

    let mut asking = one().live();
    asking.show = json!({ "openQuestions": [
        { "id": "question-000001", "attempt": 2, "toolName": "Bash", "raisedAt": 1, "expiresAt": 2, "ageSeconds": 1 },
    ] });
    let mut looped = one();
    looped.loops = Ok(json!({
        "invocations": [{ "iterations": [{ "ended": { "word": "accepted" } }] }],
        "openSteps": [{}],
    }));
    let mut loop_unread = one();
    loop_unread.loops = Err("verb-refused");
    let mut runs_unread = one();
    runs_unread.runs = Err("verb-unreadable");

    // Spec 183: a clear review, one held over findings, one that cannot be read
    // and one with more findings than an entry lists.
    let finding = |n: usize| {
        json!({
            "id": format!("{n:012x}"), "severity": "high",
            "path": "withheld", "line": 1, "summary": "withheld",
        })
    };
    let mut held = waiting(json!([finding(1)]));
    held["decision"] = json!({
        "digest": "0123456789abcdef".repeat(4), "value": "hold",
        "by": { "kind": "operator", "name": "synthetic-operator" },
    });
    held["nextReason"] = json!("hold-not-reworkable");
    let many = waiting(
        (0..=statecraft_host::reviews::MAX_FINDINGS)
            .map(finding)
            .collect(),
    );
    let pushed = |name: &str, mode: Value| {
        let idle = Ok(Duration::from_secs(30));
        pushing(name, Ok(vec![one()]), Update::None, idle, &mode)
    };
    let reviewed = |name: &str, review| {
        let projects = Ok(vec![one().reviewed(review)]);
        case(name, projects, Update::None)
    };

    vec![
        case("never-halted", Ok(vec![one()]), Update::None),
        case("halted", Ok(vec![one().halt(halted.clone())]), Update::None),
        case(
            "two-projects-one-halt-unreadable",
            Ok(vec![one().halt(halted), two().halt(unreadable)]),
            Update::None,
        ),
        case(
            "halt-head-absent",
            Ok(vec![one().halt(halted_without_head)]),
            Update::None,
        ),
        case("live-attempt", Ok(vec![one().live()]), Update::None),
        case("open-question", Ok(vec![asking]), Update::None),
        case("loop-with-last-stop", Ok(vec![looped]), Update::None),
        case("loop-unreadable", Ok(vec![loop_unread]), Update::None),
        reviewed("review-clear", Ok(waiting(json!([])))),
        reviewed("review-held-over-a-finding", Ok(held)),
        reviewed("review-unreadable", Err("verb-refused")),
        reviewed("review-findings-too-many", Ok(many)),
        case("update-none", Ok(vec![]), Update::None),
        case(
            "update-staged",
            Ok(vec![one()]),
            Update::Staged(RELEASE.to_string()),
        ),
        case("update-refused", Ok(vec![one()]), Update::Refused),
        case("update-applied", Ok(vec![one()]), Update::Applied),
        case("runs-unreadable", Ok(vec![runs_unread]), Update::None),
        case("projects-unreadable", Err("verb-refused"), Update::None),
        // Spec 171: nobody since the worker started, and the two absences.
        touched(
            "last-input-none-since-start",
            Ok(vec![one()]),
            Update::None,
            Ok(Duration::from_secs(READ_AT - STARTED_AT + 1)),
        ),
        touched(
            "last-input-unsupported",
            Ok(vec![one()]),
            Update::None,
            Err("unsupported"),
        ),
        touched(
            "last-input-unreadable",
            Ok(vec![one()]),
            Update::None,
            Err("unreadable"),
        ),
        // Spec 181: the two other choices, and the one absence.
        pushed("push-mode-always", json!("always")),
        pushed("push-mode-never", json!("never")),
        pushed("push-mode-unreadable", json!({ "absent": "unreadable" })),
    ]
}

fn generated() -> String {
    let mut text =
        serde_json::to_string_pretty(&json!({ "schema": state::SCHEMA, "cases": cases() }))
            .unwrap();
    text.push('\n');
    text
}

#[test]
fn the_committed_host_state_cases_are_what_the_worker_sends() {
    let text = generated();
    assert!(!text.contains("/synthetic"), "a path left the host");
    let committed = std::fs::read(file()).unwrap_or_default();
    assert!(
        committed == text.as_bytes(),
        "{} is not what the worker sends; it would be:\n{text}",
        file().display()
    );
}

#[test]
#[ignore = "rewrites testdata/host-state-v1.json"]
fn rewrite_the_host_state_cases() {
    std::fs::create_dir_all(file().parent().unwrap()).unwrap();
    std::fs::write(file(), generated()).unwrap();
}

/// A list a verb's answer lacks is absent with a reason and never empty: an
/// empty one says that nothing is halted, live, asked or running.
#[test]
fn a_list_the_verb_did_not_answer_is_absent_and_not_empty() {
    let sent = |project: Project| case("any", Ok(vec![project]), Update::None)["hostState"].clone();
    let new = || Project::new("alpha", "ab");
    let not_reported = json!({ "absent": "not-reported" });
    let unreadable = json!({ "absent": "halt-unreadable" });
    let halts = [
        (Value::Null, &not_reported),
        (json!({}), &not_reported),
        (json!({ "unreadable": null, "head": null }), &not_reported),
        (json!({ "halted": null }), &not_reported),
        (json!({ "halted": [{ "operator": "a" }] }), &unreadable),
        (
            json!({ "halted": [{ "scope": "dispatch" }, { "scope": null }] }),
            &unreadable,
        ),
    ];
    for (halt, want) in halts {
        assert_eq!(
            &sent(new().halt(halt.clone()))["halt"][0]["scopes"],
            want,
            "{halt}"
        );
    }

    let runs = [
        json!({}),
        json!({ "runs": [{ "attempts": [] }] }),
        json!({ "runs": [{ "id": "run-0001" }] }),
        json!({ "runs": [{ "id": "run-0001", "attempts": [{ "number": 1 }] }] }),
        json!({ "runs": [{ "id": "run-0001", "attempts": [{ "outcome": null }] }] }),
    ];
    for answer in runs {
        let mut project = new();
        project.runs = Ok(answer.clone());
        let state = sent(project);
        for member in ["lanes", "attempts", "questions"] {
            assert_eq!(state[member], not_reported, "{member}: {answer}");
        }
        // A review needs the attempt's number and not how it ended.
        let numbered = answer.pointer("/runs/0/attempts/0/number").is_some();
        let want = if numbered { &json!([]) } else { &not_reported };
        assert_eq!(&state["reviews"], want, "{answer}");
    }

    let mut asking = new().live();
    asking.show = json!({});
    assert_eq!(sent(asking)["questions"], not_reported);

    for answer in [json!({ "invocations": [] }), json!({ "openSteps": [] })] {
        let mut project = new();
        project.loops = Ok(answer.clone());
        assert_eq!(sent(project)["loop"][0]["state"], not_reported, "{answer}");
    }
}
