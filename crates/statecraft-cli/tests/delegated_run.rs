//! Spec 154 section 3.11 through the built binary: a run whose id is not its
//! spec's id is retried, accepted, decided, completed and delivered as a run
//! for the spec its intent records.
//!
//! Nothing mints a block here and no cell is asked: the run's first intent is
//! written as a delegated launch writes it, without the delegation.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

use review_fixture::{Fixture, RUN as SPEC, git, two_findings};
use serde_json::{Value, json};
use statecraft_run::record::{Entry, Identity, Kind};
use statecraft_run::session::{INTENT_SUBJECT, OUTCOME_SUBJECT};
use std::process::Command;

const DELEGATED: &str = "107-x.0123456789abcdef0123456789abcdef";

const COMPLETION_PRODUCER: &str = r#"case "$*" in
  'registry list --json')
    impl="$(/usr/bin/sed -n 's/^implementation: *//p' specs/107-x/spec.md 2>/dev/null | /usr/bin/head -n 1)"
    printf '{"items":[{"id":"107-x","status":"approved","implementation":"%s","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}' "${impl:-pending}"
    exit 0 ;;
  'verify '*' --plan --json')
    if [ -f "$here/skipped" ]; then
      printf '{"exitCode":0,"ok":true,"report":{"commands":["true"],"skipped":[{"tag":"verify:browser","count":1}],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2
      exit 0
    fi ;;
  compile)
    [ -f "$here/compile-fails" ] && exit 1
    /bin/mkdir -p .statecraft/derived && /bin/cp specs/107-x/spec.md .statecraft/derived/registry.txt
    [ -f "$here/compile-strays" ] && printf stray > stray.txt
    exit 0 ;;
  index) printf indexed > .statecraft/derived/index.txt; exit 0 ;;
esac
"#;

const COMPLETION_SPEC: &str = "---\nid: \"107-x\"\nstatus: approved\nimplementation: pending\n---\n\n# 107-x\n\nPending implementation.\n";

