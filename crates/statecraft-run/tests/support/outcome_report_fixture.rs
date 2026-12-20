//! Deterministic records shared by the fold and binary report suites.
#![allow(dead_code)]

use serde_json::{Value, json};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::review::{self, Acceptance, Delivery, DeliveryResult, VerdictRecord};

/// Timestamp shared by records unless a test supplies a run's first date.
pub const AT: &str = "2026-12-19T12:00:00Z";

fn entry(chain: &mut Chain, run: &str, n: u32, kind: Kind, subject: &str, detail: Value, at: &str) {
    chain
        .append(
            &format!("fixture/{}", chain.records().len()),
            at,
            &Entry {
                kind,
                run_id: run.into(),
                attempt: n,
                subject: subject.into(),
                idempotency_key: None,
                effect_id: Identity::Absent,
                detail,
            },
        )
        .unwrap();
}

/// Record the attempt intent with optional account placement and rework.
pub fn intent(
    chain: &mut Chain,
    run: &str,
    n: u32,
    credential: Option<&str>,
    rework: bool,
    at: &str,
) {
    let mut detail = json!({"baseCommit": "base"});
    if let Some(kind) = credential {
        detail["providerAccount"] = json!({"label": kind, "reference": "fixture", "credentialType": kind,
            "window": null, "rule": "fixture", "reason": "fixture placement"});
    }
    if rework {
        let fold = review::fold(chain, run);
        detail["rework"] = statecraft_run::rework::admit(&fold, n - 1, n - 1, 3)
            .unwrap()
            .detail();
    }

    entry(chain, run, n, Kind::Intent, "prepare-workspace", detail, at);
}

/// Spec 095 gateway usage with every token class and one catalog price.
pub fn usage(catalog: &str, micro: u64) -> Value {
    json!({"source": "gateway", "dialect": "anthropic-messages",
        "models": {"fixture-model": {"requests": 1, "inputTokens": 10, "outputTokens": 20,
            "cacheCreationInputTokens": 30, "cacheReadInputTokens": 40}},
        "incompleteRequests": 0, "unreadableRequests": 0, "refusedRequests": 0,
        "cost": {"catalog": catalog, "microUsd": micro, "unpriced": []}})
}

/// Record a concluded attempt, including unknown or absent usage.
pub fn outcome(chain: &mut Chain, run: &str, n: u32, usage: Option<Value>, posture: &str) {
    let mut detail = json!({"outcome": "completed", "specId": "164-fixture",
        "providerSession": {"adapter": "claude-code", "model": "fixture-model", "session": "builder"},
        "witnessPosture": posture});
    if let Some(usage) = usage {
        detail["usage"] = usage;
    }
    entry(chain, run, n, Kind::Outcome, "attempt", detail, AT);
}

/// Record one ordinary priced attempt.
pub fn attempt(chain: &mut Chain, run: &str, n: u32, credential: Option<&str>, micro: u64) {
    intent(chain, run, n, credential, n > 1, AT);
    outcome(
        chain,
        run,
        n,
        Some(usage("v1:digest", micro)),
        "witness-not-requested",
    );
}

/// Record acceptance using the production evidence writer.
pub fn acceptance(chain: &mut Chain, run: &str, n: u32, word: &str) {
    let record: Acceptance = serde_json::from_value(json!({"word": word, "candidate": "candidate",
        "tree": "tree", "base": "base", "policyDigest": null,
        "receiptDigest": if word == "accepted" { Some("receipt") } else { None }}))
    .unwrap();
    review::append(
        chain,
        run,
        n,
        review::ACCEPTANCE_SUBJECT,
        "accept",
        &record,
        AT,
    )
    .unwrap();
}

/// Record a bound hold with a carried finding, as an operator decision.
pub fn hold(chain: &mut Chain, run: &str, n: u32) {
    let binding = review::fold(chain, run).binding(n);
    let record: statecraft_review::decision::Decision = serde_json::from_value(json!({
        "value": "hold", "by": {"kind": "operator", "name": "fixture"}, "reason": "rework needed",
        "candidate": binding.candidate, "acceptance": binding.acceptance, "considered": [],
        "findings": [{"check": "spec-conformance", "verdict": "verdict-1", "id": "finding-1",
            "path": "source.rs", "line": 1, "severity": "high", "summary": "fix this", "disposition": "carried"}]
    })).unwrap();
    review::append(chain, run, n, review::DECISION_SUBJECT, "hold", &record, AT).unwrap();
}

