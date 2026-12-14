//! Provenance of what initialization writes: spec 002 section 5, the
//! 2026-09-24 entry that amends sections 3.2, 3.3, 3.5, 3.6 and 3.15, through
//! the built binary on real directories with an isolated `HOME`.
//!
//! The `spec-spine` on `PATH` is a stub whose `--version` answer is a file
//! beside it, so what the executable says and what the project declares can be
//! made to disagree on purpose. The governance files come from the real linked
//! library.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

use std::path::PathBuf;
use std::process::{Command, Output};

const STUB: &str = r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  --version) echo "spec-spine $(/bin/cat "$here/version")" ;;
  'check --help') exit 0 ;;
  check|compile|index) exit 0 ;;
  *) exit 3 ;;
esac
"#;

const CONFIG: &str = "spec-spine.toml";
const CONSTITUTION: &str = "standards/spec/constitution.md";
const CONTRACT: &str = "standards/spec/contract.md";
const BOOTSTRAP: &str = "specs/000-bootstrap/spec.md";
const TEMPLATE: &str = "standards/spec/templates/spec-template.md";

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new(executable_version: &str) -> Self {
        let f = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(f.bin()).unwrap();
        std::fs::create_dir_all(f.project()).unwrap();
        for args in [
            vec!["init", "--quiet", "--initial-branch=main"],
            vec!["config", "user.email", "fixture@example.invalid"],
            vec!["config", "user.name", "fixture"],
            vec!["config", "commit.gpgsign", "false"],
            vec!["commit", "--quiet", "--allow-empty", "-m", "base"],
        ] {
            let out = hermetic_git::command()
                .args(&args)
                .current_dir(f.project())
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
        }
        statecraft_adapter::fixture::install_script(&f.bin().join("spec-spine"), STUB, 0o755)
            .unwrap();
        f.set_version(executable_version);
        f
    }

    fn set_version(&self, v: &str) {
        std::fs::write(self.bin().join("version"), v).unwrap();
    }

    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }
    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }
    fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }
    fn at(&self, rel: &str) -> PathBuf {
        self.project().join(rel)
    }
    fn root(&self) -> String {
        self.project().display().to_string()
    }

    fn cli(&self, args: &[&str]) -> Output {
        self.cli_with(args, &[])
    }

    /// [`Fixture::cli`] with more names in the operator's environment.
    fn cli_with(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", self.home())
            .env("STATECRAFT_NATIVE_ROOT", self.dir.path().join("native"))
            .env("HOME", self.dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin().display()))
            .env("USER", "fixture-operator")
            .envs(extra.iter().copied())
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> (i32, serde_json::Value) {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.cli(&args);
        let value = json_naming::from_output(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "{e}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        });
        (out.status.code().expect("exited by itself"), value)
    }

    fn init(&self) -> (i32, serde_json::Value) {
        let (exit, v) = self.json(&["init", "apply", &self.root()]);
        (exit, v["report"]["value"].clone())
    }

    fn doctor(&self) -> (i32, serde_json::Value) {
        let (exit, v) = self.json(&["doctor", &self.root()]);
        (exit, v["report"].clone())
    }

    fn declaration(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.at(".statecraft/environment.json")).unwrap())
            .unwrap()
    }

    fn edit(&self, rel: &str, f: impl FnOnce(String) -> String) {
        let text = std::fs::read_to_string(self.at(rel)).unwrap();
        let edited = f(text.clone());
        assert_ne!(text, edited, "the edit changed {rel}");
        std::fs::write(self.at(rel), edited).unwrap();
    }
}

fn state_of(report: &serde_json::Value, path: &str) -> String {
    report["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .find(|e| e["path"] == path)
        .unwrap_or_else(|| panic!("{path} not in {report}"))["state"]
        .as_str()
        .unwrap()
        .to_string()
}

fn lines(report: &serde_json::Value, key: &str) -> Vec<String> {
    report[key]
        .as_array()
        .map(|a| a.iter().map(|l| l.as_str().unwrap().to_string()).collect())
        .unwrap_or_default()
}

fn entry(declaration: &serde_json::Value, path: &str) -> serde_json::Value {
    declaration["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"] == path)
        .cloned()
        .unwrap_or_else(|| panic!("{path} not recorded"))
}

