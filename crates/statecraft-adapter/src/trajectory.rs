//! A provider-neutral agent trajectory, and its writer as an Agent Trajectory
//! Interchange Format (ATIF) document (spec 102 sections 3.4 to 3.6).
//!
//! An adapter maps its provider's retained stream to [`Mapped`]. Everything
//! after that is provider-neutral and lives here: the document, the redaction
//! of known secret values and absolute paths, and the canonical encoding that
//! makes the same inputs give the same bytes. **No provider is named in this
//! module**, as this crate's rule requires.
//!
//! [`check`] states the rules of the reference validator of Harbor's RFC 0001
//! at the pinned commit (spec 102 section 3.1) that a document written here
//! could break: every object refuses a member its model does not declare, the
//! required members, sequential step ids, the agent-only members, ISO 8601
//! timestamps, the `llm_call_count` 0 rule, and every observation result
//! naming a call of its own step. [`export`] refuses to encode a document
//! that fails it.

use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The version written, as Harbor's RFC 0001 defines it (spec 102 section 3.1).
pub const SCHEMA_VERSION: &str = "ATIF-v1.7";

/// The marker for an absolute path outside the workspace and the home.
pub const OUTSIDE_WORKSPACE: &str = "[outside-workspace]";

/// The marker for a path in the product home.
pub const HOME_MARKER: &str = "[home]";

/// The shortest secret value that is used: a shorter one would redact ordinary
/// text (spec 102 section 3.5 rule 1).
pub const MIN_SECRET_BYTES: usize = 8;

/// Who a step is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The prompt the attempt was given, or a user turn the stream carried.
    User,
    /// A provider turn.
    Agent,
}

impl Source {
    fn word(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
        }
    }
}

/// One tool call a turn made.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// The provider's call id.
    pub id: String,
    /// The tool.
    pub name: String,
    /// The arguments as the provider gave them; always an object.
    pub arguments: Value,
}

/// What came back for one call.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// The call it answers.
    pub call_id: String,
    /// The output, as text; `None` for a denied call the stream gave no
    /// result for.
    pub content: Option<String>,
    /// Whether the call was denied and never ran (spec 004 section 3.11).
    pub denied: bool,
}

/// Token and cost counts a provider reported. A count it did not report is
/// `None` and is omitted, never 0.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metrics {
    /// Input tokens, cached ones included.
    pub prompt_tokens: Option<u64>,
    /// Output tokens.
    pub completion_tokens: Option<u64>,
    /// Input tokens read from a cache.
    pub cached_tokens: Option<u64>,
    /// Input tokens written to a cache, which the RFC keeps in `extra`.
    pub cache_creation_tokens: Option<u64>,
    /// The cost in US dollars.
    pub cost_usd: Option<f64>,
}

/// One step of a trajectory.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Who it is from.
    pub source: Source,
    /// When, from the provider's own record; never the clock. One that is
    /// not ISO 8601 is not written.
    pub timestamp: Option<String>,
    /// The model of an agent step.
    pub model: Option<String>,
    /// The turn's text.
    pub message: String,
    /// The turn's reasoning text.
    pub reasoning: Option<String>,
    /// The calls it made.
    pub calls: Vec<ToolCall>,
    /// What came back for them.
    pub results: Vec<ToolResult>,
    /// The turn's own counts.
    pub metrics: Option<Metrics>,
    /// How many model inferences the step is, where the stream says.
    pub llm_call_count: Option<u32>,
    /// The call of a delegating turn this step was made under, for a
    /// provider's subagent.
    pub parent_call: Option<String>,
}

impl Step {
    /// A step from `source` with this text and nothing else.
    #[must_use]
    pub fn new(source: Source, message: &str) -> Self {
        Self {
            source,
            timestamp: None,
            model: None,
            message: message.to_string(),
            reasoning: None,
            calls: Vec::new(),
            results: Vec::new(),
            metrics: None,
            llm_call_count: None,
            parent_call: None,
        }
    }
}

