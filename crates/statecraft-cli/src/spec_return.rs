//! `spec return` and what shows and answers a return (spec 131).
//!
//! The rules are `statecraft_run::spec_return`'s: the finding grammar, the
//! record and its fold, the admission of a revision and the judgments of its
//! acceptance. What this module adds is the three observations only the
//! caller can make, each through the repository's own git or the pinned
//! `spec-spine`: what HEAD holds, the item digests `content select` reads,
//! and the plan `edit-plan` answers. A return writes nothing in the
//! repository (I-1).

use crate::application::{Context, Response, Usage, failed, registered};
use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use serde_json::{Value, json};
use statecraft_run::spec_return::{self as returns, Entry, Refusal};
use std::path::Path;

/// `spec return`'s usage line.
pub const USAGE: &str = "usage: spec return <path> <spec-id> <operator> <reason...> \
     --expect-digest <sha256> --finding <severity>:<anchor>:<summary>...";

/// What `spec return` was given, as typed.
pub struct Operands<'a> {
    /// The target path.
    pub path: &'a Path,
    /// The spec id.
    pub spec_id: Option<&'a str>,
    /// Who is returning it.
    pub operator: Option<&'a str>,
    /// Why.
    pub reason: &'a str,
    /// `--expect-digest`.
    pub expect_digest: Option<&'a str>,
    /// Each `--finding`.
    pub findings: &'a [String],
}

/// A refusal as an answer: exit 2, kind `stale` where the guard no longer
/// holds, and the reason word.
#[must_use]
pub fn refusal_answer(refusal: &Refusal) -> Response {
    let mut answer = Answer::new(
        json!({
            "outcome": "refused",
            "reason": refusal.reason,
            "detail": refusal.detail,
        }),
        Exit::Refused,
        format!("refused: {}: {}\n", refusal.reason, refusal.detail),
    );
    if refusal.stale {
        answer = answer.with_kind(ErrorKind::Stale);
    }
    answer
}

fn refused(reason: &str, detail: impl Into<String>) -> Refusal {
    Refusal {
        reason: reason.to_string(),
        detail: detail.into(),
        stale: false,
    }
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    statecraft_run::trusted_git::output(root, args)
        .map(|out| out.stdout)
        .map_err(|e| e.to_string())
}

/// What HEAD holds of one spec's text.
#[derive(Debug, Clone)]
pub struct Head {
    /// HEAD's commit.
    pub commit: String,
    /// The spec.md bytes at HEAD.
    pub bytes: Vec<u8>,
}

impl Head {
    /// The file-bytes-sha256 digest of the bytes.
    #[must_use]
    pub fn digest(&self) -> String {
        returns::file_digest(&self.bytes)
    }

    /// The text, lossily.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    /// The `status` the front matter declares.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        returns::status_of(&self.text())
    }
}

/// `specs/<id>/spec.md` at HEAD, or `None` when HEAD holds no such file.
pub fn head_of(root: &Path, spec_id: &str) -> Result<Option<Head>, String> {
    let commit = String::from_utf8_lossy(&git(root, &["rev-parse", "HEAD"])?)
        .trim()
        .to_string();
    let spec = format!("{commit}:{}", returns::spec_path(spec_id));
    if git(root, &["cat-file", "-e", &spec]).is_err() {
        return Ok(None);
    }
    Ok(Some(Head {
        commit,
        bytes: git(root, &["show", &spec])?,
    }))
}

/// The digest of the spec.md a commit holds, for a candidate.
#[must_use]
pub fn digest_at(root: &Path, commit: &str, spec_id: &str) -> Option<String> {
    git(
        root,
        &["show", &format!("{commit}:{}", returns::spec_path(spec_id))],
    )
    .ok()
    .map(|bytes| returns::file_digest(&bytes))
}

// ---------------------------------------------------------- spec-spine

