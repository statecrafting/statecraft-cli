//! Spec 192 section 3.4.
#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LIST: &str = r#"{"items":[{"id":"003-draft","status":"draft","implementation":"pending","specPath":"corpus/draft/spec.md"},{"id":"002-ready","status":"draft","implementation":"pending","specPath":"specs/002-ready/spec.md"},{"id":"001-approved","status":"approved","implementation":"complete","specPath":"specs/001-approved/spec.md"}]}"#;
const PLAN: &str = r#"{"ready":[{"id":"002-ready","title":"ready","status":"draft"}]}"#;
const BYTES: &[u8] = b"exact blob\r\ninvalid utf8: \xff\n";

struct Fixture {
    scratch: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        let f = Self { scratch, root };
        f.git(&["init", "-q", "--initial-branch=main"]);
        // Maintenance after a commit can hold a lock file under `.git`, which
        // [`snapshot`] reads.
        f.git(&["config", "maintenance.auto", "false"]);
        f.git(&["config", "gc.auto", "0"]);
        f.write(
            "spec-spine.toml",
            b"[meta]\nrequired_version = \"=0.23.0\"\n",
        );
        f.write("specs/001-approved/spec.md", BYTES);
        f.write("specs/002-ready/spec.md", b"ready\n");
        f.write("corpus/draft/spec.md", b"draft\n");
        f.write("tracked", b"base\n");
        f.git(&["add", "."]);
        let tree = f.git(&["write-tree"]);
        let commit = f.git(&["commit-tree", &tree, "-m", "fixture"]);
        f.git(&["update-ref", "refs/heads/main", &commit]);
        f.git(&["update-ref", "refs/remotes/origin/main", &commit]);
        f.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        f.engine(LIST, "", 0);
        f
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let out = hermetic_git::command()
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.scratch.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }

    fn engine(&self, list: &str, during: &str, exit: u8) {
        let script = format!(
            r#"#!/bin/sh
case "$*" in
--version) echo 'spec-spine 0.23.0' ;;
'check --help') echo 'Usage: check --json' ;;
'check --json') echo '{{"exitCode":0,"outcome":"ok","report":{{"index":{{"fresh":true}},"registry":{{"fresh":true,"validationPassed":true,"warnings":0}}}},"schemaVersion":"1.1.0","summary":"check: ok","tool":"spec-spine","verb":"check"}}' ;;
'registry list --json') echo '{list}'; exit {exit} ;;
'registry plan --json')
{during}
echo '{PLAN}' ;;
*) exit 3 ;;
esac
"#
        );
        std::fs::create_dir_all(
            self.root
                .join(statecraft_home::setup::ENGINE)
                .parent()
                .unwrap(),
        )
        .unwrap();
        statecraft_adapter::fixture::install_script(
            &self.root.join(statecraft_home::setup::ENGINE),
            &script,
            0o755,
        )
        .unwrap();
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.scratch.path())
            .env("STATECRAFT_HOME", self.scratch.path().join("home"))
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap()
    }

    fn register(&self) {
        let out = self.cli(&["project", "register", self.root.to_str().unwrap()]);
        assert!(out.status.code().unwrap() <= 1, "{out:?}");
    }

    /// `--against commit`: its word, and `specs`.
    fn against(&self, commit: &str) -> (String, Value) {
        let root = self.root.to_str().unwrap();
        let out = self.cli(&["project", "specs", root, "--against", commit, "--json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        let report = &envelope["report"];
        assert_eq!(report.as_object().unwrap().len(), 5);
        assert_eq!(report["against"]["commit"], commit);
        let word = report["against"]["head"].as_str().unwrap();
        (word.to_string(), report["specs"].clone())
    }

    /// A commit of the head's tree with this parent, and no ref to it.
    fn commit(&self, parent: &str, message: &str) -> String {
        let tree = self.git(&["rev-parse", "HEAD^{tree}"]);
        self.git(&["commit-tree", &tree, "-p", parent, "-m", message])
    }

    fn output(&self) -> Output {
        self.cli(&["project", "specs", self.root.to_str().unwrap(), "--json"])
    }

    fn report(&self) -> Value {
        let out = self.output();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(envelope["exitCode"], 0);
        assert_eq!(envelope["outcome"], "ok");
        assert_eq!(envelope["verb"], "project.specs");
        let report = envelope["report"].clone();
        assert_eq!(report.as_object().unwrap().len(), 4);
        report
    }

    fn assert_list(&self, report: &Value) {
        assert_eq!(report["clean"], true);
        let specs = report["specs"].as_array().unwrap();
        assert_eq!(specs.len(), 3);
        assert_eq!(
            specs[0],
            json!({"id":"001-approved", "status":"approved", "implementation":"complete", "ready":false,
            "digest":format!("sha256:{}", statecraft_run::ratification::file_digest(BYTES))})
        );
        assert_eq!(specs[1]["id"], "002-ready");
        assert_eq!(specs[1]["ready"], true);
        assert_eq!(specs[2]["id"], "003-draft");
        assert_eq!(specs[2]["status"], "draft");
        assert_eq!(specs[2]["ready"], false);
    }
}

#[test]
fn clean_at_default_head_includes_every_spec_and_exact_blob_digest() {
    let f = Fixture::new();
    f.register();
    let r = f.report();
    f.assert_list(&r);
    assert_eq!(r["head"], f.git(&["rev-parse", "HEAD"]));
    assert_eq!(r["head"], r["defaultHead"]);
    let text = f.cli(&["project", "specs", f.root.to_str().unwrap()]);
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.starts_with("head: "));
    assert_eq!(text.lines().count(), 6);
}