/// What an adapter's mapping of one retained stream produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mapped {
    /// The provider's version, where its stream reported one.
    pub agent_version: Option<String>,
    /// The model its stream reported.
    pub model: Option<String>,
    /// The steps after the prompt, in order.
    pub steps: Vec<Step>,
    /// The provider's reported totals.
    pub totals: Metrics,
}

/// A stream the mapping could not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {detail}")]
pub struct Unreadable {
    /// The physical line, from 1.
    pub line: usize,
    /// What was wrong.
    pub detail: String,
}

/// The known secret values and the paths a document is redacted by (spec 102
/// section 3.5). Values are borrowed from their holder for as long as the
/// redaction lasts and never copied. Its `Debug` names the secrets and never
/// shows a value, so a redactor that reaches a log leaks nothing.
#[derive(Clone, Default)]
pub struct Redactor<'a> {
    secrets: Vec<(String, &'a str)>,
    skipped: BTreeSet<String>,
    unobtainable: BTreeSet<String>,
    workspaces: Vec<String>,
    homes: Vec<String>,
}

impl std::fmt::Debug for Redactor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.secrets.iter().map(|(n, _)| n.as_str()).collect();
        f.debug_struct("Redactor")
            .field("secrets", &names)
            .field("skipped", &self.skipped)
            .field("unobtainable", &self.unobtainable)
            .field("workspaces", &self.workspaces)
            .field("homes", &self.homes)
            .finish()
    }
}

/// What a redaction did, as a document records it. Names and counts only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// Secret names whose value was searched for.
    pub applied: Vec<String>,
    /// Secret names too short to use.
    pub skipped: Vec<String>,
    /// Secret names the process could not obtain.
    pub unobtainable: Vec<String>,
    /// How many absolute paths were rewritten.
    pub path_rewrites: usize,
}

fn roots(paths: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = paths
        .iter()
        .map(|p| p.trim_end_matches('/').to_string())
        .filter(|p| !p.is_empty())
        .collect();
    // The longest first, so a nested root is matched before its parent.
    out.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    out.dedup();
    out
}

/// Whether `c`, before a `/`, makes the `/` the start of a path: anything but
/// a character a relative path or a word continues with.
fn starts_word(c: char) -> bool {
    !(c.is_alphanumeric() || "_.~$-/".contains(c))
}

/// Whether `c` ends a path.
fn ends_path(c: char) -> bool {
    c.is_whitespace() || "\"'()[]{}<>,;:|*?`".contains(c)
}

impl<'a> Redactor<'a> {
    /// A redactor for a workspace and a product home. Each spelling given is a
    /// root a path may be matched against.
    #[must_use]
    pub fn new(workspaces: &[&str], homes: &[&str]) -> Self {
        Self {
            workspaces: roots(workspaces),
            homes: roots(homes),
            ..Self::default()
        }
    }

    /// Know one secret by name. A value shorter than [`MIN_SECRET_BYTES`] is
    /// listed as skipped and never used.
    pub fn know(&mut self, name: &str, value: &'a str) {
        if value.len() < MIN_SECRET_BYTES {
            self.skipped.insert(name.to_string());
        } else {
            self.secrets.push((name.to_string(), value));
        }
    }

    /// Name a secret the process could not obtain.
    pub fn unobtainable(&mut self, name: &str) {
        self.unobtainable.insert(name.to_string());
    }

    fn string(&self, text: &str, applied: &mut Applied) -> String {
        let mut out = text.to_string();
        // Longest first, so a value that contains another is replaced whole.
        let mut order: Vec<&(String, &str)> = self.secrets.iter().collect();
        order.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
        for (name, value) in order {
            if out.contains(value) {
                let marker = format!("[redacted:{name}]");
                let mut next = String::with_capacity(out.len());
                let mut copied = 0;
                for (at, _) in out.match_indices(value) {
                    next.push_str(&out[copied..at]);
                    next.push_str(&marker);
                    copied = at + value.len();
                }
                next.push_str(&out[copied..]);
                out = next;
            }
        }
        self.paths(&out, applied)
    }

