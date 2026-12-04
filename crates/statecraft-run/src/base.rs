//! The base step (spec 083 section 3.7, amending spec 003 section 3.2).
//!
//! The one change the loop driver makes to the operator's checkout: fetch the
//! default branch with the operator's own Git, and fast-forward a clean
//! checkout of that branch to the fetched head. It never merges, rebases,
//! stashes, resets or checks out another branch. Every other state is a
//! refusal that names its reason and leaves the checkout untouched.

use serde_json::Value;
use statecraft_environment::manifest::MANIFEST_PATH;
pub use statecraft_loop::record::BaseMove;
use std::path::Path;
use std::process::{Command, Output};

/// Why the base step did not leave the checkout at the fetched head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseError {
    /// `git fetch` failed, for any reason Git gives. Not retried.
    Fetch {
        /// Git's exit code, when it exited.
        code: Option<i32>,
        /// What Git said.
        detail: String,
    },
    /// A condition of section 3.7 rule 3 does not hold.
    Refused {
        /// `checkout-not-on-default-branch`, `checkout-dirty` or
        /// `base-diverged`.
        reason: &'static str,
        /// What was found.
        detail: String,
    },
    /// A read or the fast-forward itself failed.
    Failed(String),
}

fn git(root: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))
}

fn text(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = git(root, args)?;
    if !out.status.success() {
        return Err(format!(
            "git {} exited {:?}: {}",
            args.join(" "),
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Fetch `origin <branch>` and fast-forward the checkout to it (section 3.7
/// rules 1 to 3). Returns the branch's head before and after; equal when
/// there was nothing to do.
///
/// # Errors
///
/// [`BaseError`], with the checkout untouched.
pub fn step(root: &Path, branch: &str) -> Result<BaseMove, BaseError> {
    let fetched = git(root, &["fetch", "--quiet", "origin", branch])
        .map_err(|detail| BaseError::Fetch { code: None, detail })?;
    if !fetched.status.success() {
        return Err(BaseError::Fetch {
            code: fetched.status.code(),
            detail: String::from_utf8_lossy(&fetched.stderr).trim().to_string(),
        });
    }
    let after =
        text(root, &["rev-parse", "--verify", "FETCH_HEAD^{commit}"]).map_err(BaseError::Failed)?;
    let local = format!("refs/heads/{branch}");
    let before = text(
        root,
        &["rev-parse", "--verify", &format!("{local}^{{commit}}")],
    )
    .ok();
    if before.as_deref() == Some(after.as_str()) {
        return Ok(BaseMove {
            before: after.clone(),
            after,
        });
    }
    let refused = |reason, detail: String| Err(BaseError::Refused { reason, detail });
    let head = text(root, &["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
    if head != local {
        return refused(
            "checkout-not-on-default-branch",
            format!("HEAD is `{head}`, not `{local}`"),
        );
    }
    let changed = text(root, &["status", "--porcelain", "--untracked-files=no"])
        .map_err(BaseError::Failed)?;
    if !changed.is_empty() {
        return refused(
            "checkout-dirty",
            format!(
                "tracked files are modified or staged: {}",
                changed.replace('\n', "; ")
            ),
        );
    }
    let Some(before) = before else {
        return refused("base-diverged", format!("`{local}` does not resolve"));
    };
    let descends =
        git(root, &["merge-base", "--is-ancestor", &before, &after]).map_err(BaseError::Failed)?;
    if !descends.status.success() {
        return refused(
            "base-diverged",
            format!("the fetched head {after} does not descend from {before}"),
        );
    }
    // The fast-forward is the two plumbing moves a checkout of the new head
    // makes, ordered so a failure of either leaves the checkout as it was.
    // The branch moves first, compared against the head it was read at: when
    // that fails nothing has changed. Then the index and the tracked files
    // go from `before` to `after`; Git checks every path before it writes
    // one, and when it refuses the branch is put back.
    text(root, &["update-ref", &local, &after, &before]).map_err(BaseError::Failed)?;
    if let Err(detail) = text(root, &["read-tree", "-m", "-u", &before, &after]) {
        return Err(BaseError::Failed(
            match text(root, &["update-ref", &local, &before, &after]) {
                Ok(_) => detail,
                Err(restore) => {
                    format!("{detail}; and `{local}` could not be put back to {before}: {restore}")
                }
            },
        ));
    }
    Ok(BaseMove { before, after })
}

/// The declaration committed at `HEAD`, or `None` when that commit holds
/// none. Read at the commit the base step left, never from the working tree
/// or a candidate (section 3.2).
///
/// # Errors
///
/// `HEAD` does not resolve, or the file does not parse as JSON.
pub fn declaration_at_head(root: &Path) -> Result<Option<Value>, String> {
    let listed = text(
        root,
        &["ls-tree", "--name-only", "HEAD", "--", MANIFEST_PATH],
    )?;
    if listed.is_empty() {
        return Ok(None);
    }
    let out = git(root, &["show", &format!("HEAD:{MANIFEST_PATH}")])?;
    if !out.status.success() {
        return Err(format!("{MANIFEST_PATH} at HEAD could not be read"));
    }
    serde_json::from_slice(&out.stdout)
        .map(Some)
        .map_err(|e| format!("{MANIFEST_PATH} at HEAD does not parse as JSON: {e}"))
}