/// More paths than one `git ls-tree` is given, and more bytes than a pipe
/// holds, both ways: an empty file and one with no last newline included.
#[test]
fn a_large_corpus_answers_each_spec_with_its_own_digest() {
    let f = Fixture::new();
    f.register();
    let id = |n: usize| format!("{n:04}-spec");
    let bytes = |n: usize| match n {
        0 => Vec::new(),
        _ => format!("{n}\nblob 7\n{}", "x".repeat(n % 300)).into_bytes(),
    };
    let mut items = Vec::new();
    for n in 0..1100 {
        f.write(&format!("specs/{}/spec.md", id(n)), &bytes(n));
        items.push(json!({ "id": id(n), "status": "draft", "implementation": "pending" }));
    }
    f.git(&["add", "specs"]);
    let tree = f.git(&["write-tree"]);
    let commit = f.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "large"]);
    f.git(&["update-ref", "refs/heads/main", &commit]);
    f.engine(&json!({ "items": items }).to_string(), "", 0);
    let r = f.report();
    let specs = r["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 1100);
    for (n, spec) in specs.iter().enumerate() {
        let digest = statecraft_run::ratification::file_digest(&bytes(n));
        assert_eq!(spec["id"], id(n));
        assert_eq!(spec["digest"], format!("sha256:{digest}"));
    }
}

#[test]
fn a_listed_path_that_is_no_file_is_a_failure() {
    let f = Fixture::new();
    f.register();
    f.engine(
        r#"{"items":[{"id":"001-approved","status":"approved","implementation":"complete","specPath":"specs/001-approved"}]}"#,
        "",
        0,
    );
    assert_eq!(f.output().status.code(), Some(4));
}

/// Spec 197 section 3.3.
#[test]
fn the_head_is_placed_against_a_commit() {
    let f = Fixture::new();
    f.register();
    let first = f.git(&["rev-parse", "HEAD"]);
    let second = f.commit(&first, "second");
    f.git(&["update-ref", "refs/heads/main", &second]);
    let blob = f.git(&["rev-parse", "HEAD:tracked"]);
    for (commit, word) in [
        (&first, "descendant"),
        (&f.commit(&second, "third"), "ancestor"),
        (&f.commit(&first, "another"), "unrelated"),
        (&"0123456789".repeat(4), "unknown"),
        (&blob, "unknown"),
    ] {
        let (said, specs) = f.against(commit);
        assert_eq!(said, word);
        assert_eq!(specs.as_array().map(Vec::len), Some(3), "{word}");
    }
    let root = f.root.to_str().unwrap();
    for wrong in ["main", &first[..12], &first.to_uppercase()] {
        let out = f.cli(&["project", "specs", root, "--against", wrong, "--json"]);
        assert_eq!(out.status.code(), Some(3), "{wrong}: {out:?}");
    }
}

/// No spec-spine is run: this one refuses every read.
#[test]
fn an_unmoved_head_reads_no_corpus() {
    let f = Fixture::new();
    f.register();
    f.engine(LIST, "exit 4", 4);
    let head = f.git(&["rev-parse", "HEAD"]);
    let unchanged = ("same".to_string(), json!({ "absent": "unchanged" }));
    assert_eq!(f.against(&head), unchanged);
    f.write("tracked", b"changed\n");
    let dirty = ("same".to_string(), json!({ "absent": "tree-not-clean" }));
    assert_eq!(f.against(&head), dirty);
}

#[test]
fn a_shallow_clone_does_not_guess() {
    let f = Fixture::new();
    f.register();
    let first = f.git(&["rev-parse", "HEAD"]);
    let second = f.commit(&f.commit(&first, "between"), "second");
    f.git(&["update-ref", "refs/heads/main", &second]);
    assert_eq!(f.against(&first).0, "descendant");
    // As a clone of depth 1 holds the head: its parents are not looked for.
    std::fs::write(f.root.join(".git/shallow"), format!("{second}\n")).unwrap();
    assert_eq!(f.against(&first).0, "unknown");
}

#[test]
fn another_branch_answers_its_head() {
    let f = Fixture::new();
    f.register();
    let tree = f.git(&["rev-parse", "HEAD^{tree}"]);
    let commit = f.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "other"]);
    f.git(&["update-ref", "refs/heads/other", &commit]);
    f.git(&["symbolic-ref", "HEAD", "refs/heads/other"]);
    let r = f.report();
    f.assert_list(&r);
    assert_eq!(r["head"], commit);
    assert_ne!(r["head"], r["defaultHead"]);
}