/// Run one of spec-spine's request verbs (`content select`, `edit-plan`)
/// over `revision` of the repository and read its JSON answer, enveloped or
/// not.
fn spine(root: &Path, verb: &[&str], request: &Value, revision: &str) -> Result<Value, String> {
    let program = crate::judge::program(root)?;
    // The request is the child's standard input, read as a file: nothing is
    // written to a temporary directory the operator did not choose.
    let mut child = std::process::Command::new(&program)
        .args(verb)
        .args(["--request", "/dev/stdin"])
        .arg("--repo")
        .arg(root)
        .arg("--repository")
        .arg(statecraft_run::repository::key(root))
        .args(["--revision", revision, "--json"])
        .current_dir(root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} could not be run: {e}"))?;
    {
        use std::io::Write as _;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "no standard input".to_string())?;
        stdin
            .write_all(request.to_string().as_bytes())
            .map_err(|e| format!("the request could not be written: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{program} did not finish: {e}"))?;
    let answer: Value = serde_json::from_slice(&out.stdout).map_err(|_| {
        format!(
            "spec-spine {} answered no JSON (exit {}): {}",
            verb.join(" "),
            out.status
                .code()
                .map_or_else(|| "signal".into(), |c| c.to_string()),
            String::from_utf8_lossy(&out.stderr).trim()
        )
    })?;
    if answer.get("error").is_some() {
        return Err(format!(
            "spec-spine {} refused: {}",
            verb.join(" "),
            answer["error"]["message"].as_str().unwrap_or("no detail")
        ));
    }
    Ok(answer)
}

/// The item digest `content select` reads for `selector` at `revision`.
fn item_digest(root: &Path, revision: &str, selector: &Value) -> Result<String, String> {
    let mut selector = selector.clone();
    selector["projection"] = Value::from("full");
    let answer = spine(
        root,
        &["content", "select"],
        &json!({ "selectors": [selector] }),
        revision,
    )?;
    answer["items"][0]["digest"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "spec-spine content select returned no item digest".to_string())
}

// ----------------------------------------------------------- the verb

