//! `run export --trajectory` (spec 102 sections 3.3 to 3.7): one attempt as an
//! ATIF document, written to the file the operator names and nowhere else.
//!
//! A binding: the records are read through the owning crates, the mapping is
//! the adapter's, and the document, its redaction and its encoding are
//! `statecraft_adapter::trajectory`. This module decides what is exportable,
//! collects the secret values the process can obtain, and writes the file.
//! It appends nothing to the run record and changes no state.

use crate::application::{Context, Response, Usage, failed, registered};
use crate::exit::Exit;
use crate::render::Answer;
use serde_json::{Map, json};
use statecraft_adapter::trajectory::{self as atif, Provenance, Redactor};
use statecraft_environment::digest::digest_bytes;
use statecraft_run::record::{Chain, Entry, Kind};
use statecraft_run::stream::Retention;
use std::path::{Path, PathBuf};

/// The usage line.
pub const USAGE: &str = "usage: run export --trajectory <path> <run-id> --attempt <n> --out <file> \
                         [--include-unaccepted]";

/// The residual redaction cannot close, stated on every export (section 3.5).
pub const RESIDUAL: &str = "redaction is by known secret value and by path: a credential the \
     session read and printed is exported unless its value is known to this process";

/// The name the operator's provider token is redacted as.
pub const PROVIDER_TOKEN: &str = "provider-token";

/// The name the per-attempt token is listed under, as unobtainable.
pub const ATTEMPT_TOKEN: &str = "attempt-token";

/// The name listed as unobtainable when the hosted credentials do not read.
pub const HOSTED_CREDENTIALS: &str = "hosted-credentials";

/// The label that names the session events sign-in as unavailable (spec 182).
pub const SESSION_EVENTS_CREDENTIAL: &str = "session-events-credential";

/// What `run export --trajectory` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operands {
    /// The target.
    pub path: PathBuf,
    /// The run.
    pub run_id: String,
    /// The attempt.
    pub attempt: u32,
    /// Where the file is written.
    pub out: PathBuf,
    /// Whether an attempt without a receipt is exported, marked.
    pub include_unaccepted: bool,
}

/// Read the words after `run export`.
///
/// # Errors
///
/// [`Usage`] when the words are not the verb's.
pub fn parse(rest: &[String], absolute: impl Fn(&str) -> PathBuf) -> Result<Operands, Usage> {
    let usage = || Usage(USAGE.to_string());
    let mut trajectory = false;
    let mut include = false;
    let mut attempt = None;
    let mut out = None;
    let mut positional = Vec::new();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--trajectory" => trajectory = true,
            "--include-unaccepted" => include = true,
            "--attempt" => {
                attempt = Some(
                    words
                        .next()
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| *n > 0)
                        .ok_or_else(usage)?,
                );
            }
            "--out" => out = Some(words.next().ok_or_else(usage)?.clone()),
            flag if flag.starts_with("--") => return Err(usage()),
            _ => positional.push(word.clone()),
        }
    }
    let [path, run_id] = positional.as_slice() else {
        return Err(usage());
    };
    match (trajectory, attempt, out) {
        (true, Some(attempt), Some(out)) => Ok(Operands {
            path: absolute(path),
            run_id: run_id.clone(),
            attempt,
            out: absolute(&out),
            include_unaccepted: include,
        }),
        _ => Err(usage()),
    }
}

fn refused(reason: &str, detail: impl Into<String>) -> Response {
    crate::decision::refused(reason, detail)
}

