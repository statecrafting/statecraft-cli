//! Isolated workspaces: a git worktree the operator's checkout never notices.
//!
//! Spec 003 section 3.2. A run prepares an isolated git worktree under
//! `.statecraft/state/`, branched from a base revision **resolved to a commit at
//! run start and recorded**. The operator's checkout is never edited, and no
//! session, check or commit runs in it.
//!
//! Preparation is idempotent by identity: a run has exactly one workspace, and
//! re-preparing an existing one is a no-op that reports the existing path. Two
//! runs never share a workspace, which is also how section 3.7 gets its lock:
//! the workspace IS the lock.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where workspaces live inside a target.
pub const WORKSPACES_DIR: &str = ".statecraft/state/workspaces";

/// A prepared workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// The run this belongs to. One run, one workspace.
    pub run_id: String,
    /// Absolute path of the worktree.
    pub path: PathBuf,
    /// The base revision, resolved to a commit at preparation time.
    ///
    /// Recorded rather than re-resolved: a branch name evaluated twice can name
    /// two commits, and section 3.8 makes a base that moved an `interrupted`
    /// outcome, which is only detectable against a recorded commit.
    pub base_commit: String,
    /// The branch created for the worktree.
    pub branch: String,
    /// Legacy private branch moved under the admission lock, when necessary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrated_from: Option<String>,
}

/// Why preparation did not happen.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    /// The path a workspace would occupy holds something else.
    ///
    /// Refused, naming the path. **No deletion, no reuse.** Reusing it would
    /// silently adopt somebody's directory; deleting it would destroy it.
    #[error("{path} exists and is not a workspace this run prepared; refusing, and leaving it")]
    Occupied {
        /// The contested path.
        path: String,
    },
    /// The base revision does not resolve in the target.
    #[error("base revision `{revision}` does not resolve in {target}")]
    UnresolvableBase {
        /// What was asked for.
        revision: String,
        /// The target.
        target: String,
    },
    /// A git invocation failed.
    #[error("git {args} failed in {dir}: {detail}")]
    Git {
        /// The arguments.
        args: String,
        /// Where it ran.
        dir: String,
        /// What git said.
        detail: String,
    },
    /// A filesystem operation failed.
    #[error("i/o at {path}: {source}")]
    Io {
        /// The path.
        path: String,
        /// The underlying error.
        source: std::io::Error,
    },
}

fn git(dir: &Path, args: &[&str]) -> Result<String, WorkspaceError> {
    let out = crate::trusted_git::output(dir, args)?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Resolve a revision to a commit in the target.
pub fn resolve_base(target: &Path, revision: &str) -> Result<String, WorkspaceError> {
    git(
        target,
        &["rev-parse", "--verify", &format!("{revision}^{{commit}}")],
    )
    .map_err(|_| WorkspaceError::UnresolvableBase {
        revision: revision.to_string(),
        target: target.display().to_string(),
    })
}

/// The path a run's workspace occupies.
pub fn workspace_path(target: &Path, run_id: &str) -> PathBuf {
    statecraft_environment::claimant::resolve(target, WORKSPACES_DIR).join(run_id)
}

/// Prepare a run's workspace, or report the existing one unchanged.
///
/// Idempotent by identity: called twice for the same run it prepares once and
/// then reports. Called for a different run it produces a different path, so
/// two runs cannot share one.
pub fn prepare(
    target: &Path,
    run_id: &str,
    base_revision: &str,
) -> Result<Workspace, WorkspaceError> {
    let base_commit = resolve_base(target, base_revision)?;
    let path = workspace_path(target, run_id);
    let branch = format!("statecraft/{run_id}/work");

    if path.exists() {
        // Ours, and already prepared? Then this is the no-op the spec requires.
        // Anything else at this path is refused rather than adopted.
        let is_worktree = path.join(".git").exists();
        if !is_worktree {
            return Err(WorkspaceError::Occupied {
                path: path.display().to_string(),
            });
        }
        let old = format!("statecraft/run/{run_id}");
        let mut migrated_from = None;
        // Migrate only a workspace still on the old name. An unreadable new
        // branch with no old one is reported by the read below, not renamed.
        if crate::trusted_git::private_reference(target, &format!("refs/heads/{branch}")).is_err()
            && crate::trusted_git::private_reference(target, &format!("refs/heads/{old}")).is_ok()
        {
            git(target, &["branch", "-m", &old, &branch])?;
            migrated_from = Some(old);
        }
        let head = crate::trusted_git::private_reference(target, &format!("refs/heads/{branch}"))?;
        return Ok(Workspace {
            run_id: run_id.to_string(),
            path,
            // The base recorded is the one this workspace actually sits on, not
            // the one just re-resolved: re-resolving could disagree, and the
            // workspace is the fact.
            base_commit: head,
            branch,
            migrated_from,
        });
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| WorkspaceError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }

    git(
        target,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            &branch,
            &path.to_string_lossy(),
            &base_commit,
        ],
    )?;

    Ok(Workspace {
        run_id: run_id.to_string(),
        path,
        base_commit,
        branch,
        migrated_from: None,
    })
}

