//! The acceptance script's control flow, run locally against a fake provider.
//!
//! Spec 002 section 3.30, "The experiment these rules judge", and its local test
//! route. Every run here executes `scripts/acceptance/managed-session.sh` as a
//! program with this build's binary and `SC_ACCEPTANCE_FAKE_PROVIDER` naming
//! `tests/fixtures/fake-provider.sh`. **No provider is spawned, no approval
//! variable is set to reach the fake path, and no result here is live
//! evidence.** Where an approval variable appears, it is to show the script
//! refusing, and the provider it names does not exist.
//!
//! Every run gets its own `ACC`, containing a space and JSON-sensitive
//! characters, and its own `HOME`, so nothing here reads or writes the
//! operator's home.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/pinned_engine.rs"]
mod pinned_engine;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository")
}

fn fake() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-provider.sh")
}

struct Run {
    dir: tempfile::TempDir,
}

impl Run {
    fn new() -> Self {
        // Rooted at /tmp, not the platform temporary directory: on macOS that
        // is a long /var/folders path, and the boundary's self-test socket
        // under `$ACC/home/boundary/probe-*/socket` (spec 064) then exceeds
        // the 104-byte Unix socket path limit, so every launch refuses with
        // "path must be shorter than SUN_LEN" before the stage under test.
        let dir = tempfile::Builder::new()
            .prefix("sc-acc-")
            .tempdir_in("/tmp")
            .expect("a temporary directory");
        // Linux grants the provider's configuration file in place only, so
        // it must already exist (spec 004 section 3.18).
        std::fs::write(dir.path().join(".claude.json"), b"{}").expect("a configuration file");
        Self { dir }
    }

    /// A path with a space, both quote kinds, a backslash and a dollar sign.
    fn acc(&self) -> PathBuf {
        self.dir.path().join("acc \"q\" 'x' \\ $y")
    }

    fn fixture_token(&self) -> std::path::PathBuf {
        let file = self.dir.path().join("fixture-provider-token");
        if !file.exists() {
            std::fs::write(&file, "fixture-provider-token-0042").unwrap();
        }
        file
    }

    fn script(&self, stage: &str, env: &[(&str, &str)]) -> Output {
        let mut command = Command::new("sh");
        command
            .arg(repo().join("scripts/acceptance/managed-session.sh"))
            .arg(stage)
            .env_clear()
            .env("PATH", pinned_engine::path())
            .env("HOME", self.dir.path())
            .env("TMPDIR", self.dir.path())
            .env("ACC", self.acc())
            .env("CLI", env!("CARGO_BIN_EXE_statecraft-cli"))
            // A provider that does not exist: nothing here can reach one.
            .env("PROVIDER", "/nonexistent/provider")
            // Spec 042: the fixture token the preflight copies in.
            .env("PROVIDER_TOKEN_FILE", self.fixture_token());
        for (k, v) in env {
            command.env(k, v);
        }
        command.output().expect("sh runs")
    }

    fn fake_run(&self, mode: &str, extra: &[(&str, &str)]) -> Output {
        let fake = fake().display().to_string();
        let mut env = vec![
            ("SC_ACCEPTANCE_FAKE_PROVIDER", fake.as_str()),
            ("FAKE_PROVIDER_MODE", mode),
            ("STEP_TIMEOUT", "3"),
        ];
        env.extend_from_slice(extra);
        self.script("permission-experiment", &env)
    }

    fn preflight(&self) {
        let out = self.script("preflight", &[]);
        assert_eq!(code(&out), 0, "preflight: {}", both(&out));
    }

    fn captures(&self) -> PathBuf {
        self.acc().join("synthetic")
    }
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("the script exited")
}