/// Export one attempt.
#[must_use]
pub fn export(ctx: &Context<'_>, operands: &Operands) -> Response {
    let root = match registered(ctx.registry, &operands.path) {
        Ok(root) => root,
        Err(answer) => return answer,
    };
    // A read: the chain is not created where it is absent.
    let (chain, _) = match Chain::read(ctx.home, &root) {
        Ok(read) => read,
        Err(e) => return failed(&e.to_string()),
    };
    let run_id = operands.run_id.as_str();
    let n = operands.attempt;
    let Some(run) = statecraft_run::session::runs(&chain)
        .into_iter()
        .find(|r| r.id == run_id)
    else {
        return crate::slice::no_such_run_answer(run_id).erase();
    };
    let Some(attempt) = run.attempts.iter().find(|a| a.number == n) else {
        return refused(
            "no-such-attempt",
            format!("run {run_id} has no attempt {n}"),
        );
    };

    // Section 3.3: only an attempt whose acceptance holds a receipt, unless
    // asked; then it is exported and marked.
    let fold = statecraft_run::review::fold(&chain, run_id);
    let acceptance = fold.acceptance(n);
    let receipted = acceptance.is_some_and(|a| a.detail.receipt_digest.is_some());
    if !receipted && !operands.include_unaccepted {
        let why = match acceptance {
            Some(a) => format!(
                "the acceptance in force ({}) reads {}{}",
                a.id,
                a.detail.word,
                a.detail
                    .reason
                    .as_ref()
                    .map(|r| format!(": {r}"))
                    .unwrap_or_default()
            ),
            None => "the attempt has no acceptance record (not-recorded)".to_string(),
        };
        return refused(
            "not-accepted",
            format!("{why}; --include-unaccepted exports it, marked"),
        );
    }

    // The stream, from the record and the files the record names.
    let retention = match statecraft_run::stream::fold(&chain, run_id, n) {
        Ok(Some(retention)) => retention,
        Ok(None) => {
            return refused(
                "stream-not-retained",
                format!("attempt {n} has no provider-stream record"),
            );
        }
        Err(e) => return failed(&e),
    };
    let (length, digest, prompt_length, prompt_digest) = match retention {
        Retention::Retained {
            length,
            digest,
            prompt_length,
            prompt_digest,
            ..
        } => (length, digest, prompt_length, prompt_digest),
        Retention::NotRetained { reason } => {
            return refused(
                "stream-not-retained",
                format!("attempt {n}'s stream was not retained: {reason}"),
            );
        }
    };
    let places = statecraft_home::launch::Places::of(ctx.home, &root);
    let identity = statecraft_home::launch::AttemptIdentity {
        run_id: run_id.to_string(),
        attempt: n,
    };
    let paths = match identity.locate(&places) {
        Ok(paths) => paths,
        Err(e) => return failed(&e.to_string()),
    };
    let stream = match read_recorded(&paths.stream(), length, &digest) {
        Ok(bytes) => bytes,
        Err(answer) => return answer,
    };
    let prompt = match read_recorded(&paths.prompt(), prompt_length, &prompt_digest) {
        Ok(bytes) => bytes,
        Err(answer) => return answer,
    };

    // The adapter: the one the attempt's outcome names, else its work order's.
    let outcome = chain.entries().into_iter().rfind(|e| {
        e.kind == Kind::Outcome && e.run_id == run_id && e.attempt == n && e.detail.is_object()
    });
    let session = outcome.as_ref().map(|e| &e.detail["providerSession"]);
    let order = statecraft_run::work_order::recorded(&chain, run_id)
        .ok()
        .and_then(|orders| orders.into_iter().find(|(a, _)| *a == n).map(|(_, o)| o));
    let adapter = session
        .and_then(|s| s["adapter"].as_str())
        .map(String::from)
        .or_else(|| order.as_ref().map(|o| o.adapter.clone()));
    let map = match mapping(adapter.as_deref()) {
        Ok(map) => map,
        Err(why) => return refused("mapping-unavailable", format!("attempt {n}: {why}")),
    };
    let mapped = match map(&stream) {
        Ok(mapped) => mapped,
        Err(e) => {
            return refused(
                "stream-unreadable",
                format!("the retained stream does not read at {e}"),
            );
        }
    };
    let Some(agent_version) = mapped.agent_version.clone() else {
        return refused(
            "stream-unreadable",
            "the retained stream reports no provider version",
        );
    };

    // The document's provenance, from the records alone.
    let intent_hash = chain.records().iter().find_map(|r| {
        let entry: Entry = serde_json::from_value(r.payload.clone()).ok()?;
        (entry.kind == Kind::Intent
            && entry.subject == statecraft_run::session::INTENT_SUBJECT
            && entry.run_id == run_id
            && entry.attempt == n)
            .then(|| r.record_hash.clone())
    });
    let Some(trajectory_id) = intent_hash else {
        return failed(&format!("attempt {n} of run {run_id} has no intent record"));
    };
    let mut statecraft = Map::new();
    statecraft.insert("runId".into(), json!(run_id));
    statecraft.insert("attempt".into(), json!(n));
    // A run is named after its spec (spec 006 section 3.1), except a
    // revision's (spec 135 section 3.4).
    statecraft.insert(
        "specId".into(),
        json!(statecraft_run::spec_return::spec_of_run(&chain, run_id)),
    );
    if let Some(order) = &order {
        statecraft.insert("workOrderDigest".into(), json!(order.digest));
    }
    if let Some(candidate) = acceptance
        .and_then(|a| a.detail.candidate.clone())
        .or_else(|| attempt.candidate.as_ref().and_then(|c| c.commit.clone()))
    {
        statecraft.insert("candidateCommit".into(), json!(candidate));
    }
    statecraft.insert(
        "acceptance".into(),
        match acceptance {
            Some(a) => json!({
                "word": a.detail.word,
                "reason": a.detail.reason,
                "record": a.id,
                "receiptDigest": a.detail.receipt_digest,
            }),
            None => json!({ "word": "not-recorded" }),
        },
    );
    statecraft.insert("accepted".into(), json!(receipted));
    statecraft.insert(
        "outcome".into(),
        json!(attempt.outcome.map_or("live", |o| o.word())),
    );
    if let Some(decision) = fold.decision(n) {
        statecraft.insert(
            "decision".into(),
            json!({
                "word": serde_json::to_value(decision.detail.value).unwrap_or_default(),
                "record": decision.id,
                "reason": decision.detail.reason,
            }),
        );
    }
    if let Some(context) = statecraft_run::session::trace_context(&chain, run_id) {
        statecraft.insert("traceId".into(), json!(context.trace_id));
    }
    statecraft.insert("streamDigest".into(), json!(digest));
    let provenance = Provenance {
        session_id: run_id.to_string(),
        trajectory_id,
        agent_name: statecraft_adapter_claude_code::trajectory::AGENT_NAME.to_string(),
        agent_version,
        // Section 3.4: the attempt record's model, where present.
        model: session
            .and_then(|s| s["model"].as_str())
            .map(String::from)
            .or_else(|| mapped.model.clone()),
        statecraft,
    };

    // Section 3.5: every secret this process can obtain, held as secrets and
    // lent to the redactor for the length of the export.
    let workspace = statecraft_run::workspace::workspace_path(&root, run_id);
    let canonical_workspace = workspace.canonicalize().ok();
    let mut roots: Vec<String> = vec![workspace.display().to_string()];
    roots.extend(canonical_workspace.iter().map(|p| p.display().to_string()));
    let mut homes: Vec<String> = vec![ctx.home.display().to_string()];
    homes.extend(
        ctx.home
            .canonicalize()
            .ok()
            .map(|p| p.display().to_string()),
    );
    let encoded = with_known_secrets(ctx.home, |known, unavailable| {
        let mut redactor = Redactor::new(
            &roots.iter().map(String::as_str).collect::<Vec<_>>(),
            &homes.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        for (name, value) in known {
            redactor.know(name, value);
        }
        for name in unavailable {
            redactor.unobtainable(name);
        }
        // The per-attempt token died with its gateway (spec 051 section 3.2).
        redactor.unobtainable(ATTEMPT_TOKEN);
        let prompt = String::from_utf8_lossy(&prompt);
        atif::export(&provenance, &prompt, &mapped, &redactor)
    });
    let bytes = match encoded {
        Ok(bytes) => bytes,
        Err(why) => return failed(&format!("the document is not a valid trajectory: {why}")),
    };

    // Section 3.7: only to --out, never replacing, never in the workspace.
    if let Err(answer) = write_new(
        &operands.out,
        &[&workspace],
        canonical_workspace.as_deref(),
        &bytes,
    ) {
        return answer;
    }
    let summary = format!(
        "exported attempt {n} of {run_id} to {} ({} bytes, sha256 {}){}\n{RESIDUAL}\n",
        operands.out.display(),
        bytes.len(),
        digest_bytes(&bytes),
        if receipted {
            ""
        } else {
            " (not accepted, marked)"
        },
    );
    Answer::new(
        json!({
            "exported": {
                "runId": run_id,
                "attempt": n,
                "out": operands.out.display().to_string(),
                "bytes": bytes.len(),
                "digest": digest_bytes(&bytes),
                "accepted": receipted,
                "residual": RESIDUAL,
            }
        }),
        Exit::Ok,
        summary,
    )
}

/// The adapter's stream mapping (section 2): Claude Code's; the Codex
/// adapter maps its stream in a later change under spec 055.
type Mapping = fn(&[u8]) -> Result<atif::Mapped, atif::Unreadable>;

fn mapping(adapter: Option<&str>) -> Result<Mapping, String> {
    match adapter {
        Some(statecraft_adapter_claude_code::trajectory::AGENT_NAME) => {
            Ok(statecraft_adapter_claude_code::trajectory::map)
        }
        Some(other) => Err(format!("the {other} adapter maps no stream")),
        None => Err("the attempt records no adapter".to_string()),
    }
}

/// Read a retained file and refuse it unless it is the one its record names.
fn read_recorded(path: &Path, length: u64, digest: &str) -> Result<Vec<u8>, Response> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| {
        refused(
            "stream-not-retained",
            format!("{} is not there: {e}", path.display()),
        )
    })?;
    if !meta.is_file() {
        return Err(refused(
            "stream-changed",
            format!("{} is not a regular file", path.display()),
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| failed(&format!("{} could not be read: {e}", path.display())))?;
    if bytes.len() as u64 != length || digest_bytes(&bytes) != digest {
        return Err(refused(
            "stream-changed",
            format!("{} no longer matches its recorded digest", path.display()),
        ));
    }
    Ok(bytes)
}

/// Create `out` with no-replace and write `bytes`.
pub(crate) fn write_new(
    out: &Path,
    workspaces: &[&Path],
    canonical_workspace: Option<&Path>,
    bytes: &[u8],
) -> Result<(), Response> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let resolved = validate_out(out, workspaces, canonical_workspace)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&resolved)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                refused(
                    "out-exists",
                    format!("{} exists; nothing was written", out.display()),
                )
            } else {
                failed(&format!("{} could not be created: {e}", out.display()))
            }
        })?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| {
            let _ = std::fs::remove_file(&resolved);
            failed(&format!("{} could not be written: {e}", out.display()))
        })
}