/// Record a delivery or its end, with the facts land records carry.
pub fn delivery(chain: &mut Chain, run: &str, n: u32, effect: &str, state: &str, redelivery: bool) {
    let mut facts = json!({"head": "candidate", "pullRequest": 1, "repository": "fixture/repo"});
    if state == "merged" {
        facts["mergeCommit"] = json!("merge");
    }
    if redelivery {
        facts["redelivery"] = json!({"previousHead": "old"});
    }
    let record: Delivery = serde_json::from_value(json!({"effect": effect, "state": state,
        "candidate": "candidate", "facts": facts}))
    .unwrap();
    review::append(
        chain,
        run,
        n,
        review::DELIVERY_SUBJECT,
        "delivery",
        &record,
        AT,
    )
    .unwrap();
}

/// Record a pull request followed by its observed end.
pub fn end(chain: &mut Chain, run: &str, n: u32, state: &str) {
    delivery(chain, run, n, "pull-request", "done", false);
    delivery(chain, run, n, "end", state, false);
}

/// Record an outer result without inventing its usage.
pub fn result(chain: &mut Chain, run: &str, n: u32) {
    let delivered = review::fold(chain, run).delivered().unwrap();
    let record: DeliveryResult = serde_json::from_value(json!({"delivery": delivered.id,
        "head": "candidate", "pullRequest": 1, "review": "no-findings", "checkRun": 1,
        "exceptionWaiting": false, "result": "passed"}))
    .unwrap();
    review::append(
        chain,
        run,
        n,
        review::DELIVERY_RESULT_SUBJECT,
        "result",
        &record,
        AT,
    )
    .unwrap();
}

/// Record a judge's provider-claimed cost, distinct from gateway metering.
pub fn verdict(chain: &mut Chain, run: &str, n: u32) {
    let binding = review::fold(chain, run).binding(n);
    let record: VerdictRecord =
        serde_json::from_value(json!({"check": "spec-conformance", "slot": 1,
        "verdict": "no-findings", "reason": null, "findings": [], "truncated": false,
        "reviewJudge": {"adapter": "claude-code", "model": "fixture-model", "session": "judge"},
        "builder": {"adapter": "claude-code", "model": "fixture-model", "session": "builder"},
        "independence": "separate-session", "cost": {"usd": 0.25},
        "candidate": binding.candidate.unwrap(), "acceptance": binding.acceptance.unwrap()}))
        .unwrap();
    review::append(
        chain,
        run,
        n,
        review::VERDICT_SUBJECT,
        "verdict",
        &record,
        AT,
    )
    .unwrap();
}

/// Record a conclusive reconciliation in the production record shape.
pub fn reconciled(chain: &mut Chain, run: &str, n: u32) {
    let record: statecraft_run::reconcile::Reconciliation = serde_json::from_value(json!({
        "verdict": "absent", "basis": "operator-declared", "corroborated": true,
        "operator": "fixture", "operatorProvenance": "operator-supplied", "reason": "never launched",
        "evidence": [], "observed": {"launchState": "not-launched", "gateReleasedToolCall": false,
            "confirmedPid": null, "pidExists": null, "files": []},
        "retryAllowed": true, "idempotentByKey": false, "idempotencyKey": null, "at": AT
    })).unwrap();
    entry(
        chain,
        run,
        n,
        Kind::Reconciliation,
        "prepare-workspace",
        serde_json::to_value(record).unwrap(),
        AT,
    );
}

/// Record a completed loop iteration naming the run.
pub fn loop_record(chain: &mut Chain, run: &str, invocation: &str) {
    let record = serde_json::from_value(json!({"invocation": invocation, "operator": "fixture",
        "iteration": 1, "spec": "164-fixture", "pickedFrom": "ready", "run": run,
        "origin": "started", "loopDigest": "digest", "loopLayer": "project", "workOrderDigest": null,
        "steps": [], "ended": {"word": "done", "reason": null, "detail": null},
        "pullRequest": 1, "mergeCommit": "merge", "humanActs": []})).unwrap();
    statecraft_run::loop_record::append_loop(chain, AT, &record).unwrap();
}
