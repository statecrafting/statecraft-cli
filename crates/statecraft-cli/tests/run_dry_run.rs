//! Spec 094: `run <id> --dry-run`, through the built binary.
//!
//! V-1: on a fixture target, a dry run of an approved spec answers
//! `would-launch` with the work order `run` then records, digest for digest;
//! with an unarmed project, a live attempt and a held halt each, it answers
//! the refusal `run` gives, by the same code, kind and details; the target and
//! the product home are the same tree before and after every dry run (I-1);
//! and the operator's token appears in no answer (R-3). No provider is
//! spawned: the fake one is the `run_startup` suite's.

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

use run_path_fixture::{Fixture, RUN, code, json, snapshot, text};

/// Put a recorder in front of the fake provider: every invocation of the
/// adapter's executable, a version query included, appends its arguments to
/// `invocations` beside it. The real launch's sandbox may refuse that write;
/// the recorder then runs the provider anyway.
fn record_provider(f: &Fixture) {
    std::fs::rename(f.bin().join("claude"), f.bin().join("claude-real")).unwrap();
    statecraft_adapter::fixture::install_script(
        &f.bin().join("claude"),
        "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/invocations\" 2>/dev/null\n\
         exec \"$(dirname \"$0\")/claude-real\" \"$@\"\n",
        0o755,
    )
    .unwrap();
}

fn invocations(f: &Fixture) -> String {
    std::fs::read_to_string(f.bin().join("invocations")).unwrap_or_default()
}

/// A dry run, in both renderings, checked against I-1 as far as a test can
/// see it: neither tree changed (no record, lock, workspace, exchange
/// directory, gateway token or per-run directory, which is where a bound
/// gateway or witness endpoint would leave its trace), no provider process
/// started, and no token printed; its JSON answer.
fn dry(f: &Fixture, extra: &[&str]) -> (i32, serde_json::Value) {
    let root = f.root();
    let launched = invocations(f);
    let before = (snapshot(&f.project()), snapshot(&f.home()));
    let mut args = vec!["run", root.as_str(), RUN, "--dry-run"];
    args.extend_from_slice(extra);
    let human = f.cli(&args);
    args.push("--json");
    let out = f.cli(&args);
    let after = (snapshot(&f.project()), snapshot(&f.home()));
    // I-1: nothing written under the target or the product home.
    assert_eq!(before.0, after.0, "the dry run changed the target");
    assert_eq!(before.1, after.1, "the dry run changed the product home");
    // No provider was launched: the adapter's executable was not run at all.
    assert_eq!(invocations(f), launched, "the dry run started the provider");
    // R-3: the operator's token is never read, so never printed.
    for o in [&human, &out] {
        assert!(
            !text(o).contains(provider_token::FIXTURE_TOKEN),
            "{}",
            text(o)
        );
    }
    assert_eq!(code(&human), code(&out), "{}", text(&human));
    let v = json(&out);
    assert_eq!(v["verb"], "run", "{v}");
    (code(&out), v["report"].clone())
}

/// What `run` itself answered: its exit, its kind and its details.
fn ran(f: &Fixture, extra: &[&str]) -> (i32, serde_json::Value, serde_json::Value) {
    let root = f.root();
    let mut args = vec!["run", root.as_str(), RUN, "--json"];
    args.extend_from_slice(extra);
    let out = f.cli(&args);
    let v = json(&out);
    let details = v["error"]
        .get("details")
        .cloned()
        .unwrap_or_else(|| v["error"]["message"].clone());
    (code(&out), v["error"]["kind"].clone(), details)
}

