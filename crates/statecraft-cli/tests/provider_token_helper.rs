//! Spec 101's acceptance through the binary, with fake helpers and a fake
//! provider, and no real credential: `provider token set --helper` names a
//! helper in the product home and nowhere else (R-2, R-3); a launch runs it,
//! and a failing one refuses with exit 2 and starts nothing (R-1); the
//! attempt's record names the backend class only, and no file, record or
//! answer carries the token, the helper's standard error or its arguments
//! (I-1, V-1); a committed declaration naming a helper is refused, naming the
//! member (R-2).

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The fake helper's token. Fixture bytes that authenticate nothing.
const FAKE: &str = "fake-helper-token-0101";
/// An argument a real helper might pass: a vault item's name.
const ITEM: &str = "vault-item-0101";
/// What the fake helper writes to standard error.
const STDERR: &str = "helper-stderr-0101";

fn executable(path: &Path, script: &str) {
    statecraft_adapter::fixture::install_script(path, script, 0o755).unwrap();
}

fn git(path: &Path, args: &[&str]) {
    let output = hermetic_git::command()
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
    helpers: tempfile::TempDir,
    operator: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let f = Fixture {
        target: tempfile::tempdir().unwrap(),
        home: tempfile::tempdir().unwrap(),
        bin: tempfile::tempdir().unwrap(),
        helpers: tempfile::tempdir().unwrap(),
        operator: tempfile::tempdir().unwrap(),
    };
    git(f.target.path(), &["init", "--quiet"]);
    git(f.target.path(), &["config", "user.name", "fixture"]);
    git(
        f.target.path(),
        &["config", "user.email", "fixture@example.com"],
    );
    std::fs::write(f.target.path().join("source.txt"), "base").unwrap();
    git(f.target.path(), &["add", "source.txt"]);
    git(
        f.target.path(),
        &["commit", "--quiet", "-m", "fixture base"],
    );
    executable(
        &f.bin.path().join("spec-spine"),
        r#"#!/bin/sh
case "$*" in
  --version) echo 'spec-spine 0.20.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"replay","title":"recorded stream"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"replay","status":"approved","implementation":"pending"}]}' ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  *) exit 3 ;;
esac
"#,
    );
    let stream = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl");
    std::fs::copy(stream, f.bin.path().join("native.jsonl")).unwrap();
    // The fake provider leaves a mark when it runs, and what it was given.
    executable(
        &f.bin.path().join("claude"),
        r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
/bin/cat > /dev/null
echo yes > child-ran
printf '%s' "$ANTHROPIC_BASE_URL" > child-base-url
/bin/cat "$(dirname "$0")/native.jsonl"
"#,
    );
    f
}

impl Fixture {
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", self.home.path())
            .env("HOME", self.operator.path())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.bin.path().display()),
            )
            .env("USER", "fixture-operator")
            .output()
            .unwrap()
    }

    fn root(&self) -> &str {
        self.target.path().to_str().unwrap()
    }

    fn arm(&self) {
        let registered = self.run(&["project", "register", self.root()]);
        assert!(registered.status.code().unwrap() <= 1, "{registered:?}");
        let armed = self.run(&["project", "arm", self.root()]);
        assert_eq!(armed.status.code(), Some(0), "{armed:?}");
    }

    /// A fake helper, outside any work tree, running `body`.
    fn helper(&self, name: &str, body: &str) -> String {
        let path = self.helpers.path().join(name);
        executable(&path, &format!("#!/bin/sh\n{body}\n"));
        path.display().to_string()
    }

    /// `provider token set --helper --timeout 5s -- <program> --item ITEM`.
    fn configure(&self, program: &str) -> Output {
        self.run(&[
            "provider",
            "token",
            "set",
            "--helper",
            "--timeout",
            "5s",
            "--json",
            "--",
            program,
            "--item",
            ITEM,
        ])
    }

    fn files(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                match std::fs::symlink_metadata(&p) {
                    Ok(m) if m.is_dir() => walk(&p, out),
                    Ok(m) if m.is_file() => out.push(p),
                    _ => {}
                }
            }
        }
        let mut files = Vec::new();
        walk(self.home.path(), &mut files);
        walk(self.target.path(), &mut files);
        files
    }

    /// No file under the home or the target but the helper document carries
    /// any of `needles`, and neither does `output`.
    fn nothing_carries(&self, output: &Output, needles: &[&str]) {
        let document = self
            .home
            .path()
            .join("credentials/claude-code-token-helper.json");
        let text = String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr);
        for needle in needles {
            assert!(!text.contains(needle), "the answer carries {needle}");
            for file in self.files().iter().filter(|p| **p != document) {
                let bytes = std::fs::read(file).unwrap_or_default();
                assert!(
                    !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
                    "{} carries {needle}",
                    file.display()
                );
            }
        }
    }

    fn report(output: &Output) -> serde_json::Value {
        json_naming::from_output(&output.stdout).unwrap()["report"].clone()
    }
}