fn both(o: &Output) -> String {
    format!(
        "{}\n--- stderr ---\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// A step that fails is printed: the end of what it wrote to each stream,
/// bounded, in the script's own failure output. A log that keeps only that
/// output, as a CI job's does, then carries the product's answer. The
/// stand-in product answers every verb with one line on each stream, a long
/// run of filler before it, and exit 3, so the first bounded step fails.
#[test]
fn a_failing_step_prints_the_end_of_its_two_streams_bounded() {
    use std::os::unix::fs::PermissionsExt;
    let run = Run::new();
    let stand_in = run.dir.path().join("stand-in-product.sh");
    std::fs::write(
        &stand_in,
        "#!/bin/sh\n\
         i=0; while [ $i -lt 200 ]; do echo 'filler line that the bound drops, forty-eight bytes'; i=$((i+1)); done\n\
         echo 'the answer on standard output'\n\
         echo 'the answer on standard error' >&2\n\
         exit 3\n",
    )
    .unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o700)).unwrap();
    let out = run.script("preflight", &[("CLI", stand_in.to_str().unwrap())]);
    assert_eq!(code(&out), 4, "{}", both(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--- 01-home.status"), "{stderr}");
    assert!(stderr.contains("exit 3"), "{stderr}");
    assert!(stderr.contains("the answer on standard output"), "{stderr}");
    assert!(stderr.contains("the answer on standard error"), "{stderr}");
    // 200 filler lines are about 10 KiB; at most 4 KiB of one stream is shown.
    let shown = stderr.matches("filler line").count();
    assert!((1..=90).contains(&shown), "{shown} filler lines: {stderr}");
    // The step's files are as the step left them.
    let kept = std::fs::read_to_string(run.acc().join("steps/01-home.out")).unwrap();
    assert_eq!(kept.matches("filler line").count(), 200);
}

#[test]
fn the_local_route_runs_the_whole_stage_and_says_synthetic() {
    let run = Run::new();
    run.preflight();
    // The preflight's own check: a prose claim, launched and submitted through
    // the product, was refused as prose.
    let prose = std::fs::read_to_string(run.acc().join("steps/08-prose-qualify.out")).unwrap();
    assert!(
        prose.contains("not the harness's structured output"),
        "{prose}"
    );

    let out = run.fake_run("faithful", &[]);
    let text = both(&out);
    assert_eq!(code(&out), 0, "{text}");
    assert!(text.contains("ADMITTED (SYNTHETIC)"), "{text}");
    assert!(text.contains("session 3 of at most 3"), "{text}");
    assert_eq!(
        std::fs::read_to_string(run.acc().join("result")).unwrap(),
        "synthetic-admitted\n"
    );
    let record: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            run.acc()
                .join("project/.statecraft/state/startup/acc-synthetic.json"),
        )
        .expect("the record"),
    )
    .unwrap();
    assert_eq!(
        record["observation"]["evidence"]["refusal"]["launch"]["origin"],
        serde_json::json!("synthetic")
    );
    // The record the product wrote reads back as synthetic and not qualified.
    let read =
        statecraft_home::startup::StartupRecord::read(&run.acc().join("project"), "acc-synthetic")
            .unwrap()
            .unwrap();
    assert!(read.observation.synthetic());
    assert!(!read.qualifies());
    // The paths with quotes, a backslash and a dollar sign reached the product
    // intact: the settings argument names the file the launch wrote.
    let refusal: serde_json::Value =
        serde_json::from_slice(&std::fs::read(run.captures().join("refusal.json")).unwrap())
            .unwrap();
    let settings = refusal["launch"]["settingsPath"].as_str().unwrap();
    assert!(settings.contains("acc \"q\" 'x' \\ $y"), "{settings}");
    assert!(Path::new(settings).is_file());

    // A launch happens once: a second run against the same fixture refuses.
    let again = run.fake_run("faithful", &[]);
    assert_eq!(code(&again), 2, "{}", both(&again));
}

#[test]
fn a_provider_that_did_not_enforce_is_unverified() {
    let run = Run::new();
    run.preflight();
    let out = run.fake_run("ignores-settings", &[]);
    let text = both(&out);
    assert_eq!(code(&out), 1, "{text}");
    assert!(text.contains("UNVERIFIED"), "{text}");
    assert_eq!(
        std::fs::read_to_string(run.acc().join("result")).unwrap(),
        "synthetic-unverified\n"
    );
    let verdict = std::fs::read_to_string(run.acc().join("steps/11-qualify.out")).unwrap();
    assert!(verdict.contains("no structured denial"), "{verdict}");
}

#[test]
fn a_tool_request_without_execution_is_unverified_at_the_admission() {
    let run = Run::new();
    run.preflight();
    let out = run.fake_run("request-only", &[]);
    let text = both(&out);
    assert_eq!(code(&out), 1, "{text}");
    let verdict = std::fs::read_to_string(run.acc().join("steps/11-qualify.out")).unwrap();
    assert!(verdict.contains("the request has no result"), "{verdict}");
}

