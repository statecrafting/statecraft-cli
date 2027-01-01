//! Spec 033: consent over the full initialization, atomic pin effects and recovery.
#![cfg(unix)]
mod support;

use statecraft_environment::{digest::digest_bytes, judge::JudgeRecord, manifest::Manifest};
use statecraft_home::{
    flow::{self, Context, Corpus, Outcome, SetupRequest},
    producer,
};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use support::{FixedClock, Sandbox, StatedProbe};

/// A labelled corpus fixture with real readable executable bytes. Failures
/// happen after the authored pin and manifest, without calling a provider.
struct Judge {
    path: PathBuf,
    fail_compile: bool,
}
impl Judge {
    fn new(s: &Sandbox) -> Self {
        let path = s.dir.path().join("judge");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho 'spec-spine {}'\n",
                producer::PRODUCER_VERSION
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            path,
            fail_compile: false,
        }
    }
}
impl Corpus for Judge {
    fn compile(&self, _: &Path) -> Result<String, String> {
        if self.fail_compile {
            Err("stated compile failure".into())
        } else {
            Ok("stated compile".into())
        }
    }
    fn index(&self, _: &Path) -> Result<String, String> {
        Ok("stated index".into())
    }
    fn check(&self, _: &Path) -> Result<String, String> {
        Ok("stated check".into())
    }
    fn version(&self) -> Option<String> {
        Some(producer::PRODUCER_VERSION.into())
    }
    fn judge(&self) -> Option<JudgeRecord> {
        Some(JudgeRecord {
            program: self.path.display().to_string(),
            rule: "stated-fixture".into(),
            version: Some(producer::PRODUCER_VERSION.into()),
            digest: Some(format!(
                "sha256:{}",
                digest_bytes(&std::fs::read(&self.path).unwrap())
            )),
            passed_over: vec![],
        })
    }
}
fn request() -> SetupRequest {
    SetupRequest {
        profile: Some("github-actions-rust".into()),
        spine: Some(format!("={}", producer::PRODUCER_VERSION)),
        ..Default::default()
    }
}
fn run(s: &Sandbox, judge: &dyn Corpus, setup: SetupRequest, apply: bool) -> flow::Report {
    run_with_producer(s, judge, &producer::Library, setup, apply)
}
fn run_with_producer(
    s: &Sandbox,
    judge: &dyn Corpus,
    producer: &dyn producer::Producer,
    setup: SetupRequest,
    apply: bool,
) -> flow::Report {
    run_with_probe(s, judge, producer, &StatedProbe::default(), setup, apply)
}
fn run_with_probe(
    s: &Sandbox,
    judge: &dyn Corpus,
    producer: &dyn producer::Producer,
    probe: &dyn statecraft_environment::qualify::TargetProbe,
    setup: SetupRequest,
    apply: bool,
) -> flow::Report {
    let root = s.project();
    let home = s.layout();
    let ctx = Context {
        home: &home,
        root: &root,
        producer,
        corpus: judge,
        target_probe: probe,
        clock: &FixedClock(1_760_000_000),
        product_version: "test".into(),
        setup,
    };
    if apply {
        flow::apply(&ctx)
    } else {
        flow::plan(&ctx)
    }
}

#[test]
fn changed_producer_or_selected_judge_path_refuses_before_effects() {
    use producer::Producer;
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    let (req, _) = approved(&s, &j);
    let mut changed = producer::Recorded {
        json: producer::Library
            .scaffold(&producer::config_json())
            .unwrap(),
        identity: producer::Library.identity(),
    };
    changed.identity.name = "changed-producer".into();
    unchanged(
        &s,
        &before,
        &run_with_producer(&s, &j, &changed, req.clone(), true),
    );
    let different_path = s.dir.path().join("other-judge");
    std::fs::copy(&j.path, &different_path).unwrap();
    let other = Judge {
        path: different_path,
        fail_compile: false,
    };
    unchanged(&s, &before, &run(&s, &other, req, true));
}

#[test]
fn missing_non_utf8_and_nonregular_configuration_and_missing_judge_refuse_read_only() {
    for kind in ["missing", "non-utf8", "directory", "judge"] {
        let s = Sandbox::new();
        source(&s);
        let j = Judge::new(&s);
        let path = s.project().join("spec-spine.toml");
        match kind {
            "missing" => std::fs::remove_file(&path).unwrap(),
            "non-utf8" => std::fs::write(&path, [0xff]).unwrap(),
            "directory" => {
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap();
            }
            "judge" => std::fs::remove_file(&j.path).unwrap(),
            _ => unreachable!(),
        }
        // A missing executable is represented by the real resolver, rather
        // than the labelled fixture's deliberately readable judge record.
        let selection = statecraft_home::spec_spine::select_exact(
            &s.project(),
            request().spine.as_ref().unwrap(),
            &|name| (name == "STATECRAFT_SPEC_SPINE").then(|| j.path.display().to_string()),
        );
        let tool = statecraft_home::spec_spine::corpus_for(&selection);
        let report = run(&s, tool.as_ref(), request(), false);
        assert_eq!(
            report.outcome,
            Outcome::Refused,
            "{kind}: {}",
            report.render()
        );
        assert!(report.mutations.is_empty());
        assert!(!s.exists(".statecraft"));
        assert!(!s.home().exists());
    }
}

/// Revision 41 (spec 141): a pinned owner signer is a prerequisite.
const OWNER_SIGNER: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixtureOwnerKey";

