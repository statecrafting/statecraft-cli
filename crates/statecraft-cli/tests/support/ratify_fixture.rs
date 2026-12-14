//! A draft spec on the default branch of a local bare `origin`, for spec
//! 130's suites through the built binary. The review fixture's repository
//! declares `landing.default_branch`; `origin` is a bare repository beside
//! the scripts, reached by the operator's own `git`. Nothing reaches the
//! network. Each suite declares `json_naming`, `provider_token`,
//! `review_fixture` and `delivery_gh` beside it.

#![allow(dead_code)]

use super::review_fixture::{Fixture, git};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The spec the fixture's draft is.
pub const SPEC: &str = "107-x";

/// The draft's text, with `extra` appended to its decisions.
pub fn text(extra: &str) -> String {
    format!(
        "---\nid: \"{SPEC}\"\ntitle: \"A draft\"\nstatus: draft\nimplementation: pending\n---\n\n\
         # 107: A draft\n\n## 3. Behavior\n\nThe rule.\n\n## 5. Resolved decisions\n\n\
         **2026-12-01: a choice.** Made.{extra}\n\n## 6. Open\n\nNothing.\n"
    )
}

/// The SHA-256 of a text's bytes, lowercase hex.
pub fn sha256(text: &str) -> String {
    statecraft_environment::digest::digest_bytes(text.as_bytes())
}

pub fn out(at: &Path, args: &[&str]) -> String {
    let out = super::hermetic_git::command()
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What the producer answers in the scratch tree of `land ratify`'s confined
/// refresh (spec 130 section 3.6 step 3), sourced ahead of the review
/// fixture's own answers: `registry list` reads the status from the spec
/// file of the tree it runs in, and `compile` and `index` write two files
/// under the derived directory the base declares. A file beside the stub
/// makes a step fail, leave the tree stale or write outside the bound.
pub const PRODUCER: &str = r#"case "$*" in
  'registry list --json')
    status="$(/usr/bin/sed -n 's/^status: *//p' specs/107-x/spec.md 2>/dev/null | /usr/bin/head -n 1)"
    printf '{"items":[{"id":"107-x","status":"%s","implementation":"pending"}]}' "${status:-draft}"
    exit 0 ;;
  compile)
    [ -f "$here/compile-fails" ] && exit 1
    /bin/mkdir -p .statecraft/derived && /bin/cp specs/107-x/spec.md .statecraft/derived/registry.txt
    [ -f "$here/compile-strays" ] && printf stray > stray.txt
    exit 0 ;;
  index) printf indexed > .statecraft/derived/index.txt; exit 0 ;;
  check) [ -f "$here/check-stale" ] && exit 1; exit 0 ;;
esac
"#;

impl Fixture {
    /// A repository declaring `landing.default_branch: main`, whose `origin`
    /// is a local bare repository holding the draft on `main`.
    pub fn ratifiable() -> (Fixture, String) {
        Self::ratifiable_with(json!({"landing": {"default_branch": "main"}}), &text(""))
    }

    /// [`Fixture::ratifiable`], with the declaration's whole `project` block
    /// and the draft's text given. The base declares the producer's derived
    /// directory.
    pub fn ratifiable_with(project: Value, text: &str) -> (Fixture, String) {
        let f = Fixture::with_project(Some(project));
        std::fs::write(
            f.target.path().join("spec-spine.toml"),
            "[layout]\nderived_dir = \".statecraft/derived\"\n",
        )
        .unwrap();
        let text = f.commit_spec(text);
        git(f.bin.path(), &["init", "--quiet", "--bare", "origin.git"]);
        git(
            f.target.path(),
            &["remote", "add", "origin", f.origin().to_str().unwrap()],
        );
        f.publish();
        (f, text)
    }

