//! The Git and GitHub effects of `land open` and the read of `land record`
//! (spec 082 sections 3.9 and 3.10).
//!
//! Each runs in the operator's own process with the operator's own `git` and
//! `gh`, outside every confinement, and stores no credential. What is decided
//! and recorded about them is the command surface's: this module performs one
//! effect or one read and answers what happened.

use crate::action::{declared_policy, git, git_text};
use crate::policy::Policy;
use serde_json::Value;
use statecraft_home::setup::{GhHost, Host, HostError, classify_gh_failure};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The landing policy and the signing requirement of the declaration
/// committed at `revision`, never at a later head (constitution VII).
///
/// # Errors
///
/// A declaration that cannot be read or is malformed.
pub fn policy_at(root: &Path, revision: &str) -> Result<(Policy, bool), String> {
    let output = git(
        root,
        &["show", &format!("{revision}:.statecraft/environment.json")],
    )?;
    if !output.status.success() {
        return Err(
            "cannot read the declaration committed at the run's base: landing.default_branch \
             unavailable"
                .into(),
        );
    }
    let manifest = statecraft_environment::manifest::Manifest::parse(&output.stdout)
        .map_err(|_| "malformed landing declaration".to_owned())?;
    declared_policy(&manifest)
}

/// Whether `base` is an ancestor of `origin`'s `branch`, read by fetching
/// that branch.
///
/// # Errors
///
/// The fetch or the comparison failed.
pub fn base_on(root: &Path, base: &str, branch: &str) -> Result<bool, String> {
    let fetched = git(
        root,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "origin",
            &format!("refs/heads/{branch}"),
        ],
    )?;
    if !fetched.status.success() {
        return Err(format!("git fetch of origin's {branch} failed"));
    }
    let output = git(root, &["merge-base", "--is-ancestor", base, "FETCH_HEAD"])?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err("git merge-base failed".into()),
    }
}

/// Why a commit was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitError {
    /// Signing was required and no signature could be made.
    Unsigned(String),
    /// Anything else.
    Failed(String),
}

/// One commit of `tree` on `parent`, with the operator's identity, signed
/// when `signed`. Answers the commit's identity.
///
/// # Errors
///
/// [`CommitError`].
pub fn commit(
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    signed: bool,
) -> Result<String, CommitError> {
    let mut args = vec!["commit-tree", tree, "-p", parent];
    if signed {
        args.push("-S");
    }
    let failed = |e: String| CommitError::Failed(e);
    let mut child = Command::new("git")
        .args(&args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed("could not execute git".into()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(message.as_bytes())
            .map_err(|e| failed(e.to_string()))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| failed(e.to_string()))?;
    if !output.status.success() {
        return Err(if signed {
            CommitError::Unsigned("git commit-tree could not sign the commit".into())
        } else {
            failed("git commit-tree failed".into())
        });
    }
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if signed {
        let object = git(root, &["cat-file", "commit", &commit]).map_err(failed)?;
        let header = object
            .stdout
            .split(|b| *b == b'\n')
            .take_while(|l| !l.is_empty());
        if !header.into_iter().any(|l| l.starts_with(b"gpgsig")) {
            return Err(CommitError::Unsigned(
                "the commit carries no signature".into(),
            ));
        }
    }
    Ok(commit)
}

/// The tree a commit names.
///
/// # Errors
///
/// The commit does not resolve.
pub fn tree_of(root: &Path, commit: &str) -> Result<String, String> {
    git_text(root, &["rev-parse", &format!("{commit}^{{tree}}")])
}

/// The head of `origin`'s `branch`, or `None` when it has no such branch.
///
/// # Errors
///
/// `origin` could not be read.
pub fn remote_head(root: &Path, branch: &str) -> Result<Option<String>, String> {
    let listed = git_text(
        root,
        &["ls-remote", "origin", &format!("refs/heads/{branch}")],
    )?;
    Ok(listed.split_whitespace().next().map(str::to_owned))
}

/// Push `commit` to `origin` as `branch`, without force.
///
/// # Errors
///
/// The push failed.
pub fn push(root: &Path, commit: &str, branch: &str) -> Result<(), String> {
    let output = git(
        root,
        &["push", "origin", &format!("{commit}:refs/heads/{branch}")],
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err("git push failed".into())
    }
}

/// A pull request as GitHub answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Its number.
    pub number: u64,
    /// Its URL.
    pub url: String,
}

fn pull_request(value: &Value) -> Option<PullRequest> {
    Some(PullRequest {
        number: value["number"].as_u64().filter(|n| *n > 0)?,
        url: value["html_url"].as_str()?.to_string(),
    })
}

fn malformed() -> String {
    "invalid pull request response".into()
}

/// The open pull request whose head is `branch` of `repo`, if there is one.
///
/// # Errors
///
/// `gh` failed or answered something else.
pub fn open_for(repo: &str, branch: &str) -> Result<Option<PullRequest>, String> {
    let owner = repo.split('/').next().unwrap_or_default();
    let listed = GhHost::default()
        .get(&format!(
            "repos/{repo}/pulls?state=open&head={owner}:{branch}"
        ))
        .map_err(|e| e.reason())?;
    let rows = listed.as_array().ok_or_else(malformed)?;
    match rows.first() {
        None => Ok(None),
        Some(row) => pull_request(row).map(Some).ok_or_else(malformed),
    }
}

/// Open a pull request of `branch` against `base`, not as a draft.
///
/// # Errors
///
/// `gh` failed or answered something else.
pub fn create(
    repo: &str,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
) -> Result<PullRequest, String> {
    let output = Command::new(GhHost::default().program)
        .args(["api", "-X", "POST", &format!("repos/{repo}/pulls")])
        .args(["-f", &format!("title={title}")])
        .args(["-f", &format!("head={branch}")])
        .args(["-f", &format!("base={base}")])
        .args(["-f", &format!("body={body}")])
        .output()
        .map_err(|_| "could not execute gh".to_string())?;
    if !output.status.success() {
        return Err(classify_gh_failure(&String::from_utf8_lossy(&output.stderr)).reason());
    }
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|_| malformed())?;
    pull_request(&value).ok_or_else(malformed)
}

/// How a pull request stands, as GitHub answers a read of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Still open.
    Open,
    /// Merged, with the merge commit GitHub reports.
    Merged(Option<String>),
    /// Closed unmerged.
    Closed,
}

/// Read pull request `number` of `repo`.
///
/// # Errors
///
/// `gh` failed or answered something else.
pub fn read(repo: &str, number: u64) -> Result<Standing, HostError> {
    let value = GhHost::default().get(&format!("repos/{repo}/pulls/{number}"))?;
    let invalid = || HostError::Unreachable(malformed());
    match (value["state"].as_str(), value["merged"].as_bool()) {
        (Some("open"), _) => Ok(Standing::Open),
        (Some("closed"), Some(true)) => Ok(Standing::Merged(
            value["merge_commit_sha"].as_str().map(str::to_owned),
        )),
        (Some("closed"), Some(false)) => Ok(Standing::Closed),
        _ => Err(invalid()),
    }
}
