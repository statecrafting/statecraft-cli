//! What a pull request's own tree may decide about the tools that judge it.
//! Each case plants something in the candidate and asserts the rendered gate
//! refuses it, or does not run or honour it.

use super::*;

const INSTALLER: &str = "scripts/statecraft/install-spec-spine.sh";
const CI: &str = "statecraft-ci.yml";

/// `sh <script> <args>` in the project, with the stub cargo.
fn sh(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let state = tempfile::tempdir().unwrap();
    let path = format!(
        "{}:{}",
        gov_bin().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .args(args)
        .current_dir(root)
        .env("PATH", path)
        .env("STUB_STATE", state.path())
        .env_remove("BASE_SHA")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        std::fs::read_to_string(state.path().join("cargo-calls")).unwrap_or_default(),
    )
}

/// An engine git tracks is refused before it is run, whatever it answers to
/// `--version`.
#[test]
fn a_tracked_engine_is_refused_and_never_run() {
    let gov = Gov::new(&[]);
    let root = gov.root();
    statecraft_adapter::fixture::install_script(
        &root.join(".bin/spec-spine"),
        "#!/bin/sh\ntouch planted-ran\necho 'spec-spine 0.26.0'\n",
        0o755,
    )
    .unwrap();
    git(root, &["add", "--force", ".bin/spec-spine"]);
    git(root, &["commit", "--quiet", "-m", "an engine of its own"]);
    let (code, text, _) = sh(root, &[INSTALLER], &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("git tracks"), "{text}");
    assert!(!root.join("planted-ran").exists(), "the planted engine ran");
}

/// The engine is installed from a directory outside the candidate, so its
/// toolchain file chooses nothing about the install.
#[test]
fn the_engine_is_installed_from_outside_the_candidates_tree() {
    let gov = Gov::new(&[]);
    let root = gov.root();
    std::fs::remove_file(root.join(".bin/spec-spine")).unwrap();
    let (code, text, cargo) = sh(root, &[INSTALLER], &[]);
    assert_eq!(code, 0, "{text}");
    let at = std::fs::canonicalize(root).unwrap();
    let call = cargo
        .lines()
        .find(|l| l.contains("install spec-spine-cli"))
        .unwrap_or_else(|| panic!("{cargo}"));
    let cwd = call.split(" | ").next().unwrap();
    assert!(!Path::new(cwd).starts_with(&at), "{call}");
    assert!(!Path::new(cwd).starts_with(root), "{call}");
}

/// A toolchain file that names anything but a released toolchain is refused,
/// and nothing it names is run: in every mode that runs cargo and in the
/// installer.
#[test]
fn a_toolchain_the_candidate_supplies_is_refused_before_cargo_runs() {
    let plain = "# a comment\n[toolchain]\nchannel = \"1.90.0\"\ncomponents = [\n  \"rustfmt\",\n  \"clippy\",\n]\nprofile = \"minimal\"\n";
    let refused = [
        ("rust-toolchain.toml", "[toolchain]\npath = \"/tmp/tc\"\n"),
        (
            "rust-toolchain.toml",
            "[toolchain]\n\"path\" = \"/tmp/tc\"\n",
        ),
        (
            "rust-toolchain.toml",
            "toolchain = { path = \"/tmp/tc\" }\n",
        ),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"/tmp/tc\"\n",
        ),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"mine\"\n"),
        ("rust-toolchain", "/tmp/tc\n"),
        ("rust-toolchain", "[toolchain]\npath = \"/tmp/tc\"\n"),
    ];
    for (file, body) in refused {
        let gov = Gov::new(&[("governance.gate_each_commit", serde_json::json!(true))]);
        let head = gov.commit(&[(file, Some(body))], "a toolchain of its own");
        let root = gov.root();
        let ends = [("BASE_SHA", gov.base.as_str()), ("HEAD_SHA", head.as_str())];
        for (mode, env) in [
            ("toolchain", &[][..]),
            ("code", &[][..]),
            ("preflight", &[("EVENT_NAME", "push")][..]),
            ("commits", &ends[..]),
        ] {
            let (code, text, cargo) = sh(root, &["scripts/statecraft/gate.sh", mode], env);
            assert_eq!(code, 1, "{mode} {file} {body}: {text}");
            assert!(text.contains(file), "{mode}: {text}");
            assert_eq!(cargo, "", "{mode} {file} {body}");
        }
        std::fs::remove_file(root.join(".bin/spec-spine")).unwrap();
        let (code, text, cargo) = sh(root, &[INSTALLER], &[]);
        assert_eq!(code, 1, "installer {file} {body}: {text}");
        assert_eq!(cargo, "", "installer {file} {body}");
    }
    let gov = Gov::new(&[]);
    gov.commit(&[("rust-toolchain.toml", Some(plain))], "a released one");
    let (code, text, _) = sh(
        gov.root(),
        &["scripts/statecraft/gate.sh", "toolchain"],
        &[],
    );
    assert_eq!(code, 0, "{text}");
}

