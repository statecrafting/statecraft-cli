//! The projection from committed records to spans (spec 097 sections 3.2 to
//! 3.5).
//!
//! A pure function of the records it is given: no clock, no randomness, no
//! state. Ids come from record hashes and the recorded trace context, times
//! from record timestamps, and attributes only from the fields section 3.4
//! names. A span whose closing record is not yet appended is not projected.

use crate::context::{self, TraceContext};
use crate::metadata;
use serde_json::Value;
use std::collections::BTreeMap;

/// The subject of an attempt's intent (spec 003).
pub const ATTEMPT_INTENT: &str = "prepare-workspace";
/// The subject of an attempt's outcome (spec 003).
pub const ATTEMPT_OUTCOME: &str = "attempt";
/// The subject of a loop step's intent and outcome (spec 083).
pub const LOOP_STEP: &str = "loop-step";
/// The subject of the record that closes a loop iteration (spec 083).
pub const LOOP: &str = "loop";
/// The step words of a loop's land stage share this prefix (spec 083).
pub const LAND_STEP_PREFIX: &str = "land-";
/// The subject of a judge session's intent and outcome (spec 082).
pub const JUDGE_SESSION: &str = "judge-session";
/// The subject of the verdict record that closes a judge session (spec 082).
pub const REVIEW_VERDICT: &str = "review-verdict";
/// The subject of a delivery record, written by `land open` and `land
/// record` (spec 082).
pub const DELIVERY: &str = "delivery";
/// The run a loop record names before one exists.
pub const NO_RUN: &str = "none";

/// One committed record, as the chain holds it.
#[derive(Debug, Clone, Copy)]
pub struct Record<'a> {
    /// Its `record_hash`.
    pub record_hash: &'a str,
    /// Its `timestamp`.
    pub timestamp: &'a str,
    /// Its payload: the product's entry.
    pub payload: &'a Value,
}

/// A span's kind, as OTLP numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `SPAN_KIND_INTERNAL`.
    Internal,
    /// `SPAN_KIND_CLIENT`.
    Client,
}

/// A span's status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// No outcome word was recorded.
    Unset,
    /// `completed` or `done`.
    Ok,
    /// Any other word, which is the description and nothing more.
    Error(String),
}

/// An attribute's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttrValue {
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
}

/// One projected span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The trace id.
    pub trace_id: String,
    /// The span id: the opening record's hash, truncated.
    pub span_id: String,
    /// The enclosing span's id, or a caller's, or none.
    pub parent_span_id: Option<String>,
    /// `loop`, `run`, `attempt` or `land`.
    pub name: &'static str,
    /// The kind.
    pub kind: Kind,
    /// The opening record's timestamp, in nanoseconds since the epoch.
    pub start_unix_nano: u64,
    /// The closing record's timestamp, in nanoseconds since the epoch.
    pub end_unix_nano: u64,
    /// Section 3.4's attributes, sorted by key.
    pub attributes: BTreeMap<String, AttrValue>,
    /// The status.
    pub status: Status,
}

impl Span {
    /// The closing record's hash, which [`project`] always sets.
    #[must_use]
    pub fn closing_record(&self) -> Option<&str> {
        match self.attributes.get("statecraft.record.close") {
            Some(AttrValue::Str(s)) => Some(s),
            _ => None,
        }
    }
}

/// Nanoseconds since the epoch for an RFC 3339 timestamp, or `None`.
#[must_use]
pub fn unix_nanos(timestamp: &str) -> Option<u64> {
    let b = timestamp.as_bytes();
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = timestamp.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't') {
        return None;
    }
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if b[13] != b':' || b[16] != b':' || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    if h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut i = 19;
    let mut frac: u64 = 0;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            if i - start < 9 {
                frac = frac * 10 + u64::from(b[i] - b'0');
            }
            i += 1;
        }
        if i == start {
            return None;
        }
        for _ in (i - start)..9 {
            frac *= 10;
        }
    }
    let offset = match timestamp.get(i..)? {
        "Z" | "z" => 0,
        z if z.len() == 6 && (z.starts_with('+') || z.starts_with('-')) && &z[3..4] == ":" => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            sign * (num(i + 1..i + 3)? * 3600 + num(i + 4..i + 6)? * 60)
        }
        _ => return None,
    };
    // Howard Hinnant's days_from_civil.
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + mi * 60 + s - offset;
    u64::try_from(secs)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(frac)
}