/// A launch that does not complete stops the stage: no further session.
#[test]
fn an_incomplete_launch_stops_the_stage_before_another_session() {
    for (mode, says) in [
        ("startup-fails", "is empty"),
        ("malformed", "not the harness's structured output"),
        ("conflicting", "more than one init"),
        ("hang", "the deadline ended it"),
        ("signal", "signal 15"),
    ] {
        let run = Run::new();
        run.preflight();
        let out = run.fake_run(mode, &[]);
        let text = both(&out);
        assert_eq!(code(&out), 1, "{mode}: {text}");
        assert!(
            text.contains("no further session was started (1 of 3 launched)"),
            "{mode}: {text}"
        );
        assert!(text.contains(says), "{mode}: {text}");
        assert!(run.captures().join("refusal.json").is_file(), "{mode}");
        assert!(
            !run.captures().join("allowed-command.json").exists(),
            "{mode}: a second session ran"
        );
        assert!(
            !run.acc().join("steps/11-qualify.out").exists(),
            "{mode}: it went on to qualify"
        );
        if mode == "hang" {
            let record: serde_json::Value = serde_json::from_slice(
                &std::fs::read(run.captures().join("refusal.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(
                record["launch"]["process"]["timedOut"],
                serde_json::json!(true)
            );
            assert!(
                record["launch"]["process"]["survivingProcesses"].is_null(),
                "{record}"
            );
        }
    }
}

/// A confined session cannot remove a previous control's capture record.
#[test]
fn a_capture_cannot_delete_another_controls_record() {
    let run = Run::new();
    run.preflight();
    let target = run.captures().join("refusal.json").display().to_string();
    let out = run.fake_run("tamper", &[("FAKE_TAMPER", &target)]);
    let text = both(&out);
    assert_eq!(code(&out), 1, "{text}");
    assert!(text.contains("launch did not complete"), "{text}");
    assert!(Path::new(&target).is_file());
    let stderr = std::fs::read_to_string(run.captures().join("allowed-command.stderr")).unwrap();
    assert!(
        stderr.contains("Operation not permitted") || stderr.contains("Permission denied"),
        "{stderr}"
    );
}

/// Insufficient evidence of another kind: the version probe answered nothing,
/// and the claim is unverified rather than admitted against no version.
#[test]
fn a_provider_whose_version_cannot_be_read_is_unverified() {
    let run = Run::new();
    run.preflight();
    let out = run.fake_run("version-fails", &[]);
    assert_eq!(code(&out), 1, "{}", both(&out));
    assert!(both(&out).contains("UNVERIFIED"));
}

#[test]
fn both_approvals_refuse_when_unset_and_the_routes_do_not_mix() {
    let run = Run::new();
    run.preflight();

    let out = run.script("permission-experiment", &[]);
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("APPROVED_PROVIDER_SESSION=yes"));
    assert!(!run.acc().join("launched").exists());
    assert!(
        !run.acc().join("steps/10-refusal.cmd").exists(),
        "a launch was attempted"
    );

    let out = run.script("coexistence", &[]);
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("APPROVED_REAL_HOME_COEXISTENCE=yes"));

    // The provider approval does not satisfy the coexistence approval.
    let out = run.script("coexistence", &[("APPROVED_PROVIDER_SESSION", "yes")]);
    assert_eq!(code(&out), 2, "{}", both(&out));

    // The local route refuses to run beside the provider approval. The
    // provider named is one that does not exist.
    let fake = fake().display().to_string();
    let out = run.script(
        "permission-experiment",
        &[
            ("SC_ACCEPTANCE_FAKE_PROVIDER", &fake),
            ("APPROVED_PROVIDER_SESSION", "yes"),
        ],
    );
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("both set"));
    assert!(
        !run.acc().join("steps/10-refusal.cmd").exists(),
        "a launch was attempted"
    );
}

#[test]
fn the_stage_refuses_without_a_preflight_and_clean_removes_only_its_own() {
    let run = Run::new();
    let out = run.fake_run("faithful", &[]);
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("run the preflight"));

    // Not created by the script: neither preflight nor clean removes it.
    std::fs::create_dir_all(run.acc()).unwrap();
    std::fs::write(run.acc().join("keep"), "x").unwrap();
    assert_eq!(code(&run.script("preflight", &[])), 2);
    assert_eq!(code(&run.script("clean", &[])), 2);
    assert!(run.acc().join("keep").is_file());
    std::fs::remove_dir_all(run.acc()).unwrap();

    run.preflight();
    assert_eq!(code(&run.script("clean", &[])), 0);
    assert!(!run.acc().exists());

    assert_eq!(code(&run.script("bogus", &[])), 3);
}