    fn paths(&self, text: &str, applied: &mut Applied) -> String {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let at = |i: usize| chars.get(i).map_or(text.len(), |(b, _)| *b);
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i].1;
            let boundary = i == 0 || starts_word(chars[i - 1].1);
            if c != '/' || !boundary {
                i += 1;
                continue;
            }
            let mut slashes = 1;
            while chars.get(i + slashes).is_some_and(|(_, c)| *c == '/') {
                slashes += 1;
            }
            let mut end = i + slashes;
            while end < chars.len() && !ends_path(chars[end].1) {
                end += 1;
            }
            // `scheme://authority/...` is an address, not a path; `file:///x`
            // and any other run of slashes is the path its last slash starts.
            let after_scheme = i > 0 && chars[i - 1].1 == ':';
            if slashes == 2 && after_scheme {
                i = end;
                continue;
            }
            let start = i + slashes - 1;
            // A trailing full stop is the sentence's, not the path's.
            while end > start + 1 && chars[end - 1].1 == '.' {
                end -= 1;
            }
            if end > start + 1 {
                out.push_str(&text[copied..at(start)]);
                out.push_str(&self.path(&text[at(start)..at(end)]));
                applied.path_rewrites += 1;
                copied = at(end);
            }
            i = end.max(i + 1);
        }
        out.push_str(&text[copied..]);
        out
    }

    fn path(&self, path: &str) -> String {
        let under = |root: &str| {
            path == root || path.strip_prefix(root).is_some_and(|r| r.starts_with('/'))
        };
        for root in &self.workspaces {
            if under(root) {
                let rest = path[root.len()..].trim_start_matches('/');
                return format!("./{rest}");
            }
        }
        if self.homes.iter().any(|h| under(h)) {
            return HOME_MARKER.to_string();
        }
        OUTSIDE_WORKSPACE.to_string()
    }

    fn value(&self, value: &Value, applied: &mut Applied) -> Value {
        match value {
            Value::String(s) => Value::String(self.string(s, applied)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.value(v, applied)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (self.string(k, applied), self.value(v, applied)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Redact every string, and every key, of `document`.
    #[must_use]
    pub fn redact(&self, document: &Value) -> (Value, Applied) {
        let mut applied = Applied::default();
        let redacted = self.value(document, &mut applied);
        let mut names: Vec<String> = self.secrets.iter().map(|(n, _)| n.clone()).collect();
        names.sort();
        names.dedup();
        applied.applied = names;
        applied.skipped = self.skipped.iter().cloned().collect();
        applied.unobtainable = self.unobtainable.iter().cloned().collect();
        (redacted, applied)
    }
}

/// What a document says about where it came from.
#[derive(Debug, Clone)]
pub struct Provenance {
    /// `session_id`.
    pub session_id: String,
    /// `trajectory_id`.
    pub trajectory_id: String,
    /// `agent.name`: the adapter's name.
    pub agent_name: String,
    /// `agent.version`: the provider version its stream reported.
    pub agent_version: String,
    /// `agent.model_name`, where the records hold one.
    pub model: Option<String>,
    /// `extra.statecraft`, without its redaction member.
    pub statecraft: Map<String, Value>,
}

fn metrics_value(m: &Metrics, prefix: &str) -> Map<String, Value> {
    let mut out = Map::new();
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            out.insert(format!("{prefix}{k}"), v);
        }
    };
    put("prompt_tokens", m.prompt_tokens.map(Value::from));
    put("completion_tokens", m.completion_tokens.map(Value::from));
    put("cached_tokens", m.cached_tokens.map(Value::from));
    put("cost_usd", m.cost_usd.map(Value::from));
    if let Some(created) = m.cache_creation_tokens {
        out.insert(
            "extra".into(),
            json!({ "cache_creation_input_tokens": created }),
        );
    }
    out
}

fn statecraft_extra(members: Map<String, Value>) -> Value {
    json!({ "statecraft": Value::Object(members) })
}

fn step_value(id: usize, step: &Step) -> Value {
    let mut s = Map::new();
    s.insert("step_id".into(), json!(id));
    s.insert("source".into(), json!(step.source.word()));
    s.insert("message".into(), json!(step.message));
    if let Some(t) = step.timestamp.as_deref().filter(|t| is_timestamp(t)) {
        s.insert("timestamp".into(), json!(t));
    }
    let mut extra = Map::new();
    if let Some(parent) = &step.parent_call {
        extra.insert("parentCallId".into(), json!(parent));
    }
    if step.source == Source::Agent {
        if let Some(m) = &step.model {
            s.insert("model_name".into(), json!(m));
        }
        if let Some(r) = &step.reasoning {
            s.insert("reasoning_content".into(), json!(r));
        }
        if let Some(n) = step.llm_call_count {
            s.insert("llm_call_count".into(), json!(n));
        }
        if !step.calls.is_empty() {
            let calls: Vec<Value> = step
                .calls
                .iter()
                .map(|c| {
                    json!({
                        "tool_call_id": c.id,
                        "function_name": c.name,
                        "arguments": c.arguments,
                    })
                })
                .collect();
            s.insert("tool_calls".into(), Value::Array(calls));
        }
        if !step.results.is_empty() {
            let results: Vec<Value> = step
                .results
                .iter()
                .map(|r| {
                    let mut o = Map::new();
                    o.insert("source_call_id".into(), json!(r.call_id));
                    if let Some(content) = &r.content {
                        o.insert("content".into(), json!(content));
                    }
                    if r.denied {
                        let mut denied = Map::new();
                        denied.insert("denied".into(), json!(true));
                        o.insert("extra".into(), statecraft_extra(denied));
                    }
                    Value::Object(o)
                })
                .collect();
            s.insert("observation".into(), json!({ "results": results }));
        }
        if let Some(m) = &step.metrics {
            let metrics = metrics_value(m, "");
            if !metrics.is_empty() {
                s.insert("metrics".into(), Value::Object(metrics));
            }
        }
    }
    if !extra.is_empty() {
        s.insert("extra".into(), statecraft_extra(extra));
    }
    Value::Object(s)
}

/// The document, before redaction. Step 1 is the prompt; the adapter's
/// steps follow it, numbered on from 2.
#[must_use]
pub fn document(provenance: &Provenance, prompt: &str, mapped: &Mapped) -> Value {
    let mut all = vec![Step::new(Source::User, prompt)];
    all.extend(mapped.steps.iter().cloned());
    let steps: Vec<Value> = all
        .iter()
        .enumerate()
        .map(|(n, step)| step_value(n + 1, step))
        .collect();
    let mut agent = Map::new();
    agent.insert("name".into(), json!(provenance.agent_name));
    agent.insert("version".into(), json!(provenance.agent_version));
    if let Some(m) = &provenance.model {
        agent.insert("model_name".into(), json!(m));
    }
    let mut root = Map::new();
    root.insert("schema_version".into(), json!(SCHEMA_VERSION));
    root.insert("session_id".into(), json!(provenance.session_id));
    root.insert("trajectory_id".into(), json!(provenance.trajectory_id));
    root.insert("agent".into(), Value::Object(agent));
    root.insert("steps".into(), Value::Array(steps));
    let finals = metrics_value(&mapped.totals, "total_");
    if !finals.is_empty() {
        root.insert("final_metrics".into(), Value::Object(finals));
    }
    root.insert(
        "extra".into(),
        statecraft_extra(provenance.statecraft.clone()),
    );
    Value::Object(root)
}

/// The document redacted, with what was applied recorded in
/// `extra.statecraft.redaction`, checked, and encoded canonically.
///
/// # Errors
///
/// What [`check`] found wrong with the document.
pub fn export(
    provenance: &Provenance,
    prompt: &str,
    mapped: &Mapped,
    redactor: &Redactor<'_>,
) -> Result<Vec<u8>, String> {
    let (mut redacted, applied) = redactor.redact(&document(provenance, prompt, mapped));
    redacted["extra"]["statecraft"]["redaction"] = json!({
        "applied": applied.applied,
        "skipped": applied.skipped,
        "unobtainable": applied.unobtainable,
        "pathRewrites": applied.path_rewrites,
    });
    check(&redacted)?;
    Ok(canonical(&redacted))
}

/// Canonical bytes: keys sorted, no insignificant whitespace, one trailing
/// newline (spec 102 section 3.6). The order is sorted here and not left to
/// the map type, which another crate's feature can change.
#[must_use]
pub fn canonical(value: &Value) -> Vec<u8> {
    fn write(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                out.push('{');
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                for (n, k) in keys.into_iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(k.clone()).to_string());
                    out.push(':');
                    write(&map[k], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    write(item, out);
                }
                out.push(']');
            }
            scalar => out.push_str(&scalar.to_string()),
        }
    }
    let mut out = String::new();
    write(value, &mut out);
    out.push('\n');
    out.into_bytes()
}