#[test]
fn r2_r3_the_helper_is_named_only_by_the_token_verb_and_show_never_runs_it() {
    let f = fixture();
    let ran = f.helpers.path().join("ran");
    let program = f.helper(
        "print",
        &format!("echo yes > {}\nprintf '%s' {FAKE}", ran.display()),
    );
    let set = f.configure(&program);
    assert_eq!(set.status.code(), Some(0), "{set:?}");
    assert_eq!(Fixture::report(&set)["backend"], "helper");
    let document = f
        .home
        .path()
        .join("credentials/claude-code-token-helper.json");
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&document).unwrap()).unwrap();
    assert_eq!(
        written,
        serde_json::json!({"argv": [program, "--item", ITEM], "timeoutSeconds": 5, "cacheSeconds": 0})
    );

    // Show names the class, runs nothing and prints no argument.
    let shown = f.run(&["provider", "token", "show", "--json"]);
    assert_eq!(shown.status.code(), Some(0), "{shown:?}");
    let report = Fixture::report(&shown);
    assert_eq!(report["backend"], "helper");
    assert_eq!(report["usable"], true);
    let text = String::from_utf8_lossy(&shown.stdout);
    assert!(!text.contains(ITEM) && !text.contains(&program), "{text}");
    assert!(!ran.exists(), "show ran the helper");

    // R-3: one backend at a time, whichever way the second is attempted.
    let again = f.configure(&program);
    assert_eq!(again.status.code(), Some(2), "{again:?}");
    let file = {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(["provider", "token", "set"])
            .env_clear()
            .env("STATECRAFT_HOME", f.home.path())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"file-token-0101")
            .unwrap();
        child.wait_with_output().unwrap()
    };
    assert_eq!(file.status.code(), Some(2), "{file:?}");
    assert!(!f.home.path().join("credentials/claude-code-token").exists());

    // Clear removes it; a bare name and a missing `--` are refused.
    let cleared = f.run(&["provider", "token", "clear", "--json"]);
    assert_eq!(Fixture::report(&cleared)["removed"], true);
    assert!(!document.exists());
    let bare = f.run(&["provider", "token", "set", "--helper", "--", "print"]);
    assert_eq!(bare.status.code(), Some(2), "{bare:?}");
    let said =
        String::from_utf8_lossy(&bare.stdout).to_string() + &String::from_utf8_lossy(&bare.stderr);
    assert!(said.contains("token-helper-unsafe"), "{said}");
    for usage in [
        vec!["provider", "token", "set", "--helper", &program],
        vec!["provider", "token", "set", "--helper", "--"],
        vec![
            "provider", "token", "set", "--helper", "--cache", "soon", "--", &program,
        ],
        vec![
            "provider", "token", "set", "--helper", "--shell", "--", &program,
        ],
    ] {
        let refused = f.run(&usage);
        assert_eq!(refused.status.code(), Some(3), "{usage:?}: {refused:?}");
    }
    let long = f.run(&[
        "provider",
        "token",
        "set",
        "--helper",
        "--timeout",
        "2m",
        "--",
        &program,
    ]);
    assert_eq!(long.status.code(), Some(2), "{long:?}");
    assert!(!document.exists());

    // A run argument names no helper: `run` takes no such option.
    f.arm();
    let named = f.run(&["run", f.root(), "replay", "--token-helper", &program]);
    assert_ne!(named.status.code(), Some(0), "{named:?}");
    assert!(!ran.exists());
}

