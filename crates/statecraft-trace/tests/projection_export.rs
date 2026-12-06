//! Spec 097: a loop iteration's records projected and sent to a local
//! OTLP/HTTP receiver.
//!
//! The records are written in the shapes the run and loop crates append
//! (spec 003's attempt intent and outcome, spec 083's step and loop records),
//! with a prompt, a per-attempt token and a path placed where a session or a
//! verb could have put them, so the export can be searched for them.

use serde_json::{Value, json};
use statecraft_secret::SecretString;
use statecraft_trace::config::{self, Otlp};
use statecraft_trace::context::{self, TraceContext};
use statecraft_trace::export;
use statecraft_trace::projection::{self, AttrValue, Kind, Record, Span, Status};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

const PROMPT: &str = "PROMPT-implement the trace crate and tell nobody";
const TOKEN: &str = "sct_attempt_token_9f8e7d6c5b4a";
const PATH: &str = "/Users/someone/private/workspace";
const TRACE: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
const CALLER: &str = "00f067aa0ba902b7";

fn hash(n: usize) -> String {
    // 64 hex digits, as a SHA-256 record hash is, each window distinct.
    format!(
        "{:016x}{:016x}{}",
        0x1000_0000_0000_0000u64 + n as u64,
        0x2000_0000_0000_0000u64 + n as u64,
        "ab".repeat(16)
    )
}

/// The chain of one loop iteration that ran one attempt and landed.
fn chain() -> Vec<(String, String, Value)> {
    let ctx = TraceContext {
        trace_id: TRACE.into(),
        parent_span_id: Some(CALLER.into()),
        trace_state: None,
        source: context::Source::Loop,
    };
    let step = |phase: &str, id: &str, step: &str, extra: Value| {
        let mut detail = json!({
            "invocation": "inv-1", "iteration": 1, "spec": "097-x", "run": "run-1",
            "step": step, "selectedBy": "ready", "runVersion": 0,
            "argv": ["run", "097-x", "--prompt-file", PATH],
            "phase": phase, "id": id,
        });
        if phase == "outcome" {
            detail =
                json!({ "phase": phase, "id": id, "exit": 0, "reason": null, "abandoned": false });
        }
        if let (Some(d), Some(e)) = (detail.as_object_mut(), extra.as_object()) {
            d.extend(e.clone());
        }
        json!({ "kind": "evidence", "run_id": "run-1", "attempt": 0, "subject": "loop-step", "detail": detail })
    };
    let payloads = vec![
        step("intent", "loop-step-000001", "run", json!({})),
        json!({ "kind": "intent", "run_id": "run-1", "attempt": 1, "subject": "prepare-workspace",
            "detail": {
                "baseCommit": "aaaa", "prompt": PROMPT, "attemptToken": TOKEN,
                "workOrder": { "adapter": "claude-code", "digest": "sha256:order",
                    "sessionMetadata": { "team": "infra" } },
                "contract": { "request": { "specs": ["097-x"] } },
                // Spec 029's spec-spine resolution, which every managed
                // attempt's intent carries under this name.
                "judge": { "selected": "spec-spine" },
                "traceContext": serde_json::to_value(&ctx).unwrap(),
            } }),
        json!({ "kind": "outcome", "run_id": "run-1", "attempt": 1, "subject": "attempt",
            "detail": { "outcome": "completed", "workspaceRetained": PATH,
                "candidate": { "state": "committed", "commit": "cafe01" },
                "reason": PROMPT } }),
        step("outcome", "loop-step-000001", "run", json!({})),
        step("intent", "loop-step-000002", "land-record", json!({})),
        step("outcome", "loop-step-000002", "land-record", json!({})),
        step("intent", "loop-step-000003", "land-wait", json!({})),
        step("outcome", "loop-step-000003", "land-wait", json!({})),
        json!({ "kind": "evidence", "run_id": "run-1", "attempt": 0, "subject": "loop",
            "detail": { "invocation": "inv-1", "iteration": 1, "spec": "097-x", "run": "run-1",
                "workOrderDigest": "sha256:order", "ended": { "word": "done", "reason": null,
                "detail": PROMPT }, "id": "loop-000001" } }),
    ];
    payloads
        .into_iter()
        .enumerate()
        .map(|(n, p)| (hash(n), format!("2026-12-05T10:00:{n:02}Z"), p))
        .collect()
}