#[test]
fn would_launch_names_the_work_order_run_then_records_and_writes_nothing() {
    let f = Fixture::new();
    record_provider(&f);
    // The recorder records: a version query, run here, is one invocation.
    let out = std::process::Command::new(f.bin().join("claude"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(invocations(&f), "--version\n");
    let (exit, report) = dry(&f, &["--budget", "20m", "--judges", "2"]);
    assert_eq!(exit, 0, "{report:#}");
    assert_eq!(report["outcome"], "would-launch", "{report:#}");
    // I-2: an answer is not an admission.
    assert_eq!(report["admits"], false);
    assert_eq!(report["refusal"], serde_json::Value::Null);
    let steps = report["steps"].as_array().unwrap();
    for s in steps {
        assert!(
            ["admitted", "deferred-to-launch"].contains(&s["verdict"].as_str().unwrap()),
            "{s}"
        );
    }
    // R-2: the steps that spawn or write are deferred, never evaluated.
    let deferred: Vec<&str> = steps
        .iter()
        .filter(|s| s["verdict"] == "deferred-to-launch")
        .map(|s| s["step"].as_str().unwrap())
        .collect();
    for step in [
        "boundarySelfTest",
        "providerVersion",
        "providerCredential",
        "startupAcknowledgment",
    ] {
        assert!(deferred.contains(&step), "{deferred:?}");
    }
    for step in ["spendLimits", "providerAccount"] {
        assert!(!deferred.contains(&step), "{deferred:?}");
    }
    // R-1: the five forms, from the entry points `run` uses.
    let order = &report["workOrder"];
    assert_eq!(order["budgetSeconds"], 1200, "{order}");
    assert_eq!(order["judges"], 2, "{order}");
    let digest = order["digest"].as_str().unwrap().to_string();
    let names: Vec<&str> = report["environment"]["variables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"PATH") && names.contains(&"USER"),
        "{names:?}"
    );
    // R-3: the per-attempt token is named, never valued.
    let token = report["environment"]["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "CLAUDE_CODE_OAUTH_TOKEN")
        .unwrap_or_else(|| panic!("{names:?}"));
    assert_eq!(token["secret"], true);
    assert_eq!(token.get("value"), None, "{token}");
    let plan = &report["launchPlan"];
    assert_eq!(
        plan["executable"],
        f.bin().join("claude").display().to_string()
    );
    assert_eq!(plan["gatewayBound"], true);
    assert_eq!(plan["gatewayAddress"], "loopback, port assigned at launch");
    assert!(
        plan["argv"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "--settings"),
        "{plan}"
    );
    let configuration = &report["configuration"];
    assert!(
        configuration["harness"].as_str().is_some(),
        "a managed session names its harness by identity: {configuration}"
    );
    // A second dry run forms the same order: nothing was cached or recorded.
    let (_, again) = dry(&f, &["--budget", "20m", "--judges", "2"]);
    assert_eq!(again["workOrder"]["digest"], digest.as_str());

    // `run` then records the order the dry run formed, digest for digest.
    let out = f.cli(&[
        "run",
        &f.root(),
        RUN,
        "--budget",
        "20m",
        "--judges",
        "2",
        "--json",
    ]);
    assert!(code(&out) <= 1, "{}", text(&out));
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let recorded = statecraft_run::work_order::recorded(&chain, RUN).unwrap();
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].1.digest, digest);
}

/// Every step's refusal, against what `run` gives.
fn refused_as_run(f: &Fixture, step: &str) -> serde_json::Value {
    refused_as_run_with(f, step, &[])
}

/// [`refused_as_run`], both given `extra`.
fn refused_as_run_with(f: &Fixture, step: &str, extra: &[&str]) -> serde_json::Value {
    record_provider(f);
    let (exit, report) = dry(f, extra);
    assert_eq!(exit, 1, "a would-refuse answer is a finding: {report:#}");
    assert_eq!(report["outcome"], "would-refuse", "{report:#}");
    let first = &report["refusal"];
    let at = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["verdict"] == "refused")
        .unwrap();
    assert_eq!(at["step"], step, "{report:#}");
    assert_eq!(&at["refusal"], first);
    let (run_exit, kind, details) = ran(f, extra);
    assert_eq!(first["exitCode"], run_exit, "{report:#}");
    assert_eq!(first["kind"], kind, "{report:#}");
    assert_eq!(first["details"], details, "{report:#}");
    report
}

#[test]
fn an_unarmed_project_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    let out = f.cli(&["project", "disarm", &f.root()]);
    assert!(code(&out) <= 1, "{}", text(&out));
    let report = refused_as_run(&f, "armed");
    // R-2: the first refusal does not end the dry run.
    let later = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["step"] == "workOrder")
        .unwrap();
    assert_eq!(later["verdict"], "admitted", "{report:#}");
}

