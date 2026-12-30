//! Spec 207: on a runner, the engine that judges is a verified release of
//! spec-spine or the job fails. `gh`, `cargo`, `sleep` and `uname` are
//! recording stand-ins, so no case downloads, builds or waits.

use super::*;

const INSTALLER: &str = "scripts/statecraft/install-spec-spine.sh";
const ENGINE: &str = ".bin/spec-spine";
const BUILT: &str = "7d649eb2c6876d3fad01512dccf5f11fa12db5cf";
const RETRIED: &str = "error connecting to api.github.com";

/// `gh`: a download takes the next line of `$STUB_STATE/plan`, `ok` when none
/// is left, and prints any other line as gh's answer. A download asked for
/// after an engine has judged something is recorded as late.
const RUNNER_GH: &str = r#"#!/bin/sh
echo "$*" >> "$STUB_STATE/gh-calls"
case "$1 $2" in
  "release download")
    [ ! -f "$STUB_STATE/spec-spine-calls" ] || echo "$3" >> "$STUB_STATE/late"
    next=$(sed -n 1p "$STUB_STATE/plan" 2>/dev/null)
    if [ -n "$next" ]; then sed 1d "$STUB_STATE/plan" > "$STUB_STATE/rest"; mv "$STUB_STATE/rest" "$STUB_STATE/plan"; fi
    asset=$7
    [ ! -e "$asset" ] || { echo "a failed attempt left $asset"; exit 1; }
    case "$next" in
      "" | ok) ;;
      *) echo part > "$asset"; echo "$next" >&2; exit 1 ;;
    esac
    dir=$(mktemp -d)
    sed "s/spec-spine 0\.26\.0/spec-spine ${3#v}/" "$(dirname "$0")/spec-spine" > "$dir/spec-spine"
    chmod 755 "$dir/spec-spine"
    tar -czf "$asset" -C "$dir" ./spec-spine
    rm -r "$dir" ;;
  "attestation verify")
    [ ! -f "$STUB_STATE/unverified" ] || { echo "no attestation" >&2; exit 1; }
    echo 7d649eb2c6876d3fad01512dccf5f11fa12db5cf ;;
  "api repos/statecrafting/spec-spine/compare/"*)
    cat "$STUB_STATE/on-main" 2>/dev/null || echo behind ;;
  *) echo "gh stub: unsupported $*" >&2; exit 98 ;;
esac
"#;

const UNAME: &str = r#"#!/bin/sh
if [ "$1" = -s ]; then echo "${STUB_OS:-Linux}"; else echo "${STUB_ARCH:-x86_64}"; fi
"#;

/// The stand-ins, and beside them `bare`: what the installer needs before it
/// asks for `gh`, and no `gh`.
fn runner_bin() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        for (name, body) in [
            ("gh", RUNNER_GH),
            ("uname", UNAME),
            ("cargo", CARGO),
            ("sleep", FETCH_SLEEP),
            ("spec-spine", SPEC_SPINE),
            ("bare/uname", UNAME),
            ("bare/cargo", CARGO),
        ] {
            let at = dir.join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            statecraft_adapter::fixture::install_script(&at, body, 0o755).unwrap();
        }
        for tool in ["awk", "git", "mktemp", "rm"] {
            let found = ["/usr/bin", "/bin"]
                .iter()
                .map(|d| Path::new(d).join(tool))
                .find(|p| p.exists())
                .unwrap();
            std::os::unix::fs::symlink(found, dir.join("bare").join(tool)).unwrap();
        }
        dir
    })
}