#[test]
fn changed_tracked_file_in_either_index_or_worktree_is_absent() {
    for staged in [false, true] {
        let f = Fixture::new();
        f.register();
        f.write("tracked", b"changed\n");
        if staged {
            f.git(&["add", "tracked"]);
        }
        let r = f.report();
        assert_eq!(r["clean"], false);
        assert_eq!(r["specs"], json!({"absent":"tree-not-clean"}));
    }
}

#[test]
fn untracked_file_outside_corpus_is_ignored() {
    let f = Fixture::new();
    f.register();
    f.write("untracked", b"untracked");
    let r = f.report();
    f.assert_list(&r);
    assert_eq!(r["head"], r["defaultHead"]);
}

#[test]
fn listed_untracked_spec_makes_the_whole_list_absent() {
    let f = Fixture::new();
    f.register();
    f.write("specs/004-new/spec.md", b"new");
    let mut list: Value = serde_json::from_str(LIST).unwrap();
    list["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"004-new","status":"draft","implementation":"pending"}));
    f.engine(&list.to_string(), "", 0);
    let r = f.report();
    assert_eq!(r["clean"], true);
    assert_eq!(r["specs"], json!({"absent":"spec-not-at-head"}));
}

#[test]
fn no_remote_answers_null() {
    let f = Fixture::new();
    f.register();
    f.git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    f.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let r = f.report();
    f.assert_list(&r);
    assert!(r["defaultHead"].is_null());
}

#[test]
fn unregistered_path_is_refused() {
    let f = Fixture::new();
    assert_eq!(f.output().status.code(), Some(2));
}

#[test]
fn head_moved_between_reads_names_no_specs() {
    let f = Fixture::new();
    f.register();
    let tree = f.git(&["rev-parse", "HEAD^{tree}"]);
    let commit = f.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "moved"]);
    f.engine(LIST, &format!("unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE\n/usr/bin/git update-ref refs/heads/main {commit}"), 0);
    let r = f.report();
    assert_eq!(r["clean"], true);
    assert_eq!(r["specs"], json!({"absent":"head-moved"}));
}

#[test]
fn a_tree_that_is_not_clean_at_either_read_is_named_so_even_when_head_moved() {
    for (dirty, moves) in [(false, false), (true, false), (false, true)] {
        let f = Fixture::new();
        f.register();
        if dirty {
            f.write("tracked", b"dirty");
        }
        let mut during = "printf changed > tracked".to_string();
        if moves {
            let tree = f.git(&["rev-parse", "HEAD^{tree}"]);
            let commit = f.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "moved"]);
            during.push_str(&format!(
                "\nunset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE\n/usr/bin/git update-ref refs/heads/main {commit}"
            ));
        }
        f.engine(LIST, &during, 0);
        let r = f.report();
        assert_eq!(r["clean"], false);
        assert_eq!(
            r["specs"],
            json!({"absent": "tree-not-clean"}),
            "dirty first: {dirty}, HEAD moved: {moves}"
        );
    }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, path: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().into(),
                    std::fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

#[test]
fn repository_refs_index_and_product_home_keep_identical_bytes() {
    let f = Fixture::new();
    f.register();
    let before = snapshot(f.scratch.path());
    f.assert_list(&f.report());
    assert_eq!(snapshot(f.scratch.path()), before);
}

#[test]
fn failed_spec_spine_command_never_becomes_a_list_even_with_valid_json() {
    let f = Fixture::new();
    f.register();
    f.engine(LIST, "", 4);
    let out = f.output();
    assert!(matches!(out.status.code(), Some(2 | 4)), "{out:?}");
}

#[test]
fn git_failure_never_becomes_clean() {
    let f = Fixture::new();
    f.register();
    std::fs::write(f.root.join(".git/index"), b"broken index").unwrap();
    assert_eq!(f.output().status.code(), Some(4));
}

#[test]
fn default_tracking_ref_can_be_missing_while_other_origin_refs_exist() {
    let f = Fixture::new();
    f.register();
    f.git(&["update-ref", "refs/remotes/origin/other", "HEAD"]);
    f.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let r = f.report();
    f.assert_list(&r);
    assert!(r["defaultHead"].is_null());
}

#[test]
fn declared_default_branch_is_used_when_origin_head_is_not_recorded() {
    let f = Fixture::new();
    f.register();
    f.git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    f.write(
        ".statecraft/environment.json",
        &serde_json::to_vec(&json!({
            "version": 2,
            "pins": {"product":"fixture", "spec_spine":"0.23.0"},
            "project": {"landing":{"default_branch":"main"}}
        }))
        .unwrap(),
    );
    f.git(&["add", ".statecraft/environment.json"]);
    let tree = f.git(&["write-tree"]);
    let commit = f.git(&["commit-tree", &tree, "-p", "HEAD", "-m", "declaration"]);
    f.git(&["update-ref", "refs/heads/main", &commit]);
    f.git(&["update-ref", "refs/remotes/origin/main", &commit]);
    let r = f.report();
    f.assert_list(&r);
    assert_eq!(r["defaultHead"], r["head"]);
    f.git(&["update-ref", "refs/remotes/origin/other", "HEAD"]);
    f.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert!(f.report()["defaultHead"].is_null());
}
