//! `spec ratify` (spec 130 sections 3.1 to 3.4 and 3.8).
//!
//! The verb records which bytes of a draft the owner ratified: the SHA-256
//! of `specs/<spec-id>/spec.md` at a commit of the default branch. It reads
//! the file from the object database, never from a working tree, appends one
//! `ratification` record to the repository's run record under the repository
//! lock, and writes nothing else. The record and its fold are
//! `statecraft_run::ratification`'s; the fetch is `statecraft_land`'s, with
//! the operator's own `git`.
//!
//! The verb ratifies nothing (section 3.9, I-1): the spec becomes `approved`
//! only when the pull request `land ratify` opens merges under the owner's
//! review-exception approval.

use crate::application::{Context, Response, Usage, failed, registered};
use crate::decision::{now, refused};
use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use serde_json::{Value, json};
use statecraft_land::deliver;
use statecraft_run::ratification::{self, Act, Ratification};
use statecraft_run::record::Chain;
use std::path::Path;

/// `spec ratify`'s usage line.
pub const USAGE: &str = "usage: spec ratify <path> <spec-id> --head <commit> \
     [--expect-digest <sha256>] <operator> <reason...>";

/// What `spec ratify` was given, as typed.
pub struct Operands<'a> {
    /// The target path.
    pub path: &'a Path,
    /// The spec id.
    pub spec_id: Option<&'a str>,
    /// `--head`.
    pub head: Option<&'a str>,
    /// `--expect-digest`.
    pub expect_digest: Option<&'a str>,
    /// Who ratifies, as supplied.
    pub operator: Option<&'a str>,
    /// Why.
    pub reason: &'a str,
}

/// `inside-run-attempt` when this process runs inside a run attempt (spec
/// 130 section 3.8, spec 063 section 3.9): the attempt binding is present,
/// even empty. Read before any other read or write, for both ratify verbs.
#[must_use]
pub fn inside_run_attempt(verb: &str) -> Option<Response> {
    ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
        .then(|| {
            refused(
                "inside-run-attempt",
                format!("{verb} is refused inside a run attempt"),
            )
        })
}

/// A refusal of error kind `stale` with the reason `stale-draft`, naming
/// both digests (sections 3.2 and 3.5; cli draft 126's convention).
#[must_use]
pub fn stale_draft(expected: &str, current: &str, at: &str) -> Response {
    refused(
        "stale-draft",
        format!("expected sha256 {expected}, current sha256 {current} at {at}"),
    )
    .with_kind(ErrorKind::Stale)
}

/// The `landing.default_branch` the declaration committed at HEAD supplies,
/// or the refusal naming the key (spec 063 section 3.1 rule 3), and whether
/// commits are to be signed.
///
/// # Errors
///
/// The refusal to answer.
pub fn default_branch(root: &Path) -> Result<(String, bool), Response> {
    let unsupplied = |e: String| refused("landing-unsupplied", e);
    let (policy, signed) = deliver::policy_at(root, "HEAD").map_err(unsupplied)?;
    let branch = policy
        .require(&["default_branch"])
        .map_err(unsupplied)?
        .remove("default_branch")
        .and_then(|s| s.value.as_str().map(str::to_owned))
        .filter(|b| !b.is_empty())
        .ok_or_else(|| unsupplied("unsupplied landing.default_branch".into()))?;
    Ok((branch, signed))
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    statecraft_run::trusted_git::output(root, args)
        .map(|out| out.stdout)
        .map_err(|e| e.to_string())
}

/// What a commit holds of one spec's text, read from the object database.
#[derive(Debug, Clone)]
pub struct Text {
    /// The spec.md bytes.
    pub bytes: Vec<u8>,
    /// The file's blob identifier at that commit.
    pub blob: String,
}

impl Text {
    /// The SHA-256 of the bytes: the binding.
    #[must_use]
    pub fn sha256(&self) -> String {
        ratification::file_digest(&self.bytes)
    }

    /// The `status` the front matter declares.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        statecraft_run::spec_return::status_of(&String::from_utf8_lossy(&self.bytes))
    }

    /// The `id` the front matter declares.
    #[must_use]
    pub fn id(&self) -> Option<String> {
        statecraft_run::spec_return::id_of(&String::from_utf8_lossy(&self.bytes))
    }
}

/// `specs/<spec-id>/spec.md` as `commit` holds it, or `None` when the commit
/// holds no such file. Nothing is read from a working tree or the index.
#[must_use]
pub fn text_at(root: &Path, commit: &str, spec_id: &str) -> Option<Text> {
    if !ratification::is_spec_id(spec_id) {
        return None;
    }
    let object = format!("{commit}:{}", ratification::spec_path(spec_id));
    let bytes = git(root, &["cat-file", "blob", &object]).ok()?;
    let blob = git(root, &["rev-parse", "--verify", &object]).ok()?;
    Some(Text {
        bytes,
        blob: String::from_utf8_lossy(&blob).trim().to_string(),
    })
}

