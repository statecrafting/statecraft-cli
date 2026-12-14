//! The one place this crate's test code obtains a `git` command (spec 157
//! section 3.1).
//!
//! A run attempt's child inherits the variables that name the attempt's
//! repository to Git (spec 004 section 3 rule 3), and Git sets
//! `GIT_INDEX_FILE` for a hook. A test that runs `git init` in a temporary
//! directory with any of them inherited acts on that repository instead, so
//! the constructor removes all six before the caller adds a setting. A test
//! that means to name a repository through one of them sets it on the
//! command returned here, after the removal.
//!
//! Integration tests include this file by path; the crate's own test modules
//! include it from the library root under `#[cfg(test)]`. The workspace check
//! in `crates/statecraft-run/tests/test_git_is_hermetic.rs` refuses a `git`
//! command built anywhere else in test code.

use std::ffi::OsStr;
use std::process::Command;

/// A `git` command with the inherited repository-location variables removed.
pub fn command() -> Command {
    at("git")
}

/// The same command for a test that names the Git binary by path, so that a
/// stub earlier on `PATH` cannot answer it.
pub fn at(program: impl AsRef<OsStr>) -> Command {
    let mut git = Command::new(program);
    for name in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ] {
        git.env_remove(name);
    }
    git
}