/// Items 1, 3 and 4 on a fresh project: roles from the closed list, the one
/// producer identity from the build, and a pin that is what the project
/// declares and never what `PATH` answered. Since spec 018 section 3.3 the
/// producer scaffolds its own exact pin, so a fresh project declares the
/// linked producer's version and `PATH` must offer a binary it admits.
#[test]
fn a_fresh_initialization_records_roles_the_linked_producer_and_the_declared_pin() {
    let version = statecraft_home::producer::PRODUCER_VERSION;
    let f = Fixture::new(version);
    let (exit, report) = f.init();
    assert_eq!(exit, 0, "{report}");
    assert_eq!(report["outcome"], "complete", "{report}");

    // The observation is reported, and named as one.
    let observed = &report["observedSpecSpine"];
    assert_eq!(observed["version"], version, "{report}");
    // Selected by spec 002 section 5's rule of 2026-09-25 and run by its
    // path, so the program is the file that answered.
    assert_eq!(observed["foundBy"], "path");
    assert_eq!(
        observed["program"],
        f.bin().join("spec-spine").display().to_string()
    );

    let d = f.declaration();
    // The producer's scaffold carries its own exact pin (spec 018 section
    // 3.3), read from the file written rather than from what `PATH` answered.
    assert_eq!(d["pins"]["spec_spine"], version, "{d}");
    let config = std::fs::read_to_string(f.at(CONFIG)).unwrap();
    assert_eq!(statecraft_home::setup::exact_pin(&config).unwrap(), version);
    let producer = &d["pins"]["producer"];
    assert_eq!(producer["name"], "spec-spine-core");
    assert_eq!(
        producer["version"],
        statecraft_home::producer::PRODUCER_VERSION
    );
    assert_eq!(
        producer["checksum"],
        statecraft_home::producer::PRODUCER_CHECKSUM
    );

    for path in [CONFIG, CONSTITUTION, CONTRACT, BOOTSTRAP] {
        let e = entry(&d, path);
        assert_eq!(e["class"], "managed", "{e}");
        assert_eq!(e["role"], "authored-input", "{e}");
    }
    for path in [TEMPLATE, ".statecraft/AGENTS.md"] {
        let e = entry(&d, path);
        assert!(e.get("role").is_none(), "a reference omits the role: {e}");
    }
}