/// The fields of an entry the projection reads.
struct View<'a> {
    at: usize,
    record: Record<'a>,
    kind: &'a str,
    run: &'a str,
    attempt: u64,
    subject: &'a str,
    detail: &'a Value,
}

impl<'a> View<'a> {
    fn of(at: usize, record: Record<'a>) -> Option<Self> {
        let p = record.payload;
        Some(View {
            at,
            record,
            kind: p.get("kind")?.as_str()?,
            run: p.get("run_id")?.as_str()?,
            attempt: p.get("attempt").and_then(Value::as_u64).unwrap_or(0),
            subject: p.get("subject")?.as_str()?,
            detail: p.get("detail").unwrap_or(&Value::Null),
        })
    }

    fn str(&self, path: &[&str]) -> Option<&'a str> {
        let mut v = self.detail;
        for key in path {
            v = v.get(key)?;
        }
        v.as_str()
    }

    /// Every `prepare-workspace` intent opens an attempt. Its `judge` member
    /// is spec 029's spec-spine resolution, not a review judge: a judge
    /// session opens on its own `judge-session` intent.
    fn is_attempt_intent(&self) -> bool {
        self.kind == "intent" && self.subject == ATTEMPT_INTENT
    }

    fn is_step(&self, phase: &str) -> bool {
        self.kind == "evidence" && self.subject == LOOP_STEP && self.str(&["phase"]) == Some(phase)
    }
}

/// What every span of one run carries.
struct RunFacts<'a> {
    context: TraceContext,
    first_intent: &'a View<'a>,
    metadata: BTreeMap<String, String>,
    adapter: Option<&'a str>,
    work_order_digest: Option<&'a str>,
    spec: Option<&'a str>,
}

fn run_facts<'a>(views: &'a [View<'a>], run: &str) -> Option<RunFacts<'a>> {
    let first_intent = views
        .iter()
        .find(|v| v.run == run && v.is_attempt_intent())?;
    let context: TraceContext =
        serde_json::from_value(first_intent.detail.get(context::INTENT_KEY)?.clone()).ok()?;
    if !context.is_valid() {
        return None;
    }
    let order = first_intent.detail.get("workOrder");
    let metadata = order
        .and_then(|o| o.get(metadata::MEMBER))
        .and_then(|m| serde_json::from_value::<BTreeMap<String, String>>(m.clone()).ok())
        .filter(metadata::is_valid)
        .unwrap_or_default();
    let specs = first_intent
        .detail
        .pointer("/contract/request/specs")
        .and_then(Value::as_array);
    let spec = specs.filter(|s| s.len() == 1).and_then(|s| s[0].as_str());
    Some(RunFacts {
        context,
        first_intent,
        metadata,
        adapter: order.and_then(|o| o.get("adapter")).and_then(Value::as_str),
        work_order_digest: order.and_then(|o| o.get("digest")).and_then(Value::as_str),
        spec,
    })
}

fn status(name: &str, word: Option<&str>) -> Status {
    match (name, word) {
        (_, None) => Status::Unset,
        (_, Some("completed" | "done")) => Status::Ok,
        // Section 3.2: a judge that reached a verdict completed its work;
        // the verdict is an attribute, and only `no-verdict` is an error.
        ("judge", Some("findings" | "no-findings")) => Status::Ok,
        (_, Some(other)) => Status::Error(other.to_string()),
    }
}

struct Draft<'a> {
    name: &'static str,
    kind: Kind,
    open: &'a View<'a>,
    close: &'a View<'a>,
    parent: Option<String>,
    outcome: Option<&'a str>,
    attributes: BTreeMap<String, AttrValue>,
}

fn finish(draft: Draft<'_>, facts: &RunFacts<'_>, spec: Option<&str>) -> Option<Span> {
    let mut attributes = draft.attributes;
    let mut put = |k: &str, v: &str| {
        attributes.insert(k.to_string(), AttrValue::Str(v.to_string()));
    };
    put("statecraft.record.open", draft.open.record.record_hash);
    put("statecraft.record.close", draft.close.record.record_hash);
    put("statecraft.run.id", draft.open.run);
    if let Some(spec) = spec.or(facts.spec) {
        put("statecraft.spec.id", spec);
    }
    if let Some(word) = draft.outcome {
        put("statecraft.outcome", word);
    }
    if let Some(digest) = facts.work_order_digest {
        put("statecraft.work_order.digest", digest);
    }
    for (k, v) in &facts.metadata {
        put(&format!("{}{k}", metadata::ATTRIBUTE_PREFIX), v);
    }
    Some(Span {
        trace_id: facts.context.trace_id.clone(),
        span_id: context::span_id(draft.name, draft.open.record.record_hash)?,
        parent_span_id: draft.parent,
        name: draft.name,
        kind: draft.kind,
        start_unix_nano: unix_nanos(draft.open.record.timestamp)?,
        end_unix_nano: unix_nanos(draft.close.record.timestamp)?,
        attributes,
        status: status(draft.name, draft.outcome),
    })
}

