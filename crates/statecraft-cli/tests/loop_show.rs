//! Spec 083 sections 3.1, 3.9 and 3.13 through the built binary: `loop show`
//! folds the loop records of a registered repository's chain into its
//! invocations, their iterations and their steps, and writes nothing.
//!
//! No `loop run` exists yet, so the records are appended with the run
//! crate's own entry points, exactly as the driver will append them.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

use serde_json::{Value, json};
use statecraft_run::loop_record::{self, Ending, LoopRecord, NO_RUN, StepIntent, StepOutcome};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use std::path::PathBuf;
use std::process::{Command, Output};

const TS: &str = "2026-12-03T00:00:00Z";
const RUN: &str = "010-a-run-1";

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
    bin: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let f = Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
            bin: tempfile::tempdir().unwrap(),
        };
        for args in [
            vec!["init", "--quiet"],
            vec!["config", "user.name", "fixture"],
            vec!["config", "user.email", "fixture@example.com"],
            vec!["commit", "--quiet", "--allow-empty", "-m", "fixture base"],
        ] {
            assert!(
                hermetic_git::command()
                    .current_dir(f.target.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        statecraft_adapter::fixture::install_script(
            &f.bin.path().join("spec-spine"),
            "#!/bin/sh\ncase \"$*\" in\n  --version) echo 'spec-spine 0.20.0' ;;\n  check|'check --help') exit 0 ;;\n  *) exit 3 ;;\nesac\n",
            0o755,
        )
        .unwrap();
        assert!(
            f.cli(&["project", "register", f.root()])
                .status
                .code()
                .unwrap()
                <= 1
        );
        f
    }

    fn root(&self) -> &str {
        self.target.path().to_str().unwrap()
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", self.home.path())
            .env("HOME", self.home.path())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.bin.path().display()),
            )
            .output()
            .unwrap()
    }

    /// `loop show <root> --json`: the exit code and the whole envelope.
    fn show(&self) -> (i32, Value) {
        let out = self.cli(&["loop", "show", self.root(), "--json"]);
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), v)
    }

    fn chain_path(&self) -> PathBuf {
        statecraft_run::record::chain_path(self.home.path(), self.target.path())
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }
}

fn intent(invocation: &str, run: &str, step: &str, selected_by: &str) -> StepIntent {
    StepIntent {
        invocation: invocation.into(),
        iteration: 1,
        spec: "010-a".into(),
        run: run.into(),
        step: step.into(),
        selected_by: selected_by.into(),
        run_version: 0,
        argv: vec![step.into(), "/target".into()],
        // As an intent appended before spec 106 reads: no operator.
        operator: None,
    }
}

/// A record about the run, as the verb a step invoked would append it.
fn about(chain: &mut Chain, subject: &str) {
    let id = format!("{RUN}/1/{subject}/{}", chain.records().len());
    chain
        .append(
            &id,
            TS,
            &Entry {
                kind: Kind::Evidence,
                run_id: RUN.into(),
                attempt: 1,
                subject: subject.into(),
                idempotency_key: None,
                detail: json!({}),
                effect_id: Identity::Absent,
            },
        )
        .unwrap();
}

/// One bracketed step that exits `exit`, appending `subject` about the run.
fn step(chain: &mut Chain, intent: &StepIntent, subject: Option<&str>, exit: i32) -> String {
    let id = loop_record::append_step_intent(chain, TS, intent).unwrap();
    if let Some(subject) = subject {
        about(chain, subject);
    }
    let outcome = StepOutcome {
        exit: Some(exit),
        last_record: loop_record::last_record(chain, &intent.run),
        ..StepOutcome::default()
    };
    loop_record::append_step_outcome(chain, TS, &id, &intent.run, &outcome).unwrap();
    id
}

#[test]
fn a_chain_with_no_loop_records_folds_to_no_invocation_and_creates_no_chain() {
    let f = Fixture::new();
    let (code, v) = f.show();
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["verb"], "loop.show");
    assert_eq!(v["report"]["invocations"], json!([]));
    assert_eq!(v["report"]["openSteps"], json!([]));
    let human = f.cli(&["loop", "show", f.root()]);
    assert_eq!(human.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&human.stdout), "no loop records\n");
    assert!(!f.chain_path().exists(), "a read created the chain");
}