    /// From here on the operator's own `git` and `gh`, as `land ratify`
    /// reaches them: a wrapper answers `remote get-url origin` with a GitHub
    /// URL, so the repository is `o/r`, and records each push, which a file
    /// beside it makes fail; `gh` is the shared scripted one
    /// (`support/delivery_gh.rs`); the producer answers for the scratch
    /// tree. Nothing reaches the network.
    pub fn with_operator_tools(&self) {
        let real = Command::new("which").arg("git").output().unwrap();
        let real = String::from_utf8(real.stdout).unwrap();
        let wrapper = format!(
            r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  'remote get-url origin') echo git@github.com:o/r.git; exit 0 ;;
  push*) printf 'git %s\n' "$*" >> "$here/calls"
         if [ -f "$here/push-failure" ]; then echo 'fatal: unreachable' >&2; exit 128; fi ;;
esac
exec '{}' "$@"
"#,
            real.trim()
        );
        statecraft_adapter::fixture::install_script(&self.bin.path().join("git"), &wrapper, 0o755)
            .unwrap();
        super::delivery_gh::install(self.bin.path());
        std::fs::write(self.bin.path().join("producer.sh"), PRODUCER).unwrap();
    }

    /// `land ratify` of the fixture's spec.
    pub fn land_ratify(&self) -> (i32, Value) {
        self.json(&["land", "ratify", &self.root(), SPEC])
    }

    /// Every call the scripted `git push` and `gh` recorded, in order.
    pub fn calls(&self) -> String {
        std::fs::read_to_string(self.bin.path().join("calls")).unwrap_or_default()
    }

    /// A Git read of the bare `origin`.
    pub fn remote(&self, args: &[&str]) -> String {
        let out = super::hermetic_git::command()
            .args(args)
            .current_dir(self.origin())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    pub fn origin(&self) -> PathBuf {
        self.bin.path().join("origin.git")
    }

    /// Commit `text` as the spec, locally.
    pub fn commit_spec(&self, text: &str) -> String {
        let t = self.target.path();
        std::fs::create_dir_all(t.join(format!("specs/{SPEC}"))).unwrap();
        std::fs::write(t.join(format!("specs/{SPEC}/spec.md")), text).unwrap();
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", "the spec"]);
        text.to_string()
    }

    /// A local commit that leaves the spec alone.
    pub fn commit_elsewhere(&self, name: &str) {
        let t = self.target.path();
        std::fs::write(t.join(name), name).unwrap();
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", name]);
    }

    /// Make `origin`'s `main` the local HEAD.
    pub fn publish(&self) {
        git(
            self.target.path(),
            &["push", "--quiet", "origin", "HEAD:refs/heads/main"],
        );
    }

    pub fn head(&self) -> String {
        out(self.target.path(), &["rev-parse", "HEAD"])
    }

    /// `spec ratify` of the fixture's spec at `head`, with `rest` between
    /// the flags and the operator.
    pub fn ratify(&self, head: &str, rest: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = vec!["spec", "ratify", root.as_str(), SPEC, "--head", head];
        args.extend(rest);
        args.extend(["bart", "read", "and", "agreed"]);
        self.json(&args)
    }

    /// The whole envelope of a `--json` invocation, for what a refusal's
    /// `error` names.
    pub fn envelope(&self, args: &[&str]) -> (i32, Value) {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.cli(&args);
        let v = super::json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), v)
    }

    /// Every ratification record's `detail`, oldest first, read from the
    /// chain file as stored.
    pub fn ratifications(&self) -> Vec<Value> {
        self.stored("ratification")
    }

    /// The `detail` of every stored record of kind `ratification` with
    /// `subject`.
    pub fn stored(&self, subject: &str) -> Vec<Value> {
        let path = statecraft_run::record::chain_path(self.home.path(), self.target.path());
        let Ok(text) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        text.lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .map(|r| r["payload"].clone())
            .filter(|p| p["kind"] == "ratification" && p["subject"] == subject)
            .map(|p| p["detail"].clone())
            .collect()
    }

    /// How many records the chain file holds, of any kind.
    pub fn chain_lines(&self) -> usize {
        let path = statecraft_run::record::chain_path(self.home.path(), self.target.path());
        std::fs::read_to_string(path).map_or(0, |t| t.lines().count())
    }
}
