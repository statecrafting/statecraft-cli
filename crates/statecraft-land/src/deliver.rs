//! The Git and GitHub effects of `land open` and the read of `land record`
//! (spec 082 sections 3.9 and 3.10), and spec 087's read of the outer gate
//! and the two writes a redelivery adds: disarming and the body.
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

/// The tip of `origin`'s `branch`, read by fetching that branch (spec 130
/// sections 3.2 and 3.5): the commit the fetch brought, resolved before
/// anything else can move `FETCH_HEAD`.
///
/// # Errors
///
/// The fetch failed, or what it fetched names no commit.
pub fn fetch_tip(root: &Path, branch: &str) -> Result<String, String> {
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
    git_text(root, &["rev-parse", "--verify", "FETCH_HEAD^{commit}"])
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
    /// Still open, at this head, and whether auto-merge is requested.
    Open {
        /// The pull request's current head.
        head: String,
        /// Auto-merge is requested.
        armed: bool,
    },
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
        (Some("open"), _) => Ok(Standing::Open {
            head: value["head"]["sha"]
                .as_str()
                .filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(invalid)?
                .to_string(),
            armed: value.get("auto_merge").is_some_and(|a| !a.is_null()),
        }),
        (Some("closed"), Some(true)) => Ok(Standing::Merged(
            value["merge_commit_sha"].as_str().map(str::to_owned),
        )),
        (Some("closed"), Some(false)) => Ok(Standing::Closed),
        _ => Err(invalid()),
    }
}

/// What the outer gate said of a delivered head (spec 087 section 3.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// The review has not ended: nothing is recorded.
    Pending,
    /// The review ended.
    Ended {
        /// Its outcome word, as spec 062 reads it.
        review: String,
        /// The counting check run's identity, where one counted.
        check_run: Option<u64>,
        /// The record's findings, as listed.
        findings: Option<Value>,
        /// Each required check that ended other than in success: its name and
        /// its conclusion.
        failed: Vec<(String, String)>,
        /// A run waits on the review-exception Environment for this head.
        exception_waiting: bool,
    },
}

/// Read the outer gate for `head` of pull request `number`: the review as
/// `review status` reads it, then the head's required checks as `land arm`
/// reads them, then whether a run for the head waits on the exception. No
/// log is read and nothing is written.
///
/// # Errors
///
/// A read failed or answered something else.
pub fn outer_gate(
    directory: &Path,
    repo: &str,
    number: u64,
    head: &str,
) -> Result<Gate, HostError> {
    use statecraft_home::review_status::{self, Error, Outcome, Request};
    let status = review_status::status(
        &GhHost::default(),
        Request {
            pull_request: number,
            head: Some(head),
            repository: Some(repo),
            directory,
        },
    )
    .map_err(|e| match e {
        Error::Read(e) => e,
        Error::Usage(why) => HostError::Unreachable(why.into()),
    })?;
    match status.outcome {
        Outcome::Pending => return Ok(Gate::Pending),
        Outcome::Stale => {
            return Err(HostError::Unreachable(
                "the pull request's head moved during the read".into(),
            ));
        }
        _ => {}
    }
    let remote = crate::action::Remote::new();
    let failed = crate::arm::read_checks(&remote, repo, number, head, false)?
        .failed
        .into_iter()
        .map(|f| name_and_conclusion(&f))
        .collect();
    let heads = std::collections::BTreeSet::from([head]);
    let exception_waiting = crate::runs::waiting(&remote, repo, &heads)?
        .iter()
        .any(|r| r.head_sha == head);
    Ok(Gate::Ended {
        review: status.outcome.word(),
        check_run: status.check_run.map(|c| c.id),
        findings: status.record.and_then(|r| r.get("findings").cloned()),
        failed,
        exception_waiting,
    })
}

/// Disable auto-merge on pull request `number` (spec 087 section 3.5), as
/// `land push` does.
///
/// # Errors
///
/// `gh` failed.
pub fn disarm(repo: &str, number: u64) -> Result<(), String> {
    crate::action::Remote::new()
        .merge(repo, number, &["--disable-auto"])
        .map_err(|e| e.reason())
}

/// Replace the body of pull request `number`; its title is not sent.
///
/// # Errors
///
/// `gh` failed.
pub fn edit_body(repo: &str, number: u64, body: &str) -> Result<(), String> {
    let output = Command::new(GhHost::default().program)
        .args([
            "api",
            "-X",
            "PATCH",
            &format!("repos/{repo}/pulls/{number}"),
        ])
        .args(["-f", &format!("body={body}")])
        .output()
        .map_err(|_| "could not execute gh".to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(classify_gh_failure(&String::from_utf8_lossy(&output.stderr)).reason())
    }
}

/// A failed check as `land arm` reads it is `<name>: <conclusion>`. The
/// conclusion is one word of GitHub's and holds no separator, while a check's
/// name may, so the pair is split at the last separator.
fn name_and_conclusion(failed: &str) -> (String, String) {
    match failed.rsplit_once(": ") {
        Some((name, conclusion)) => (name.to_string(), conclusion.to_string()),
        None => (failed.to_string(), String::new()),
    }
}

#[cfg(test)]
mod name_and_conclusion_tests {
    use super::name_and_conclusion;

    #[test]
    fn a_check_name_holding_the_separator_keeps_its_whole_name() {
        assert_eq!(
            name_and_conclusion("build: linux: FAILURE"),
            ("build: linux".to_string(), "FAILURE".to_string())
        );
        assert_eq!(
            name_and_conclusion("code: TIMED_OUT"),
            ("code".to_string(), "TIMED_OUT".to_string())
        );
        assert_eq!(
            name_and_conclusion("unnamed"),
            ("unnamed".to_string(), String::new())
        );
    }
}