/// Whether `t` is an ISO 8601 date-time the reference validator reads:
/// `YYYY-MM-DDTHH:MM:SS`, optional fraction, then `Z` or `±HH:MM`.
#[must_use]
pub fn is_timestamp(t: &str) -> bool {
    let b = t.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|s| s.iter().all(u8::is_ascii_digit));
    let shape = b.len() >= 20
        && digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && (b[10] == b'T' || b[10] == b' ')
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19);
    if !shape {
        return false;
    }
    let number = |r: std::ops::Range<usize>| t[r].parse::<u32>().unwrap_or(99);
    let ranged = (1..=12).contains(&number(5..7))
        && (1..=31).contains(&number(8..10))
        && number(11..13) < 24
        && number(14..16) < 60
        && number(17..19) < 60;
    let mut rest = &t[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let n = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return false;
        }
        rest = &fraction[n..];
    }
    let zone = rest == "Z"
        || (rest.len() == 6
            && (rest.starts_with('+') || rest.starts_with('-'))
            && rest.as_bytes()[3] == b':'
            && rest[1..3].bytes().all(|c| c.is_ascii_digit())
            && rest[4..6].bytes().all(|c| c.is_ascii_digit()));
    ranged && zone
}

const ROOT: &[&str] = &[
    "schema_version",
    "session_id",
    "trajectory_id",
    "agent",
    "steps",
    "notes",
    "final_metrics",
    "continued_trajectory_ref",
    "extra",
    "subagent_trajectories",
];
const AGENT: &[&str] = &["name", "version", "model_name", "tool_definitions", "extra"];
const FINAL_METRICS: &[&str] = &[
    "total_prompt_tokens",
    "total_completion_tokens",
    "total_cached_tokens",
    "total_cost_usd",
    "total_steps",
    "extra",
];
const STEP: &[&str] = &[
    "step_id",
    "timestamp",
    "source",
    "model_name",
    "reasoning_effort",
    "message",
    "reasoning_content",
    "tool_calls",
    "observation",
    "metrics",
    "is_copied_context",
    "llm_call_count",
    "extra",
];
const AGENT_ONLY: &[&str] = &[
    "model_name",
    "reasoning_effort",
    "reasoning_content",
    "tool_calls",
    "metrics",
];
const TOOL_CALL: &[&str] = &["tool_call_id", "function_name", "arguments", "extra"];
const METRICS: &[&str] = &[
    "prompt_tokens",
    "completion_tokens",
    "cached_tokens",
    "cost_usd",
    "prompt_token_ids",
    "completion_token_ids",
    "logprobs",
    "extra",
];
const OBSERVATION: &[&str] = &["results"];
const OBSERVATION_RESULT: &[&str] = &[
    "source_call_id",
    "content",
    "subagent_trajectory_ref",
    "extra",
];