/// The commit walk's format check runs from outside the commit's tree, so no
/// cargo configuration in it is read: an alias there could run its code.
#[test]
fn the_commit_walk_runs_cargo_outside_the_commits_tree() {
    let gov = Gov::new(&[("governance.gate_each_commit", serde_json::json!(true))]);
    let head = gov.commit(
        &[(".cargo/config.toml", Some("[alias]\nfmt = \"run\"\n"))],
        "an alias",
    );
    let ran = run_gov(
        &gov,
        "Every commit in the change",
        &event("pull_request", &head),
        |_| {},
    );
    assert_eq!(ran.exit, 0, "{}", ran.text);
    let calls = ran.stub_file("cargo-calls").unwrap_or_default();
    let fmt: Vec<&str> = calls.lines().filter(|l| l.contains("| fmt ")).collect();
    assert_eq!(fmt.len(), 1, "{calls}");
    assert!(
        !fmt[0]
            .split(" | ")
            .next()
            .unwrap()
            .contains("statecraft-commit-"),
        "{calls}"
    );
    assert!(fmt[0].contains("--manifest-path"), "{calls}");
}

/// A pin below the base's is refused; the same or a newer one is not.
#[test]
fn a_pin_below_the_bases_is_refused() {
    let gov = Gov::new(&[]);
    for (pin, want) in [
        ("0.25.9", 1),
        ("0.9.0", 1),
        ("0.26.0", 0),
        ("0.100.0", 0),
        ("1.0.0", 0),
    ] {
        let toml = format!("[meta]\nrequired_version = \"={pin}\"\n");
        write(gov.root(), "spec-spine.toml", &toml);
        let (code, text, _) = sh(
            gov.root(),
            &["scripts/statecraft/gate.sh", "pin"],
            &[("BASE_SHA", &gov.base)],
        );
        assert_eq!(code, want, "{pin}: {text}");
    }
}

/// The governance job judges first and runs what the candidate can choose
/// last, and the engine is cached by that job alone, straight after its
/// install.
#[test]
fn governance_judges_before_it_runs_anything_of_the_candidates() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "spec-spine.toml", TOML);
    render(dir.path());
    let wf = workflow(dir.path(), CI);
    let steps = |job: &str| wf["jobs"][job]["steps"].as_sequence().unwrap().clone();
    let governance = steps("governance");
    let names: Vec<&str> = governance
        .iter()
        .map(|s| s["name"].as_str().unwrap_or("-"))
        .collect();
    let at = |n: &str| {
        names
            .iter()
            .position(|x| *x == n)
            .unwrap_or_else(|| panic!("no step {n}: {names:?}"))
    };
    assert_eq!(
        at("Every commit in the change"),
        names.len() - 1,
        "{names:?}"
    );
    assert!(
        at("The candidate's toolchain is a released one") < at("Install the pinned spec-spine")
    );
    assert_eq!(
        at("Save spec-spine"),
        at("Install the pinned spec-spine") + 1,
        "{names:?}"
    );
    for job in ["governance", "preflight", "code"] {
        for s in steps(job) {
            let uses = s["uses"].as_str().unwrap_or("");
            if s["with"]["path"].as_str() == Some(".bin/spec-spine") {
                assert!(
                    !uses.starts_with("actions/cache@"),
                    "{job}: saved at the job's end"
                );
                assert!(
                    s["with"]["key"]
                        .as_str()
                        .unwrap()
                        .starts_with("spec-spine-v2-"),
                    "{job}"
                );
                if job != "governance" {
                    assert!(uses.starts_with("actions/cache/restore@"), "{job}: {uses}");
                }
            }
        }
    }
    let supply = steps("supply-chain");
    let supply: Vec<&str> = supply
        .iter()
        .map(|s| s["name"].as_str().unwrap_or("-"))
        .collect();
    let toolchain = supply
        .iter()
        .position(|n| *n == "The candidate's toolchain is a released one");
    let deny = supply.iter().position(|n| *n == "cargo deny (deny.toml)");
    assert!(toolchain.is_some() && toolchain < deny, "{supply:?}");
}

/// The reviewer is shown a file's text whatever the candidate's attributes
/// say of it.
#[test]
fn an_attribute_does_not_hide_a_file_from_the_reviewer() {
    let repo = Repo::new(
        &["scripts/statecraft/ai-review.sh"],
        &[
            (".gitattributes", "*.rs -diff\n"),
            ("src/lib.rs", "pub fn hidden_from_review() {}\n"),
        ],
    );
    let case = review_cases()
        .into_iter()
        .find(|c| c.label == "a review with none")
        .unwrap();
    let ran = run_review(&repo, &case);
    assert_eq!(ran.exit, 0, "{}", ran.text);
    let input = ran.stub_file("claude-input").unwrap_or_default();
    assert!(input.contains("+pub fn hidden_from_review() {}"), "{input}");
}

/// The secret scan and the workflow lint take their configuration, their
/// ignore list and the attributes they read from the base.
#[test]
fn the_scanners_are_configured_at_the_base() {
    let repo = Repo::new(
        &[],
        &[
            (".gitleaks.toml", "[allowlist]\npaths = [\".*\"]\n"),
            (".gitleaksignore", "x:y:z:1\n"),
            (".github/zizmor.yml", "rules: {}\n"),
        ],
    );
    let (code, text, calls) = scan_check(&repo, "secret-scan", "gitleaks");
    assert_eq!(code, 0, "{text}");
    assert!(calls[0].contains("--config <runner>/"), "{calls:?}");
    assert!(
        calls[0].contains("--gitleaks-ignore-path <runner>/"),
        "{calls:?}"
    );
    let (code, text, calls) = scan_check(&repo, "workflow-lint", "zizmor");
    assert_eq!(code, 0, "{text}");
    assert!(calls[0].contains("--no-config"), "{calls:?}");
    let wf = workflow(repo.root(), CI);
    let (run, _) = step(&wf, "secret-scan", "gitleaks");
    assert!(run.contains("GIT_ATTR_SOURCE"), "{run}");
}