#[test]
fn a_held_halt_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    let out = f.cli(&["halt", &f.root(), "bart", "incident"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let report = refused_as_run(&f, "halt");
    assert_eq!(report["refusal"]["details"]["reason"], "halted");
}

/// Spec 094 section 5, 2026-12-30: a project with an environment and no
/// harness requirement registers no gate, so a run that asks is refused, by
/// both, before a workspace is made or anything is recorded. One that asks
/// nothing is not.
#[test]
fn an_asking_run_with_no_required_revision_is_refused_as_run_refuses_it() {
    use statecraft_environment::manifest::Manifest;
    let f = Fixture::new();
    let mut manifest = Manifest::read(&f.project()).unwrap().unwrap();
    let required = &mut manifest.project.requirements;
    required
        .remove(statecraft_home::required::REQUIREMENT_KEY)
        .expect("the fixture requires a revision");
    manifest.write(&f.project()).unwrap();
    f.git(&["commit", "--quiet", "-am", "no harness requirement"]);
    let (exit, report) = dry(&f, &[]);
    assert_eq!(exit, 0, "asking nothing needs no gate: {report:#}");

    let before = (snapshot(&f.project()), snapshot(&f.home()));
    let report = refused_as_run_with(&f, "askAdmission", &["--mode", "ask"]);
    let details = &report["refusal"]["details"];
    assert_eq!(details["reason"], "work-order-refused", "{report:#}");
    assert_eq!(details["member"], "mode", "{report:#}");
    assert_eq!(report["refusal"]["exitCode"], 2, "{report:#}");
    let detail = details["detail"].as_str().unwrap();
    assert!(detail.contains("no harness revision"), "{detail}");
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    assert!(statecraft_run::session::runs(&chain).is_empty());
    let workspaces = f.project().join(".statecraft/state/workspaces").join(RUN);
    assert!(!workspaces.exists());
    assert_eq!(before.0, snapshot(&f.project()), "`run` changed the target");
}

#[test]
fn a_live_attempt_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    let (mut chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    statecraft_run::session::begin(
        &mut chain,
        &f.project(),
        RUN,
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();
    drop(chain);
    refused_as_run(&f, "liveAttempt");
}

#[test]
fn an_unregistered_target_evaluates_nothing_that_depends_on_it() {
    let f = Fixture::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let out = f.cli(&[
        "run",
        elsewhere.path().to_str().unwrap(),
        RUN,
        "--dry-run",
        "--json",
    ]);
    assert_eq!(code(&out), 1, "{}", text(&out));
    let report = json(&out)["report"].clone();
    for s in report["steps"].as_array().unwrap() {
        match s["step"].as_str().unwrap() {
            "registered" => assert_eq!(s["verdict"], "refused"),
            "armed" | "runRecord" | "workOrder" | "liveAttempt" => {
                assert_eq!(s["verdict"], "not-evaluated", "{s}");
                assert!(s["dependsOn"].is_string(), "{s}");
            }
            _ => {}
        }
    }
}

#[test]
fn rework_takes_no_other_flag_so_a_dry_rework_is_usage() {
    let f = Fixture::new();
    let out = f.cli(&["run", &f.root(), RUN, "--rework", RUN, "--dry-run"]);
    assert_eq!(code(&out), 3, "{}", text(&out));
}

/// Spec 116 R-1 and section 3.2: a committed question policy whose judge
/// names an adapter no question judge of this build runs through is refused
/// at ask admission, by the dry run exactly as `run` refuses it, and `run`
/// appends nothing: no attempt, so no question and no judge. `doctor` names
/// the same refusal as information.
#[test]
fn a_policy_naming_a_codex_judge_is_refused_as_run_refuses_it_and_doctor_says_so() {
    let f = Fixture::new();
    let declaration = f.project().join(".statecraft/environment.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&declaration).unwrap()).unwrap();
    value["project"]["questions"] = serde_json::json!({
        "rules": [{ "tool": "write", "path": "**/Cargo.toml", "answer": "judge" }],
        "judge": { "adapter": "codex", "budgetSeconds": 120 }
    });
    let mut bytes = serde_json::to_vec_pretty(&value).unwrap();
    bytes.push(b'\n');
    std::fs::write(&declaration, bytes).unwrap();
    f.git(&["commit", "--quiet", "-am", "a codex question judge"]);
    let report = refused_as_run(&f, "askAdmission");
    let details = &report["refusal"]["details"];
    assert_eq!(
        details["reason"], "question-judge-unavailable",
        "{report:#}"
    );
    assert_eq!(details["member"], "project.questions", "{report:#}");
    assert_eq!(details["adapter"], "codex", "{report:#}");
    assert_eq!(details["judges"], serde_json::json!(["claude-code"]));
    let (chain, _) = statecraft_run::record::Chain::read(&f.home(), &f.project()).unwrap();
    assert!(
        statecraft_run::session::runs(&chain).is_empty(),
        "run appended an attempt"
    );
    let doctor = f.cli(&["doctor", &f.root()]);
    let said = text(&doctor);
    assert!(
        said.contains("question policy: run refuses it, question-judge-unavailable"),
        "{said}"
    );
}

/// The accounts a run may use are read from the home, credentials unread, so
/// the dry run gives the refusal `run` gives before its intent.
#[test]
fn an_account_run_cannot_be_placed_on_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    let report = refused_as_run_with(&f, "providerAccount", &["--account", "missing"]);
    let details = &report["refusal"]["details"];
    assert_eq!(details["reason"], "no-such-account", "{report:#}");
}

/// A cost limit is counted on an API-key account alone, so an order that sets
/// one is not placed on a subscription (spec 168 section 3.3).
#[test]
fn a_cost_limit_no_account_can_hold_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    let set = "provider account set default --type subscription";
    let out = f.cli(&set.split(' ').collect::<Vec<_>>());
    assert_eq!(code(&out), 0, "{}", text(&out));
    let report = refused_as_run_with(&f, "providerAccount", &["--budget-cost", "1"]);
    let details = &report["refusal"]["details"];
    assert_eq!(details["reason"], "no-account-headroom", "{report:#}");
}

/// The program on this home as it is: `cli` stores the fixture token again on
/// every call.
fn on_home_as_is(f: &Fixture, args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(args)
        .env_clear()
        .env("STATECRAFT_HOME", f.home())
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("USER", "fixture-operator")
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .output()
        .unwrap()
}

fn as_stored(f: &Fixture, extra: &[&str]) -> (i32, serde_json::Value) {
    let root = f.root();
    let out = on_home_as_is(f, &[&["run", &root, RUN, "--json"], extra].concat());
    assert!(!text(&out).contains(provider_token::FIXTURE_TOKEN));
    (code(&out), json(&out))
}

fn verdict<'a>(answer: &'a serde_json::Value, step: &str) -> &'a serde_json::Value {
    let steps = answer["report"]["steps"].as_array().unwrap();
    let at = steps.iter().find(|s| s["step"] == step).unwrap();
    &at["verdict"]
}

