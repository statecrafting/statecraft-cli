//! Spec 083 section 3.7: a base step that fails leaves the checkout as it
//! was. The fast-forward is two moves, and the second can be refused after
//! the first was made.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_run::base::{BaseError, step};
use std::path::Path;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_fast_forward_git_refuses_leaves_the_branch_and_the_files_as_they_were() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let origin = tmp.path().join("origin.git");
    let seed = tmp.path().join("seed");
    let checkout = tmp.path().join("checkout");
    std::fs::create_dir_all(&seed).expect("seed dir");
    git(
        tmp.path(),
        &["init", "--quiet", "--bare", "-b", "main", "origin.git"],
    );
    git(&seed, &["init", "--quiet", "-b", "main"]);
    std::fs::write(seed.join("kept.txt"), "one\n").expect("write");
    git(&seed, &["add", "kept.txt"]);
    git(&seed, &["commit", "--quiet", "-m", "one"]);
    git(
        &seed,
        &["push", "--quiet", origin.to_str().expect("utf-8"), "main"],
    );
    git(
        tmp.path(),
        &[
            "clone",
            "--quiet",
            origin.to_str().expect("utf-8"),
            "checkout",
        ],
    );
    let before = git(&checkout, &["rev-parse", "refs/heads/main"]);

    // The remote gains a file the checkout holds untracked: every condition
    // of the step holds, and Git refuses to write over the untracked file.
    std::fs::write(seed.join("arrives.txt"), "from the remote\n").expect("write");
    git(&seed, &["add", "arrives.txt"]);
    git(&seed, &["commit", "--quiet", "-m", "two"]);
    git(
        &seed,
        &["push", "--quiet", origin.to_str().expect("utf-8"), "main"],
    );
    std::fs::write(checkout.join("arrives.txt"), "the operator's own\n").expect("write");

    let failed = step(&checkout, "main").expect_err("the fast-forward is refused");
    assert!(matches!(failed, BaseError::Failed(_)), "{failed:?}");
    assert_eq!(git(&checkout, &["rev-parse", "refs/heads/main"]), before);
    assert_eq!(
        git(
            &checkout,
            &["status", "--porcelain", "--untracked-files=no"]
        ),
        ""
    );
    assert_eq!(
        std::fs::read_to_string(checkout.join("arrives.txt")).expect("read"),
        "the operator's own\n"
    );
    assert!(checkout.join("kept.txt").is_file());
}