fn object<'v>(
    value: &'v Value,
    allowed: &[&str],
    what: &str,
) -> Result<&'v Map<String, Value>, String> {
    let map = value
        .as_object()
        .ok_or_else(|| format!("{what} must be an object"))?;
    if let Some(key) = map.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(format!(
            "{what} has a member the RFC does not define: {key}"
        ));
    }
    if let Some(extra) = map.get("extra")
        && !extra.is_object()
    {
        return Err(format!("{what}.extra must be an object"));
    }
    Ok(map)
}

fn text(map: &Map<String, Value>, key: &str, what: &str) -> Result<(), String> {
    map.get(key)
        .and_then(Value::as_str)
        .map(|_| ())
        .ok_or_else(|| format!("{what}.{key} must be a string"))
}

fn optional<'v>(map: &'v Map<String, Value>, key: &str) -> Option<&'v Value> {
    map.get(key).filter(|v| !v.is_null())
}

fn counts(map: &Map<String, Value>, keys: &[&str], what: &str) -> Result<(), String> {
    for key in keys {
        if let Some(v) = optional(map, key)
            && !v.is_u64()
        {
            return Err(format!("{what}.{key} must be a non-negative integer"));
        }
    }
    Ok(())
}

fn check_metrics(value: &Value, what: &str) -> Result<(), String> {
    let m = object(value, METRICS, what)?;
    counts(
        m,
        &["prompt_tokens", "completion_tokens", "cached_tokens"],
        what,
    )?;
    if let Some(v) = optional(m, "cost_usd")
        && !v.is_number()
    {
        return Err(format!("{what}.cost_usd must be a number"));
    }
    Ok(())
}