/// Item 2 and the bundle proposal's case 8: an edited pin line and date in
/// authored inputs read `customized` and are not findings; an edited template
/// reads `drifted` and is one. Re-running the initialization rewrites neither
/// authored input.
#[test]
fn edited_authored_inputs_are_customized_information_and_an_edited_template_is_drifted() {
    // The executable matches the linked producer, whichever release is adopted.
    let f = Fixture::new(statecraft_home::producer::PRODUCER_VERSION);
    assert_eq!(f.init().0, 0);
    let (before_exit, before) = f.doctor();
    assert_eq!(state_of(&before, CONFIG), "seeded", "{before}");

    // Spec 018 scaffolds the exact pin already. Customize valid authored
    // bytes without introducing a duplicate [meta] table.
    f.edit(CONFIG, |t| format!("{t}\n# customized configuration\n"));
    f.edit(CONSTITUTION, |t| format!("{t}\nAmended 2026-09-24.\n"));
    let config_bytes = std::fs::read(f.at(CONFIG)).unwrap();

    let (exit, report) = f.doctor();
    assert_eq!(exit, before_exit, "{report}");
    assert_eq!(
        lines(&report, "findings"),
        lines(&before, "findings"),
        "customized authored inputs add no finding"
    );
    assert_eq!(state_of(&report, CONFIG), "customized", "{report}");
    assert_eq!(state_of(&report, CONSTITUTION), "customized");
    assert_eq!(state_of(&report, CONTRACT), "seeded");
    let findings = lines(&report, "findings");
    assert!(
        !findings
            .iter()
            .any(|l| l.contains(CONFIG) || l.contains(CONSTITUTION)),
        "{findings:?}"
    );
    assert!(
        lines(&report, "notes")
            .iter()
            .any(|l| l.contains("not") || l.contains("control")),
        "{report}"
    );

    // A re-run keeps both, reports them as kept rather than withheld, and now
    // records the pin the project declares.
    let (exit, rerun) = f.init();
    assert_eq!(exit, 0, "{rerun}");
    assert_eq!(rerun["outcome"], "complete", "{rerun}");
    let kept = lines(&rerun, "kept");
    assert!(
        kept.iter().any(|l| l.starts_with(&format!(
            "customized {CONFIG}, authored input, never rewritten"
        ))),
        "{kept:?}"
    );
    assert!(
        !lines(&rerun, "withheld").iter().any(|l| l.contains(CONFIG)),
        "{rerun}"
    );
    assert_eq!(std::fs::read(f.at(CONFIG)).unwrap(), config_bytes);
    assert_eq!(
        f.declaration()["pins"]["spec_spine"],
        statecraft_home::producer::PRODUCER_VERSION
    );

    // A template is a reference: an edit is drift, and a finding.
    f.edit(TEMPLATE, |t| format!("{t}\nlocal edit\n"));
    let (exit, report) = f.doctor();
    assert_eq!(state_of(&report, TEMPLATE), "drifted", "{report}");
    assert_eq!(exit, 1);
}

/// Item 4 and case 6's rows that need no bundle: the declared pin, the
/// producer identity and the observed executable disagreeing are distinct
/// reports, each naming both values. The executable is a finding; the
/// producer is information, because a project may move its own pin.
#[test]
fn a_declared_pin_the_producer_and_the_executable_disagreeing_are_distinct_reports() {
    let version = statecraft_home::producer::PRODUCER_VERSION;
    let f = Fixture::new(version);
    assert_eq!(f.init().0, 0);
    // The project moves its own pin: the scaffold's exact pin (spec 018
    // section 3.3) is edited, which an authored input allows.
    f.edit(CONFIG, |t| {
        let moved = t.replace(
            &format!("required_version = \"={version}\""),
            "required_version = \"=0.24.0\"",
        );
        assert_ne!(moved, t, "the scaffold carries the exact pin");
        moved
    });
    // The executable on PATH does not satisfy the pin, so initialization does
    // not run it (spec 002 section 5, 2026-09-25, the rule the delivered
    // hooks apply): the corpus step is refused, naming it, and the run is
    // partial. The pin is recorded all the same.
    let (exit, rerun) = f.init();
    assert_eq!(exit, 1, "{rerun}");
    assert_eq!(rerun["outcome"], "partial", "{rerun}");
    let rendered = rerun.to_string();
    assert!(
        rendered.contains(&format!(
            "(PATH, reports {version}): it does not satisfy pin =0.24.0"
        )),
        "{rerun}"
    );
    assert_eq!(f.declaration()["pins"]["spec_spine"], "0.24.0");

    let (exit, report) = f.doctor();
    assert_eq!(exit, 1, "{report}");
    let findings = lines(&report, "findings");
    assert!(
        findings.contains(&format!(
            "pin spec-spine: declared 0.24.0, observed executable {version}"
        )),
        "{findings:?}"
    );
    let producer = format!(
        "pin spec-spine: declared 0.24.0, producer identity spec-spine-core@{}",
        statecraft_home::producer::PRODUCER_VERSION
    );
    assert!(lines(&report, "notes").contains(&producer), "{report}");
    assert!(
        !findings.iter().any(|l| l.contains("producer identity")),
        "{findings:?}"
    );
}