#[test]
fn one_finished_invocation_shows_its_iteration_steps_and_ending_and_appends_nothing() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let base = step(
        &mut chain,
        &intent("inv-1", NO_RUN, "base", "iteration"),
        None,
        0,
    );
    let run = step(
        &mut chain,
        &intent("inv-1", RUN, "run", "none"),
        Some("session"),
        0,
    );
    let accept = step(
        &mut chain,
        &intent("inv-1", RUN, "accept", "accept"),
        Some("acceptance"),
        1,
    );
    let record = LoopRecord {
        invocation: "inv-1".into(),
        operator: "ana".into(),
        iteration: 1,
        spec: "010-a".into(),
        picked_from: "ready".into(),
        run: RUN.into(),
        origin: "started".into(),
        loop_digest: "sha256:aa".into(),
        loop_layer: "project".into(),
        work_order_digest: Some("sha256:bb".into()),
        steps: vec![base.clone(), run.clone(), accept.clone()],
        ended: Ending {
            word: "operator-required".into(),
            reason: Some("not-accepted".into()),
            detail: None,
        },
        pull_request: None,
        merge_commit: None,
        human_acts: Vec::new(),
    };
    let closing = loop_record::append_loop(&mut chain, TS, &record).unwrap();
    drop(chain);
    let before = std::fs::read(f.chain_path()).unwrap();

    let (code, v) = f.show();
    assert_eq!(code, 0, "{v}");
    let report = &v["report"];
    let invocations = report["invocations"].as_array().unwrap();
    assert_eq!(invocations.len(), 1);
    let invocation = &invocations[0];
    assert_eq!(invocation["invocation"], "inv-1");
    assert_eq!(invocation["operator"], "ana");
    let iteration = &invocation["iterations"][0];
    assert_eq!(iteration["iteration"], 1);
    assert_eq!(iteration["state"], "closed");
    assert_eq!(iteration["spec"], "010-a");
    assert_eq!(iteration["run"], RUN);
    assert_eq!(iteration["loopRecord"], closing.as_str());
    assert_eq!(
        iteration["ended"],
        json!({"word": "operator-required", "reason": "not-accepted", "detail": null})
    );
    assert_eq!(iteration["record"]["humanActs"], json!([]));
    let steps = iteration["steps"].as_array().unwrap();
    let ids: Vec<&str> = steps.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [base.as_str(), run.as_str(), accept.as_str()]);
    let words: Vec<&str> = steps
        .iter()
        .map(|s| s["intent"]["step"].as_str().unwrap())
        .collect();
    assert_eq!(words, ["base", "run", "accept"]);
    assert!(steps.iter().all(|s| s["state"] == "closed"));
    assert_eq!(steps[2]["outcome"]["exit"], 1);
    assert!(
        steps[2]["outcome"]["lastRecord"]["id"]
            .as_str()
            .unwrap()
            .contains("acceptance")
    );
    assert_eq!(report["openSteps"], json!([]));

    let human = f.cli(&["loop", "show", f.root()]);
    assert_eq!(human.status.code(), Some(0));
    let text = String::from_utf8_lossy(&human.stdout);
    assert!(text.contains("invocation inv-1 by ana"), "{text}");
    assert!(
        text.contains("ended operator-required, not-accepted"),
        "{text}"
    );
    assert!(text.contains(&accept), "{text}");

    assert_eq!(
        std::fs::read(f.chain_path()).unwrap(),
        before,
        "loop show appended to the chain"
    );
}

#[test]
fn an_invocation_with_no_closing_record_shows_its_iteration_and_step_open() {
    let f = Fixture::new();
    let mut chain = f.chain();
    step(
        &mut chain,
        &intent("inv-1", NO_RUN, "base", "iteration"),
        None,
        0,
    );
    let open =
        loop_record::append_step_intent(&mut chain, TS, &intent("inv-1", NO_RUN, "run", "none"))
            .unwrap();
    drop(chain);

    let (code, v) = f.show();
    assert_eq!(code, 0, "{v}");
    let invocation = &v["report"]["invocations"][0];
    assert_eq!(invocation["operator"], Value::Null);
    let iteration = &invocation["iterations"][0];
    assert_eq!(iteration["state"], "open");
    assert_eq!(iteration["ended"], Value::Null);
    assert_eq!(iteration["loopRecord"], Value::Null);
    assert_eq!(iteration["steps"][1]["state"], "open");
    assert_eq!(iteration["steps"][1]["outcome"], Value::Null);
    assert_eq!(v["report"]["openSteps"], json!([open]));
    let text = String::from_utf8_lossy(&f.cli(&["loop", "show", f.root()]).stdout).to_string();
    assert!(text.contains("not closed"), "{text}");
    assert!(text.contains(&format!("open steps: {open}")), "{text}");

    // A later invocation closes the step abandoned (section 3.10 rule 1);
    // the iteration it belonged to is still not closed.
    let mut chain = f.chain();
    assert_eq!(loop_record::close_abandoned(&mut chain, TS).unwrap(), 1);
    drop(chain);
    let (_, v) = f.show();
    let iteration = &v["report"]["invocations"][0]["iterations"][0];
    assert_eq!(iteration["state"], "open");
    assert_eq!(iteration["steps"][1]["state"], "abandoned");
    assert_eq!(iteration["steps"][1]["outcome"]["exit"], Value::Null);
    assert_eq!(v["report"]["openSteps"], json!([]));
}

