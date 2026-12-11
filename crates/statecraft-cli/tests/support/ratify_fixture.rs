//! A draft spec on the default branch of a local bare `origin`, for spec
//! 130's suites through the built binary. The review fixture's repository
//! declares `landing.default_branch`; `origin` is a bare repository beside
//! the scripts, reached by the operator's own `git`. Nothing reaches the
//! network. Each suite declares `json_naming`, `provider_token` and
//! `review_fixture` beside it.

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
    let out = Command::new("git")
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl Fixture {
    /// A repository declaring `landing.default_branch: main`, whose `origin`
    /// is a local bare repository holding the draft on `main`.
    pub fn ratifiable() -> (Fixture, String) {
        let f = Fixture::with_project(Some(json!({"landing": {"default_branch": "main"}})));
        let text = f.commit_spec(&text(""));
        git(f.bin.path(), &["init", "--quiet", "--bare", "origin.git"]);
        git(
            f.target.path(),
            &["remote", "add", "origin", f.origin().to_str().unwrap()],
        );
        f.publish();
        (f, text)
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
