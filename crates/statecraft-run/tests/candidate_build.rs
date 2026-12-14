//! Spec 084 sections 3.3 to 3.5: the candidate is one unsigned commit on the
//! attempt's base, made with a fixed identity, no hook and no configuration,
//! named by a reference that is created once; an unchanged tree is `empty`
//! and gets neither.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_run::candidate::{self, Record, State};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn git(at: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .current_dir(at)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn resolves(at: &Path, name: &str) -> bool {
    hermetic_git::command()
        .args(["rev-parse", "--verify", "--quiet", name])
        .current_dir(at)
        .output()
        .unwrap()
        .status
        .success()
}

/// A repository whose base commit tracks `kept.txt`, `gone.txt` and
/// `tool.sh`. Returns it and the base commit.
fn repository() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let t = dir.path();
    git(t, &["init", "--quiet"]);
    git(t, &["config", "user.name", "operator"]);
    git(t, &["config", "user.email", "operator@example.com"]);
    for (name, text) in [
        ("kept.txt", "base"),
        ("gone.txt", "base"),
        ("tool.sh", "#!/bin/sh\n"),
    ] {
        std::fs::write(t.join(name), text).unwrap();
    }
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "base"]);
    let base = git(t, &["rev-parse", "HEAD"]);
    (dir, base)
}

type Files = BTreeMap<PathBuf, (u32, Vec<u8>)>;

/// A workspace read: `kept.txt` modified, `gone.txt` deleted, a new file in
/// a new directory, an executable and a link.
fn changed() -> Files {
    BTreeMap::from([
        (PathBuf::from("kept.txt"), (0o100644, b"changed".to_vec())),
        (
            PathBuf::from("tool.sh"),
            (0o100755, b"#!/bin/sh\n".to_vec()),
        ),
        (PathBuf::from("new/added.txt"), (0o100644, b"new".to_vec())),
        (PathBuf::from("link"), (0o120000, b"kept.txt".to_vec())),
    ])
}

fn build(target: &Path, base: &str, run: &str, attempt: u32, files: &Files) -> Record {
    candidate::build(target, base, run, attempt, files, &BTreeMap::new())
}

#[test]
fn one_unsigned_commit_on_the_base_with_the_fixed_identity_dates_and_message() {
    let (dir, base) = repository();
    let t = dir.path();
    let record = build(t, &base, "107-x", 1, &changed());
    assert_eq!(record.state, State::Committed, "{record:?}");
    let commit = record.commit.clone().unwrap();
    assert_eq!(record.parent, base);
    assert_eq!(
        record.reference.as_deref(),
        Some("refs/statecraft/candidates/107-x/1")
    );
    assert_eq!(
        git(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        commit
    );
    assert_eq!((record.entries, record.bytes), (Some(4), Some(28)));

    let when = git(t, &["show", "-s", "--format=%ct", &base]);
    let tree = record.tree.clone().unwrap();
    assert_eq!(
        git(t, &["cat-file", "commit", &commit]),
        format!(
            "tree {tree}\nparent {base}\n\
             author statecraft <candidate@statecraft.invalid> {when} +0000\n\
             committer statecraft <candidate@statecraft.invalid> {when} +0000\n\n\
             statecraft candidate 107-x attempt 1"
        ),
        "one parent, the fixed identity, the base's date, no signature and no other header"
    );
    assert_eq!(
        git(t, &["ls-tree", "-r", &commit])
            .lines()
            .map(|l| {
                let (meta, path) = l.split_once('\t').unwrap();
                format!("{} {path}", meta.split(' ').next().unwrap())
            })
            .collect::<Vec<_>>(),
        [
            "100644 kept.txt",
            "120000 link",
            "100644 new/added.txt",
            "100755 tool.sh"
        ],
        "the tree is exactly what was read: the deleted path is gone"
    );
    assert_eq!(
        git(t, &["cat-file", "blob", &format!("{commit}:kept.txt")]),
        "changed"
    );
    assert_eq!(
        git(t, &["cat-file", "blob", &format!("{commit}:link")]),
        "kept.txt"
    );
    // The build's own reference is gone, and no branch moved.
    assert!(!resolves(t, "refs/statecraft/building/107-x/1"));
    assert_eq!(git(t, &["rev-parse", "HEAD"]), base);
}

/// I-1: the identity is a function of the base, the bytes, the run and the
/// attempt. A hook, a signing configuration, a configured identity and a
/// commit somebody else made change none of it.
#[test]
fn the_same_base_bytes_run_and_attempt_are_the_same_commit_whatever_is_configured() {
    let (dir, base) = repository();
    let t = dir.path();
    let first = build(t, &base, "107-x", 1, &changed());
    let commit = first.commit.clone().unwrap();

    // A second repository with the same base, configured to sign, to run
    // hooks that fail, and holding a session's own commit on its branch.
    let other = tempfile::tempdir().unwrap();
    let o = other.path();
    git(o, &["clone", "--quiet", &t.display().to_string(), "."]);
    let hooks = o.join("hooks");
    std::fs::create_dir(&hooks).unwrap();
    for hook in [
        "pre-commit",
        "commit-msg",
        "post-commit",
        "reference-transaction",
    ] {
        let path = hooks.join(hook);
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho ran > '{}'\nexit 1\n",
                o.join("hook-ran").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    }
    for (key, value) in [
        ("core.hooksPath", hooks.to_str().unwrap()),
        ("commit.gpgsign", "true"),
        ("gpg.format", "ssh"),
        ("user.signingkey", "/nonexistent/key"),
        ("user.name", "session"),
        ("user.email", "session@example.com"),
        ("core.autocrlf", "true"),
    ] {
        git(o, &["config", key, value]);
    }
    std::fs::write(o.join("kept.txt"), "session's own").unwrap();
    git(
        o,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-am",
            "session",
        ],
    );
    git(
        o,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "branch",
            "statecraft/107-x/work",
        ],
    );

    let second = build(o, &base, "107-x", 1, &changed());
    assert_eq!(
        second.commit.as_deref(),
        Some(commit.as_str()),
        "{second:?}"
    );
    assert!(!o.join("hook-ran").exists(), "no hook runs");
    assert!(!git(o, &["cat-file", "commit", &commit]).contains("gpgsig"));

    // Built again where it already is: the same commit, the reference left.
    let again = build(t, &base, "107-x", 1, &changed());
    assert_eq!(again, first);

    // Another attempt, another run or another byte is another commit.
    let mut other_bytes = changed();
    other_bytes.insert(PathBuf::from("kept.txt"), (0o100644, b"changed!".to_vec()));
    for different in [
        build(t, &base, "107-x", 2, &changed()),
        build(t, &base, "108-y", 1, &changed()),
        build(t, &base, "109-z", 1, &other_bytes),
    ] {
        assert_eq!(different.state, State::Committed);
        assert_ne!(different.commit.as_deref(), Some(commit.as_str()));
    }
    // Each attempt has its own reference, and the first is where it was.
    assert_eq!(
        git(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        commit
    );
    assert!(resolves(t, "refs/statecraft/candidates/107-x/2"));
}