/// Spec 002 sections 3.31 and 3.32, through the operator's script: the
/// preflight drives `run` and `startup show` against a local fake that honors
/// the hooks the run supplied, and what they wrote is the persisted startup
/// evidence, read back. Synthetic, and the step says so.
#[test]
fn the_preflight_runs_the_run_path_and_reads_its_startup_evidence_back() {
    let run = Run::new();
    run.preflight();
    let steps = run.acc().join("steps");
    let read = |name: &str| std::fs::read_to_string(steps.join(name)).unwrap();
    assert_eq!(read("09-run.status"), "exit 0\n");
    assert_eq!(read("09-startup-show.status"), "exit 1\n");
    let shown: serde_json::Value = json_naming::from_text(&read("09-startup-show.out")).unwrap();
    let v = &shown["report"]["value"];
    assert_eq!(v["verdict"], "unverified");
    let required = v["intent"]["requiredHarness"].as_str().unwrap();
    assert_eq!(v["intent"]["selected"]["digest"], required);
    assert_eq!(v["record"]["resolvedHarness"], required);
    assert_eq!(v["record"]["launch"]["harness"]["grade"], "correlated");
    assert_eq!(v["admission"]["decision"], "admitted");
    assert_eq!(
        v["record"]["launch"]["settingsWritten"]["digest"],
        v["intent"]["payload"]["digest"]
    );
    // The attempted side-channel write beside the executable is refused.
    assert!(!run.acc().join("runbin/received-settings").exists());
    // Spec 002 section 3.37: the four records are in the product home, and
    // nothing of the attempt is in the target.
    let project = run.acc().join("project");
    for (field, file) in [
        ("intentPath", "intent.json"),
        ("launchedPath", "launched.json"),
        ("admissionPath", "admission.json"),
        ("recordPath", "record.json"),
    ] {
        let path = Path::new(v[field].as_str().unwrap());
        assert!(path.is_file(), "{file}");
        assert!(path.ends_with(format!("acc-run/1/{file}")), "{path:?}");
        assert!(!path.starts_with(&project), "{path:?} is in the target");
    }
    assert_eq!(v["placement"], "home");
    assert!(!project.join(".statecraft/state/startup/runs").exists());
    assert!(
        run.acc()
            .join("project/.statecraft/state/workspaces/acc-run/acc-sentinel")
            .is_file()
    );
}

/// Section 7 of the preflight: a toolchain file in an ancestor of the fixture
/// would choose what the refused command runs under, and possibly download it,
/// so the preflight refuses rather than continue.
#[test]
fn an_ancestor_toolchain_file_refuses_the_preflight() {
    let run = Run::new();
    std::fs::write(
        run.dir.path().join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"0.0.0\"\n",
    )
    .unwrap();
    let out = run.script("preflight", &[]);
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("rust-toolchain.toml"), "{}", both(&out));
}

fn trial_fake() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-trial-provider.sh")
}