/// Validate the destination without creating it.
pub(crate) fn validate_out(
    out: &Path,
    workspaces: &[&Path],
    canonical_workspace: Option<&Path>,
) -> Result<PathBuf, Response> {
    if out.symlink_metadata().is_ok() {
        return Err(refused(
            "out-exists",
            format!("{} exists; nothing was written", out.display()),
        ));
    }
    let (Some(parent), Some(name)) = (out.parent(), out.file_name()) else {
        return Err(refused(
            "out-parent-missing",
            format!("{} names no file", out.display()),
        ));
    };
    let Ok(parent) = parent.canonicalize() else {
        return Err(refused(
            "out-parent-missing",
            format!("the parent of {} does not exist", out.display()),
        ));
    };
    let resolved = parent.join(name);
    let inside = workspaces
        .iter()
        .copied()
        .chain(canonical_workspace)
        .any(|w| resolved.starts_with(w) || out.starts_with(w));
    if inside {
        return Err(refused(
            "out-in-workspace",
            format!("{} is inside the run's workspace", out.display()),
        ));
    }
    Ok(resolved)
}

/// Lend obtainable secrets to an exporter, retaining the secret types until it returns.
pub(crate) fn with_known_secrets<T>(
    home: &Path,
    export: impl FnOnce(&[(&str, &str)], &[&str]) -> T,
) -> T {
    let token = statecraft_home::provider_token::resolve(home);
    let mut unavailable = Vec::new();
    if token
        .as_ref()
        .is_err_and(|e| !matches!(e, statecraft_home::provider_token::TokenError::Absent))
    {
        unavailable.push(PROVIDER_TOKEN);
    }
    let mut hosted = statecraft_hosted::credential::Store::new(home)
        .held()
        .unwrap_or_else(|_| {
            unavailable.push(HOSTED_CREDENTIALS);
            Vec::new()
        });
    // Spec 182 section 3.7: the sign-in for session events is a secret too.
    hosted.extend(
        statecraft_hosted::session_events::store(home)
            .held()
            .unwrap_or_else(|_| {
                unavailable.push(SESSION_EVENTS_CREDENTIAL);
                Vec::new()
            }),
    );
    let names: Vec<_> = hosted
        .iter()
        .map(|c| {
            (
                format!("hosted-access-token@{}", c.origin),
                c.refresh_token
                    .as_ref()
                    .map(|_| format!("hosted-refresh-token@{}", c.origin)),
            )
        })
        .collect();
    let mut values = Vec::new();
    if let Ok((token, _)) = &token {
        values.push((PROVIDER_TOKEN, token.expose()));
    }
    for (c, (access, refresh)) in hosted.iter().zip(&names) {
        values.push((access.as_str(), c.access_token.expose()));
        if let (Some(token), Some(name)) = (&c.refresh_token, refresh) {
            values.push((name.as_str(), token.expose()));
        }
    }
    export(&values, &unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(ToString::to_string).collect()
    }

    fn abs(p: &str) -> PathBuf {
        PathBuf::from(p)
    }

    #[test]
    fn the_verb_reads_its_operands_in_any_flag_order() {
        let ops = parse(
            &words(&[
                "--trajectory",
                "/t",
                "r-1",
                "--out",
                "/o.json",
                "--attempt",
                "2",
            ]),
            abs,
        )
        .unwrap();
        assert_eq!(ops.run_id, "r-1");
        assert_eq!(ops.attempt, 2);
        assert!(!ops.include_unaccepted);
    }

    #[test]
    fn a_missing_operand_is_a_usage_error() {
        for bad in [
            words(&["/t", "r", "--attempt", "1", "--out", "/o"]),
            words(&["--trajectory", "/t", "r", "--out", "/o"]),
            words(&["--trajectory", "/t", "r", "--attempt", "0", "--out", "/o"]),
            words(&["--trajectory", "/t", "--attempt", "1", "--out", "/o"]),
            words(&[
                "--trajectory",
                "/t",
                "r",
                "--attempt",
                "1",
                "--out",
                "/o",
                "--x",
            ]),
        ] {
            assert!(parse(&bad, abs).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn r2_an_adapter_that_maps_no_stream_is_refused() {
        assert!(mapping(Some("claude-code")).is_ok());
        assert!(mapping(Some("codex")).unwrap_err().contains("codex"));
        assert!(mapping(None).is_err());
    }

    #[test]
    fn an_existing_out_is_refused_and_left_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("t.json");
        std::fs::write(&out, b"mine").unwrap();
        assert!(write_new(&out, &[], None, b"new").is_err());
        assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    }

    #[test]
    fn a_missing_parent_and_a_path_in_the_workspace_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(write_new(&dir.path().join("no/such/t.json"), &[], None, b"x").is_err());
        let workspace = dir.path().join("ws");
        std::fs::create_dir(&workspace).unwrap();
        let inside = workspace.join("t.json");
        assert!(write_new(&inside, &[&workspace], None, b"x").is_err());
        assert!(!inside.exists());
        let fine = dir.path().join("t.json");
        write_new(&fine, &[&workspace], None, b"x").unwrap();
        assert_eq!(std::fs::read(&fine).unwrap(), b"x");
    }
}
