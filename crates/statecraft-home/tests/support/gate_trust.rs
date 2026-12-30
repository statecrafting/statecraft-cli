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
        .env_remove("GITHUB_ACTIONS")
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
/// last, and no job caches the engine.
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
    for job in ["governance", "preflight", "code"] {
        for s in steps(job) {
            let path = s["with"]["path"].as_str().unwrap_or("");
            assert!(!path.contains(".bin"), "{job}: the engine is cached");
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

/// On a runner the engine is the released binary, and only with provenance
/// from spec-spine's release workflow at the pinned version's own tag.
#[test]
fn a_runner_takes_the_released_engine_only_with_its_provenance() {
    let bin = tempfile::tempdir().unwrap();
    for (name, body) in [
        (
            "uname",
            "#!/bin/sh\n[ \"$1\" = -s ] && echo Linux || echo x86_64\n",
        ),
        (
            "gh",
            "#!/bin/sh\necho \"$*\" >> \"$STUB_STATE/cargo-calls\"\nif [ \"$1\" = attestation ]; then echo \"$BUILT\"; exit \"$VERIFIES\"; fi\nif [ \"$1\" = api ]; then echo \"$ON_MAIN\"; exit 0; fi\n[ \"$HAS_ASSET\" = 1 ] || { echo release not found >&2; exit 1; }\nprintf '#!/bin/sh\\necho spec-spine 0.26.0\\n' > spec-spine\nchmod 755 spec-spine\ntar -czf spec-spine-v0.26.0-x86_64-unknown-linux-gnu.tar.gz ./spec-spine\nrm spec-spine\n",
        ),
    ] {
        statecraft_adapter::fixture::install_script(&bin.path().join(name), body, 0o755).unwrap();
    }
    let path = format!(
        "{}:{}:{}",
        bin.path().display(),
        gov_bin().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let sha = "7d649eb2c6876d3fad01512dccf5f11fa12db5cf";
    for (has, verifies, built, on_main, want, builds) in [
        ("1", "0", sha, "behind", 0, false),
        ("1", "0", sha, "identical", 0, false),
        ("1", "0", sha, "diverged", 4, false),
        ("1", "0", sha, "ahead", 4, false),
        ("1", "0", sha, "", 4, false),
        ("1", "0", "", "behind", 4, false),
        ("1", "1", sha, "behind", 4, false),
        ("0", "0", sha, "behind", 4, false),
    ] {
        let gov = Gov::new(&[]);
        std::fs::remove_file(gov.root().join(".bin/spec-spine")).unwrap();
        let (code, text, calls) = sh(
            gov.root(),
            &[INSTALLER],
            &[
                ("PATH", &path),
                ("GITHUB_ACTIONS", "true"),
                ("GH_TOKEN", "t"),
                ("HAS_ASSET", has),
                ("VERIFIES", verifies),
                ("BUILT", built),
                ("ON_MAIN", on_main),
            ],
        );
        assert_eq!(code, want, "{has} {verifies} {built} {on_main}: {text}");
        assert_eq!(calls.contains("install spec-spine-cli"), builds, "{calls}");
        assert_eq!(gov.root().join(".bin/spec-spine").exists(), want == 0);
        if has == "1" {
            assert!(calls.contains("--source-ref refs/tags/v0.26.0"), "{calls}");
            assert!(
                calls.contains(
                    "--signer-workflow statecrafting/spec-spine/.github/workflows/release.yml"
                ),
                "{calls}"
            );
        }
    }
}

/// Git before 2.41 ignores the attribute source silently, so the reviewer
/// and the secret scan refuse it.
#[test]
fn a_git_that_cannot_read_attributes_at_the_base_is_refused() {
    let bin = tempfile::tempdir().unwrap();
    let real = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let repo = Repo::new(&["scripts/statecraft/ai-review.sh"], &[]);
    for (version, want) in [("2.40.9", 2), ("1.99.0", 2), ("2.41.0", 0), ("3.0.0", 0)] {
        statecraft_adapter::fixture::install_script(
            &bin.path().join("git"),
            format!(
                "#!/bin/sh\nif [ \"$1\" = version ]; then echo git version {version}; exit 0; fi\nexec {} \"$@\"\n",
                real.trim()
            ),
            0o755,
        )
        .unwrap();
        let mut path = format!("{}:{}", bin.path().display(), scan_stub_bin().display());
        path.push_str(&format!(":{}", std::env::var("PATH").unwrap_or_default()));
        let wf = workflow(repo.root(), CI);
        let (run, env) = step(&wf, "secret-scan", "gitleaks");
        let ran = run_step(
            repo.root(),
            &run,
            &env,
            &gate_ctx(&repo, "pull_request", "{}", "topic"),
            &[("PATH", &path)],
            |_| {},
        );
        assert_eq!(ran.exit, want, "scan, git {version}: {}", ran.text);
        let mut case = review_cases()
            .into_iter()
            .find(|c| c.label == "a review with none")
            .unwrap();
        let path = format!(
            "{}:{}:{}",
            bin.path().display(),
            stub_bin().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        case.extra.push(("PATH", path));
        let ran = run_review(&repo, &case);
        assert_eq!(ran.exit, want, "review, git {version}: {}", ran.text);
        assert_eq!(ran.stub_file("claude-called").is_some(), want == 0);
    }
}

/// A project whose base carries everything the profile rendered.
fn adopted() -> Repo {
    let mut repo = authority_repo(None);
    let root = repo.root().to_path_buf();
    git(&root, &["add", "--all"]);
    git(&root, &["commit", "--quiet", "-m", "the whole profile"]);
    repo.base = git(&root, &["rev-parse", "HEAD"]);
    repo.commit("README.md", "# edited again\n");
    assert_eq!(authority_output(&repo).output("authority_change"), "false");
    repo
}

/// Every way a pull request can touch the gate's own files asks for the
/// owner exception: moving one away, and a name git prints quoted.
#[test]
fn a_moved_or_oddly_named_gate_file_is_an_authority_change() {
    let gate = "scripts/statecraft/ci-gate.sh";
    let odd = [
        ".github/workflows/\u{e9}.yml",
        ".github/workflows/a\nb.yml",
        ".github/workflows/a\"b.yml",
        "scripts/statecraft/\u{e9}.sh",
    ];
    for change in std::iter::once(None).chain(odd.map(Some)) {
        let mut repo = adopted();
        let root = repo.root().to_path_buf();
        match change {
            None => {
                std::fs::create_dir_all(root.join("docs")).unwrap();
                git(&root, &["mv", gate, "docs/ci-gate.sh"]);
            }
            Some(path) => write(&root, path, "on: push\n"),
        }
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "touch the gate"]);
        repo.head = git(&root, &["rev-parse", "HEAD"]);
        let results = needs(
            &as_refs(&with(("review-exception", "skipped"))),
            Some("no-findings"),
            false,
        );
        let ran = run_gate(&repo, "pull_request", &results, "topic");
        assert_eq!(ran.exit, 1, "ci-gate, {change:?}: {}", ran.text);
        assert!(
            ran.text.contains("authority change"),
            "{change:?}: {}",
            ran.text
        );
        let ran = authority_output(&repo);
        assert_eq!(
            ran.output("authority_change"),
            "true",
            "{change:?}: {}",
            ran.text
        );
    }
}

/// A spec under a name git prints quoted is ratified only with the owner
/// exception, like any other.
#[test]
fn a_ratification_under_an_oddly_named_directory_is_seen() {
    let mut repo = adopted();
    let root = repo.root().to_path_buf();
    write(
        &root,
        "specs/900-\u{e9}/spec.md",
        "---\nid: \"900\"\nstatus: approved\n---\n# x\n",
    );
    git(&root, &["add", "--all"]);
    git(&root, &["commit", "--quiet", "-m", "a spec"]);
    repo.head = git(&root, &["rev-parse", "HEAD"]);
    let ran = authority_output(&repo);
    assert_eq!(ran.output("ratification"), "true", "{}", ran.text);
    let results = needs(
        &as_refs(&with(("review-exception", "skipped"))),
        Some("no-findings"),
        false,
    );
    let ran = run_gate(&repo, "pull_request", &results, "topic");
    assert_eq!(ran.exit, 1, "{}", ran.text);
}

/// `text` with its `status` line said some other way.
fn restated(text: &str, line: &str) -> String {
    text.replace("status: draft\n", line)
}

const DRAFT: &str =
    "---\nid: \"900-x\"\ntitle: \"X\"\nstatus: draft\nimplementation: pending\n---\n# x\n";

/// Every way the real engine compiled as `approved` while the text reader saw
/// something else (spec-spine 0.32.0), and those it refuses today.
const OTHER_FORMS: [&str; 19] = [
    "status : approved\n",
    "\"status\": approved\n",
    "'status': approved\n",
    "status: approved # yes\n",
    "status: &s approved\n",
    "status: !!str approved\n",
    "status: 'approved'\n",
    "status:\n  approved\n",
    "status: >-\n  approved\n",
    "status:\tapproved\n",
    "? status\n: approved\n",
    "\"\\x73tatus\": approved\n",
    "<<: {status: approved}\n",
    "status: draft\nstatus: approved\n",
    "status: draft\r\n",
    "created_by: 1\rstatus: approved\n",
    "status:\u{a0}approved\n",
    "status: \u{a0}approved\n",
    "implementation : complete\nstatus: draft\n",
];

/// The owner is asked for a changed spec the gate cannot read as spec-spine
/// does, by the workflow and by the gate at the base.
#[test]
fn a_spec_not_in_the_plain_form_asks_for_the_owner() {
    let at = "specs/900-x/spec.md";
    let results = needs(
        &as_refs(&with(("review-exception", "skipped"))),
        Some("no-findings"),
        false,
    );
    let judge = |repo: &Repo, asks: bool, case: &str| {
        let ran = authority_output(repo);
        assert_eq!(
            ran.output("ratification"),
            asks.to_string(),
            "{case}: {}",
            ran.text
        );
        let ran = run_gate(repo, "pull_request", &results, "topic");
        assert_eq!(ran.exit, i32::from(asks), "{case}: {}", ran.text);
    };
    let mut repo = adopted();
    repo.commit(at, DRAFT);
    judge(&repo, false, "a plain draft");
    let mut texts: Vec<String> = OTHER_FORMS.iter().map(|l| restated(DRAFT, l)).collect();
    texts.push(restated(DRAFT, "status: approved\n").replace('\n', "\r\n"));
    texts.push(restated(DRAFT, "status: approved\n").replacen("---\n", "--- \n", 1));
    texts.push(format!("\n{}", restated(DRAFT, "status: approved\n")));
    texts.push(format!("\u{feff}{}", restated(DRAFT, "status: approved\n")));
    for text in &texts {
        repo.commit(at, text);
        judge(&repo, true, text);
    }
    let root = repo.root().to_path_buf();
    write(
        &root,
        "docs/hidden.md",
        &restated(DRAFT, "status: approved\n"),
    );
    std::fs::remove_file(root.join(at)).unwrap();
    std::os::unix::fs::symlink("../../docs/hidden.md", root.join(at)).unwrap();
    git(&root, &["add", "--all"]);
    git(&root, &["commit", "--quiet", "-m", "a link"]);
    repo.head = git(&root, &["rev-parse", "HEAD"]);
    judge(&repo, true, "a link");
}

/// Where the engine is trusted, a spec whose text and compiled values differ
/// is refused whoever approves it.
#[test]
fn governance_refuses_a_spec_that_reads_otherwise_to_the_engine() {
    let gov = Gov::new(&[]);
    let root = gov.root();
    let stub = root.join(".bin/spec-spine");
    let real = std::fs::read_to_string(&stub).unwrap();
    let says = |status: &str| {
        let list = format!(
            "  \"registry list\"*) echo '{{\"items\": [{{\"id\": \"900-x\", \"status\": \"{status}\", \"implementation\": \"pending\", \"specPath\": \"specs/900-x/spec.md\"}}]}}' ;;\n"
        );
        let text = real.replacen(
            "  \"registry list\"*)\n",
            &format!("{list}  \"unused\")\n"),
            1,
        );
        assert_ne!(text, real);
        statecraft_adapter::fixture::install_script(&stub, &text, 0o755).unwrap();
    };
    for (line, status, want) in [
        ("status: draft\n", "draft", 0),
        ("status: \"draft\"\n", "draft", 0),
        ("status: draft\n", "approved", 1),
        ("status : approved\n", "approved", 1),
        ("status: approved # yes\n", "approved", 1),
    ] {
        gov.commit(
            &[("specs/900-x/spec.md", Some(&restated(DRAFT, line)))],
            "a spec",
        );
        says(status);
        let (code, text, _) = sh(root, &["scripts/statecraft/gate.sh", "governance"], &[]);
        assert_eq!(code, want, "{line} {status}: {text}");
        assert_eq!(text.contains("read alike"), want == 0, "{line}: {text}");
    }
}

/// The reviewer that runs is the one this run installed, in a folder of its
/// own, and a failed install says why.
#[test]
fn the_reviewer_is_installed_for_this_run_alone() {
    let repo = Repo::new(&["scripts/statecraft/ai-review.sh"], &[]);
    let case = |label: &str| {
        review_cases()
            .into_iter()
            .find(|c| c.label == label)
            .unwrap()
    };
    // Another job's reviewer, first on PATH.
    let left = tempfile::tempdir().unwrap();
    statecraft_adapter::fixture::install_script(
        &left.path().join("claude"),
        "#!/bin/sh\ntouch \"$STUB_STATE/left-behind-ran\"\nexit 1\n",
        0o755,
    )
    .unwrap();
    let path = format!(
        "{}:{}:{}",
        left.path().display(),
        stub_bin().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut none = case("a review with none");
    none.extra.push(("PATH", path));
    let ran = run_review(&repo, &none);
    assert_eq!(ran.exit, 0, "{}", ran.text);
    assert!(ran.stub_file("left-behind-ran").is_none(), "{}", ran.text);
    assert!(ran.stub_file("claude-called").is_some());

    let mut failed = case("a review with none");
    failed.npm_exit = "1";
    let ran = run_review(&repo, &failed);
    assert_ne!(ran.exit, 0);
    assert!(
        ran.text.contains("npm: npm error ENOTEMPTY"),
        "{}",
        ran.text
    );
}

/// The directory the gate takes for generated is the engine's, however
/// spec-spine.toml spells it: TOML has more ways than one line.
#[test]
fn governance_refuses_a_derived_directory_it_reads_otherwise() {
    for (line, engine, want) in [
        ("derived_dir = \".zz\"\n", ".zz", 0),
        ("", ".derived", 0),
        ("derived_dir = '.zz'\n", ".zz", 1),
        ("\"derived_dir\" = \".zz\"\n", ".zz", 1),
    ] {
        let gov = Gov::new(&[]);
        let toml = format!("{TOML}\n[layout]\n{line}");
        gov.commit(&[("spec-spine.toml", Some(&toml))], "a layout");
        let stub = gov.root().join(".bin/spec-spine");
        let real = std::fs::read_to_string(&stub).unwrap();
        let text = real.replace(
            "dir=$(cat \"$STUB_STATE/ss-derived\"",
            &format!("dir=$(echo {engine}; true || cat x"),
        );
        assert_ne!(text, real);
        statecraft_adapter::fixture::install_script(&stub, &text, 0o755).unwrap();
        let (code, text, _) = sh(
            gov.root(),
            &["scripts/statecraft/gate.sh", "governance"],
            &[],
        );
        assert_eq!(code, want, "{line}: {text}");
    }
}

/// The needs record where the coupling step said a waiver asks for the owner.
pub(crate) fn waiving(needs_json: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(needs_json).unwrap();
    v["governance"]["outputs"]["waiver"] = serde_json::json!("true");
    v.to_string()
}

/// A waiver over anything but dependency manifests and lock files asks for
/// the owner, on a pull request and in the queue; what it covers is what the
/// engine refuses without it, and an answer nobody can read counts as such.
#[test]
fn a_waiver_over_more_than_manifests_asks_for_the_owner() {
    let finding = |paths: &str| {
        format!(
            "{{\"outcome\": \"finding\", \"exitCode\": 1, \"report\": {{\"violations\": [{paths}]}}}}"
        )
    };
    let ok = "{\"outcome\": \"ok\", \"exitCode\": 0, \"report\": {\"violations\": []}}";
    let manifests = "{\"path\": \"Cargo.toml\"}, {\"path\": \"crates/a/Cargo.toml\"}, {\"path\": \"npm/package-lock.json\"}";
    for (unwaived, want) in [
        (ok.to_string(), "false"),
        (finding(manifests), "false"),
        (
            finding(&format!("{manifests}, {{\"path\": \"src/lib.rs\"}}")),
            "true",
        ),
        (finding("{\"path\": \"spec-spine.toml\"}"), "true"),
        (finding("{\"path\": \"specs/900-x/spec.md\"}"), "true"),
        (finding("{\"path\": \"Cargo.toml/x.rs\"}"), "true"),
        (finding("{\"code\": \"C-009\"}"), "true"),
        (finding(""), "true"),
        ("not json".to_string(), "true"),
        (String::new(), "true"),
    ] {
        let gov = Gov::new(&[]);
        let head = gov.commit(&[("docs/a.md", Some("a\n"))], "a change");
        let stub = gov.root().join(".bin/spec-spine");
        let real = std::fs::read_to_string(&stub).unwrap();
        // With the body coupling passes; with none it says what is unwaived.
        let text = real.replacen(
            '\n',
            &format!(
                "\ncase \"$*\" in couple*--json) cat <<'JSON'\n{unwaived}\nJSON\n  exit 1 ;; esac\n"
            ),
            1,
        );
        statecraft_adapter::fixture::install_script(&stub, &text, 0o755).unwrap();
        for (step, name) in [
            ("Coupling gate", "pull_request"),
            ("Coupling gate (merge queue)", "merge_group"),
        ] {
            let ran = run_gov(&gov, step, &event(name, &head), |state: &Path| {
                std::fs::write(state.join("gh-pr-files"), "docs/a.md\n").unwrap();
                std::fs::write(state.join("gh-head"), "{\"body\": \"\"}\n").unwrap();
            });
            assert_eq!(ran.exit, 0, "{step} {unwaived}: {}", ran.text);
            assert_eq!(
                ran.output("waiver"),
                want,
                "{step} {unwaived}: {}",
                ran.text
            );
        }
    }

    let repo = adopted();
    let plain = needs(&ALL_OK, Some("no-findings"), false);
    let excepted = needs(
        &as_refs(&with(("review-exception", "success"))),
        Some("no-findings"),
        false,
    );
    for (needs_json, want) in [(waiving(&plain), 1), (waiving(&excepted), 0), (plain, 0)] {
        let ran = run_gate(&repo, "pull_request", &needs_json, "topic");
        assert_eq!(ran.exit, want, "{}", ran.text);
    }
    let ran = run_gate_signed(
        &repo,
        "pull_request",
        &waiving(&excepted),
        "topic",
        Signed::Nobody,
    );
    assert_eq!(ran.exit, 1, "an unsigned exception: {}", ran.text);
    for (exception, want) in [("skipped", 1), ("success", 0)] {
        let q = queue("queue, waiver", want);
        let ran = run_queue(
            &repo,
            &Queue {
                needs_json: waiving(&q.needs_json),
                exception,
                ..q
            },
        );
        assert_eq!(ran.exit, want, "{exception}: {}", ran.text);
    }
}
