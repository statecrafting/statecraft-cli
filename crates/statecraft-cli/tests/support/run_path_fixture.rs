//! The managed fixture `run_dry_run` and `doctor_run_path` share (spec 094):
//! an initialized, required, registered and armed project, a fake `claude`
//! and a synthetic scheduler on a `PATH` of their own, and a product home
//! holding the fixture provider token. No provider is spawned; nothing here
//! is live evidence. Needs `json_naming`, `provider_token` and
//! `fake_provider` declared beside it.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The run the fixture's scheduler offers as ready.
pub const RUN: &str = "replay";

pub fn code(out: &Output) -> i32 {
    out.status.code().expect("exited by itself")
}

pub fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

pub fn json(out: &Output) -> serde_json::Value {
    crate::json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(out)))
}

pub struct Fixture {
    pub dir: tempfile::TempDir,
}

impl Fixture {
    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }
    pub fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }
    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }
    pub fn root(&self) -> String {
        self.project().display().to_string()
    }

    pub fn git(&self, args: &[&str]) {
        let out = super::hermetic_git::command()
            .args(args)
            .current_dir(self.project())
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out));
    }

    /// The binary, with the fixture's home, `HOME` and `PATH` and nothing
    /// else from this process.
    pub fn cli(&self, args: &[&str]) -> Output {
        self.cli_on(args, &format!("{}:/usr/bin:/bin", self.bin().display()))
    }

    /// [`Fixture::cli`] with another `PATH`.
    pub fn cli_on(&self, args: &[&str], path: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env(
                "STATECRAFT_HOME",
                crate::provider_token::with_token(self.home()),
            )
            .env("STATECRAFT_NATIVE_ROOT", self.dir.path().join("native"))
            .env("HOME", self.dir.path())
            .env("PATH", path)
            .env("USER", "fixture-operator")
            .output()
            .unwrap()
    }

    /// The operator's route: initialization, the harness requirement, the
    /// bridge, a commit, registration and arming.
    pub fn new() -> Self {
        let f = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(f.project()).unwrap();
        std::fs::create_dir_all(f.bin()).unwrap();
        std::fs::write(f.dir.path().join(".claude.json"), b"{}").unwrap();
        f.git(&["init", "--quiet", "--initial-branch=main"]);
        f.git(&["config", "user.email", "fixture@example.invalid"]);
        f.git(&["config", "user.name", "fixture"]);
        f.git(&["config", "commit.gpgsign", "false"]);
        // A commit starts maintenance, which can still hold a lock file under
        // `.git` after the commit has returned: a snapshot would see it, or
        // lose it while reading. Set here, so it holds for every git started
        // in the repository, the program's own among them.
        f.git(&["config", "maintenance.auto", "false"]);
        f.git(&["config", "gc.auto", "0"]);
        std::fs::write(f.project().join("README.md"), "x\n").unwrap();
        f.git(&["add", "."]);
        f.git(&["commit", "--quiet", "-m", "base"]);
        statecraft_adapter::fixture::install_script(
            &f.bin().join("spec-spine"),
            crate::fake_provider::as_linked(
                r#"#!/bin/sh
case "$*" in
  --version) echo 'spec-spine 0.20.0' ;;
  check|'check --help') exit 0 ;;
  compile|index) exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"replay","title":"recorded stream"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"replay","status":"approved","implementation":"pending"}]}' ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  *) exit 3 ;;
esac
"#,
            ),
            0o755,
        )
        .unwrap();
        let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl");
        std::fs::copy(recorded, f.bin().join("native.jsonl")).unwrap();
        statecraft_adapter::fixture::install_script(
            &f.bin().join("claude"),
            crate::fake_provider::FAKE_PROVIDER,
            0o755,
        )
        .unwrap();
        let root = f.root();
        for (args, ok) in [
            (vec!["home", "apply"], &[0, 1][..]),
            (vec!["init", "apply", &root], &[0, 1]),
            (vec!["harness", "upgrade", &root], &[0]),
        ] {
            let out = f.cli(&args);
            assert!(ok.contains(&code(&out)), "{args:?}: {}", text(&out));
        }
        std::fs::write(
            f.project().join("AGENTS.md"),
            "@.statecraft/AGENTS.md\n\n# the fixture project\n",
        )
        .unwrap();
        f.git(&["add", "-A"]);
        f.git(&["commit", "--quiet", "-m", "managed"]);
        for args in [["project", "register"], ["project", "arm"]] {
            let out = f.cli(&[args[0], args[1], &f.root()]);
            assert!(code(&out) <= 1, "{args:?}: {}", text(&out));
        }
        f
    }

    /// A qualification record for the fake provider's version.
    pub fn qualify(&self) {
        let record = statecraft_adapter_claude_code::qualification::record(
            "2.1.267",
            statecraft_adapter::manifest::SUITE_VERSION,
            "2026-12-05T00:00:00Z",
        );
        std::fs::write(
            self.home().join("qualifications.json"),
            serde_json::to_vec(&vec![record]).unwrap(),
        )
        .unwrap();
    }
}

/// Every entry under `dir`, by relative path: a directory, a link and its
/// target, or a file's digest and mode. Two equal snapshots are the same tree.
pub fn snapshot(dir: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path.strip_prefix(base).unwrap().to_path_buf();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                let to = std::fs::read_link(&path).unwrap();
                out.insert(rel, format!("link {}", to.display()));
            } else if meta.is_dir() {
                out.insert(rel, "dir".to_string());
                walk(base, &path, out);
            } else {
                use std::os::unix::fs::PermissionsExt;
                let bytes = std::fs::read(&path).unwrap_or_default();
                out.insert(
                    rel,
                    format!(
                        "file {:o} {}",
                        meta.permissions().mode(),
                        statecraft_environment::digest::digest_bytes(&bytes)
                    ),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}