/// Item 3: a declaration written before provenance is read as it is. No
/// producer is guessed, the entries read as references, and the report says
/// the producer was recorded before provenance.
#[test]
fn a_declaration_recorded_before_provenance_is_read_without_guessed_values() {
    let f = Fixture::new("0.20.0");
    std::fs::create_dir_all(f.at(".statecraft")).unwrap();
    std::fs::write(f.at("notes.md"), "n").unwrap();
    let digest = statecraft_environment::digest::digest_bytes(b"n");
    let old = serde_json::json!({
        "version": 2,
        "pins": { "product": "0.0.0", "spec_spine": "0.20.0", "adapters": {} },
        "entries": [{
            "path": "notes.md",
            "class": "managed",
            "source": { "kind": "template", "identity": "t" },
            "digest": digest,
            "bytes": 1,
            "written_at": "2026-09-17T00:00:00Z"
        }]
    });
    let bytes = serde_json::to_vec_pretty(&old).unwrap();
    std::fs::write(f.at(".statecraft/environment.json"), &bytes).unwrap();
    let out = f.cli(&["project", "register", &f.root()]);
    assert!(out.status.code().unwrap() <= 1, "{out:?}");

    let (_, report) = f.doctor();
    assert_eq!(state_of(&report, "notes.md"), "present", "{report}");
    assert!(
        lines(&report, "notes")
            .iter()
            .any(|l| l.contains("recorded before provenance")),
        "{report}"
    );
    assert!(
        !lines(&report, "findings")
            .iter()
            .any(|l| l.contains("producer identity")),
        "{report}"
    );
    // Diagnosis writes nothing.
    assert_eq!(
        std::fs::read(f.at(".statecraft/environment.json")).unwrap(),
        bytes
    );

    std::fs::write(f.at("notes.md"), "edited").unwrap();
    let (_, report) = f.doctor();
    assert_eq!(state_of(&report, "notes.md"), "drifted", "{report}");
}

/// Spec 112 through the binary, on a declaration shaped as this repository's
/// is: the configuration and the constitution recorded `adopted`, with no
/// role, and a template recorded as a managed reference. Edited adopted
/// authored inputs read `customized` and add no finding (R-1, R-2); an edited
/// managed reference is still `drifted`, exit 1 (I-1); a missing adopted
/// authored input is still a finding (I-2).
#[test]
fn adopted_authored_inputs_edited_are_customized_and_drift_and_absence_still_count() {
    use statecraft_environment::manifest::{Class, Manifest, Role};
    let f = Fixture::new(statecraft_home::producer::PRODUCER_VERSION);
    assert_eq!(f.init().0, 0);
    let mut m = Manifest::read(&f.project()).unwrap().unwrap();
    for path in [CONFIG, CONSTITUTION] {
        let mut e = m.entry(path).unwrap().clone();
        e.class = Class::Adopted;
        e.role = Role::Reference;
        m.upsert(e);
    }
    m.write(&f.project()).unwrap();
    let (before_exit, before) = f.doctor();
    assert_eq!(state_of(&before, CONFIG), "present", "{before}");
    // The fixture home has no harness, so the baseline carries its own
    // findings; what this test compares is what the edits add. The exit
    // codes themselves are the library tests' (`adopted_authored_inputs`).

    f.edit(CONFIG, |t| format!("{t}\n# the owner moved something\n"));
    f.edit(CONSTITUTION, |t| format!("{t}\nAmended 2026-12-06.\n"));
    let declaration = std::fs::read(f.at(".statecraft/environment.json")).unwrap();
    let config = std::fs::read(f.at(CONFIG)).unwrap();
    let (exit, report) = f.doctor();
    assert_eq!(exit, before_exit, "{report}");
    assert_eq!(
        lines(&report, "findings"),
        lines(&before, "findings"),
        "{report}"
    );
    assert_eq!(state_of(&report, CONFIG), "customized", "{report}");
    assert_eq!(state_of(&report, CONSTITUTION), "customized", "{report}");
    assert!(
        lines(&report, "notes")
            .iter()
            .any(|l| l.contains("observed at adoption")),
        "{report}"
    );
    // The human answer names both digests.
    let out = f.cli(&["doctor", &f.root()]);
    let human = String::from_utf8_lossy(&out.stdout).to_string();
    let adopted = entry(&f.declaration(), CONFIG)["digest"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        human.contains(&format!(
            "customized {CONFIG} (adopted {adopted}, found {})",
            statecraft_environment::digest::digest_bytes(&config)
        )),
        "{human}"
    );
    // Diagnosis writes nothing.
    assert_eq!(
        std::fs::read(f.at(".statecraft/environment.json")).unwrap(),
        declaration
    );
    assert_eq!(std::fs::read(f.at(CONFIG)).unwrap(), config);

    // A managed reference that differs is still a finding.
    let template = std::fs::read(f.at(TEMPLATE)).unwrap();
    f.edit(TEMPLATE, |t| format!("{t}\nlocal edit\n"));
    let (exit, report) = f.doctor();
    assert_eq!(state_of(&report, TEMPLATE), "drifted", "{report}");
    assert_eq!(exit, 1);

    // An adopted authored input that is gone is still a finding.
    // Alone: the reference is restored first.
    std::fs::write(f.at(TEMPLATE), template).unwrap();
    assert_eq!(f.doctor().0, before_exit);
    std::fs::remove_file(f.at(CONSTITUTION)).unwrap();
    let (exit, report) = f.doctor();
    assert_eq!(state_of(&report, CONSTITUTION), "missing", "{report}");
    assert_eq!(exit, 1);
}