fn records(chain: &[(String, String, Value)]) -> Vec<Record<'_>> {
    chain
        .iter()
        .map(|(h, t, p)| Record {
            record_hash: h,
            timestamp: t,
            payload: p,
        })
        .collect()
}

fn named<'a>(spans: &'a [Span], name: &str) -> &'a Span {
    spans.iter().find(|s| s.name == name).unwrap()
}

fn attr<'a>(span: &'a Span, key: &str) -> Option<&'a str> {
    match span.attributes.get(key) {
        Some(AttrValue::Str(s)) => Some(s),
        _ => None,
    }
}

/// A receiver that answers every request with `status` and hands back each
/// request's bytes.
fn receiver(status: u16, requests: usize) -> (String, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for _ in 0..requests {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut raw = Vec::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                raw.extend_from_slice(line.as_bytes());
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            raw.extend_from_slice(&body);
            let mut stream = reader.into_inner();
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            tx.send(raw).unwrap();
        }
    });
    (url, rx)
}

fn otlp(endpoint: &str) -> Otlp {
    config::parse(
        &json!({ "otlp": { "endpoint": endpoint, "encoding": "json", "timeoutMs": 5000 } }),
    )
    .unwrap()
    .unwrap()
}

/// V-1: one trace id across the loop, run, attempt and land spans, parented
/// as section 3.3 says, each carrying the record hashes it came from.
#[test]
fn v1_one_trace_and_the_nesting_of_section_3_3() {
    let chain = chain();
    let spans = projection::project(&records(&chain));
    let names: Vec<&str> = spans.iter().map(|s| s.name).collect();
    assert_eq!(names, ["loop", "run", "attempt", "land"]);
    assert!(spans.iter().all(|s| s.trace_id == TRACE));

    let (lp, run, attempt, land) = (
        named(&spans, "loop"),
        named(&spans, "run"),
        named(&spans, "attempt"),
        named(&spans, "land"),
    );
    assert_eq!(lp.parent_span_id.as_deref(), Some(CALLER));
    assert_eq!(run.parent_span_id.as_ref(), Some(&lp.span_id));
    assert_eq!(attempt.parent_span_id.as_ref(), Some(&run.span_id));
    assert_eq!(land.parent_span_id.as_ref(), Some(&run.span_id));

    // Span ids are the opening records' hashes, truncated, and each span
    // names both of its records.
    assert_eq!(lp.span_id, hash(0)[..16]);
    assert_eq!(attr(lp, "statecraft.record.open"), Some(hash(0).as_str()));
    assert_eq!(attr(lp, "statecraft.record.close"), Some(hash(8).as_str()));
    assert_eq!(run.span_id, hash(1)[16..32]);
    // The run's last record inside the iteration, the loop's own step
    // records aside: the attempt's outcome.
    assert_eq!(attr(run, "statecraft.record.close"), Some(hash(2).as_str()));
    // The run and its first attempt open on the same record; the id carries
    // the kind, so they differ and the attempt's parent is the run.
    assert_eq!(attempt.span_id, hash(1)[..16]);
    assert_ne!(attempt.span_id, run.span_id);
    let ids: std::collections::BTreeSet<&str> = spans.iter().map(|s| s.span_id.as_str()).collect();
    assert_eq!(ids.len(), spans.len(), "every span id is distinct");
    assert_eq!(
        attr(attempt, "statecraft.record.close"),
        Some(hash(2).as_str())
    );
    assert_eq!(land.span_id, hash(4)[..16]);
    assert_eq!(
        attr(land, "statecraft.record.close"),
        Some(hash(7).as_str())
    );

    assert_eq!(attempt.kind, Kind::Client);
    assert_eq!(attempt.status, Status::Ok);
    assert_eq!(attr(attempt, "gen_ai.operation.name"), Some("invoke_agent"));
    assert_eq!(attr(attempt, "gen_ai.agent.name"), Some("claude-code"));
    assert_eq!(attr(attempt, "statecraft.candidate.commit"), Some("cafe01"));
    assert_eq!(attr(attempt, "statecraft.spec.id"), Some("097-x"));
    assert_eq!(attr(attempt, "gen_ai.request.model"), None);
    assert_eq!(attempt.attributes.get("gen_ai.usage.input_tokens"), None);
    assert_eq!(attr(lp, "gen_ai.operation.name"), Some("invoke_workflow"));
    assert_eq!(attr(lp, "statecraft.outcome"), Some("done"));
    for span in &spans {
        assert_eq!(
            attr(span, "statecraft.session.metadata.team"),
            Some("infra"),
            "{}",
            span.name
        );
        assert_eq!(
            attr(span, "statecraft.work_order.digest"),
            Some("sha256:order")
        );
        assert!(span.start_unix_nano <= span.end_unix_nano);
    }
}