/// A check of a document against the reference validator's rules that a
/// document written here could break.
///
/// # Errors
///
/// The first rule the document breaks.
pub fn check(document: &Value) -> Result<(), String> {
    let root = object(document, ROOT, "the document")?;
    if root.get("schema_version") != Some(&json!(SCHEMA_VERSION)) {
        return Err(format!("schema_version must be {SCHEMA_VERSION}"));
    }
    for key in ["session_id", "trajectory_id"] {
        if optional(root, key).is_some() {
            text(root, key, "the document")?;
        }
    }
    let agent = object(root.get("agent").unwrap_or(&Value::Null), AGENT, "agent")?;
    text(agent, "name", "agent")?;
    text(agent, "version", "agent")?;
    if optional(agent, "model_name").is_some() {
        text(agent, "model_name", "agent")?;
    }
    if let Some(finals) = optional(root, "final_metrics") {
        let f = object(finals, FINAL_METRICS, "final_metrics")?;
        counts(
            f,
            &[
                "total_prompt_tokens",
                "total_completion_tokens",
                "total_cached_tokens",
                "total_steps",
            ],
            "final_metrics",
        )?;
        if let Some(v) = optional(f, "total_cost_usd")
            && !v.is_number()
        {
            return Err("final_metrics.total_cost_usd must be a number".into());
        }
    }
    let steps = root
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("steps must be an array")?;
    for (n, value) in steps.iter().enumerate() {
        let id = n + 1;
        let what = format!("steps[{n}]");
        let step = object(value, STEP, &what)?;
        if step.get("step_id") != Some(&json!(id)) {
            return Err(format!("{what}.step_id must be {id}"));
        }
        let source = step
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !["system", "user", "agent"].contains(&source) {
            return Err(format!("{what}.source {source:?} is not allowed"));
        }
        text(step, "message", &what)?;
        if let Some(t) = optional(step, "timestamp")
            && !t.as_str().is_some_and(is_timestamp)
        {
            return Err(format!("{what}.timestamp is not ISO 8601"));
        }
        if source != "agent"
            && let Some(member) = AGENT_ONLY.iter().find(|m| optional(step, m).is_some())
        {
            return Err(format!("{what}.{member} is for an agent step"));
        }
        if let Some(v) = optional(step, "llm_call_count") {
            if !v.is_u64() {
                return Err(format!(
                    "{what}.llm_call_count must be a non-negative integer"
                ));
            }
            if v == &json!(0)
                && source == "agent"
                && (optional(step, "metrics").is_some()
                    || optional(step, "reasoning_content").is_some())
            {
                return Err(format!(
                    "{what}: llm_call_count 0 forbids metrics and reasoning"
                ));
            }
        }
        if optional(step, "reasoning_content").is_some() {
            text(step, "reasoning_content", &what)?;
        }
        if let Some(m) = optional(step, "metrics") {
            check_metrics(m, &format!("{what}.metrics"))?;
        }
        let mut calls = BTreeSet::new();
        if let Some(list) = optional(step, "tool_calls") {
            for call in list
                .as_array()
                .ok_or(format!("{what}.tool_calls must be an array"))?
            {
                let c = object(call, TOOL_CALL, &format!("{what}.tool_calls[]"))?;
                text(c, "tool_call_id", "tool_call")?;
                text(c, "function_name", "tool_call")?;
                if !c.get("arguments").is_some_and(Value::is_object) {
                    return Err(format!("{what}: a tool call's arguments must be an object"));
                }
                calls.insert(c["tool_call_id"].as_str().unwrap_or_default());
            }
        }
        if let Some(observation) = optional(step, "observation") {
            let o = object(observation, OBSERVATION, &format!("{what}.observation"))?;
            let results = o
                .get("results")
                .and_then(Value::as_array)
                .ok_or(format!("{what}.observation.results must be an array"))?;
            for result in results {
                let r = object(
                    result,
                    OBSERVATION_RESULT,
                    &format!("{what}.observation.results[]"),
                )?;
                if let Some(content) = optional(r, "content")
                    && !content.is_string()
                {
                    return Err(format!("{what}: a result's content must be a string"));
                }
                if let Some(call) = optional(r, "source_call_id") {
                    let call = call
                        .as_str()
                        .ok_or(format!("{what}: source_call_id must be a string"))?;
                    if !calls.contains(call) {
                        return Err(format!(
                            "{what}: a result names {call:?}, which is not a call of the step"
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "sk-ant-oat01-secretvalue";

    fn redactor() -> Redactor<'static> {
        let mut r = Redactor::new(&["/work/space", "/work/space/nested"], &["/home/p"]);
        r.know("provider-token", TOKEN);
        r.know("short", "abc");
        r.unobtainable("attempt-token");
        r
    }

    fn provenance() -> Provenance {
        Provenance {
            session_id: "run".into(),
            trajectory_id: "t".into(),
            agent_name: "a".into(),
            agent_version: "1".into(),
            model: None,
            statecraft: Map::new(),
        }
    }

    /// R-3: a known value is replaced by a marker naming it, and a short
    /// value is skipped and named, never used.
    #[test]
    fn r3_a_known_value_is_replaced_by_its_name_and_a_short_one_is_skipped() {
        let (out, applied) = redactor().redact(&json!({
            "a": format!("x {TOKEN} y abc {TOKEN}"),
            TOKEN: 1,
        }));
        assert_eq!(
            out["a"],
            "x [redacted:provider-token] y abc [redacted:provider-token]"
        );
        assert_eq!(out["[redacted:provider-token]"], 1, "keys are redacted too");
        assert_eq!(applied.applied, ["provider-token"]);
        assert_eq!(applied.skipped, ["short"]);
        assert_eq!(applied.unobtainable, ["attempt-token"]);
    }

    /// R-3: a redactor's debug form names its secrets and never shows one.
    #[test]
    fn r3_a_redactors_debug_form_names_secrets_and_shows_no_value() {
        let shown = format!("{:?}", redactor());
        assert!(shown.contains("provider-token"), "{shown}");
        assert!(!shown.contains(TOKEN), "{shown}");
    }

    /// R-3: every absolute path is relative to the workspace, the home
    /// marker, or the outside marker; a URL and a relative path are left.
    #[test]
    fn r3_paths_are_relative_to_the_workspace_or_a_marker() {
        let (out, applied) = redactor().redact(&json!({
            "a": "edit /work/space/src/main.rs, then /etc/passwd. also (/home/p/records/x) and /work/space",
            "b": "see https://example.com/a/b and a/b, ./c, ~/d and 1/2",
            "c": "open file:///Users/someone/key.pem; cat>/tmp/x \"/var/y\" --out=/opt/z",
            "d": "/work/spaces/other and /work/space/nested/n",
        }));
        assert_eq!(
            out["a"],
            "edit ./src/main.rs, then [outside-workspace]. also ([home]) and ./"
        );
        assert_eq!(
            out["b"],
            "see https://example.com/a/b and a/b, ./c, ~/d and 1/2"
        );
        assert_eq!(
            out["c"],
            "open file://[outside-workspace]; cat>[outside-workspace] \"[outside-workspace]\" --out=[outside-workspace]"
        );
        assert_eq!(out["d"], "[outside-workspace] and ./n");
        assert_eq!(applied.path_rewrites, 10);
    }

    /// R-4: keys sorted, no insignificant whitespace, one trailing newline.
    #[test]
    fn r4_the_encoding_sorts_keys_and_ends_with_one_newline() {
        let bytes = canonical(&json!({"b": [1, {"z": 1, "a": 2}], "a": "x\n"}));
        assert_eq!(bytes, b"{\"a\":\"x\\n\",\"b\":[1,{\"a\":2,\"z\":1}]}\n");
    }

    #[test]
    fn a_result_naming_no_call_of_its_step_is_refused() {
        let mut step = Step::new(Source::Agent, "x");
        step.results.push(ToolResult {
            call_id: "nope".into(),
            content: None,
            denied: false,
        });
        let mapped = Mapped {
            steps: vec![step],
            ..Mapped::default()
        };
        assert!(check(&document(&provenance(), "p", &mapped)).is_err());
    }

    #[test]
    fn a_member_the_rfc_does_not_define_is_refused() {
        let mut doc = document(&provenance(), "p", &Mapped::default());
        assert_eq!(check(&doc), Ok(()));
        doc["steps"][0]["extra_member"] = json!(1);
        assert!(check(&doc).unwrap_err().contains("extra_member"));
    }

    #[test]
    fn timestamps_are_iso_8601_or_not_written() {
        assert!(is_timestamp("2026-09-17T12:34:56.789Z"));
        assert!(is_timestamp("2026-09-17T12:34:56+02:00"));
        assert!(!is_timestamp("2026-13-17T12:34:56Z"));
        assert!(!is_timestamp("yesterday"));
        let mut step = Step::new(Source::Agent, "x");
        step.timestamp = Some("yesterday".into());
        let mapped = Mapped {
            steps: vec![step],
            ..Mapped::default()
        };
        let doc = document(&provenance(), "p", &mapped);
        assert!(doc["steps"][1].get("timestamp").is_none());
        assert_eq!(check(&doc), Ok(()));
    }

    #[test]
    fn a_total_the_provider_did_not_report_is_omitted_never_zero() {
        let doc = document(&provenance(), "p", &Mapped::default());
        assert!(doc.get("final_metrics").is_none());
        let mapped = Mapped {
            totals: Metrics {
                cost_usd: Some(0.5),
                ..Metrics::default()
            },
            ..Mapped::default()
        };
        let doc = document(&provenance(), "p", &mapped);
        assert_eq!(doc["final_metrics"], json!({"total_cost_usd": 0.5}));
    }
}
