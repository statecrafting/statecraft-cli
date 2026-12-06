//! The trace context (spec 097 section 3.6).
//!
//! Where a run's trace id comes from, in order: a caller's `TRACEPARENT`, the
//! loop that started the run, or a new random id when export is configured.
//! The answer is recorded once, as `traceContext` beside the work order in
//! the run's first intent, and every span of the run reads it from there.

use serde::{Deserialize, Serialize};

/// The intent member the context is recorded as.
pub const INTENT_KEY: &str = "traceContext";

/// Where a context came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The caller's `TRACEPARENT`, continued.
    Caller,
    /// The loop that started the run.
    Loop,
    /// A new random trace id, made because export is configured.
    Generated,
}

/// The recorded context: `traceId`, `parentSpanId` or none, `traceState` or
/// none, and `source`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceContext {
    /// 32 lowercase hex digits, not all zero.
    pub trace_id: String,
    /// The span the run's outermost span is a child of: the caller's, or
    /// none for a root.
    pub parent_span_id: Option<String>,
    /// The caller's `TRACESTATE`, kept as given.
    pub trace_state: Option<String>,
    /// Where it came from.
    pub source: Source,
}

/// A parsed W3C Trace Context version `00` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceParent {
    /// The trace id.
    pub trace_id: String,
    /// The parent id.
    pub parent_id: String,
    /// The flags byte, as two hex digits.
    pub flags: String,
}

fn is_lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_zero(s: &str) -> bool {
    s.bytes().all(|b| b == b'0')
}

/// Parse `TRACEPARENT` as version `00`: `00-<32 hex>-<16 hex>-<2 hex>`,
/// lowercase, with a non-zero trace id and parent id. Anything else is `None`,
/// which W3C Trace Context says to ignore.
#[must_use]
pub fn parse_traceparent(value: &str) -> Option<TraceParent> {
    let mut parts = value.split('-');
    let (version, trace, parent, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || version != "00"
        || !is_lower_hex(trace, 32)
        || !is_lower_hex(parent, 16)
        || !is_lower_hex(flags, 2)
        || is_zero(trace)
        || is_zero(parent)
    {
        return None;
    }
    Some(TraceParent {
        trace_id: trace.to_string(),
        parent_id: parent.to_string(),
        flags: flags.to_string(),
    })
}

/// The span name whose id is taken from the second window of its opening
/// record's hash: a run opens on the same record as its first attempt.
pub const SECOND_WINDOW: &str = "run";

/// The id of the span named `span` that `record_hash` opens (section 3.2):
/// 16 hex digits of the hash, after any `<algorithm>:` prefix, the first 16
/// for every span but a run and the next 16 for a run. `None` when the hash
/// has no such digits or they are all zero, which W3C forbids for a span id.
#[must_use]
pub fn span_id(span: &str, record_hash: &str) -> Option<String> {
    let hex = record_hash.rsplit(':').next().unwrap_or(record_hash);
    let from = if span == SECOND_WINDOW { 16 } else { 0 };
    let window = hex.get(from..from + 16)?.to_ascii_lowercase();
    (is_lower_hex(&window, 16) && !is_zero(&window)).then_some(window)
}

/// A new random trace id, from the operating system's random source.
///
/// # Errors
///
/// The random source could not be read.
pub fn generate_trace_id() -> Result<String, getrandom::Error> {
    loop {
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes)?;
        let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if !is_zero(&id) {
            return Ok(id);
        }
    }
}

/// Section 3.6's order: the caller's context, then the loop's, then a
/// generated one when export is configured, else none.
///
/// `traceparent` and `tracestate` are the process environment's values. A
/// malformed `TRACEPARENT` is ignored, and its `TRACESTATE` with it.
///
/// # Errors
///
/// A trace id had to be generated and the random source could not be read.
pub fn resolve(
    traceparent: Option<&str>,
    tracestate: Option<&str>,
    from_loop: Option<&TraceContext>,
    export_configured: bool,
) -> Result<Option<TraceContext>, getrandom::Error> {
    if let Some(parent) = traceparent.and_then(parse_traceparent) {
        return Ok(Some(TraceContext {
            trace_id: parent.trace_id,
            parent_span_id: Some(parent.parent_id),
            trace_state: tracestate.map(str::to_string),
            source: Source::Caller,
        }));
    }
    if let Some(outer) = from_loop {
        return Ok(Some(TraceContext {
            source: Source::Loop,
            ..outer.clone()
        }));
    }
    if export_configured {
        return Ok(Some(TraceContext {
            trace_id: generate_trace_id()?,
            parent_span_id: None,
            trace_state: None,
            source: Source::Generated,
        }));
    }
    Ok(None)
}