/// The head of a run's private branch, when it reads.
pub fn branch_head(target: &Path, run_id: &str) -> Option<String> {
    crate::trusted_git::private_reference(target, &format!("refs/heads/statecraft/{run_id}/work"))
        .ok()
}

/// Prepare a run's workspace afresh at `base_commit` (spec 093 section 3.2).
///
/// An existing worktree at the run's path is removed with its tree, and the
/// private branch is set to `base_commit` whatever it held. A path that is
/// not a worktree is refused, naming it, and left. Deletes no reference.
pub fn reprepare(
    target: &Path,
    run_id: &str,
    base_commit: &str,
) -> Result<Workspace, WorkspaceError> {
    let path = workspace_path(target, run_id);
    let branch = format!("statecraft/{run_id}/work");
    if path.symlink_metadata().is_ok() {
        if !path.join(".git").exists() {
            return Err(WorkspaceError::Occupied {
                path: path.display().to_string(),
            });
        }
        git(
            target,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        )?;
    } else {
        // A directory removed by hand may still be registered, which keeps
        // its branch from being set. Removing the registration of a missing
        // worktree touches no file; a path Git does not know is an error
        // that changes nothing, and the add below reports what remains.
        let _ = git(
            target,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        );
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| WorkspaceError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    // `-B` sets a branch that survived its worktree.
    git(
        target,
        &[
            "worktree",
            "add",
            "--quiet",
            "--force",
            "-B",
            &branch,
            &path.to_string_lossy(),
            base_commit,
        ],
    )?;
    Ok(Workspace {
        run_id: run_id.to_string(),
        path,
        base_commit: base_commit.to_string(),
        branch,
        migrated_from: None,
    })
}

/// Whether the target's base revision still points where the workspace expects.
///
/// Section 3.8: a base revision that moves during an attempt makes the outcome
/// `interrupted`. This is the observation that decides it.
pub fn base_moved(target: &Path, workspace: &Workspace, base_revision: &str) -> bool {
    match resolve_base(target, base_revision) {
        Ok(now) => now != workspace.base_commit,
        // A base that no longer resolves has certainly moved.
        Err(_) => true,
    }
}

/// Remove a run's worktree. Used when a run ends; never during one.
///
/// Spec 084 section 3.4: the run's candidate references, and any building
/// reference a build left, share the workspace's life, so they are deleted
/// once the worktree is gone. A worktree that could not be removed keeps
/// them. A reference that could not be deleted fails the release, as any
/// other step of it does, naming the reference; the worktree is then already
/// gone, and [`prune_references`] can be called again on its own.
pub fn release(target: &Path, workspace: &Workspace) -> Result<(), WorkspaceError> {
    git(
        target,
        &[
            "worktree",
            "remove",
            "--force",
            &workspace.path.to_string_lossy(),
        ],
    )?;
    prune_references(target, &workspace.run_id)
}

/// Delete the private branch of a run whose workspace is gone. Only a run
/// with no attempt is given up like this (spec 154 section 3.3).
pub fn delete_branch(target: &Path, workspace: &Workspace) -> Result<(), WorkspaceError> {
    git(target, &["branch", "-D", &workspace.branch]).map(|_| ())
}

/// Delete `refs/statecraft/candidates/<run-id>/*` and
/// `refs/statecraft/building/<run-id>/*` with the trusted Git, and no other
/// run's. Each is deleted only if it still holds what was listed. Every
/// reference is attempted; those that could not be deleted are named in the
/// error.
pub fn prune_references(target: &Path, run_id: &str) -> Result<(), WorkspaceError> {
    let prefixes = [
        format!("refs/statecraft/candidates/{run_id}/"),
        format!("refs/statecraft/building/{run_id}/"),
    ];
    let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
    let patterns: Vec<String> = prefixes
        .iter()
        .map(|p| p.trim_end_matches('/').to_string())
        .collect();
    args.extend(patterns.iter().map(String::as_str));
    let listed = git(target, &args)?;
    let mut failed = Vec::new();
    for line in listed.lines() {
        let Some((object, name)) = line.split_once(' ') else {
            continue;
        };
        // The pattern matches by prefix up to a slash; a run id with a glob
        // character must still never reach another run's references.
        if !prefixes.iter().any(|p| name.starts_with(p.as_str())) {
            continue;
        }
        if let Err(e) = crate::trusted_git::output(target, &["update-ref", "-d", name, object]) {
            failed.push(format!("{name} ({e})"));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(WorkspaceError::Git {
            args: "update-ref -d".into(),
            dir: target.display().to_string(),
            detail: format!(
                "run {run_id}'s references could not all be deleted: {}",
                failed.join("; ")
            ),
        })
    }
}