/// The commit `head` resolves to, or `None`.
fn resolve(root: &Path, head: &str) -> Option<String> {
    // A word Git would read as an option names no commit.
    if head.is_empty() || head.starts_with('-') {
        return None;
    }
    let out = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{head}^{{commit}}"),
        ],
    )
    .ok()?;
    let commit = String::from_utf8_lossy(&out).trim().to_string();
    (!commit.is_empty()).then_some(commit)
}

/// Whether `commit` is `tip` or an ancestor of it.
fn on_branch(root: &Path, commit: &str, tip: &str) -> Result<bool, String> {
    let status = statecraft_run::trusted_git::command(root)
        .map_err(|e| e.to_string())?
        .args(["merge-base", "--is-ancestor", commit, tip])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("git merge-base could not run: {e}"))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err("git merge-base failed".into()),
    }
}

/// `spec ratify <path> <spec-id> --head <commit> [--expect-digest <sha256>]
/// <operator> <reason...>`. Exit 0 with one record appended, 2 a refusal
/// with nothing appended, 4 a read or write that failed.
///
/// # Errors
///
/// [`Usage`] when the spec id, `--head`, the operator or the reason is
/// missing as an operand.
pub fn execute(ctx: &Context<'_>, ops: &Operands<'_>) -> Result<Response, Usage> {
    let (Some(spec_id), Some(head), Some(operator)) = (ops.spec_id, ops.head, ops.operator) else {
        return Err(Usage(USAGE.to_string()));
    };
    if operator.trim().is_empty() || ops.reason.trim().is_empty() {
        return Err(Usage(USAGE.to_string()));
    }
    let root = match registered(ctx.registry, ops.path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    // Section 3.3: the record is appended under the repository lock, as spec
    // 050 appends a halt entry.
    let _held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => held,
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(crate::slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    Ok(
        match record(ctx, &root, spec_id, head, operator, ops.reason, ops) {
            Ok(answer) | Err(answer) => answer,
        },
    )
}

/// The checks of section 3.2, in its order, then the one append.
fn record(
    ctx: &Context<'_>,
    root: &Path,
    spec_id: &str,
    head: &str,
    operator: &str,
    reason: &str,
    ops: &Operands<'_>,
) -> Result<Response, Response> {
    // `landing.default_branch` is supplied.
    let (branch, _) = default_branch(root)?;
    // The fetch of `origin`: the default branch's tip, as the remote has it.
    let tip = deliver::fetch_tip(root, &branch).map_err(|e| failed(&e))?;
    // `--head` resolves to a commit.
    let commit = resolve(root, head)
        .ok_or_else(|| refused("unknown-head", format!("{head} resolves to no commit")))?;
    // That commit is the remote default branch tip or an ancestor of it.
    if !on_branch(root, &commit, &tip).map_err(|e| failed(&e))? {
        return Err(refused(
            "head-not-on-default-branch",
            format!("{commit} is not origin's {branch} tip {tip} or an ancestor of it"),
        ));
    }
    // The spec exists at that commit, and is the spec named.
    let text = text_at(root, &commit, spec_id)
        .filter(|text| text.id().as_deref() == Some(spec_id))
        .ok_or_else(|| {
            refused(
                "unknown-spec",
                format!(
                    "{commit} holds no {} whose id is {spec_id}",
                    ratification::spec_path(spec_id)
                ),
            )
        })?;
    // Its status is `draft`.
    let status = text.status();
    if status.as_deref() != Some("draft") {
        return Err(refused(
            "not-draft",
            format!(
                "{spec_id} reads status {} at {commit}",
                status.as_deref().unwrap_or("absent")
            ),
        ));
    }
    // The bytes the operator read, when they said which.
    let sha256 = text.sha256();
    if let Some(expected) = ops.expect_digest
        && expected != sha256
    {
        return Err(stale_draft(expected, &sha256, &commit));
    }

    let (mut chain, _) = Chain::open(ctx.home, root).map_err(|e| failed(&e.to_string()))?;
    let earlier = ratification::fold(&chain).map_err(|e| failed(&e.to_string()))?;
    let replaces = ratification::in_force(&earlier, spec_id).map(|r| r.digest.clone());
    let recorded = ratification::append(
        &mut chain,
        &Ratification {
            spec: spec_id.to_string(),
            head: commit.clone(),
            sha256: sha256.clone(),
            blob: text.blob,
            operator: operator.to_string(),
            reason: reason.to_string(),
            act: Act::not_recorded(),
            at: now(ctx),
        },
    )
    .map_err(|e| failed(&e.to_string()))?;

    let mut value = serde_json::to_value(&recorded).unwrap_or(Value::Null);
    value["outcome"] = json!("recorded");
    value["construction"] = json!(ratification::CONSTRUCTION);
    value["replaces"] = json!(replaces);
    Ok(Answer::new(
        value,
        Exit::Ok,
        format!(
            "recorded the ratification of {spec_id} at {commit}\n  sha256 {sha256}\n  record \
             {}\n  this records which bytes were read and approves nothing: the spec is approved \
             only when the pull request of `land ratify` merges under the owner's \
             review-exception approval\n",
            recorded.digest
        ),
    ))
}