#[test]
fn v1_a_launch_runs_the_helper_and_its_record_names_only_the_class() {
    let f = fixture();
    let program = f.helper(
        "print",
        &format!("echo {STDERR} >&2\nprintf '%s\\n' {FAKE}"),
    );
    assert_eq!(f.configure(&program).status.code(), Some(0));
    f.arm();
    let output = f.run(&["run", f.root(), "replay", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let workspace = PathBuf::from(
        Fixture::report(&output)["workspaceRetained"]
            .as_str()
            .unwrap(),
    );
    assert!(workspace.join("child-ran").exists());
    let base_url = std::fs::read_to_string(workspace.join("child-base-url")).unwrap();
    assert!(base_url.starts_with("http://127.0.0.1:"), "{base_url}");

    // The attempt's record names the class, and nothing else about it.
    let carrying: Vec<_> = f
        .files()
        .into_iter()
        .filter(|p| {
            String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default())
                .contains("\"credentialBackend\":\"helper\"")
        })
        .collect();
    assert!(!carrying.is_empty(), "no record names the backend");
    f.nothing_carries(&output, &[FAKE, STDERR, ITEM, &program]);
    for file in std::fs::read_dir(&workspace)
        .unwrap()
        .flatten()
        .map(|e| e.path())
    {
        let bytes = std::fs::read(&file).unwrap_or_default();
        assert!(
            !String::from_utf8_lossy(&bytes).contains(FAKE),
            "{}",
            file.display()
        );
    }
    let show = f.run(&["run", "show", f.root(), "--json"]);
    f.nothing_carries(&show, &[FAKE, STDERR, ITEM]);
}

#[test]
fn v1_a_failing_helper_refuses_the_launch_with_exit_2_and_starts_nothing() {
    for (name, body, code) in [
        (
            "exit",
            format!("echo {STDERR} >&2\nprintf '%s' {FAKE}\nexit 7"),
            "token-helper-exit",
        ),
        ("silent", "exit 0".to_string(), "token-helper-empty"),
        (
            "two",
            format!("printf '%s\\n%s\\n' {FAKE} {FAKE}"),
            "token-helper-malformed",
        ),
    ] {
        let f = fixture();
        let program = f.helper(name, &body);
        assert_eq!(f.configure(&program).status.code(), Some(0));
        f.arm();
        let output = f.run(&["run", f.root(), "replay", "--json"]);
        assert_eq!(output.status.code(), Some(2), "{name}: {output:?}");
        let text = String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr);
        assert!(text.contains(code), "{name}: {text}");
        assert!(
            !f.files()
                .iter()
                .any(|p| p.file_name().is_some_and(|n| n == "child-ran")),
            "{name}: the provider ran"
        );
        f.nothing_carries(&output, &[FAKE, STDERR, ITEM, &program]);
    }
}

#[test]
fn r2_a_declaration_naming_a_helper_is_refused_naming_the_member() {
    use statecraft_environment::manifest::{Manifest, ManifestError, Pins};
    let manifest = Manifest::new(Pins {
        product: "0.0.0".into(),
        spec_spine: "0.20.0".into(),
        adapters: Default::default(),
        producer: None,
    });
    let mut value = serde_json::to_value(&manifest).unwrap();
    value["project"]["tokenHelper"] = serde_json::json!({"argv": ["/bin/echo", FAKE]});
    let refused = Manifest::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err();
    assert!(
        matches!(refused, ManifestError::TokenHelper { .. }),
        "{refused}"
    );
    assert!(refused.to_string().contains("project.tokenHelper"));
    assert!(!refused.to_string().contains(FAKE));

    // Through the binary: a committed declaration that tries is told.
    let f = fixture();
    let declaration = f.target.path().join(".statecraft/environment.json");
    std::fs::create_dir_all(declaration.parent().unwrap()).unwrap();
    std::fs::write(&declaration, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    git(f.target.path(), &["add", ".statecraft/environment.json"]);
    git(
        f.target.path(),
        &["commit", "--quiet", "-m", "names a helper"],
    );
    let registered = f.run(&["project", "register", f.root()]);
    let output = if registered.status.code().unwrap_or(9) <= 1 {
        f.run(&["env", "plan", f.root()])
    } else {
        registered
    };
    let text = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{text}");
    assert!(text.contains("project.tokenHelper"), "{text}");
}
