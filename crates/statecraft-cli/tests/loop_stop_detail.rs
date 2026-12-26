//! Spec 147 section 3.4: a loop that stops because the run's latest attempt
//! was refused or failed says which word that attempt recorded, and names the
//! verb that starts a new one.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/fake_provider.rs"]
mod fake_provider;

#[path = "support/run_path_fixture.rs"]
mod run_path_fixture;

use run_path_fixture::{Fixture, RUN, code, json, text};
use serde_json::{Value, json as value};
use statecraft_run::attempt::Outcome;
use statecraft_run::record::Chain;

/// The managed fixture with a bare `origin` and a committed `loop` member.
fn looped() -> Fixture {
    let f = Fixture::new();
    let declaration = f.project().join(".statecraft/environment.json");
    let mut declared: Value =
        serde_json::from_slice(&std::fs::read(&declaration).unwrap()).unwrap();
    let project = &mut declared["project"];
    project["landing"] = value!({"default_branch": "main"});
    project["review"] = value!({"decision": {"mode": "policy", "requires": ["spec-conformance"]}});
    project["loop"] = value!({"max_runs": 5, "wait_seconds": 60, "work_order": {}});
    std::fs::write(&declaration, format!("{declared:#}\n")).unwrap();
    f.git(&["add", "-A"]);
    f.git(&["commit", "--quiet", "-m", "the loop member"]);
    let origin = f.dir.path().join("origin.git");
    let origin = origin.to_str().unwrap();
    f.git(&["init", "--quiet", "--bare", origin]);
    f.git(&["remote", "add", "origin", origin]);
    f.git(&["push", "--quiet", "origin", "HEAD:refs/heads/main"]);
    f
}

/// `loop run`: its report, after the text of a second invocation, which
/// starts nothing, was held to the same stop.
fn stopped(f: &Fixture, outcome: Outcome) -> Value {
    let root = f.root();
    let out = f.cli(&["loop", "run", &root, "bart", "--json"]);
    let report = json_naming::payload(&json(&out)).clone();
    assert_eq!(code(&out), 1, "{report:#}");
    assert_eq!(report["stop"]["word"], "operator-required", "{report:#}");
    assert_eq!(report["stop"]["reason"], "attempt-not-completed");
    let attempts = || {
        let (chain, _) = Chain::open(&f.home(), &f.project()).unwrap();
        let runs = statecraft_run::session::runs(&chain);
        let run = runs.iter().find(|run| run.id == RUN).unwrap();
        run.attempts.iter().map(|a| a.outcome).collect::<Vec<_>>()
    };
    assert_eq!(attempts(), [Some(outcome)]);
    // Section 3.4 rule 2: in both forms, and the text ends with it.
    assert_eq!(report["nextVerb"], value!(["run", root, RUN]));
    let human = text(&f.cli(&["loop", "run", &root, "bart"]));
    let last = format!("a new attempt is: statecraft-cli run {root} {RUN}\n");
    assert!(human.ends_with(&last), "{human}");
    if let Some(detail) = report["stop"]["detail"].as_str() {
        let line = format!("operator-required, attempt-not-completed, {detail}");
        assert!(human.contains(&line), "{human}");
    }
    assert_eq!(attempts().len(), 1, "the loop started an attempt");
    report
}

#[test]
fn a_refused_attempt_stop_names_the_word_that_refused_it() {
    let f = looped();
    // It answers its version, and ends before its first event.
    statecraft_adapter::fixture::install_script(
        &f.bin().join("claude"),
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '2.1.267 (Claude Code)'; exit 0; fi\nexit 71\n",
        0o755,
    )
    .unwrap();
    let report = stopped(&f, Outcome::Refused);
    assert_eq!(report["stop"]["detail"], "startup-admission", "{report:#}");
}

#[test]
fn a_refused_attempt_stop_names_the_guard_and_an_interrupted_attempt_has_no_word() {
    for (stream, outcome, detail) in [
        ("denied.jsonl", Outcome::Refused, value!("gate-bypassed")),
        ("api-error.jsonl", Outcome::Interrupted, Value::Null),
    ] {
        let f = looped();
        let recorded = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream")
            .join(stream);
        std::fs::copy(recorded, f.bin().join("native.jsonl")).unwrap();
        // The denied call of the recording also went past the gate, which is
        // what refused the attempt.
        let report = stopped(&f, outcome);
        assert_eq!(report["stop"]["detail"], detail, "{stream}: {report:#}");
    }
}