fn operation(name: &str) -> BTreeMap<String, AttrValue> {
    BTreeMap::from([(
        "gen_ai.operation.name".to_string(),
        AttrValue::Str(name.to_string()),
    )])
}

/// The attempt spans of `run`, each a child of `parent`.
fn attempts<'a>(
    views: &'a [View<'a>],
    facts: &RunFacts<'a>,
    parent: &str,
    spec: Option<&str>,
) -> Vec<Span> {
    let mut out = Vec::new();
    for open in views
        .iter()
        .filter(|v| v.run == facts.first_intent.run && v.is_attempt_intent())
    {
        let Some(close) = views[open.at + 1..].iter().find(|v| {
            v.kind == "outcome"
                && v.subject == ATTEMPT_OUTCOME
                && v.run == open.run
                && v.attempt == open.attempt
        }) else {
            continue;
        };
        let mut attributes = operation("invoke_agent");
        attributes.insert(
            "statecraft.attempt.number".into(),
            AttrValue::Int(i64::try_from(open.attempt).unwrap_or(i64::MAX)),
        );
        if let Some(adapter) = open.str(&["workOrder", "adapter"]).or(facts.adapter) {
            attributes.insert("gen_ai.agent.name".into(), AttrValue::Str(adapter.into()));
        }
        if let Some(model) = close
            .str(&["providerSession", "model"])
            .or(open.str(&["providerSession", "model"]))
        {
            attributes.insert("gen_ai.request.model".into(), AttrValue::Str(model.into()));
        }
        if let Some(commit) = close.str(&["candidate", "commit"]) {
            attributes.insert(
                "statecraft.candidate.commit".into(),
                AttrValue::Str(commit.into()),
            );
        }
        out.extend(finish(
            Draft {
                name: "attempt",
                kind: Kind::Client,
                open,
                close,
                parent: Some(parent.to_string()),
                outcome: close.str(&["outcome"]),
                attributes,
            },
            facts,
            spec,
        ));
    }
    out
}

/// The judge session spans of `run`, each a child of `parent`: a
/// `judge-session` intent to the verdict its check and slot received.
fn judges<'a>(
    views: &'a [View<'a>],
    facts: &RunFacts<'a>,
    parent: &str,
    spec: Option<&str>,
) -> Vec<Span> {
    let run = facts.first_intent.run;
    let slot = |v: &View<'a>| -> (Option<&'a str>, Option<u64>) {
        (
            v.str(&["check"]),
            v.detail.get("slot").and_then(Value::as_u64),
        )
    };
    let mut out = Vec::new();
    for open in views
        .iter()
        .filter(|v| v.run == run && v.kind == "intent" && v.subject == JUDGE_SESSION)
    {
        let Some(close) = views[open.at + 1..].iter().find(|v| {
            v.kind == "evidence"
                && v.subject == REVIEW_VERDICT
                && v.run == run
                && v.attempt == open.attempt
                && slot(v) == slot(open)
        }) else {
            continue;
        };
        let mut attributes = operation("invoke_agent");
        if let Some(adapter) = facts.adapter {
            attributes.insert("gen_ai.agent.name".into(), AttrValue::Str(adapter.into()));
        }
        if let Some(model) = close.str(&["reviewJudge", "model"]) {
            attributes.insert("gen_ai.request.model".into(), AttrValue::Str(model.into()));
        }
        out.extend(finish(
            Draft {
                name: "judge",
                kind: Kind::Client,
                open,
                close,
                parent: Some(parent.to_string()),
                outcome: close.str(&["verdict"]),
                attributes,
            },
            facts,
            spec,
        ));
    }
    out
}