/// A second `spec-spine`, off `PATH`, that records every invocation.
fn alternative(f: &Fixture) -> PathBuf {
    let alt = f.dir.path().join("alt/spec-spine");
    std::fs::create_dir_all(alt.parent().unwrap()).unwrap();
    // The version the fresh scaffold pins (spec 018 section 3.3), so the
    // override is admitted and judges.
    std::fs::write(
        alt.parent().unwrap().join("version"),
        statecraft_home::producer::PRODUCER_VERSION,
    )
    .unwrap();
    let script = STUB.replace(
        "here=\"$(dirname \"$0\")\"\n",
        "here=\"$(dirname \"$0\")\"\necho \"$*\" >> \"$here/calls\"\n",
    );
    statecraft_adapter::fixture::install_script(&alt, &script, 0o755).unwrap();
    alt
}

/// Spec 002 section 5, 2026-09-25: initialization selects its `spec-spine` by
/// the one variable. `STATECRAFT_SPEC_SPINE` outside a managed session is the
/// operator's override and judges; the retired `SPEC_SPINE_BIN` selects
/// nothing, and `PATH` judges.
#[test]
fn initialization_selects_spec_spine_by_the_one_variable() {
    let f = Fixture::new(statecraft_home::producer::PRODUCER_VERSION);
    let alt = alternative(&f);
    let alt_s = alt.display().to_string();
    let calls = alt.parent().unwrap().join("calls");

    // The retired name: never invoked, PATH answers.
    let out = f.cli_with(
        &["init", "apply", &f.root(), "--json"],
        &[("SPEC_SPINE_BIN", &alt_s)],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let observed = &v["report"]["value"]["observedSpecSpine"];
    assert_eq!(observed["foundBy"], "path", "{v}");
    assert_eq!(
        observed["program"],
        f.bin().join("spec-spine").display().to_string()
    );
    assert!(!calls.exists(), "the retired name selected a binary");

    // The one variable: the override judges, and is named as one.
    let out = f.cli_with(
        &["init", "apply", &f.root(), "--json"],
        &[("STATECRAFT_SPEC_SPINE", &alt_s)],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let observed = &v["report"]["value"]["observedSpecSpine"];
    assert_eq!(observed["foundBy"], "override", "{v}");
    assert_eq!(observed["program"], alt_s);
    let seen = std::fs::read_to_string(&calls).unwrap_or_default();
    assert!(seen.lines().any(|l| l == "check"), "{seen}");
}