/// `spec return` (spec 131 sections 3.1 to 3.4).
///
/// # Errors
///
/// [`Usage`] when the spec id, operator, reason, `--expect-digest` or a
/// finding is missing as an operand.
pub fn execute(ctx: &Context<'_>, ops: &Operands<'_>) -> Result<Response, Usage> {
    let (Some(spec_id), Some(operator), Some(expected)) =
        (ops.spec_id, ops.operator, ops.expect_digest)
    else {
        return Err(Usage(USAGE.to_string()));
    };
    if ops.reason.trim().is_empty() {
        return Err(Usage(USAGE.to_string()));
    }
    let root = match registered(ctx.registry, ops.path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    // Spec 003 section 3.1.4 rule 7: the repository lock, as every write to
    // a record in the home takes it.
    let _held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => held,
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(crate::slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    Ok(record(ctx, &root, spec_id, operator, ops, expected))
}

fn record(
    ctx: &Context<'_>,
    root: &Path,
    spec_id: &str,
    operator: &str,
    ops: &Operands<'_>,
    expected: &str,
) -> Response {
    // 1. The spec id is in `registry list` at HEAD.
    let known = match crate::judge::report_source(root).and_then(|cli| {
        use statecraft_run::report::ReportSource;
        cli.corpus_report(root)
    }) {
        Ok(report) => report.lifecycle_of(spec_id).is_some(),
        Err(e) => return crate::slice::report_error_answer(&e).erase(),
    };
    let unknown = || {
        refusal_answer(&refused(
            "unknown-spec",
            format!("{spec_id} is not in the corpus at HEAD"),
        ))
    };
    // Nothing is asked of git about an id the corpus does not hold.
    if !known {
        return unknown();
    }
    let head = match head_of(root, spec_id) {
        Ok(Some(head)) => head,
        Ok(None) => return unknown(),
        Err(e) => return failed(&e),
    };
    // 2. Committed: the working tree and the index agree with HEAD.
    let own = returns::spec_path(spec_id);
    match git(root, &["status", "--porcelain", "--", &own]) {
        Ok(status) if status.iter().all(u8::is_ascii_whitespace) => {}
        Ok(_) => {
            return refusal_answer(&refused(
                "uncommitted-draft",
                format!("{own} differs from HEAD in the working tree or the index"),
            ));
        }
        Err(e) => return failed(&e),
    }
    // 3. A draft.
    let status = head.status();
    if status.as_deref() != Some("draft") {
        return refusal_answer(&refused(
            "not-draft",
            format!(
                "{spec_id} reads status {}",
                status.as_deref().unwrap_or("absent")
            ),
        ));
    }
    // 4. The bytes the operator read.
    let digest = head.digest();
    if digest != expected {
        return refusal_answer(&Refusal {
            reason: "stale-draft".to_string(),
            detail: format!("expected digest {expected}, current digest {digest}"),
            stale: true,
        });
    }
    // 5. The item digest of the full projection at HEAD.
    let item = match item_digest(
        root,
        &head.commit,
        &json!({ "kind": "spec", "spec": spec_id }),
    ) {
        Ok(item) => item,
        Err(why) => return refusal_answer(&refused("digest-unavailable", why)),
    };
    // Spec 135 section 3.1: the `file` selector's item digest over the same
    // spec.md at the same commit, fixed in the record now because it is what
    // a revision's plan is guarded by.
    let file_item = match item_digest(root, &head.commit, &json!({ "kind": "file", "path": own })) {
        Ok(item) => item,
        Err(why) => return refusal_answer(&refused("digest-unavailable", why)),
    };
    let findings = match returns::parse_findings(ops.findings, spec_id, &head.text()) {
        Ok(findings) => findings,
        Err(refusal) => return refusal_answer(&refusal),
    };
    let blob = match git(root, &["rev-parse", &format!("{}:{own}", head.commit)]) {
        Ok(oid) => String::from_utf8_lossy(&oid).trim().to_string(),
        Err(e) => return failed(&e),
    };
    let entries = match returns::read(ctx.home, root) {
        Ok(entries) => entries,
        Err(e) => return failed(&e.to_string()),
    };
    let replaces = returns::in_force(&entries, spec_id, status.as_deref()).map(|e| e.id.clone());
    let entry = match returns::append(
        ctx.home,
        root,
        &returns::New {
            spec: spec_id,
            commit: &head.commit,
            digest: &digest,
            blob: &blob,
            item_digest: &item,
            file_item_digest: &file_item,
            operator,
            reason: ops.reason,
            findings,
        },
        replaces.as_deref(),
    ) {
        Ok(entry) => entry,
        Err(e) => return failed(&e.to_string()),
    };
    let ids: Vec<&str> = entry.findings.iter().map(|f| f.id.as_str()).collect();
    Answer::new(
        json!({
            "outcome": "returned",
            "id": entry.id,
            "recordHash": entry.record_hash,
            "spec": entry.spec,
            "digest": entry.digest,
            "findings": ids,
            "replaces": entry.replaces,
        }),
        Exit::Ok,
        format!(
            "returned {spec_id} as {} (record {}), digest {}, findings {}\n  a return ratifies \
             nothing and writes nothing in the repository\n",
            entry.id,
            entry.record_hash,
            entry.digest.value,
            ids.join(", ")
        ),
    )
    .erase()
}

// -------------------------------------------------- work list and show

/// The returns in force, by spec id, as `work list` and `work show` carry
/// them (spec 131 section 3.6).
pub struct Shown {
    /// Each return in force, by the id of the spec it returned.
    pub in_force: std::collections::BTreeMap<String, InForce>,
}

/// One return in force, against what HEAD holds of its spec.
pub struct InForce {
    /// The entry as the record holds it.
    pub entry: Entry,
    /// What the lists carry of it.
    pub view: returns::View,
    /// The file-bytes-sha256 digest of HEAD's spec.md.
    pub head_digest: String,
    /// The `status` HEAD's spec.md reads, as read and not assumed.
    pub status: String,
}

impl Shown {
    /// The view of one spec's return, when one is in force.
    #[must_use]
    pub fn view(&self, spec_id: &str) -> Option<&returns::View> {
        self.in_force.get(spec_id).map(|held| &held.view)
    }
}

/// Read the returns and fold them against HEAD.
///
/// # Errors
///
/// What did not read: the record, git, or the run record.
pub fn shown(home: &Path, root: &Path) -> Result<Shown, String> {
    let entries = returns::read(home, root).map_err(|e| e.to_string())?;
    let mut in_force = std::collections::BTreeMap::new();
    if entries.is_empty() {
        return Ok(Shown { in_force });
    }
    // Read, creating nothing: `work list` writes nothing.
    let chain = statecraft_run::record::Chain::read(home, root)
        .map_err(|e| e.to_string())?
        .0;
    let specs: std::collections::BTreeSet<&str> = entries.iter().map(|e| e.spec.as_str()).collect();
    for spec in specs {
        let head = head_of(root, spec)?;
        let status = head.as_ref().and_then(Head::status);
        let Some(entry) = returns::in_force(&entries, spec, status.as_deref()) else {
            continue;
        };
        let (Some(head), Some(status)) = (head, status.clone()) else {
            continue;
        };
        let digest = head.digest();
        let view = returns::View::of(entry, &digest, || {
            returns::revised_by(&chain, spec, entry, &digest, &|sha| {
                digest_at(root, sha, spec)
            })
        });
        in_force.insert(
            spec.to_string(),
            InForce {
                entry: entry.clone(),
                view,
                head_digest: digest,
                status,
            },
        );
    }
    Ok(Shown { in_force })
}

// ----------------------------------------------------------- acceptance

/// Every path that differs between the return's commit and the candidate,
/// with rename detection off: a file the candidate moved is its removal and
/// an addition, so a path moved under the derived directory is still named
/// where it was. Section 3.8 check 1 is decided on this listing.
fn changed(target: &Path, base: &str, candidate: &str) -> Result<Vec<String>, String> {
    let listed = git(
        target,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--name-only",
            "-z",
            &format!("{base}..{candidate}"),
        ],
    )?;
    Ok(listed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// The checks of a revision's acceptance (spec 131 section 3.8, checks 1 to
/// 4), each named for the receipt that records them.
///
/// # Errors
///
/// The first that fails, with its word.
pub fn judge_revision(
    target: &Path,
    candidate: &str,
    entry: &Entry,
) -> Result<Vec<statecraft_acceptance::independence::Check>, returns::NotAccepted> {
    use statecraft_acceptance::independence::Check;
    let spec_id = entry.spec.as_str();
    let word = |word: &str, detail: String| returns::NotAccepted {
        word: word.to_string(),
        detail,
    };
    // 1. Only the subject's spec.md and the shards a refresh writes. A
    // listing that cannot be read is not an empty one.
    let paths = changed(target, &entry.commit, candidate).map_err(|e| {
        word(
            "revise-out-of-scope",
            format!("the candidate's changed paths could not be read: {e}"),
        )
    })?;
    returns::check_scope(&paths, spec_id)?;
    // 2. Still a draft, and the same spec.
    let bytes = git(
        target,
        &[
            "show",
            &format!("{candidate}:{}", returns::spec_path(spec_id)),
        ],
    )
    .map_err(|e| {
        word(
            "revise-out-of-scope",
            format!("the candidate has no spec.md: {e}"),
        )
    })?;
    // The plan is asked about text, and check 4 compares bytes: a spec.md
    // that is not UTF-8 has no text that is its bytes.
    let text = String::from_utf8(bytes).map_err(|_| {
        word(
            "revise-plan-mismatch",
            "the candidate's spec.md is not UTF-8, so no plan's post-image is its bytes".into(),
        )
    })?;
    returns::check_status(&text, spec_id)?;
    // 3 and 4. The plan, guarded by the digest the return recorded.
    let returned = git(
        target,
        &[
            "show",
            &format!("{}:{}", entry.commit, returns::spec_path(spec_id)),
        ],
    )
    .map_err(|e| word("digest-unavailable", e))?;
    // Spec 135 section 3.2: the guard is the file item digest the return
    // recorded when the operator returned the draft. Nothing is asked of
    // `content select` here and nothing is computed from the commit.
    let request = returns::plan_request(spec_id, &entry.file_item_digest, &text);
    let answer = spine(target, &["edit-plan"], &request, &entry.commit)
        .map_err(|e| word("plan-unavailable", e))?;
    let plan_digest =
        returns::judge_plan(&answer, spec_id, &text, &String::from_utf8_lossy(&returned))?;
    Ok(vec![
        Check::ran("revise-scope", 0, Some(true)),
        Check::ran("revise-status", 0, Some(true)),
        Check::ran(
            &format!("spec-spine edit-plan {plan_digest}"),
            0,
            Some(true),
        ),
    ])
}

/// The return an attempt revises a draft for, read from its intent's
/// `detail.revise`; `None` for every other attempt. An attempt that names a
/// return the record does not hold intact is an `Err`, never an ordinary
/// attempt: it is not accepted, rather than judged by the declared suite.
#[must_use]
pub fn revised_entry(
    home: &Path,
    root: &Path,
    chain: &statecraft_run::record::Chain,
    run_id: &str,
    attempt: u32,
) -> Option<Result<Entry, String>> {
    let intent = chain.entries().into_iter().find(|e| {
        e.kind == statecraft_run::record::Kind::Intent
            && e.subject == statecraft_run::session::INTENT_SUBJECT
            && e.run_id == run_id
            && e.attempt == attempt
    })?;
    let id = intent.detail[returns::INTENT_KEY]["return"]
        .as_str()?
        .to_string();
    Some(match returns::read(home, root) {
        Ok(entries) => entries
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| format!("the record holds no return {id}")),
        Err(e) => Err(e.to_string()),
    })
}