fn origin(f: &Fixture, args: &[&str]) -> String {
    let mut command = hermetic_git::command();
    let out = command
        .args(args)
        .current_dir(f.bin.path().join("origin.git"));
    String::from_utf8(out.output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// A project that lets delivery complete the spec, and a run of it under an
/// id of its own, whose attempt 2 failed; number 1 was left out.
fn recorded() -> Fixture {
    let mut f = Fixture::with_project(Some(json!({
        "landing": {"default_branch": "main"}, "review": {"completion": "delivery"}
    })));
    f.run_id = DELEGATED;
    let t = f.target.path();
    std::fs::create_dir_all(t.join("specs/107-x")).unwrap();
    std::fs::write(t.join("specs/107-x/spec.md"), COMPLETION_SPEC).unwrap();
    let layout = "[layout]\nderived_dir = \".statecraft/derived\"\n";
    std::fs::write(t.join("spec-spine.toml"), layout).unwrap();
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "the spec"]);
    git(f.bin.path(), &["init", "--quiet", "--bare", "origin.git"]);
    let origin = f.bin.path().join("origin.git");
    git(t, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git(t, &["push", "--quiet", "origin", "HEAD:refs/heads/main"]);
    let mut chain = f.chain();
    for (kind, subject, detail) in [
        (Kind::Intent, INTENT_SUBJECT, json!({"spec": SPEC})),
        (Kind::Outcome, OUTCOME_SUBJECT, json!({"outcome": "failed"})),
    ] {
        let entry = Entry {
            kind,
            run_id: DELEGATED.into(),
            attempt: 2,
            subject: subject.into(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        };
        let id = format!("fixture/{}", chain.records().len());
        chain.append(&id, "2026-12-31T00:00:00Z", &entry).unwrap();
    }
    f
}

fn retry(f: &Fixture) {
    let (code, lease) = f.verb(&["run", "lease"], &["acquire", "cockpit"]);
    assert_eq!(code, 0, "{lease}");
    let (id, version) = (
        lease["lease"]["id"].to_string(),
        lease["version"].to_string(),
    );
    let (code, answer) = f.verb(&["run", "op"], &["retry", "cockpit", &id, "k1", &version]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["outcome"]["result"], "launched", "{answer}");
}

#[test]
fn run_spec_of_a_retried_run_is_built_accepted_completed_and_delivered() {
    let f = recorded();
    retry(&f);
    let chain = f.chain();
    let runs = statecraft_run::session::runs(&chain);
    assert!(
        runs.iter().all(|r| r.id != SPEC),
        "no run has the spec's id"
    );
    assert_eq!(f.attempt(), 3);
    let intent = chain
        .entries()
        .into_iter()
        .rfind(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT)
        .unwrap();
    assert_eq!((intent.run_id.as_str(), intent.attempt), (DELEGATED, 3));
    assert_eq!(intent.detail["spec"], SPEC);
    drop(chain);

    let (code, accepted) = f.accept("true");
    assert_eq!(code, 0, "{accepted}");
    f.verdict("spec-conformance", two_findings());
    let (code, decided) = f.verb(&["review", "land"], &["bart", "both", "are", "wrong"]);
    assert_eq!(code, 0, "{decided}");
    // The operator's own `git` and `gh` from here on.
    let real = Command::new("which").arg("git").output().unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let wrapper = format!(
        r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  'remote get-url origin') echo git@github.com:o/r.git; exit 0 ;;
  push*) printf 'git %s\n' "$*" >> "$here/calls"
         if [ -f "$here/push-failure" ]; then echo 'fatal: unreachable' >&2; exit 128; fi ;;
esac
exec '{}' "$@"
"#,
        real.trim()
    );
    statecraft_adapter::fixture::install_script(&f.bin.path().join("git"), &wrapper, 0o755)
        .unwrap();
    delivery_gh::install(f.bin.path());
    std::fs::write(f.bin.path().join("producer.sh"), COMPLETION_PRODUCER).unwrap();

    let (code, opened): (i32, Value) = f.verb(&["land", "open"], &[]);
    assert_eq!(code, 0, "{opened}");
    assert_eq!(opened["completion"]["state"], "completed", "{opened}");
    let branch = format!("statecraft/{DELEGATED}/3");
    assert_eq!(opened["branch"], branch);
    let head = opened["head"].as_str().unwrap();
    assert_eq!(
        origin(&f, &["rev-parse", &format!("refs/heads/{branch}")]),
        head
    );
    // The run's own id names the branch; every line on the spec names the spec.
    let delivered = opened["commit"].as_str().unwrap();
    let subject = |commit| origin(&f, &["log", "-1", "--format=%s", commit]);
    assert!(
        subject(delivered).starts_with("107-x: "),
        "{}",
        subject(delivered)
    );
    assert_eq!(subject(head), "statecraft: 107-x implementation complete");
    let spec = origin(&f, &["show", &format!("{head}:specs/107-x/spec.md")]);
    assert!(spec.contains("implementation: complete"), "{spec}");
    let body = std::fs::read_to_string(f.bin.path().join("body")).unwrap();
    assert!(
        body.contains(&format!("Statecraft-Run: {DELEGATED} attempt 3\n")),
        "{body}"
    );
    assert!(body.contains("Statecraft-Spec: 107-x contract "), "{body}");
}

/// A rework names the run and its spec: another spec is refused with the one
/// the run is for, and the run's own is not taken for a revision.
#[test]
fn run_spec_decides_which_spec_a_rework_may_name() {
    let f = recorded();
    retry(&f);
    assert_eq!(f.accept("true").0, 0);
    let root = f.root();
    let detail = |spec: &str| {
        let (code, answer) = f.json(&["run", &root, spec, "--rework", DELEGATED]);
        assert_eq!(code, 2, "{answer}");
        answer["detail"].as_str().unwrap_or_default().to_string()
    };
    let other = detail("108-y");
    assert_eq!(
        other,
        format!("run {DELEGATED} is for spec 107-x, not 108-y")
    );
    let own = detail(SPEC);
    assert!(
        !own.contains("revision") && !own.contains("is for spec"),
        "{own}"
    );
}