#[test]
fn a_tree_equal_to_the_bases_is_empty_and_gets_no_commit_and_no_reference() {
    let (dir, base) = repository();
    let t = dir.path();
    let unchanged: Files = BTreeMap::from([
        (PathBuf::from("kept.txt"), (0o100644, b"base".to_vec())),
        (PathBuf::from("gone.txt"), (0o100644, b"base".to_vec())),
        (
            PathBuf::from("tool.sh"),
            (0o100644, b"#!/bin/sh\n".to_vec()),
        ),
    ]);
    let record = build(t, &base, "107-x", 1, &unchanged);
    assert_eq!(record.state, State::Empty, "{record:?}");
    assert_eq!(
        (&record.commit, &record.tree, &record.reference),
        (&None, &None, &None)
    );
    assert_eq!(record.detail, None);
    assert_eq!(record.parent, base);
    assert!(!resolves(t, "refs/statecraft/candidates/107-x/1"));
    assert!(!resolves(t, "refs/statecraft/building/107-x/1"));
    assert_eq!(serde_json::to_value(&record).unwrap()["state"], "empty");
}

/// Section 3.4: the reference is created once and never moved. One that
/// holds another commit ends the build `not-built`.
#[test]
fn a_reference_that_holds_another_commit_is_not_moved() {
    let (dir, base) = repository();
    let t = dir.path();
    git(
        t,
        &["update-ref", "refs/statecraft/candidates/107-x/1", &base],
    );
    let record = build(t, &base, "107-x", 1, &changed());
    assert_eq!(record.state, State::NotBuilt, "{record:?}");
    assert_eq!(record.commit, None);
    let detail = record.detail.unwrap();
    assert!(detail.contains("already holds"), "{detail}");
    assert_eq!(
        git(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        base
    );
    assert!(!resolves(t, "refs/statecraft/building/107-x/1"));
}

#[test]
fn a_base_that_does_not_resolve_is_not_built() {
    let (dir, _) = repository();
    let record = build(dir.path(), &"0".repeat(40), "107-x", 1, &changed());
    assert_eq!(record.state, State::NotBuilt, "{record:?}");
    assert_eq!(record.parent, "0".repeat(40));
}

/// Section 3.2: a base entry that is another repository's commit is listed
/// apart from the tracked paths and carried into the tree unchanged.
#[test]
fn a_submodule_entry_of_the_base_is_carried_over_unchanged() {
    let (dir, first) = repository();
    let t = dir.path();
    git(
        t,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{first},vendored"),
        ],
    );
    git(t, &["commit", "--quiet", "-m", "with a submodule entry"]);
    let base = git(t, &["rev-parse", "HEAD"]);

    let tree = candidate::base_tree(t, &base).unwrap();
    assert_eq!(
        tree.paths
            .iter()
            .map(|p| p.to_str().unwrap())
            .collect::<Vec<_>>(),
        ["gone.txt", "kept.txt", "tool.sh"]
    );
    assert_eq!(
        tree.gitlinks,
        BTreeMap::from([(PathBuf::from("vendored"), first.clone())])
    );

    let record = candidate::build(t, &base, "107-x", 1, &changed(), &tree.gitlinks);
    assert_eq!(record.state, State::Committed, "{record:?}");
    let listed = git(
        t,
        &["ls-tree", record.commit.as_deref().unwrap(), "vendored"],
    );
    assert_eq!(listed, format!("160000 commit {first}\tvendored"));
}