fn runner_path() -> String {
    format!(
        "{}:{}",
        runner_bin().display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// What one run of the rendered installer did.
struct Installed {
    exit: i32,
    out: String,
    err: String,
    downloads: usize,
    verified: bool,
    built_by_cargo: bool,
    sleeps: Vec<String>,
    engine: bool,
}

/// The rendered installer on a runner, with the stand-ins' `state` files and
/// `env` over a runner's own.
fn on_a_runner(state: &[(&str, &str)], env: &[(&str, &str)]) -> Installed {
    let gov = Gov::new(&[]);
    std::fs::remove_file(gov.root().join(ENGINE)).unwrap();
    install(gov.root(), state, env)
}

fn install(root: &Path, state: &[(&str, &str)], env: &[(&str, &str)]) -> Installed {
    let stubs = tempfile::tempdir().unwrap();
    for (name, text) in state {
        std::fs::write(stubs.path().join(name), text).unwrap();
    }
    let out = Command::new("/bin/sh")
        .arg(INSTALLER)
        .current_dir(root)
        .env("PATH", runner_path())
        .env("STUB_STATE", stubs.path())
        .env("GITHUB_ACTIONS", "true")
        .env("GH_TOKEN", "fixture-token")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let read = |name: &str| std::fs::read_to_string(stubs.path().join(name)).unwrap_or_default();
    let gh = read("gh-calls");
    Installed {
        exit: out.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
        downloads: gh.matches("release download").count(),
        verified: gh.contains("attestation verify"),
        built_by_cargo: read("cargo-calls").contains("install"),
        sleeps: read("sleeps").lines().map(str::to_string).collect(),
        engine: root.join(ENGINE).exists(),
    }
}

/// R-1 and R-5: a verified archive is installed, and one line names the
/// version and the commit it was built from.
#[test]
fn a_verified_release_is_installed_and_names_its_commit() {
    for arch in ["x86_64", "aarch64", "arm64"] {
        let ran = on_a_runner(&[], &[("STUB_ARCH", arch)]);
        assert_eq!(ran.exit, 0, "{arch}: {}", ran.err);
        assert_eq!(
            ran.out,
            format!("spec-spine 0.26.0 installed: verified release, built from {BUILT} on main\n")
        );
        assert!(ran.engine && ran.verified && !ran.built_by_cargo);
        assert_eq!((ran.downloads, ran.sleeps.len()), (1, 0));
    }
}

/// R-1: an engine that is already there says its version and nothing of where
/// it came from, so a runner replaces it. Off a runner it stays.
#[test]
fn an_engine_already_there_is_replaced_on_a_runner_alone() {
    let gov = Gov::new(&[]);
    let planted = "#!/bin/sh\necho 'spec-spine 0.26.0'\n";
    let engine = gov.root().join(ENGINE);
    statecraft_adapter::fixture::install_script(&engine, planted, 0o755).unwrap();
    let ran = install(gov.root(), &[], &[("GITHUB_ACTIONS", "")]);
    assert_eq!((ran.exit, ran.downloads), (0, 0), "{}", ran.err);
    assert_eq!(std::fs::read_to_string(&engine).unwrap(), planted);
    let ran = install(gov.root(), &[], &[]);
    assert_eq!((ran.exit, ran.downloads), (0, 1), "{}", ran.err);
    assert_ne!(std::fs::read_to_string(&engine).unwrap(), planted);
}

/// R-2: a download that fails is attempted at most five times, with spec 076's
/// pauses, and what arrives in the end is verified like any other.
#[test]
fn a_failed_download_is_retried_with_the_pinned_pauses() {
    let pauses = ["5", "10", "20", "40"];
    for failures in 1..=5 {
        let plan = format!("{RETRIED}\n").repeat(failures);
        let ran = on_a_runner(&[("plan", &plan)], &[]);
        assert_eq!(ran.sleeps, pauses[..failures.min(4)], "{}", ran.err);
        assert_eq!(ran.downloads, (failures + 1).min(5));
        assert!(!ran.built_by_cargo);
        assert!(!ran.err.contains("left spec-spine"), "{}", ran.err);
        assert_eq!(ran.engine, failures < 5);
        assert_eq!(ran.verified, failures < 5);
        assert_eq!(ran.exit, if failures < 5 { 0 } else { 4 }, "{}", ran.err);
        if failures == 5 {
            let last = ran.err.lines().last().unwrap();
            assert!(
                last.contains("spec-spine 0.26.0 cannot be installed"),
                "{last}"
            );
            assert!(last.contains("attempt 5 of 5"), "{last}");
            assert!(last.contains(RETRIED), "{last}");
        }
    }
    let ran = on_a_runner(
        &[("plan", &format!("{RETRIED}\n")), ("unverified", "")],
        &[],
    );
    assert_eq!((ran.exit, ran.downloads, ran.engine), (4, 2, false));
}

/// R-2 and R-3: what another attempt cannot change fails at once, with one
/// line that names the version and the reason, and nothing is installed.
#[test]
fn what_a_retry_cannot_change_fails_at_once() {
    type Files = &'static [(&'static str, &'static str)];
    let cases: [(Files, Files, i32, usize, &str); 8] = [
        (
            &[("plan", "release not found")],
            &[],
            4,
            1,
            "has no release v0.26.0",
        ),
        (
            &[("plan", "no assets match the file pattern")],
            &[],
            4,
            1,
            "holds no spec-spine-v0.26.0-x86_64-unknown-linux-gnu.tar.gz",
        ),
        (
            &[("unverified", "")],
            &[],
            4,
            1,
            "has no build provenance for v0.26.0",
        ),
        (&[("on-main", "diverged")], &[], 4, 1, "not shown to be on"),
        (
            &[],
            &[("STUB_OS", "Darwin"), ("STUB_ARCH", "arm64")],
            2,
            0,
            "this runner is Darwin-arm64",
        ),
        (
            &[],
            &[("STUB_ARCH", "riscv64")],
            2,
            0,
            "Linux-x86_64 and Linux-aarch64 alone",
        ),
        (&[], &[("GH_TOKEN", "")], 2, 0, "GH_TOKEN is not set"),
        (&[], &[("PATH", "bare")], 2, 0, "gh is not on PATH"),
    ];
    let bare = runner_bin().join("bare").display().to_string();
    for (state, env, exit, downloads, why) in cases {
        let env: Vec<_> = env
            .iter()
            .map(|(k, v)| (*k, if *v == "bare" { bare.as_str() } else { *v }))
            .collect();
        let ran = on_a_runner(state, &env);
        assert_eq!(ran.exit, exit, "{why}: {}", ran.err);
        assert_eq!(ran.downloads, downloads, "{why}");
        let said: Vec<&str> = ran
            .err
            .lines()
            .filter(|l| l.starts_with("install-spec-spine.sh: "))
            .collect();
        assert_eq!(said.len(), 1, "{why}: {}", ran.err);
        assert!(said[0].contains(why), "{why}: {}", said[0]);
        assert!(said[0].contains("0.26.0"), "{why}: {}", said[0]);
        assert!(
            ran.sleeps.is_empty() && !ran.engine && !ran.built_by_cargo,
            "{why}"
        );
    }
}

/// I-1: off a runner cargo builds the exact pin, and gh is not asked.
#[test]
fn off_a_runner_cargo_installs_the_pin() {
    let ran = on_a_runner(&[], &[("GITHUB_ACTIONS", "")]);
    assert_eq!(ran.exit, 0, "{}", ran.err);
    assert!(ran.built_by_cargo && ran.engine && !ran.verified);
    assert_eq!(ran.downloads, 0);
}

/// R-4: the engine of a commit that pins another version is installed by the
/// base's installer and by the same rule, before any commit is judged. One
/// that cannot be installed refuses each commit that pins it, and says why.
#[test]
fn every_commits_engine_is_verified_before_the_first_is_judged() {
    let gov = Gov::new(&[("governance.gate_each_commit", serde_json::json!(true))]);
    let pin = |v: &str| format!("[meta]\nrequired_version = \"={v}\"\n");
    // The candidate's own installer is never the one that runs.
    let first = gov.commit(
        &[(INSTALLER, Some("#!/bin/sh\necho planted-installer\n"))],
        "the head's pin",
    );
    let other = gov.commit(&[("spec-spine.toml", Some(&pin("0.25.0")))], "another pin");
    let again = gov.commit(&[("README.md", Some("# again\n"))], "the same pin");
    let head = gov.commit(&[("spec-spine.toml", Some(TOML))], "back");
    let path = runner_path();
    let walk = |plan: &str| {
        run_job_step(
            gov.root(),
            "governance",
            "Every commit in the change",
            &gov_ctx(&gov, &event("pull_request", &head)),
            &[("PATH", path.as_str()), ("GITHUB_ACTIONS", "true")],
            |stubs| std::fs::write(stubs.join("plan"), plan).unwrap(),
        )
    };
    let passes = |c: &str| {
        format!(
            "{}: the gate and the format check pass at its own tree",
            gov.short(c)
        )
    };

    let ran = walk(&format!("{RETRIED}\n"));
    assert_eq!(ran.exit, 0, "{}", ran.text);
    let installed = ran
        .text
        .find(&format!(
            "spec-spine 0.25.0 installed: verified release, built from {BUILT}"
        ))
        .unwrap_or_else(|| panic!("{}", ran.text));
    assert!(installed < ran.text.find(&passes(&first)).unwrap());
    for c in [&first, &other, &again, &head] {
        assert!(ran.text.contains(&passes(c)), "{}", ran.text);
    }
    assert_eq!(ran.stub_file("late"), None);
    // One retry, and one install for the two commits that share the pin.
    let gh = ran.stub_file("gh-calls").unwrap_or_default();
    assert_eq!(gh.matches("release download v0.25.0").count(), 2, "{gh}");
    assert_eq!(gh.matches("release download").count(), 2, "{gh}");
    assert!(!ran.text.contains("planted-installer"), "{}", ran.text);
    let cargo = ran.stub_file("cargo-calls").unwrap_or_default();
    assert!(!cargo.contains("install"), "{cargo}");

    let ran = walk("release not found\n");
    assert_eq!(ran.exit, 1, "{}", ran.text);
    for c in [&other, &again] {
        let at = format!("{} pins spec-spine 0.25.0", gov.short(c));
        assert!(ran.text.contains(&at), "{}", ran.text);
    }
    // Said once at the install, and once with each commit.
    assert_eq!(
        ran.text.matches("has no release v0.25.0").count(),
        3,
        "{}",
        ran.text
    );
    for c in [&first, &head] {
        assert!(ran.text.contains(&passes(c)), "{}", ran.text);
    }
    let cargo = ran.stub_file("cargo-calls").unwrap_or_default();
    assert!(!cargo.contains("install"), "{cargo}");
}

/// R-1 and R-3: every job that installs the engine gives that step its token,
/// and on a runner its whole gate then passes with the verified release. The
/// steps get what the workflow gives them and nothing else, so a step without
/// `GH_TOKEN` stops its job before anything is judged.
#[test]
fn every_job_that_installs_the_engine_runs_its_gate_on_a_runner() {
    const TOOLCHAIN: &str = "The candidate's toolchain is a released one";
    let gov = Gov::new(&[("governance.gate_each_commit", serde_json::json!(true))]);
    let head = gov.commit(&[("README.md", Some("# edited\n"))], "a change");
    let mut installs = Vec::new();
    for entry in std::fs::read_dir(gov.root().join(".github/workflows")).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        let wf = workflow(gov.root(), &file);
        for (job, def) in wf["jobs"].as_mapping().unwrap() {
            for s in def["steps"].as_sequence().into_iter().flatten() {
                let run = s["run"].as_str().unwrap_or_default();
                if run.contains("${STATECRAFT_INSTALL")
                    || run.contains("sh scripts/statecraft/install")
                {
                    installs.push((
                        job.as_str().unwrap().to_string(),
                        s["name"].as_str().unwrap().to_string(),
                    ));
                }
            }
        }
    }
    let jobs: Vec<&str> = installs.iter().map(|(job, _)| job.as_str()).collect();
    assert_eq!(jobs, ["governance", "preflight", "code"]);

    let wf = workflow(gov.root(), "statecraft-ci.yml");
    let path = runner_path();
    for (job, install) in &installs {
        let gates: &[&str] = match job.as_str() {
            "governance" => &["Governance", "Every commit in the change"],
            "preflight" => &["Preflight"],
            _ => &["Build, test, clippy, fmt"],
        };
        let mut names = vec![READ_GATE, TOOLCHAIN, install.as_str()];
        names.extend(gates);
        let mut steps: Vec<_> = names.iter().map(|name| step(&wf, job, name)).collect();
        let run = |steps: &[(String, Vec<(String, String)>)]| {
            let _ = std::fs::remove_file(gov.root().join(ENGINE));
            run_steps(
                gov.root(),
                steps,
                &gov_ctx(&gov, &event("pull_request", &head)),
                &[("PATH", path.as_str()), ("GITHUB_ACTIONS", "true")],
                |_| {},
            )
        };

        let ran = run(&steps);
        assert_eq!(ran.exit, 0, "{job}: {}", ran.text);
        let said = format!("spec-spine 0.26.0 installed: verified release, built from {BUILT}");
        assert_eq!(ran.text.matches(&said).count(), 1, "{job}: {}", ran.text);
        assert_eq!(ran.stub_file("late"), None, "{job}");
        let cargo = ran.stub_file("cargo-calls").unwrap_or_default();
        assert!(!cargo.contains("install"), "{job}: {cargo}");
        let judged = ran.stub_file("spec-spine-calls").unwrap_or_default();
        match job.as_str() {
            "code" => assert!(cargo.contains("test"), "{cargo}"),
            _ => assert!(judged.contains("check"), "{job}: {judged}"),
        }

        let token = steps[2].1.iter().position(|(k, _)| k == "GH_TOKEN");
        steps[2]
            .1
            .remove(token.unwrap_or_else(|| panic!("{job} gives no GH_TOKEN")));
        let ran = run(&steps);
        assert_eq!(ran.exit, 2, "{job}: {}", ran.text);
        assert!(ran.text.contains("GH_TOKEN is not set"), "{}", ran.text);
        assert!(!gov.root().join(ENGINE).exists(), "{job}");
    }
}