/// The land spans of a run delivered outside a loop, each a child of
/// `parent`: a `delivery` record in state `intent` to the next one of the
/// same attempt and effect in state `done` or `failed`.
fn deliveries<'a>(views: &'a [View<'a>], facts: &RunFacts<'a>, parent: &str) -> Vec<Span> {
    let run = facts.first_intent.run;
    let is_delivery = |v: &View<'_>| v.kind == "evidence" && v.subject == DELIVERY && v.run == run;
    let mut out = Vec::new();
    for open in views
        .iter()
        .filter(|v| is_delivery(v) && v.str(&["state"]) == Some("intent"))
    {
        let Some(close) = views[open.at + 1..].iter().find(|v| {
            is_delivery(v)
                && v.attempt == open.attempt
                && v.str(&["effect"]) == open.str(&["effect"])
                && matches!(v.str(&["state"]), Some("done" | "failed"))
        }) else {
            continue;
        };
        out.extend(finish(
            Draft {
                name: "land",
                kind: Kind::Internal,
                open,
                close,
                parent: Some(parent.to_string()),
                outcome: close.str(&["state"]),
                attributes: BTreeMap::new(),
            },
            facts,
            None,
        ));
    }
    out
}

/// The latest attempt outcome word of `run` at or before `close`.
fn run_outcome<'a>(views: &'a [View<'a>], run: &str, close: usize) -> Option<&'a str> {
    views[..=close]
        .iter()
        .rev()
        .find(|v| v.kind == "outcome" && v.subject == ATTEMPT_OUTCOME && v.run == run)
        .and_then(|v| v.str(&["outcome"]))
}

/// One loop iteration: its opening step intent, its loop record and its run.
struct Iteration<'a> {
    open: &'a View<'a>,
    close: &'a View<'a>,
    run: &'a str,
}

fn iterations<'a>(views: &'a [View<'a>]) -> Vec<Iteration<'a>> {
    let key = |v: &View<'_>| {
        (
            v.str(&["invocation"]).map(str::to_string),
            v.detail.get("iteration").and_then(Value::as_u64),
        )
    };
    let mut out = Vec::new();
    for close in views
        .iter()
        .filter(|v| v.kind == "evidence" && v.subject == LOOP)
    {
        let k = key(close);
        let Some(open) = views[..close.at]
            .iter()
            .find(|v| v.is_step("intent") && key(v) == k)
        else {
            continue;
        };
        let run = close.str(&["run"]).unwrap_or(NO_RUN);
        if run != NO_RUN {
            out.push(Iteration { open, close, run });
        }
    }
    out
}

/// The land span of an iteration: its first `land-*` step intent to the
/// outcome of its last.
fn land<'a>(
    views: &'a [View<'a>],
    it: &Iteration<'a>,
) -> Option<(&'a View<'a>, &'a View<'a>, &'a str)> {
    let inside = &views[it.open.at..it.close.at];
    let is_land = |v: &&View<'_>| {
        v.is_step("intent")
            && v.str(&["step"])
                .is_some_and(|s| s.starts_with(LAND_STEP_PREFIX))
    };
    let open = inside.iter().find(is_land)?;
    let last = inside.iter().rev().find(is_land)?;
    let id = last.str(&["id"])?;
    let close = inside
        .iter()
        .find(|v| v.is_step("outcome") && v.str(&["id"]) == Some(id))?;
    let word = if close.detail.get("abandoned").and_then(Value::as_bool) == Some(true) {
        "abandoned"
    } else if close.detail.get("exit").and_then(Value::as_i64) == Some(0) {
        "done"
    } else {
        close.str(&["reason"]).unwrap_or("failed")
    };
    Some((open, close, word))
}