#[test]
fn a_path_git_would_quote_is_written_as_it_is_named() {
    let (dir, base) = repository();
    let t = dir.path();
    let mut files = changed();
    files.insert(
        PathBuf::from("\"quoted\" name.txt"),
        (0o100644, b"q".to_vec()),
    );
    files.insert(PathBuf::from("line\nbreak.txt"), (0o100644, b"n".to_vec()));
    let record = build(t, &base, "107-x", 1, &files);
    assert_eq!(record.state, State::Committed, "{record:?}");
    let commit = record.commit.unwrap();
    let names = git(t, &["ls-tree", "-r", "-z", "--name-only", &commit]);
    let names: Vec<&str> = names.split('\0').filter(|n| !n.is_empty()).collect();
    assert!(names.contains(&"\"quoted\" name.txt"), "{names:?}");
    assert!(names.contains(&"line\nbreak.txt"), "{names:?}");
}

/// Section 3.4: a run's candidate references, and a building reference a
/// build left, are deleted when that run's workspace is released, and no
/// other run's are. A new run with the same id then builds attempt 1 again
/// and ends `committed`, where before the release it ended `not-built`.
#[test]
fn releasing_a_workspace_prunes_that_runs_references_and_no_other_runs() {
    use statecraft_run::workspace;
    let (dir, base) = repository();
    let t = dir.path();
    let released = workspace::prepare(t, "107-x", "HEAD").unwrap();
    for (run, attempt) in [("107-x", 1), ("107-x", 2), ("107-xy", 1), ("108-y", 1)] {
        assert_eq!(
            build(t, &base, run, attempt, &changed()).state,
            State::Committed
        );
    }
    git(
        t,
        &["update-ref", "refs/statecraft/building/107-x/3", &base],
    );
    git(
        t,
        &["update-ref", "refs/statecraft/building/108-y/1", &base],
    );
    let mut later = changed();
    later.insert(PathBuf::from("kept.txt"), (0o100644, b"later".to_vec()));
    let refused = build(t, &base, "107-x", 1, &later);
    assert_eq!(refused.state, State::NotBuilt, "{refused:?}");

    workspace::release(t, &released).unwrap();
    assert!(!released.path.exists());
    for gone in [
        "refs/statecraft/candidates/107-x/1",
        "refs/statecraft/candidates/107-x/2",
        "refs/statecraft/building/107-x/3",
    ] {
        assert!(!resolves(t, gone), "{gone} survived the release");
    }
    for kept in [
        "refs/statecraft/candidates/107-xy/1",
        "refs/statecraft/candidates/108-y/1",
        "refs/statecraft/building/108-y/1",
    ] {
        assert!(resolves(t, kept), "{kept} was deleted with another run");
    }

    let again = build(t, &base, "107-x", 1, &later);
    assert_eq!(again.state, State::Committed, "{again:?}");
    assert_eq!(
        git(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        again.commit.unwrap()
    );
}

/// A reference that cannot be deleted is not swallowed: the release fails
/// naming it, and pruning again once the obstacle is gone deletes it.
#[test]
fn a_reference_the_release_cannot_delete_fails_the_release_naming_it() {
    use statecraft_run::workspace;
    let (dir, base) = repository();
    let t = dir.path();
    let released = workspace::prepare(t, "107-x", "HEAD").unwrap();
    assert_eq!(
        build(t, &base, "107-x", 1, &changed()).state,
        State::Committed
    );
    let lock = t.join(".git/refs/statecraft/candidates/107-x/1.lock");
    std::fs::write(&lock, "").unwrap();

    let error = workspace::release(t, &released).unwrap_err().to_string();
    assert!(
        error.contains("refs/statecraft/candidates/107-x/1"),
        "{error}"
    );
    assert!(resolves(t, "refs/statecraft/candidates/107-x/1"));

    std::fs::remove_file(&lock).unwrap();
    workspace::prune_references(t, "107-x").unwrap();
    assert!(!resolves(t, "refs/statecraft/candidates/107-x/1"));
}