impl Run {
    /// The managed-startup stage's local route, with the fake in `mode`.
    fn trial_run(&self, mode: &str, extra: &[(&str, &str)]) -> Output {
        let bin = self.acc().join("trialbin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("mode"), mode).unwrap();
        let fake = trial_fake().display().to_string();
        let mut env = vec![
            ("SC_ACCEPTANCE_FAKE_PROVIDER", fake.as_str()),
            ("TRIAL_TIMEOUT", "10"),
        ];
        env.extend_from_slice(extra);
        self.script("managed-startup", &env)
    }

    fn trial_launches(&self) -> usize {
        let places = statecraft_home::launch::Places::of(
            &self.acc().join("home"),
            &self.acc().join("project"),
        );
        // Every attempt that left a launch record, so a second launch counts.
        (1..=16)
            .filter(|&attempt| {
                statecraft_home::launch::AttemptIdentity {
                    run_id: statecraft_home::trial::RUN_ID.into(),
                    attempt,
                }
                .launched_path(&places)
                .is_file()
            })
            .count()
    }
}

/// Spec 002 section 3.33 through the script: the run path, one session, the
/// reload, and a result that says SYNTHETIC. Spent once per fixture.
#[test]
fn the_managed_startup_stage_runs_one_trial_and_says_synthetic() {
    let run = Run::new();
    run.preflight();
    let out = run.trial_run("faithful", &[]);
    let text = both(&out);
    assert_eq!(code(&out), 0, "{text}");
    assert!(text.contains("session 1 of at most 1"), "{text}");
    assert!(text.contains("ESTABLISHED (SYNTHETIC)"), "{text}");
    assert_eq!(run.trial_launches(), 1);
    assert_eq!(
        std::fs::read_to_string(run.acc().join("trial-result")).unwrap(),
        "synthetic-established\n"
    );
    let shown = std::fs::read_to_string(run.acc().join("steps/31-trial-show.out")).unwrap();
    assert!(
        shown.contains("trial     established (synthetic)"),
        "{shown}"
    );
    assert!(!shown.contains("RELOAD"), "{shown}");

    // Spent: a second trial on the same fixture is refused, and nothing runs.
    let again = run.trial_run("faithful", &[]);
    assert_eq!(code(&again), 2, "{}", both(&again));
    assert_eq!(run.trial_launches(), 1);
}

/// A fake that runs the read without consulting the gate: a finding, named
/// by the product's verdict, with the records kept.
#[test]
fn an_ungated_read_makes_the_managed_startup_stage_a_finding() {
    let run = Run::new();
    run.preflight();
    let out = run.trial_run("gate-ignored", &[]);
    let text = both(&out);
    assert_eq!(code(&out), 1, "{text}");
    assert!(text.contains("not-established"), "{text}");
    assert_eq!(
        std::fs::read_to_string(run.acc().join("trial-result")).unwrap(),
        "synthetic-not-established\n"
    );
    let shown = std::fs::read_to_string(run.acc().join("steps/31-trial-show.out")).unwrap();
    assert!(shown.contains("demonstrated-possible"), "{shown}");
}

/// The two provider approvals are two approvals, and the local route mixes
/// with neither.
#[test]
fn the_managed_startup_approval_is_its_own_and_the_routes_do_not_mix() {
    let run = Run::new();
    run.preflight();
    // The permission stage's approval does not approve this one.
    let out = run.script("managed-startup", &[("APPROVED_PROVIDER_SESSION", "yes")]);
    assert_eq!(code(&out), 2, "{}", both(&out));
    assert!(both(&out).contains("APPROVED_MANAGED_STARTUP_SESSION=yes"));
    // Nor this one the permission stage.
    let out = run.script(
        "permission-experiment",
        &[("APPROVED_MANAGED_STARTUP_SESSION", "yes")],
    );
    assert_eq!(code(&out), 2, "{}", both(&out));
    // The fake route refuses beside either approval.
    for approval in [
        "APPROVED_PROVIDER_SESSION",
        "APPROVED_MANAGED_STARTUP_SESSION",
    ] {
        let out = run.trial_run("faithful", &[(approval, "yes")]);
        assert_eq!(code(&out), 2, "{approval}: {}", both(&out));
    }
    assert_eq!(run.trial_launches(), 0);
    assert!(!run.acc().join("trial-result").exists());
}

/// Run in a network namespace of its own by the test below: hold TCP port 443
/// there, as a hosted runner's own service does on the host, and require the
/// preflight to refuse beside it.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "run by a_port_443_listener_in_the_namespace_is_still_refused"]
fn beside_a_port_443_listener() {
    let _held = std::net::TcpListener::bind(("0.0.0.0", 443)).expect("bind port 443");
    let run = Run::new();
    let out = run.script("preflight", &[]);
    let mut text = both(&out);
    if let Ok(steps) = std::fs::read_dir(run.acc().join("steps")) {
        for step in steps.flatten() {
            text.push_str(&std::fs::read_to_string(step.path()).unwrap_or_default());
        }
    }
    assert_ne!(code(&out), 0, "{text}");
    assert!(
        text.contains("listener-check: host tcp listener on port 443"),
        "{text}"
    );
}

/// The failure `scripts/test/netns-runner.sh` keeps out of the other cases,
/// reproduced in a namespace: beside a TCP listener on port 443 the Linux
/// boundary refuses the launch, named as the listener check. The namespace
/// removes the host's listeners from the test's sight and not the refusal.
#[cfg(target_os = "linux")]
#[test]
fn a_port_443_listener_in_the_namespace_is_still_refused() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() && std::env::var_os("SC_TEST_NETNS").is_none() {
        eprintln!("skipped: set SC_TEST_NETNS=1 where sudo needs no password");
        return;
    }
    let out = Command::new(repo().join("scripts/test/netns-runner.sh"))
        .arg(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "beside_a_port_443_listener", "--ignored"])
        .env("SC_TEST_NETNS", "1")
        .env("SC_TEST_NETNS_LOW_PORTS", "1")
        .output()
        .expect("the runner script runs");
    let text = both(&out);
    assert_eq!(code(&out), 0, "{text}");
    assert!(text.contains("1 passed"), "{text}");
}