impl TraceContext {
    /// The two variables the supervisor adds to a child's environment for
    /// the span `span`: `TRACEPARENT`, and `TRACESTATE` when one was given.
    #[must_use]
    pub fn child_environment(&self, span: &str) -> Vec<(&'static str, String)> {
        let mut vars = vec![("TRACEPARENT", format!("00-{}-{span}-01", self.trace_id))];
        if let Some(state) = &self.trace_state {
            vars.push(("TRACESTATE", state.clone()));
        }
        vars
    }

    /// Whether the trace id is well formed, so a span may carry it.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        is_lower_hex(&self.trace_id, 32)
            && !is_zero(&self.trace_id)
            && self
                .parent_span_id
                .as_deref()
                .is_none_or(|p| is_lower_hex(p, 16) && !is_zero(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

    #[test]
    fn a_version_00_header_parses() {
        let p = parse_traceparent(GOOD).unwrap();
        assert_eq!(p.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
        assert_eq!(p.parent_id, "00f067aa0ba902b7");
    }

    #[test]
    fn a_malformed_header_is_ignored() {
        for bad in [
            "",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-x",
            "00-4bf92f3577b34da6a3ce929d0e0e473-00f067aa0ba902b7-01",
        ] {
            assert!(parse_traceparent(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_caller_comes_first_then_the_loop_then_a_generated_id() {
        let caller = resolve(Some(GOOD), Some("k=v"), None, false)
            .unwrap()
            .unwrap();
        assert_eq!(caller.source, Source::Caller);
        assert_eq!(caller.parent_span_id.as_deref(), Some("00f067aa0ba902b7"));
        assert_eq!(caller.trace_state.as_deref(), Some("k=v"));

        let from_loop = resolve(None, None, Some(&caller), false).unwrap().unwrap();
        assert_eq!(from_loop.source, Source::Loop);
        assert_eq!(from_loop.trace_id, caller.trace_id);

        let generated = resolve(Some("garbage"), Some("k=v"), None, true)
            .unwrap()
            .unwrap();
        assert_eq!(generated.source, Source::Generated);
        assert!(generated.is_valid());
        assert_eq!(generated.trace_state, None);
    }

    /// R-1: with no endpoint configured and no caller context, there is no
    /// context, so nothing is placed in a child's environment.
    #[test]
    fn r1_no_context_without_export_or_caller() {
        assert_eq!(resolve(None, None, None, false).unwrap(), None);
        assert_eq!(resolve(Some("garbage"), None, None, false).unwrap(), None);
    }

    #[test]
    fn r4_the_child_receives_the_attempt_span_and_the_callers_state() {
        let ctx = resolve(Some(GOOD), Some("k=v"), None, false)
            .unwrap()
            .unwrap();
        let env = ctx.child_environment("1111222233334444");
        assert_eq!(
            env,
            vec![
                (
                    "TRACEPARENT",
                    "00-4bf92f3577b34da6a3ce929d0e0e4736-1111222233334444-01".to_string()
                ),
                ("TRACESTATE", "k=v".to_string()),
            ]
        );
    }

    #[test]
    fn a_span_id_carries_its_kind_and_the_record_hash() {
        let hash = "sha256:ABCDEF0123456789fedcba9876543210ff";
        assert_eq!(
            span_id("attempt", hash).as_deref(),
            Some("abcdef0123456789")
        );
        assert_eq!(span_id("run", hash).as_deref(), Some("fedcba9876543210"));
        assert_ne!(span_id("run", hash), span_id("attempt", hash));
        assert_eq!(span_id("run", "0123456789abcdef00"), None);
        assert_eq!(span_id("loop", "short"), None);
        assert_eq!(span_id("loop", "0000000000000000aa"), None);
    }

    #[test]
    fn the_recorded_shape_is_camel_case_with_explicit_nones() {
        let ctx = TraceContext {
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".into(),
            parent_span_id: None,
            trace_state: None,
            source: Source::Generated,
        };
        assert_eq!(
            serde_json::to_value(&ctx).unwrap(),
            serde_json::json!({
                "traceId": "4bf92f3577b34da6a3ce929d0e0e4736",
                "parentSpanId": null,
                "traceState": null,
                "source": "generated",
            })
        );
    }
}