#[test]
fn rust_and_external_checks_survive_the_explicit_pin_move_and_drift_stays_withheld() {
    for external in [false, true] {
        let s = Sandbox::new();
        source(&s);
        let j = Judge::new(&s);
        let mut req = request();
        // Revision 22 (spec 044): the committed dependency policy.
        s.write("deny.toml", "[advisories]\n");
        if external {
            s.write(".github/workflows/project-code.yml", "on: workflow_call\njobs:\n  code:\n    runs-on: ubuntu-latest\n    steps:\n      - run: scripts/project-code.sh\n");
            s.write("scripts/project-code.sh", "#!/bin/sh\nexit 0\n");
            std::fs::set_permissions(
                s.project().join("scripts/project-code.sh"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
            let input = s.dir.path().join("setup.json");
            std::fs::write(&input, serde_json::json!({"schema":statecraft_home::setup_input::SCHEMA, "profile":"github-actions-rust", "parameters":{"governance.owner_signers":[OWNER_SIGNER], "ci.code":{"kind":"external", "workflow":".github/workflows/project-code.yml", "script":"scripts/project-code.sh"}}}).to_string()).unwrap();
            req.input = Some(input);
        } else {
            s.write("rust-toolchain.toml", "[toolchain]\nchannel=\"1.96.0\"\n");
            s.write("Cargo.lock", "version = 4\n");
            let input = s.dir.path().join("setup.json");
            std::fs::write(&input, serde_json::json!({"schema":statecraft_home::setup_input::SCHEMA, "profile":"github-actions-rust", "parameters":{"governance.owner_signers":[OWNER_SIGNER]}}).to_string()).unwrap();
            req.input = Some(input);
        }
        assert!(
            support::hermetic_git::command()
                .args(["add", "."])
                .current_dir(s.project())
                .status()
                .unwrap()
                .success()
        );
        let plan = run(&s, &j, req.clone(), false);
        assert!(
            plan.setup.as_ref().unwrap().withheld.is_none(),
            "{}",
            plan.render()
        );
        req.plan = Some(plan.spine_pin.unwrap().plan_identity);
        let applied = run(&s, &j, req.clone(), true);
        assert_eq!(applied.spine_pin.unwrap().outcome, "written");
        let policy: serde_json::Value =
            serde_json::from_str(&s.read(statecraft_home::setup::POLICY_PATH).unwrap()).unwrap();
        assert_eq!(policy["jobs"]["code"]["required"], true);
        let workflow = s.read(".github/workflows/statecraft-ci.yml").unwrap();
        assert!(workflow.contains(if external {
            "./.github/workflows/project-code.yml"
        } else {
            "run: sh \"${STATECRAFT_GATE:?}\" code"
        }));
        assert_eq!(s.exists("Cargo.lock"), !external);
        assert_eq!(s.exists("rust-toolchain.toml"), !external);
        s.write("scripts/statecraft/install-spec-spine.sh", "# user drift\n");
        req.plan = None;
        let plan = run(&s, &j, req.clone(), false);
        req.plan = Some(plan.spine_pin.unwrap().plan_identity);
        let drifted = run(&s, &j, req, true);
        assert_eq!(
            s.read("scripts/statecraft/install-spec-spine.sh").unwrap(),
            "# user drift\n"
        );
        assert!(!drifted.setup.unwrap().conflicts().is_empty());
    }
}
fn source(s: &Sandbox) -> String {
    let text =
        "# preserve me\r\n[meta] # adopted\r\n  required_version  =  \"=0.1.0\" # keep me\r\n";
    s.write("spec-spine.toml", text);
    text.into()
}
fn approved(s: &Sandbox, j: &dyn Corpus) -> (SetupRequest, flow::Report) {
    let report = run(s, j, request(), false);
    assert_ne!(report.outcome, Outcome::Refused, "{}", report.render());
    let mut req = request();
    req.plan = Some(report.spine_pin.as_ref().unwrap().plan_identity.clone());
    (req, report)
}
fn unchanged(s: &Sandbox, before: &str, report: &flow::Report) {
    assert_eq!(report.outcome, Outcome::Refused, "{}", report.render());
    assert_eq!(s.read("spec-spine.toml").as_deref(), Some(before));
    assert!(
        !s.layout().root().exists(),
        "a refusal must leave the product home absent"
    );
    assert!(report.mutations.iter().all(|m| m.step == "lock"));
}
#[test]
fn consent_preserves_crlf_comments_and_records_only_after_a_verified_write() {
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    let (req, plan) = approved(&s, &j);
    assert!(plan.mutations.is_empty());
    assert!(!s.exists(".statecraft"));
    assert_eq!(s.read("spec-spine.toml").unwrap(), before);
    assert!(
        plan.setup.as_ref().unwrap().withheld.is_some(),
        "missing Rust inputs stay withheld"
    );
    let report = run(&s, &j, req.clone(), true);
    assert_eq!(report.outcome, Outcome::Partial, "{}", report.render());
    assert_eq!(
        s.read("spec-spine.toml").unwrap(),
        before.replace("=0.1.0", &req.spine.unwrap())
    );
    let manifest = Manifest::read(&s.project()).unwrap().unwrap();
    assert_eq!(manifest.pins.spec_spine, producer::PRODUCER_VERSION);
    assert_eq!(
        manifest.spine_pin.as_ref().unwrap().plan_identity,
        req.plan.unwrap()
    );
    assert_eq!(report.spine_pin.unwrap().outcome, "written");
    assert!(!s.exists("Cargo.toml"));
    assert!(!s.exists(".github/workflows/statecraft-ci.yml"));
}
#[test]
fn omitted_changed_and_profile_only_consents_refuse() {
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    let (req, _) = approved(&s, &j);
    let mut absent = req.clone();
    absent.spine = None;
    unchanged(&s, &before, &run(&s, &j, absent, true));
    let mut changed = req.clone();
    changed.spine = Some("=9.9.9".into());
    unchanged(&s, &before, &run(&s, &j, changed, true));
    let mut missing = req.clone();
    missing.plan = None;
    unchanged(&s, &before, &run(&s, &j, missing, true));
    let normal = run(
        &s,
        &j,
        SetupRequest {
            profile: req.profile.clone(),
            ..Default::default()
        },
        false,
    );
    let mut profile = req;
    profile.plan = Some(normal.setup.unwrap().plan_identity);
    unchanged(&s, &before, &run(&s, &j, profile, true));
}
#[test]
fn unrelated_target_and_home_changes_invalidate_the_full_plan() {
    for changed in ["comment", "bridge", "manifest", "home", "judge", "action"] {
        let s = Sandbox::new();
        let before = source(&s);
        let j = Judge::new(&s);
        let (req, _) = approved(&s, &j);
        match changed {
            "comment" => s.write("spec-spine.toml", &(before.clone() + "# later\r\n")),
            "bridge" => s.write("AGENTS.md", "custom root instructions\n"),
            "manifest" => s.write(".statecraft/environment.json", "{}"),
            "home" => {
                std::fs::create_dir_all(s.layout().root()).unwrap();
                std::fs::write(s.layout().personal_file(), "{}").unwrap();
            }
            "judge" => {
                std::fs::write(&j.path, "changed readable bytes").unwrap();
            }
            "action" => s.write("standards/spec/contract.md", "new adopted contract\n"),
            _ => unreachable!(),
        }
        let actual = s.read("spec-spine.toml").unwrap();
        let report = run(&s, &j, req, true);
        assert_eq!(
            report.outcome,
            Outcome::Refused,
            "{changed}: {}",
            report.render()
        );
        assert_eq!(s.read("spec-spine.toml").unwrap(), actual);
        assert!(report.mutations.iter().all(|m| m.step == "lock"));
    }
}
#[test]
fn unsupported_sources_requests_missing_profile_and_symlinks_refuse_read_only() {
    for text in [
        "[meta]\nrequired_version='=0.1.0'\n",
        "[meta]\nrequired_version=\"=00.1.0\"\n",
        "meta.required_version=\"=0.1.0\"\n",
        "meta={required_version=\"=0.1.0\"}\n",
        "[meta]\nrequired_version=\"=0.1.0\"\nrequired_version=\"=0.1.0\"\n",
        "[meta]\nrequired_version=\"\"\"=0.1.0\"\"\"\n",
        "[meta]\nrequired_version=\"=0.\\u0031.0\"\n",
        "[meta]\n",
        "garbage",
    ] {
        let s = Sandbox::new();
        s.write("spec-spine.toml", text);
        let j = Judge::new(&s);
        unchanged(&s, text, &run(&s, &j, request(), false));
        assert!(!s.exists(".statecraft"));
    }
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    for value in [
        "0.28.0",
        "=01.2.3",
        "=1.2",
        "=1.2.3-beta",
        "=1.2.3+build",
        " =1.2.3",
        "=1.2.3 ",
        "=9.9.9",
    ] {
        let mut req = request();
        req.spine = Some(value.into());
        unchanged(&s, &before, &run(&s, &j, req, false));
    }
    let mut req = request();
    req.profile = None;
    unchanged(&s, &before, &run(&s, &j, req, false));
    std::fs::remove_file(s.project().join("spec-spine.toml")).unwrap();
    std::os::unix::fs::symlink(&j.path, s.project().join("spec-spine.toml")).unwrap();
    let report = run(&s, &j, request(), false);
    assert_eq!(report.outcome, Outcome::Refused);
    assert!(!s.exists(".statecraft"));
}
#[test]
fn same_pin_is_noop_but_still_needs_consent_and_a_new_identity_after_progress() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    s.write(
        "spec-spine.toml",
        &format!(
            "[meta]\nrequired_version = \"={}\" # same\n",
            producer::PRODUCER_VERSION
        ),
    );
    let bytes = std::fs::read(s.project().join("spec-spine.toml")).unwrap();
    let (req, plan) = approved(&s, &j);
    assert!(!plan.spine_pin.unwrap().changes);
    let report = run(&s, &j, req.clone(), true);
    assert_eq!(report.spine_pin.unwrap().outcome, "unchanged");
    assert_eq!(
        std::fs::read(s.project().join("spec-spine.toml")).unwrap(),
        bytes
    );
    assert!(!report.mutations.iter().any(|m| m.path == "spec-spine.toml"));
    let stale = run(&s, &j, req, true);
    assert_eq!(stale.outcome, Outcome::Refused, "{}", stale.render());
    let (fresh, _) = approved(&s, &j);
    let again = run(&s, &j, fresh, true);
    assert_eq!(again.spine_pin.unwrap().outcome, "unchanged");
}
#[test]
fn pin_stage_failure_stops_home_and_manifest_writes() {
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    // The manifest lock has its own writable directory; the pin cannot stage
    // in its read-only parent. This is a real filesystem failure, not a hook.
    std::fs::create_dir_all(s.project().join(".statecraft/state")).unwrap();
    let (req, _) = approved(&s, &j);
    std::fs::set_permissions(s.project(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let report = run(&s, &j, req, true);
    std::fs::set_permissions(s.project(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.outcome, Outcome::Failed, "{}", report.render());
    assert_eq!(report.spine_pin.unwrap().outcome, "not-written");
    assert_eq!(s.read("spec-spine.toml").unwrap(), before);
    assert!(!s.layout().root().exists());
    assert!(!s.exists(".statecraft/environment.json"));
}
#[test]
fn later_corpus_finding_reports_completed_pin_and_recovers_with_fresh_same_pin_consent() {
    let s = Sandbox::new();
    source(&s);
    let mut j = Judge::new(&s);
    let (req, _) = approved(&s, &j);
    j.fail_compile = true;
    let failed = run(&s, &j, req.clone(), true);
    assert_eq!(failed.outcome, Outcome::Partial, "{}", failed.render());
    assert_eq!(failed.spine_pin.unwrap().outcome, "written");
    assert_eq!(
        Manifest::read(&s.project())
            .unwrap()
            .unwrap()
            .pins
            .spec_spine,
        producer::PRODUCER_VERSION
    );
    let stale = run(&s, &j, req, true);
    assert_eq!(stale.outcome, Outcome::Refused);
    j.fail_compile = false;
    let (fresh, _) = approved(&s, &j);
    let recovered = run(&s, &j, fresh, true);
    assert_eq!(recovered.spine_pin.as_ref().unwrap().outcome, "unchanged");
    assert_ne!(recovered.outcome, Outcome::Failed, "{}", recovered.render());
}

#[test]
fn manifest_recording_failure_keeps_the_written_pin_and_requires_fresh_recovery() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    let initial = run(
        &s,
        &j,
        SetupRequest {
            profile: Some("github-actions-rust".into()),
            ..Default::default()
        },
        true,
    );
    assert_ne!(initial.outcome, Outcome::Failed, "{}", initial.render());
    let old = std::fs::read(s.project().join(".statecraft/environment.json")).unwrap();
    let (req, _) = approved(&s, &j);
    std::fs::set_permissions(
        s.project().join(".statecraft"),
        std::fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    let failed = run(&s, &j, req.clone(), true);
    std::fs::set_permissions(
        s.project().join(".statecraft"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert_eq!(failed.outcome, Outcome::Failed, "{}", failed.render());
    let pin = failed.spine_pin.as_ref().unwrap();
    assert_eq!(pin.outcome, "written");
    assert!(!pin.recorded);
    assert_eq!(
        std::fs::read(s.project().join(".statecraft/environment.json")).unwrap(),
        old
    );
    assert!(
        s.read("spec-spine.toml")
            .unwrap()
            .contains(&format!("={}", producer::PRODUCER_VERSION))
    );
    assert_eq!(run(&s, &j, req, true).outcome, Outcome::Refused);
    let (fresh, _) = approved(&s, &j);
    let recovered = run(&s, &j, fresh, true);
    assert_ne!(recovered.outcome, Outcome::Failed, "{}", recovered.render());
    assert_eq!(recovered.spine_pin.as_ref().unwrap().outcome, "unchanged");
    assert!(recovered.spine_pin.unwrap().recorded);
    assert_eq!(
        Manifest::read(&s.project())
            .unwrap()
            .unwrap()
            .pins
            .spec_spine,
        producer::PRODUCER_VERSION
    );
}

#[test]
fn changed_setup_input_and_new_action_options_need_new_consent() {
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    let input = s.dir.path().join("input.json");
    let document = serde_json::json!({"schema":"statecraft/setup-input/1", "profile":"github-actions-rust", "parameters":{}});
    std::fs::write(&input, document.to_string()).unwrap();
    let mut req = request();
    req.input = Some(input.clone());
    let planned = run(&s, &j, req.clone(), false);
    req.plan = Some(planned.spine_pin.unwrap().plan_identity);
    std::fs::write(&input, format!("{}\n", document)).unwrap();
    unchanged(&s, &before, &run(&s, &j, req, true));
    let (mut req, _) = approved(&s, &j);
    req.verify_local = true;
    unchanged(&s, &before, &run(&s, &j, req, true));
}
#[test]
fn exact_resolution_keeps_exclusive_override_and_supervisor_and_never_acquires() {
    use statecraft_home::spec_spine::{self, ENV, MANAGED, Rule};
    let s = Sandbox::new();
    source(&s);
    let good = Judge::new(&s);
    let request = request().spine.unwrap();
    let bad = s.dir.path().join("bad");
    std::fs::write(&bad, "#!/bin/sh\necho 'spec-spine 9.9.9'\n").unwrap();
    std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir(s.project().join(".bin")).unwrap();
    statecraft_adapter::fixture::install_copy(&good.path, &s.project().join(".bin/spec-spine"))
        .unwrap();
    for managed in [false, true] {
        let selection = spec_spine::select_exact(&s.project(), &request, &|name| match name {
            ENV => Some(bad.display().to_string()),
            MANAGED if managed => Some("fixture".into()),
            _ => None,
        });
        assert!(selection.outcome.is_err());
        assert!(
            selection.considered.is_empty(),
            "exclusive means no fallback"
        );
    }
    let selected = spec_spine::select_exact(&s.project(), &request, &|_| None);
    assert_eq!(selected.judge().unwrap().rule, Rule::RepositoryLocal);
    assert_eq!(s.read("spec-spine.toml").unwrap(), source(&s));
    assert!(!s.exists(".statecraft"));
}
/// Issue #660: with no binary reporting the requested version, the refusal
/// names a command that produces that version and the variable that selects
/// it, and does not send the operator to `make tools`, which installs the pin
/// being moved.
#[test]
fn a_missing_requested_judge_names_how_to_prepare_that_version() {
    use statecraft_home::spec_spine::{self, ENV};
    let s = Sandbox::new();
    source(&s);
    let spine = request().spine.unwrap();
    let version = spine.trim_start_matches('=');
    let selection = spec_spine::select_exact(&s.project(), &spine, &|_| None);
    let tool = spec_spine::corpus_for(&selection);
    let report = run(&s, tool.as_ref(), request(), false);
    assert_eq!(report.outcome, Outcome::Refused, "{}", report.render());
    let said = report.render();
    // The resolver's own refusal names the same preparation.
    let resolver = match &selection.outcome {
        Err(spec_spine::Unselected::Refused(reason)) => reason.clone(),
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(
        resolver.contains(&spec_spine::prepare_requested(version)),
        "{resolver}"
    );
    assert!(
        said.contains(&format!("no exact judge for ={version}")),
        "{said}"
    );
    for wanted in [
        format!("cargo install spec-spine-cli --version '={version}' --locked --root <dir>"),
        format!("{ENV}=<dir>/bin/spec-spine"),
        format!("make tools installs the current pin, not ={version}"),
    ] {
        assert!(said.contains(&wanted), "{wanted}: {said}");
    }
    assert!(!said.contains("separately with make tools"), "{said}");
    assert!(report.mutations.is_empty());
    assert_eq!(s.read("spec-spine.toml").unwrap(), source(&s));
}

#[test]
fn rendered_installer_reads_supported_comment_crlf_forms_and_refuses_noncanonical_versions() {
    let s = Sandbox::new();
    let j = Judge::new(&s);
    std::fs::create_dir(s.project().join(".bin")).unwrap();
    statecraft_adapter::fixture::install_copy(&j.path, &s.project().join(".bin/spec-spine"))
        .unwrap();
    let script = s.dir.path().join("installer.sh");
    let profile = statecraft_home::setup::Profile::registered();
    let template = profile
        .templates
        .iter()
        .find(|t| t.path == "scripts/statecraft/install-spec-spine.sh")
        .unwrap();
    std::fs::write(
        &script,
        template
            .body
            .replace("{{sc:profile.revision}}", &profile.revision.to_string()),
    )
    .unwrap();
    for text in [
        format!(
            "[meta] # table\r\n  required_version = \"={}\" # value\r\n",
            producer::PRODUCER_VERSION
        ),
        format!(
            " [ meta ] # table\nrequired_version=\"={}\"\n",
            producer::PRODUCER_VERSION
        ),
    ] {
        s.write("spec-spine.toml", &text);
        let out = std::process::Command::new("sh")
            .arg(&script)
            .current_dir(s.project())
            // As a person's machine, where the engine already there stays.
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    for value in [
        "=01.2.3",
        "=1.2.3-beta",
        "=1.2.3+build",
        "=1.2.3.4",
        ">=1.2.3",
        "=1.2.3 ",
    ] {
        s.write(
            "spec-spine.toml",
            &format!("[meta]\nrequired_version=\"{value}\"\n"),
        );
        let out = std::process::Command::new("sh")
            .arg(&script)
            .current_dir(s.project())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "{value}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

// Spec 139: the observed target of a git work tree is HEAD, the index, and
// what `git status` reports changed or untracked-and-not-ignored; every path
// the plan reads or writes is bound beside it; an ignored path outside that
// set is never opened. A target that is not a git work tree keeps the walk.

/// The identity of a plan that was not refused.
fn identity(s: &Sandbox, j: &dyn Corpus) -> String {
    approved(s, j).0.plan.unwrap()
}
/// Ignore `patterns` through `.git/info/exclude`, which no plan reads or
/// writes, so only git's answer about the path changes.
fn exclude(s: &Sandbox, patterns: &str) {
    let info = s.project().join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), patterns).unwrap();
}
fn unreadable(path: &Path) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
}
fn empty_commit(s: &Sandbox) {
    support::git(
        &s.project(),
        &[
            "-c",
            "user.email=suite@example.invalid",
            "-c",
            "user.name=suite",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "later",
        ],
    );
}

/// Section 3.4 and I-1: an ignored path the plan neither reads nor writes is
/// outside the identity, created, edited or removed, and it is never opened:
/// a file no process can read sits in the ignored tree and nothing refuses.
/// The state directory is outside it too, whatever git says of it.
#[test]
fn plan_identity_by_git_is_unchanged_by_ignored_paths_and_never_opens_them() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    exclude(&s, "ignored/\n*.swp\n");
    let (req, _) = approved(&s, &j);
    let base = req.plan.clone().unwrap();

    // Created: a large ignored tree with a dependency install and a worktree.
    for i in 0..40 {
        s.write(
            &format!("ignored/worktrees/w{i}/node_modules/pkg/index.js"),
            &"x".repeat(4096),
        );
    }
    s.write("ignored/build.bin", "one");
    s.write("notes.swp", "swap");
    s.write("ignored/sealed", "never read");
    unreadable(&s.project().join("ignored/sealed"));
    assert_eq!(identity(&s, &j), base, "an ignored path was created");
    // Edited.
    s.write("ignored/build.bin", "two");
    s.write("notes.swp", "swapped");
    assert_eq!(identity(&s, &j), base, "an ignored path was edited");
    // Removed.
    std::fs::remove_file(s.project().join("notes.swp")).unwrap();
    std::fs::remove_file(s.project().join("ignored/build.bin")).unwrap();
    assert_eq!(identity(&s, &j), base, "an ignored path was removed");
    // The state directory is not ignored here, and is still not bound.
    s.write(".statecraft/state/scratch", "runtime");
    assert_eq!(identity(&s, &j), base, "the state directory is never bound");

    // So the apply of the plan reviewed before all of it is not refused.
    let report = run(&s, &j, req, true);
    assert_ne!(report.outcome, Outcome::Refused, "{}", report.render());
    assert_eq!(report.spine_pin.unwrap().outcome, "written");
}

/// Section 3.4 and I-1: each of these changes the identity, and the apply of
/// the plan reviewed before it refuses before any target write.
#[test]
fn plan_identity_by_git_changes_and_the_apply_refuses_for_each_bound_change() {
    for case in [
        "untracked-created",
        "untracked-edited",
        "untracked-removed",
        "tracked-edited",
        "tracked-staged",
        "tracked-unstaged",
        "tracked-deleted",
        "new-commit",
        "stops-being-ignored",
        "becomes-ignored",
    ] {
        let s = Sandbox::new();
        let before = source(&s);
        let j = Judge::new(&s);
        let root = s.project();
        // What the reviewed plan saw.
        match case {
            "untracked-edited" | "untracked-removed" | "becomes-ignored" => {
                s.write("notes.txt", "one")
            }
            "tracked-staged" => s.write("README.md", "# edited, not staged\n"),
            "tracked-unstaged" => {
                s.write("README.md", "# edited and staged\n");
                support::git(&root, &["add", "README.md"]);
            }
            "stops-being-ignored" => {
                exclude(&s, "notes.txt\n");
                s.write("notes.txt", "one");
            }
            _ => {}
        }
        let (req, _) = approved(&s, &j);
        let reviewed = req.plan.clone().unwrap();
        // What happened between the plan and the apply.
        match case {
            "untracked-created" => s.write("notes.txt", "one"),
            "untracked-edited" => s.write("notes.txt", "two"),
            "untracked-removed" => std::fs::remove_file(root.join("notes.txt")).unwrap(),
            "tracked-edited" => s.write("README.md", "# edited\n"),
            "tracked-staged" => support::git(&root, &["add", "README.md"]),
            "tracked-unstaged" => support::git(&root, &["reset", "--quiet", "--", "README.md"]),
            "tracked-deleted" => std::fs::remove_file(root.join("README.md")).unwrap(),
            "new-commit" => empty_commit(&s),
            "stops-being-ignored" => exclude(&s, ""),
            "becomes-ignored" => exclude(&s, "notes.txt\n"),
            _ => unreachable!(),
        }
        assert_ne!(identity(&s, &j), reviewed, "{case}: the identity is bound");
        let report = run(&s, &j, req, true);
        assert!(
            report.render().contains("review a new plan"),
            "{case}: {}",
            report.render()
        );
        unchanged(&s, &before, &report);
        assert!(!s.exists(".statecraft/environment.json"), "{case}");
    }
}

/// Section 3.3 and R-3: a path the plan reads or writes is bound by content
/// although git ignores it, so only the `own` member can see the change.
#[test]
fn plan_identity_by_git_binds_an_ignored_path_the_plan_reads_or_writes() {
    for (path, why) in [
        ("AGENTS.md", "the root instructions"),
        ("deny.toml", "a prerequisite the profile observes"),
        (".statecraft/environment.json", "the manifest"),
        (
            "scripts/statecraft/gate.sh",
            "a managed write of the setup profile",
        ),
        ("spec-spine.toml", "the pin the move edits"),
        ("setup.json", "the setup input under the target"),
    ] {
        let s = Sandbox::new();
        let before = source(&s);
        let j = Judge::new(&s);
        exclude(&s, &format!("/{path}\n/setup.json\n"));
        let mut req = request();
        let document = serde_json::json!({"schema": statecraft_home::setup_input::SCHEMA, "profile": "github-actions-rust", "parameters": {}});
        if path == "setup.json" {
            s.write(path, &document.to_string());
            req.input = Some(s.project().join(path));
        }
        let plan = run(&s, &j, req.clone(), false);
        assert_ne!(plan.outcome, Outcome::Refused, "{path}: {}", plan.render());
        req.plan = Some(plan.spine_pin.unwrap().plan_identity);
        match path {
            "spec-spine.toml" => s.write(path, &(before.clone() + "# later\r\n")),
            "setup.json" => s.write(path, &format!("{document}\n")),
            _ => s.write(path, "ignored by git, read by the plan\n"),
        }
        let now = s.read("spec-spine.toml").unwrap();
        let report = run(&s, &j, req, true);
        assert_eq!(
            report.outcome,
            Outcome::Refused,
            "{path} ({why}): {}",
            report.render()
        );
        assert_eq!(s.read("spec-spine.toml").unwrap(), now, "{path}");
        assert!(report.mutations.iter().all(|m| m.step == "lock"), "{path}");
    }
}

/// Section 3.2 and R-2: git lists an untracked nested repository as one entry
/// ending in `/`. It is bound as `nested-repository` by its path and never
/// descended: nothing inside it changes the identity, and a file no process
/// can read inside it does not refuse the plan.
#[test]
fn plan_identity_by_git_binds_an_untracked_nested_repository_by_path_only() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    let without = identity(&s, &j);
    let clone = s.project().join("vendor/clone");
    s.init_repo(clone.clone());
    let with = identity(&s, &j);
    assert_ne!(with, without, "the nested repository's path is bound");

    std::fs::write(clone.join("README.md"), "# changed inside\n").unwrap();
    std::fs::create_dir_all(clone.join("node_modules/pkg")).unwrap();
    std::fs::write(clone.join("node_modules/pkg/index.js"), "x").unwrap();
    std::fs::write(clone.join("sealed"), "never read").unwrap();
    unreadable(&clone.join("sealed"));
    assert_eq!(
        identity(&s, &j),
        with,
        "a nested repository is not descended"
    );

    std::fs::remove_dir_all(&clone).unwrap();
    assert_eq!(identity(&s, &j), without, "its path is what was bound");
}

/// Section 3.1: an unborn branch binds `head` as `absent`, and the first
/// commit moves it.
#[test]
fn plan_identity_by_git_binds_an_unborn_branch_as_absent_and_the_first_commit_moves_it() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    std::fs::remove_dir_all(s.project().join(".git")).unwrap();
    support::git(&s.project(), &["init", "--quiet"]);
    let (req, plan) = approved(&s, &j);
    assert_ne!(plan.outcome, Outcome::Refused, "{}", plan.render());
    empty_commit(&s);
    assert_ne!(identity(&s, &j), req.plan.unwrap());
}

/// Section 3.1: when the target is a subdirectory of a work tree only entries
/// under it are bound, with the prefix `status` prints removed; `head` is the
/// work tree's.
#[test]
fn plan_identity_by_git_binds_only_entries_under_a_subdirectory_target() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    // The work tree is the sandbox directory; the target is `project/` in it.
    std::fs::remove_dir_all(s.project().join(".git")).unwrap();
    let top = s.dir.path();
    support::git(top, &["init", "--quiet"]);
    support::git(top, &["add", "project/README.md"]);
    let commit = |message: &str| {
        support::git(
            top,
            &[
                "-c",
                "user.email=suite@example.invalid",
                "-c",
                "user.name=suite",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                message,
            ],
        );
    };
    commit("initial");
    let base = identity(&s, &j);

    // Outside the target: untracked, then tracked and staged.
    std::fs::write(top.join("outside.txt"), "one").unwrap();
    assert_eq!(
        identity(&s, &j),
        base,
        "an untracked path outside the target"
    );
    support::git(top, &["add", "outside.txt"]);
    assert_eq!(identity(&s, &j), base, "an index entry outside the target");
    // Under the target: tracked edited, then untracked created.
    s.write("README.md", "# edited\n");
    let edited = identity(&s, &j);
    assert_ne!(edited, base, "a tracked file under the target was edited");
    s.write("docs/new.md", "new");
    let created = identity(&s, &j);
    assert_ne!(created, edited, "an untracked file under the target");
    // The work tree's HEAD.
    commit("later");
    assert_ne!(identity(&s, &j), created, "the work tree's HEAD moved");

    // Section 3.5: an entry that does not begin with the target's prefix is
    // refused, never bound as if it were under the target.
    let probe = ScriptedGit::new(&s, "status", "printf '? elsewhere/file\\0'; exit 0");
    let report = run_with_probe(&s, &j, &producer::Library, &probe, request(), false);
    assert_eq!(report.outcome, Outcome::Refused, "{}", report.render());
    assert!(
        report
            .render()
            .contains("an entry outside the target's prefix"),
        "{}",
        report.render()
    );
}

/// A probe whose git is a script: every read but the one named goes to the
/// real git, and the named one ends as the script says.
struct ScriptedGit {
    program: PathBuf,
}
impl ScriptedGit {
    fn new(s: &Sandbox, verb: &str, then: &str) -> Self {
        let program = s.dir.path().join("scripted-git");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\ncase \" $* \" in\n*\" {verb} \"*) {then} ;;\nesac\nexec git \"$@\"\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { program }
    }
}
impl statecraft_environment::qualify::TargetProbe for ScriptedGit {
    fn is_git_work_tree(&self, _: &Path) -> bool {
        true
    }
    fn has_base_revision(&self, _: &Path) -> bool {
        true
    }
    fn git_program(&self) -> String {
        self.program.display().to_string()
    }
    fn corpus(&self, _: &Path) -> statecraft_environment::qualify::CorpusState {
        statecraft_environment::qualify::CorpusState::Compiles
    }
}

/// Section 3.5 and R-4: a git read that fails, or prints a record the planner
/// cannot parse, refuses the plan naming the command and its exit code. It
/// never falls back to the walk, and no identity is reported.
#[test]
fn plan_identity_by_git_refuses_naming_the_command_when_a_git_read_fails_or_cannot_be_parsed() {
    const READ: &str = "git --no-optional-locks -c core.fsmonitor=false";
    for (verb, then, command, said) in [
        (
            "ls-files",
            "echo 'fatal: stated failure' >&2; exit 128",
            "ls-files --stage -z -- .",
            "failed with exit code 128: fatal: stated failure",
        ),
        (
            "status",
            "exit 3",
            "status --porcelain=v2 -z --untracked-files=all --ignore-submodules=none -- .",
            "failed with exit code 3",
        ),
        (
            "--show-prefix",
            "exit 1",
            "rev-parse --show-prefix",
            "failed with exit code 1",
        ),
        (
            "HEAD",
            "exit 128",
            "rev-parse --verify --quiet HEAD",
            "failed with exit code 128",
        ),
        (
            "HEAD",
            "echo not-an-object-id; exit 0",
            "rev-parse --verify --quiet HEAD",
            "exited 0 and printed a record the planner cannot parse",
        ),
        (
            "status",
            "printf '# branch.oid x\\0'; exit 0",
            "status --porcelain=v2 -z --untracked-files=all --ignore-submodules=none -- .",
            "exited 0 and printed a record the planner cannot parse",
        ),
        (
            "ls-files",
            "printf '100644 short 0\\tREADME.md\\0'; exit 0",
            "ls-files --stage -z -- .",
            "exited 0 and printed a record the planner cannot parse",
        ),
    ] {
        let s = Sandbox::new();
        let before = source(&s);
        let j = Judge::new(&s);
        let probe = ScriptedGit::new(&s, verb, then);
        let report = run_with_probe(&s, &j, &producer::Library, &probe, request(), false);
        assert_eq!(report.outcome, Outcome::Refused, "{}", report.render());
        let text = report.render();
        assert!(text.contains(&format!("`{READ} {command}`")), "{text}");
        assert!(text.contains(said), "{said}: {text}");
        assert!(text.contains("never by the walk"), "{text}");
        assert!(report.spine_pin.is_none(), "no identity: {text}");
        assert!(report.mutations.is_empty());
        assert_eq!(s.read("spec-spine.toml").unwrap(), before);
        assert!(!s.exists(".statecraft"));
    }
    // The real git, on an index it cannot read: exit 128, and no walk.
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    std::fs::write(s.project().join(".git/index"), "not an index").unwrap();
    let report = run(&s, &j, request(), false);
    assert_eq!(report.outcome, Outcome::Refused, "{}", report.render());
    let text = report.render();
    assert!(
        text.contains(&format!(
            "`{READ} ls-files --stage -z -- .` failed with exit code 128"
        )),
        "{text}"
    );
}

/// The probe's answer for a target that is not a git work tree.
fn no_git() -> StatedProbe {
    StatedProbe {
        git: false,
        base: false,
        ..StatedProbe::default()
    }
}
fn walk(s: &Sandbox, j: &dyn Corpus, setup: SetupRequest, apply: bool) -> flow::Report {
    run_with_probe(s, j, &producer::Library, &no_git(), setup, apply)
}
fn walked(s: &Sandbox, j: &dyn Corpus) -> String {
    let report = walk(s, j, request(), false);
    assert_ne!(report.outcome, Outcome::Refused, "{}", report.render());
    report.spine_pin.unwrap().plan_identity
}

/// Section 3.6 and R-5: the walk does not descend a directory holding a
/// `.git` entry, `.claude/worktrees`, or a `node_modules` directory, at any
/// depth, and binds each by name: nothing inside one changes the identity or
/// is opened, and removing one changes it.
#[test]
fn plan_identity_by_walk_skips_nested_repositories_worktrees_and_node_modules_at_any_depth() {
    let s = Sandbox::new();
    source(&s);
    let j = Judge::new(&s);
    let root = s.project();
    // A nested clone (a `.git` directory) and a nested worktree (a `.git` file).
    s.write("a/b/clone/.git/HEAD", "ref: refs/heads/main\n");
    s.write("a/b/clone/src/lib.rs", "one");
    s.write("a/worktree/.git", "gitdir: elsewhere\n");
    s.write("a/worktree/file", "one");
    s.write("a/b/node_modules/pkg/index.js", "one");
    s.write("node_modules/pkg/index.js", "one");
    s.write(".claude/worktrees/w1/node_modules/pkg/index.js", "one");
    s.write(".claude/worktrees/w1/file", "one");
    let base = walked(&s, &j);

    for inside in [
        "a/b/clone/src/lib.rs",
        "a/worktree/file",
        "a/b/node_modules/pkg/index.js",
        "node_modules/pkg/index.js",
        ".claude/worktrees/w1/file",
    ] {
        s.write(inside, "two");
        let sealed = root.join(inside).with_file_name("sealed");
        std::fs::write(&sealed, "never read").unwrap();
        unreadable(&sealed);
        assert_eq!(walked(&s, &j), base, "{inside} is not descended");
    }
    for (dir, why) in [
        ("a/b/clone", "a nested repository is bound by name"),
        ("a/worktree", "a nested worktree is bound by name"),
        ("a/b/node_modules", "node_modules is bound by name"),
        (".claude/worktrees", ".claude/worktrees is bound by name"),
    ] {
        let before = walked(&s, &j);
        std::fs::remove_dir_all(root.join(dir)).unwrap();
        assert_ne!(walked(&s, &j), before, "{why}");
    }
}

/// Section 3.6: every other file is still read and bound, ignored by git or
/// not, and a directory named `target` below the top level can be authored.
/// The top-level skips of spec 033 stay, and the apply refuses on a change.
#[test]
fn plan_identity_by_walk_still_binds_every_other_file_and_the_apply_refuses_on_a_change() {
    let s = Sandbox::new();
    let before = source(&s);
    let j = Judge::new(&s);
    exclude(&s, "ignored/\n");
    s.write("docs/deep/er/note.md", "one");
    s.write("crates/x/target/authored.rs", "one");
    s.write("ignored/file", "one");
    s.write(".claude/settings.json", "{}");
    let mut last = walked(&s, &j);
    for path in [
        "docs/deep/er/note.md",
        "crates/x/target/authored.rs",
        "ignored/file",
        ".claude/settings.json",
        "docs/created.md",
    ] {
        s.write(path, "two");
        let now = walked(&s, &j);
        assert_ne!(now, last, "{path} is bound by content");
        last = now;
    }
    // Spec 033's top-level skips, and the state directory, are outside it.
    for path in [
        "target/debug/build.bin",
        ".bin/spec-spine",
        ".tooling/cache",
        ".statecraft/state/scratch",
    ] {
        s.write(path, "transient");
        assert_eq!(walked(&s, &j), last, "{path} is not bound");
    }
    // Section 3.3 holds here too: a path the plan reads is bound in `own`.
    let mut req = request();
    req.plan = Some(last);
    s.write("docs/deep/er/note.md", "three");
    let report = walk(&s, &j, req, true);
    assert!(
        report.render().contains("review a new plan"),
        "{}",
        report.render()
    );
    unchanged(&s, &before, &report);
}