/// A `loop` record of `invocation` on [`RUN`] that ended `word`.
fn close(chain: &mut Chain, invocation: &str, word: &str, reason: Option<&str>) -> String {
    let record = LoopRecord {
        invocation: invocation.into(),
        operator: "ana".into(),
        iteration: 1,
        spec: "010-a".into(),
        picked_from: "ready".into(),
        run: RUN.into(),
        origin: "started".into(),
        loop_digest: "sha256:aa".into(),
        loop_layer: "project".into(),
        work_order_digest: None,
        steps: Vec::new(),
        ended: Ending {
            word: word.into(),
            reason: reason.map(str::to_string),
            detail: None,
        },
        pull_request: None,
        merge_commit: None,
        human_acts: Vec::new(),
    };
    loop_record::append_loop(chain, TS, &record).unwrap()
}

/// Each stop says whether it is settled and by which record, as the inbox
/// publisher reads it (spec 129 section 3.3); an ending that raises no item
/// says nothing.
#[test]
fn stop_settled_names_the_record_that_settled_it() {
    let f = Fixture::new();
    let mut chain = f.chain();
    close(&mut chain, "inv-1", "waiting", Some("running"));
    drop(chain);
    let settled = |v: &Value, n: usize| {
        let all = v["report"]["invocations"].as_array().unwrap();
        let name = format!("inv-{}", n + 1);
        let one = all.iter().find(|i| i["invocation"] == name.as_str());
        one.unwrap()["iterations"][0]["settled"].clone()
    };
    let text = || String::from_utf8_lossy(&f.cli(&["loop", "show", f.root()]).stdout).to_string();
    let (code, v) = f.show();
    assert_eq!(code, 0, "{v}");
    assert_eq!(settled(&v, 0), json!({"state": "open", "by": null}));
    assert!(text().contains("settled: open"), "{}", text());

    // A later invocation on the same run settles it.
    let mut chain = f.chain();
    let by = step(
        &mut chain,
        &intent("inv-2", RUN, "accept", "accept"),
        None,
        0,
    );
    close(&mut chain, "inv-2", "done", None);
    drop(chain);
    let (_, v) = f.show();
    assert_eq!(settled(&v, 0)["state"], "settled");
    let named = settled(&v, 0)["by"].as_str().unwrap().to_string();
    assert!(named.contains(&by), "{named} is not of {by}");
    assert_eq!(settled(&v, 1), Value::Null);
    assert!(
        text().contains(&format!("settled by {named}")),
        "{}",
        text()
    );
}

/// Spec 106 section 3.2: an invocation killed before it closed an
/// iteration is named by its step intents; older intents beside them name
/// nobody and are not given a name.
#[test]
fn step_operator_names_an_invocation_that_closed_nothing() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let named = |invocation: &str, step: &str| StepIntent {
        operator: Some("ana".into()),
        ..intent(invocation, NO_RUN, step, "iteration")
    };
    step(
        &mut chain,
        &intent("inv-old", NO_RUN, "base", "iteration"),
        None,
        0,
    );
    step(&mut chain, &named("inv-new", "base"), None, 0);
    loop_record::append_step_intent(&mut chain, TS, &named("inv-new", "run")).unwrap();
    drop(chain);

    let (code, v) = f.show();
    assert_eq!(code, 0, "{v}");
    let invocations = v["report"]["invocations"].as_array().unwrap();
    assert_eq!(invocations[0]["invocation"], "inv-old");
    assert_eq!(invocations[0]["operator"], Value::Null);
    let old = &invocations[0]["iterations"][0]["steps"][0]["intent"];
    assert!(old.get("operator").is_none(), "{old}");
    assert_eq!(invocations[1]["invocation"], "inv-new");
    assert_eq!(invocations[1]["operator"], "ana");
    for step in invocations[1]["iterations"][0]["steps"].as_array().unwrap() {
        assert_eq!(step["intent"]["operator"], "ana", "{step}");
    }
    let text = String::from_utf8_lossy(&f.cli(&["loop", "show", f.root()]).stdout).to_string();
    assert!(text.contains("invocation inv-new by ana"), "{text}");
    assert!(
        text.contains("invocation inv-old by (not recorded)"),
        "{text}"
    );
}

#[test]
fn an_unregistered_target_is_refused() {
    let f = Fixture::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let out = f.cli(&["loop", "show", elsewhere.path().to_str().unwrap(), "--json"]);
    let v = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["kind"], "not-found");
}

#[test]
fn an_unreadable_chain_fails() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.chain_path().parent().unwrap()).unwrap();
    std::fs::write(f.chain_path(), "not a record\n").unwrap();
    let (code, v) = f.show();
    assert_eq!(code, 4, "{v}");
    assert_eq!(v["error"]["kind"], "io");
}

#[test]
fn a_missing_or_extra_operand_is_usage() {
    let f = Fixture::new();
    assert_eq!(f.cli(&["loop", "show"]).status.code(), Some(3));
    assert_eq!(
        f.cli(&["loop", "show", f.root(), "extra"]).status.code(),
        Some(3)
    );
}