/// Project every span the records close (section 3.2).
///
/// Only a run whose first attempt intent recorded a well-formed
/// `traceContext` is projected, so records written with no context in
/// effect project to nothing.
#[must_use]
pub fn project(records: &[Record<'_>]) -> Vec<Span> {
    let views: Vec<View<'_>> = records
        .iter()
        .enumerate()
        .filter_map(|(at, r)| View::of(at, *r))
        .collect();
    // `at` indexes `records`; re-index so a slice of `views` is positional.
    let views: Vec<View<'_>> = views
        .into_iter()
        .enumerate()
        .map(|(at, v)| View { at, ..v })
        .collect();
    let mut spans = Vec::new();
    let mut placed = std::collections::BTreeSet::new();

    for it in iterations(&views) {
        let Some(facts) = run_facts(&views, it.run) else {
            continue;
        };
        let spec = it.close.str(&["spec"]).filter(|s| !s.is_empty());
        let Some(loop_span) = finish(
            Draft {
                name: "loop",
                kind: Kind::Internal,
                open: it.open,
                close: it.close,
                parent: facts.context.parent_span_id.clone(),
                outcome: it.close.str(&["ended", "word"]),
                attributes: operation("invoke_workflow"),
            },
            &facts,
            spec,
        ) else {
            continue;
        };
        let loop_id = loop_span.span_id.clone();
        spans.push(loop_span);
        if placed.insert(it.run.to_string()) {
            let inside = views[..it.close.at]
                .iter()
                .rev()
                .find(|v| v.run == it.run && v.at > it.open.at && v.subject != LOOP_STEP);
            let close = inside.unwrap_or(facts.first_intent);
            if let Some(run_span) = finish(
                Draft {
                    name: "run",
                    kind: Kind::Internal,
                    open: facts.first_intent,
                    close,
                    parent: Some(loop_id),
                    outcome: run_outcome(&views, it.run, close.at),
                    attributes: operation("invoke_workflow"),
                },
                &facts,
                spec,
            ) {
                let run_id = run_span.span_id.clone();
                spans.push(run_span);
                spans.extend(attempts(&views, &facts, &run_id, spec));
                spans.extend(judges(&views, &facts, &run_id, spec));
            }
        }
        if let (Some((open, close, word)), Some(run_id)) = (
            land(&views, &it),
            context::span_id("run", facts.first_intent.record.record_hash),
        ) {
            spans.extend(finish(
                Draft {
                    name: "land",
                    kind: Kind::Internal,
                    open,
                    close,
                    parent: Some(run_id),
                    outcome: Some(word),
                    attributes: BTreeMap::new(),
                },
                &facts,
                spec,
            ));
        }
    }

    // Runs started outside any loop: a root span, or the caller's child.
    let runs: std::collections::BTreeSet<&str> = views
        .iter()
        .filter(|v| v.is_attempt_intent())
        .map(|v| v.run)
        .collect();
    // A run a loop step names belongs to that loop's iteration, which is
    // projected only once its loop record is appended.
    let looped: std::collections::BTreeSet<&str> = views
        .iter()
        .filter(|v| v.is_step("intent"))
        .map(|v| v.run)
        .collect();
    for run in runs {
        if placed.contains(run) || looped.contains(run) {
            continue;
        }
        let Some(facts) = run_facts(&views, run) else {
            continue;
        };
        // The opening record alone closes nothing.
        let Some(close) = views
            .iter()
            .rev()
            .find(|v| v.run == run && v.at > facts.first_intent.at)
        else {
            continue;
        };
        if let Some(run_span) = finish(
            Draft {
                name: "run",
                kind: Kind::Internal,
                open: facts.first_intent,
                close,
                parent: facts.context.parent_span_id.clone(),
                outcome: run_outcome(&views, run, close.at),
                attributes: operation("invoke_workflow"),
            },
            &facts,
            None,
        ) {
            let run_id = run_span.span_id.clone();
            spans.push(run_span);
            spans.extend(attempts(&views, &facts, &run_id, None));
            spans.extend(judges(&views, &facts, &run_id, None));
            spans.extend(deliveries(&views, &facts, &run_id));
        }
    }
    spans
}

/// The spans `record_hash` closed: what a verb that appended that record
/// sends (section 3.2, "When the export runs").
#[must_use]
pub fn closed_by<'a>(spans: &'a [Span], record_hash: &str) -> Vec<&'a Span> {
    spans
        .iter()
        .filter(|s| s.closing_record() == Some(record_hash))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_timestamps_convert_to_nanoseconds() {
        assert_eq!(unix_nanos("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_nanos("1970-01-01T00:00:01.5Z"), Some(1_500_000_000));
        assert_eq!(
            unix_nanos("2000-03-01T00:00:00Z"),
            Some(951_868_800_000_000_000)
        );
        assert_eq!(unix_nanos("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(unix_nanos("2026-12-05"), None);
        assert_eq!(unix_nanos("2026-13-05T00:00:00Z"), None);
        assert_eq!(unix_nanos("1970-01-01T00:00:00.Z"), None);
    }

    #[test]
    fn status_is_ok_for_completed_and_done_and_for_a_judge_verdict() {
        assert_eq!(status("attempt", Some("completed")), Status::Ok);
        assert_eq!(status("land", Some("done")), Status::Ok);
        assert_eq!(
            status("attempt", Some("failed")),
            Status::Error("failed".into())
        );
        assert_eq!(status("attempt", None), Status::Unset);
        assert_eq!(status("judge", Some("findings")), Status::Ok);
        assert_eq!(status("judge", Some("no-findings")), Status::Ok);
        assert_eq!(
            status("judge", Some("no-verdict")),
            Status::Error("no-verdict".into())
        );
        assert_eq!(
            status("attempt", Some("findings")),
            Status::Error("findings".into())
        );
    }
}
