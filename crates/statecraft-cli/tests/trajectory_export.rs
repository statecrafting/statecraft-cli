//! Spec 102 through the built binary: an attempt run against a recorded
//! Claude Code stream is retained by the launch path, accepted, and exported
//! by `run export --trajectory` as an ATIF document.
//!
//! No provider is launched: the fixture's provider replays a recorded stream
//! (`statecraft-adapter-claude-code/testdata/stream/`) as its standard
//! output, so the stream the supervisor retains is the recorded one, and the
//! acceptance is the product's own.
//!
//! Each document is checked by `statecraft_adapter::trajectory::check`, which
//! states the rules of RFC 0001's reference validator that a document written
//! here could break. With `STATECRAFT_ATIF_EVIDENCE` set to a directory, each
//! exported document is also copied there, so the reference validator itself
//! can be run over exactly these bytes.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn recorded(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream")
            .join(name),
    )
    .unwrap()
}

/// A fixture whose provider will replay `stream`.
fn replaying(stream: &[u8]) -> Fixture {
    let f = Fixture::new(None);
    std::fs::write(f.bin.path().join("native.jsonl"), stream).unwrap();
    f
}

/// Run and accept, as an operator would.
fn run_and_accept(f: &Fixture) {
    f.run();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
}

fn export_attempt(f: &Fixture, attempt: &str, out: &Path, extra: &[&str]) -> (i32, Value) {
    let root = f.root();
    let out = out.display().to_string();
    let mut args = vec![
        "run",
        "export",
        "--trajectory",
        root.as_str(),
        RUN,
        "--attempt",
        attempt,
        "--out",
        out.as_str(),
    ];
    args.extend(extra);
    let answer = f.json(&args);
    if answer.0 == 0
        && let Some(dir) = std::env::var_os("STATECRAFT_ATIF_EVIDENCE")
    {
        let name = format!(
            "{}.json",
            statecraft_environment::digest::digest_bytes(&std::fs::read(&out).unwrap())
        );
        std::fs::copy(&out, Path::new(&dir).join(name)).unwrap();
    }
    answer
}