fn token_file(f: &Fixture) -> std::path::PathBuf {
    f.home().join("credentials").join("claude-code-token")
}

/// Spec 212 R-1: nothing is stored, so the dry run gives `run`'s refusal.
#[test]
fn a_home_with_no_account_and_no_token_is_refused_as_run_refuses_it() {
    let f = Fixture::new();
    std::fs::remove_file(token_file(&f)).unwrap();
    let before = snapshot(&f.home());
    let (exit, dry) = as_stored(&f, &["--dry-run"]);
    assert_eq!(before, snapshot(&f.home()), "the dry run changed the home");
    assert_eq!(exit, 1, "{dry:#}");
    assert_eq!(dry["report"]["outcome"], "would-refuse", "{dry:#}");
    assert_eq!(verdict(&dry, "providerAccount"), "refused");
    let refusal = &dry["report"]["refusal"];
    let (exit, ran) = as_stored(&f, &[]);
    assert_eq!(exit, 2, "{ran:#}");
    assert_eq!(refusal["exitCode"], exit);
    for member in ["kind", "message", "details"] {
        assert!(!ran["error"][member].is_null(), "{ran:#}");
        assert_eq!(refusal[member], ran["error"][member], "{member}: {dry:#}");
    }
    assert_eq!(refusal["details"]["reason"], "no-account-headroom");
}

/// Spec 212 I-1: a stored credential is found and not used. A token file no
/// one may read and a helper that would record its start are both admitted,
/// and whether they give a token is left to the launch.
#[test]
fn a_stored_credential_is_found_without_being_read_or_started() {
    use std::os::unix::fs::PermissionsExt;
    let found = |f: &Fixture, case: &str| {
        let (exit, dry) = as_stored(f, &["--dry-run"]);
        assert_eq!(exit, 0, "{case}: {dry:#}");
        assert_eq!(verdict(&dry, "providerAccount"), "admitted", "{case}");
        let credential = verdict(&dry, "providerCredential");
        assert_eq!(credential, "deferred-to-launch", "{case}");
        dry.to_string()
    };
    let f = Fixture::new();
    found(&f, "a stored token");
    let unreadable = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(token_file(&f), unreadable).unwrap();
    found(&f, "a token file no one may read");

    let f = Fixture::new();
    let set = "provider account set default --type subscription";
    let out = f.cli(&set.split(' ').collect::<Vec<_>>());
    assert_eq!(code(&out), 0, "{}", text(&out));
    std::fs::remove_file(token_file(&f)).unwrap();
    found(&f, "an account whose token is gone");

    let f = Fixture::new();
    let (helper, started) = (f.bin().join("helper"), f.bin().join("helper-started"));
    let script = format!("#!/bin/sh\necho yes > '{}'\nexit 1\n", started.display());
    statecraft_adapter::fixture::install_script(&helper, &script, 0o755).unwrap();
    let helper = helper.display().to_string();
    std::fs::remove_file(token_file(&f)).unwrap();
    let set = ["provider", "token", "set", "--helper", "--", &helper];
    let out = on_home_as_is(&f, &set);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let _ = std::fs::remove_file(&started);
    let said = found(&f, "a helper");
    assert!(!started.exists(), "the dry run started the helper");
    assert!(!said.contains(&helper), "{said}");
}