/// R-2 and V-1: projecting the same records twice yields the same spans.
#[test]
fn r2_the_projection_is_a_pure_function_of_the_records() {
    let chain = chain();
    assert_eq!(
        projection::project(&records(&chain)),
        projection::project(&records(&chain))
    );
    // A span with no closing record yet is not projected.
    // The attempt has ended and the iteration has not: its spans wait for
    // the loop record.
    assert!(projection::project(&records(&chain[..4])).is_empty());
    // Outside a loop, the attempt's intent alone closes nothing.
    assert!(projection::project(&records(&chain[1..2])).is_empty());
}

/// R-1: records written with no trace context in effect project to nothing.
#[test]
fn r1_no_recorded_context_projects_nothing() {
    let mut chain = chain();
    chain[1].2["detail"]
        .as_object_mut()
        .unwrap()
        .remove("traceContext");
    assert!(projection::project(&records(&chain)).is_empty());
}

/// R-3 and V-1: every exported byte is searched for the prompt, the
/// per-attempt token and the path, and none of them is there.
#[test]
fn r3_nothing_outside_section_3_4_is_exported() {
    let chain = chain();
    let spans = projection::project(&records(&chain));
    let all: Vec<&Span> = spans.iter().collect();
    let (url, rx) = receiver(200, 1);
    export::send(&otlp(&url), &[], &all).unwrap();
    let sent = rx.recv().unwrap();
    let text = String::from_utf8_lossy(&sent);
    for needle in [PROMPT, TOKEN, PATH, "prompt-file"] {
        assert!(!text.contains(needle), "{needle} was exported");
    }
    let body: Value = serde_json::from_str(text.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    let keys: std::collections::BTreeSet<String> =
        body["resourceSpans"][0]["scopeSpans"][0]["spans"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["attributes"].as_array().unwrap().clone())
            .map(|a| a["key"].as_str().unwrap().to_string())
            .collect();
    let allowed = [
        "gen_ai.operation.name",
        "gen_ai.agent.name",
        "statecraft.record.open",
        "statecraft.record.close",
        "statecraft.run.id",
        "statecraft.spec.id",
        "statecraft.attempt.number",
        "statecraft.outcome",
        "statecraft.work_order.digest",
        "statecraft.candidate.commit",
        "statecraft.session.metadata.team",
    ];
    for key in &keys {
        assert!(
            allowed.contains(&key.as_str()),
            "{key} is not in section 3.4"
        );
    }
}

/// I-1 and V-1: a receiver that refuses every request yields one line naming
/// the host, the count and the class, and nothing else.
#[test]
fn i1_a_refused_export_is_one_line_on_standard_error() {
    let chain = chain();
    let spans = projection::project(&records(&chain));
    let all: Vec<&Span> = spans.iter().collect();
    let (url, _rx) = receiver(503, 1);
    let headers = vec![("Authorization".to_string(), SecretString::from(TOKEN))];
    let mut stderr = Vec::new();
    export::send_reporting(&otlp(&url), &headers, &all, &mut stderr);
    let line = String::from_utf8(stderr).unwrap();
    assert_eq!(
        line,
        "statecraft-cli: span export to 127.0.0.1 failed: 4 span(s) not sent: refused (HTTP 503)\n"
    );
    assert!(!line.contains(TOKEN));

    // Nothing listens: a connection failure, reported the same way.
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", dead.local_addr().unwrap());
    drop(dead);
    let failure = export::send(&otlp(&url), &[], &all).unwrap_err();
    assert_eq!((failure.host.as_str(), failure.spans), ("127.0.0.1", 4));
}

/// Section 3.2: a verb sends the spans the record it appended closed.
#[test]
fn the_spans_a_record_closed_are_the_ones_sent() {
    let chain = chain();
    let spans = projection::project(&records(&chain));
    let names = |hash: &str| -> Vec<&str> {
        projection::closed_by(&spans, hash)
            .iter()
            .map(|s| s.name)
            .collect()
    };
    assert_eq!(names(&hash(2)), ["run", "attempt"]);
    assert_eq!(names(&hash(7)), ["land"]);
    assert_eq!(projection::closed_by(&spans, &hash(8))[0].name, "loop");
}

/// Section 3.3: a run outside a loop is a root span, or the caller's child.
#[test]
fn a_run_outside_a_loop_is_a_root_or_the_callers_child() {
    let chain: Vec<_> = chain()
        .into_iter()
        .filter(|(_, _, p)| p["kind"] != "evidence")
        .collect();
    let spans = projection::project(&records(&chain));
    let names: Vec<&str> = spans.iter().map(|s| s.name).collect();
    assert_eq!(names, ["run", "attempt"]);
    assert_eq!(spans[0].parent_span_id.as_deref(), Some(CALLER));
    assert_eq!(attr(&spans[0], "statecraft.outcome"), Some("completed"));
}

/// Section 3.2 and 3.3: a judge session runs from its `judge-session`
/// intent to the verdict its check and slot received, is a client span
/// under the run, and is `OK` for a verdict and `ERROR` for `no-verdict`; a
/// session with no verdict yet is not projected.
#[test]
fn a_judge_session_is_a_child_of_its_run_and_ok_when_it_reached_a_verdict() {
    let mut payloads: Vec<Value> = chain()
        .into_iter()
        .map(|(_, _, p)| p)
        .filter(|p| p["kind"] != "evidence")
        .collect();
    let judge = |kind: &str, subject: &str, check: &str, detail: Value| {
        let mut detail = detail;
        detail["check"] = json!(check);
        detail["slot"] = json!(1);
        json!({ "kind": kind, "run_id": "run-1", "attempt": 1, "subject": subject, "detail": detail })
    };
    payloads.extend([
        judge(
            "intent",
            "judge-session",
            "obligations",
            json!({ "prompt": PROMPT }),
        ),
        judge(
            "evidence",
            "review-verdict",
            "obligations",
            json!({ "verdict": "findings", "findings": [{ "summary": PROMPT }],
                "reviewJudge": { "adapter": "claude-code", "model": "m-1", "session": "s" } }),
        ),
        judge(
            "outcome",
            "judge-session",
            "obligations",
            json!({ "outcome": "completed" }),
        ),
        judge("intent", "judge-session", "safety", json!({})),
        judge(
            "evidence",
            "review-verdict",
            "safety",
            json!({ "verdict": "no-verdict", "reason": "timed-out" }),
        ),
        judge("intent", "judge-session", "style", json!({})),
    ]);
    let chain: Vec<_> = payloads
        .into_iter()
        .enumerate()
        .map(|(n, p)| (hash(n), format!("2026-12-05T10:00:{n:02}Z"), p))
        .collect();
    let spans = projection::project(&records(&chain));
    let names: Vec<&str> = spans.iter().map(|s| s.name).collect();
    assert_eq!(names, ["run", "attempt", "judge", "judge"]);
    let run = named(&spans, "run");
    let (found, none) = (&spans[2], &spans[3]);
    for judge in [found, none] {
        assert_eq!(judge.parent_span_id.as_deref(), Some(run.span_id.as_str()));
        assert_eq!(judge.kind, Kind::Client);
        assert_eq!(judge.trace_id, TRACE);
        assert_eq!(attr(judge, "gen_ai.operation.name"), Some("invoke_agent"));
        assert_eq!(attr(judge, "gen_ai.agent.name"), Some("claude-code"));
    }
    assert_eq!(found.status, Status::Ok);
    assert_eq!(attr(found, "statecraft.outcome"), Some("findings"));
    assert_eq!(attr(found, "gen_ai.request.model"), Some("m-1"));
    assert_eq!(
        found.span_id,
        context::span_id("judge", &chain[2].0).unwrap()
    );
    assert_eq!(none.status, Status::Error("no-verdict".into()));
    let sent =
        serde_json::to_string(&spans.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>()).unwrap();
    assert!(!sent.contains(PROMPT));
}

fn delivery(effect: &str, state: &str) -> Value {
    json!({ "kind": "evidence", "run_id": "run-1", "attempt": 1, "subject": "delivery",
        "detail": { "effect": effect, "state": state, "candidate": "cafe01",
            "facts": { "url": "https://example.com/o/r/pull/7?token=x", "reason": PROMPT } } })
}

fn stamped(payloads: Vec<Value>) -> Vec<(String, String, Value)> {
    payloads
        .into_iter()
        .enumerate()
        .map(|(n, p)| (hash(n), format!("2026-12-05T10:00:{n:02}Z"), p))
        .collect()
}

/// Section 3.2's land row outside a loop: each delivery intent to its
/// outcome is a land span under the run, `OK` when `done` and `ERROR` when
/// `failed`; an intent with no outcome yet is not projected. Inside a loop
/// the land stage alone is the land span.
#[test]
fn a_delivery_outside_a_loop_is_a_land_span_per_intent_and_outcome() {
    let mut payloads: Vec<Value> = chain()
        .into_iter()
        .map(|(_, _, p)| p)
        .filter(|p| p["kind"] != "evidence")
        .collect();
    payloads.extend([
        delivery("commit", "intent"),
        delivery("commit", "done"),
        delivery("push", "intent"),
        delivery("push", "failed"),
        delivery("pull-request", "intent"),
    ]);
    let delivered = stamped(payloads);
    let spans = projection::project(&records(&delivered));
    let names: Vec<&str> = spans.iter().map(|s| s.name).collect();
    assert_eq!(names, ["run", "attempt", "land", "land"]);
    let run = named(&spans, "run");
    let (commit, push) = (&spans[2], &spans[3]);
    for land in [commit, push] {
        assert_eq!(land.parent_span_id.as_deref(), Some(run.span_id.as_str()));
        assert_eq!(land.kind, Kind::Internal);
    }
    assert_eq!(commit.status, Status::Ok);
    assert_eq!(
        attr(commit, "statecraft.record.open"),
        Some(delivered[2].0.as_str())
    );
    assert_eq!(
        attr(commit, "statecraft.record.close"),
        Some(delivered[3].0.as_str())
    );
    assert_eq!(push.status, Status::Error("failed".into()));
    let sent = format!("{spans:?}");
    assert!(!sent.contains(PROMPT) && !sent.contains("token=x"));

    // Inside a loop the delivery records add no land span.
    let mut looped: Vec<Value> = chain().into_iter().map(|(_, _, p)| p).collect();
    let at = looped.len() - 1;
    looped.splice(
        at..at,
        [delivery("commit", "intent"), delivery("commit", "done")],
    );
    let spans = projection::project(&records(&stamped(looped)));
    assert_eq!(spans.iter().filter(|s| s.name == "land").count(), 1);
}