fn export(f: &Fixture, out: &Path, extra: &[&str]) -> (i32, Value) {
    export_attempt(f, "1", out, extra)
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

fn stream_file(f: &Fixture) -> PathBuf {
    let found: Vec<PathBuf> = tree(f.home.path())
        .into_iter()
        .map(|(p, _)| p)
        .filter(|p| p.file_name().is_some_and(|n| n == "stream.jsonl"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

/// V-1: an accepted attempt exports a valid document, twice byte-identical,
/// and the export writes only `--out` and appends nothing (R-4, R-5).
#[test]
fn v1_an_accepted_attempt_exports_a_valid_document_byte_identical_twice() {
    let f = replaying(&recorded("success.jsonl"));
    run_and_accept(&f);
    let out = tempfile::tempdir().unwrap();
    let first = out.path().join("one.json");
    let second = out.path().join("two.json");
    let records = f.records();
    let home = tree(f.home.path());
    let target = tree(f.target.path());
    let (code, answer) = export(&f, &first, &[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(export(&f, &second, &[]).0, 0);
    assert_eq!(f.records(), records, "the export appends nothing");
    assert_eq!(tree(f.home.path()), home, "nothing else is written");
    assert_eq!(tree(f.target.path()), target, "nothing else is written");

    let bytes = std::fs::read(&first).unwrap();
    assert_eq!(bytes, std::fs::read(&second).unwrap());
    assert!(bytes.ends_with(b"}\n"));
    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(statecraft_adapter::trajectory::canonical(&document), bytes);
    statecraft_adapter::trajectory::check(&document).unwrap();

    assert_eq!(document["schema_version"], "ATIF-v1.7");
    assert_eq!(document["session_id"], RUN);
    assert_eq!(document["agent"]["name"], "claude-code");
    assert!(document["agent"]["version"].is_string());
    assert_eq!(document["steps"][0]["source"], "user");
    assert_eq!(document["steps"][1]["source"], "agent");
    assert_eq!(document["steps"][1]["message"], "OK");
    assert_eq!(document["final_metrics"]["total_cost_usd"], 0.044009);
    let statecraft = &document["extra"]["statecraft"];
    assert_eq!(statecraft["accepted"], true);
    assert_eq!(statecraft["acceptance"]["word"], "accepted");
    assert!(statecraft["acceptance"]["receiptDigest"].is_string());
    assert_eq!(statecraft["specId"], RUN);
    assert!(statecraft["workOrderDigest"].is_string());
    let kept = std::fs::read(stream_file(&f)).unwrap();
    assert_eq!(
        statecraft["streamDigest"],
        statecraft_environment::digest::digest_bytes(&kept)
    );
    assert!(
        document["trajectory_id"]
            .as_str()
            .is_some_and(|t| t.starts_with("sha256:"))
    );
    assert!(
        answer["exported"]["residual"]
            .as_str()
            .unwrap()
            .contains("known secret value")
    );
}

/// V-1, R-3: a line holding a known secret value and an absolute path
/// outside the workspace exports neither; a path in the workspace is made
/// relative, and the document names the secrets, never a value.
#[test]
fn v1_a_known_secret_and_an_outside_path_are_not_exported() {
    let access = "hosted-access-token-value-0038";
    let refresh = "hosted-refresh-token-value-0038";
    let f = Fixture::new(None);
    let origin = statecraft_hosted::Origin::parse("https://cell.example").unwrap();
    statecraft_hosted::credential::Store::new(&provider_token::with_token(
        f.home.path().to_path_buf(),
    ))
    .save(
        &origin,
        &statecraft_hosted::credential::Credential {
            origin: origin.as_str().to_string(),
            access_token: access.into(),
            refresh_token: Some(refresh.into()),
            expires_in: 600,
            issued_at: 5,
            scope: None,
        },
    )
    .unwrap();
    let workspace = f.workspace();
    let leak = serde_json::json!({
        "type": "assistant",
        "message": {"id": "msg_leak", "content": [{"type": "text", "text": format!(
            "token {} and {access} and {refresh}; key at /Users/nobody/secret/key.pem, file:///etc/shadow and {}/src/a.rs",
            provider_token::FIXTURE_TOKEN,
            workspace.display(),
        )}]},
    });
    let recorded = String::from_utf8(recorded("success.jsonl")).unwrap();
    let mut lines: Vec<String> = recorded.lines().map(String::from).collect();
    let at = lines
        .iter()
        .position(|l| l.contains("\"type\":\"result\""))
        .unwrap();
    lines.insert(at, leak.to_string());
    std::fs::write(f.bin.path().join("native.jsonl"), lines.join("\n") + "\n").unwrap();
    run_and_accept(&f);

    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.json");
    let (code, answer) = export(&f, &path, &[]);
    assert_eq!(code, 0, "{answer}");
    let text = std::fs::read_to_string(&path).unwrap();
    for value in [
        provider_token::FIXTURE_TOKEN,
        access,
        refresh,
        "/Users/nobody",
        "/etc/shadow",
    ] {
        assert!(!text.contains(value), "{value} was exported: {text}");
    }
    assert!(
        !text.contains(&f.home.path().display().to_string()),
        "{text}"
    );
    assert!(text.contains("[redacted:provider-token]"), "{text}");
    assert!(
        text.contains("[redacted:hosted-access-token@https://cell.example]"),
        "{text}"
    );
    assert!(text.contains("[outside-workspace]"));
    assert!(text.contains("./src/a.rs"), "{text}");
    let document: Value = serde_json::from_str(&text).unwrap();
    statecraft_adapter::trajectory::check(&document).unwrap();
    let redaction = &document["extra"]["statecraft"]["redaction"];
    assert_eq!(
        redaction["applied"],
        serde_json::json!([
            "hosted-access-token@https://cell.example",
            "hosted-refresh-token@https://cell.example",
            "provider-token",
        ])
    );
    assert_eq!(
        redaction["unobtainable"],
        serde_json::json!(["attempt-token"])
    );
    assert!(redaction["pathRewrites"].as_u64().unwrap() >= 3);
}

/// V-1, R-2: an unaccepted attempt is refused without the flag, naming the
/// acceptance word, and exported marked with it.
#[test]
fn v1_an_unaccepted_attempt_is_refused_and_exported_marked_with_the_flag() {
    let f = replaying(&recorded("success.jsonl"));
    f.run();
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.json");
    let (code, answer) = export(&f, &path, &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "not-accepted");
    assert!(answer["detail"].as_str().unwrap().contains("not-recorded"));
    assert!(!path.exists());

    let (code, answer) = export(&f, &path, &["--include-unaccepted"]);
    assert_eq!(code, 0, "{answer}");
    let document: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    statecraft_adapter::trajectory::check(&document).unwrap();
    assert_eq!(document["extra"]["statecraft"]["accepted"], false);
    assert_eq!(
        document["extra"]["statecraft"]["acceptance"]["word"],
        "not-recorded"
    );
}

/// Spec 102 section 3.4: a denied call is an observation result marked
/// denied, in an attempt exported with the flag whatever its outcome.
#[test]
fn a_denied_call_is_exported_as_a_result_marked_denied() {
    let f = replaying(&recorded("denied.jsonl"));
    let (code, answer) = f.json(&["run", &f.root(), RUN]);
    assert!(code <= 2, "{answer}");
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.json");
    let (code, answer) = export(&f, &path, &["--include-unaccepted"]);
    assert_eq!(code, 0, "{answer}");
    let document: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    statecraft_adapter::trajectory::check(&document).unwrap();
    let step = &document["steps"][1];
    assert_eq!(step["tool_calls"][0]["function_name"], "Bash");
    let result = &step["observation"]["results"][0];
    assert_eq!(
        result["source_call_id"],
        step["tool_calls"][0]["tool_call_id"]
    );
    assert_eq!(result["extra"]["statecraft"]["denied"], true);
}

/// V-1, R-5: an existing `--out` is refused and left unchanged; a path in
/// the run's workspace and a missing parent are refused and nothing written.
#[test]
fn v1_the_out_path_is_never_replaced_nor_in_the_workspace_nor_without_a_parent() {
    let f = replaying(&recorded("success.jsonl"));
    run_and_accept(&f);
    let out = tempfile::tempdir().unwrap();
    let existing = out.path().join("t.json");
    std::fs::write(&existing, b"mine").unwrap();
    let (code, answer) = export(&f, &existing, &[]);
    assert_eq!((code, answer["reason"].as_str()), (2, Some("out-exists")));
    assert_eq!(std::fs::read(&existing).unwrap(), b"mine");

    std::fs::create_dir_all(f.workspace()).unwrap();
    let inside = f.workspace().join("t.json");
    let (code, answer) = export(&f, &inside, &[]);
    assert_eq!(
        (code, answer["reason"].as_str()),
        (2, Some("out-in-workspace"))
    );
    assert!(!inside.exists());

    let (code, answer) = export(&f, &out.path().join("no/parent/t.json"), &[]);
    assert_eq!(
        (code, answer["reason"].as_str()),
        (2, Some("out-parent-missing"))
    );
    assert!(!out.path().join("no").exists());
}

/// R-2: a stream whose file no longer matches its recorded digest is
/// refused naming it.
#[test]
fn a_stream_that_no_longer_matches_its_digest_is_refused() {
    let f = replaying(&recorded("success.jsonl"));
    run_and_accept(&f);
    std::fs::write(stream_file(&f), b"{}\n").unwrap();
    let out = tempfile::tempdir().unwrap();
    let (code, answer) = export(&f, &out.path().join("t.json"), &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "stream-changed");
}

/// R-2: an attempt whose retained stream is gone is refused
/// `stream-not-retained`, and nothing is written.
#[test]
fn an_attempt_whose_stream_is_gone_is_refused_not_retained() {
    let f = replaying(&recorded("success.jsonl"));
    run_and_accept(&f);
    std::fs::remove_file(stream_file(&f)).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (code, answer) = export(&f, &out.path().join("t.json"), &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "stream-not-retained");
    assert!(!out.path().join("t.json").exists());
}

#[test]
fn an_attempt_the_run_does_not_have_is_refused() {
    let f = replaying(&recorded("success.jsonl"));
    run_and_accept(&f);
    let out = tempfile::tempdir().unwrap();
    let (code, answer) = export_attempt(&f, "2", &out.path().join("t.json"), &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "no-such-attempt");
}
