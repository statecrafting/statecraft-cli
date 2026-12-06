//! Spec 097 at the command surface: which export is configured, the trace
//! context a run records and hands its child, and the send after a verb.
//!
//! Nothing here changes an exit code, an outcome, a record or a stop word.
//! A configuration that cannot be used and a send that fails are each one
//! line on standard error (section 3.8), and the verb's answer is unchanged.

use statecraft_run::record::{Chain, Kind};
use statecraft_run::session::INTENT_SUBJECT;
use statecraft_trace::config::Otlp;
use statecraft_trace::context::{self, TraceContext};
use statecraft_trace::{export, projection};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The export `home.json` configures for `root`, or why there is none to use.
///
/// # Errors
///
/// The line to print: `home.json` does not read, its `telemetry` member is
/// malformed, or the project declaration carries one.
pub fn configured(home: &Path, root: &Path) -> Result<Option<Otlp>, String> {
    let layout = statecraft_home::home::Layout::new(home);
    let personal = statecraft_home::home::Personal::read(&layout).map_err(|e| e.to_string())?;
    let manifest = statecraft_environment::manifest::Manifest::read(root)
        .ok()
        .flatten();
    statecraft_home::telemetry::configured(&personal, manifest.as_ref().map(|m| &m.project))
        .map_err(|r| r.to_string())
}

/// The context the run's first intent records, and the context in effect for
/// this attempt (section 3.6). A run that already has an intent records
/// nothing more and continues the one it recorded, if any.
///
/// # Errors
///
/// A trace id had to be generated and the random source could not be read.
pub fn for_attempt(
    chain: &Chain,
    run_id: &str,
    export_configured: bool,
    from_loop: Option<&TraceContext>,
) -> Result<(Option<TraceContext>, Option<TraceContext>), String> {
    let begun = chain
        .entries()
        .iter()
        .any(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT && e.run_id == run_id);
    if begun {
        return Ok((None, statecraft_run::session::trace_context(chain, run_id)));
    }
    let resolved = context::resolve(
        std::env::var("TRACEPARENT").ok().as_deref(),
        std::env::var("TRACESTATE").ok().as_deref(),
        from_loop,
        export_configured,
    )
    .map_err(|e| format!("the random source could not be read: {e}"))?;
    Ok((resolved.clone(), resolved))
}

/// `TRACEPARENT`, naming the span of the attempt `attempt` of `run_id`, and
/// `TRACESTATE` when one was given (section 3.6). Empty when the attempt's
/// intent is not in the chain.
#[must_use]
pub fn child_variables(
    chain: &Chain,
    run_id: &str,
    attempt: u32,
    ctx: &TraceContext,
) -> Vec<(String, String)> {
    let intent = chain.records().iter().rev().find(|r| {
        let p = &r.payload;
        p["kind"] == "intent"
            && p["subject"] == INTENT_SUBJECT
            && p["run_id"] == run_id
            && p["attempt"] == attempt
    });
    let Some(span) = intent.and_then(|r| context::span_id("attempt", &r.record_hash)) else {
        return Vec::new();
    };
    ctx.child_environment(&span)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}

/// `TRACEPARENT`, naming the span of the judge session whose intent is the
/// chain's last record, and `TRACESTATE` when one was given (section 3.6, "A
/// judge session gets the same with its own span id"). Empty when the run
/// recorded no context or the last record is not that intent.
#[must_use]
pub fn judge_variables(chain: &Chain, run_id: &str) -> Vec<(String, String)> {
    let Some(ctx) = statecraft_run::session::trace_context(chain, run_id) else {
        return Vec::new();
    };
    let Some(intent) = chain.records().last().filter(|r| {
        let p = &r.payload;
        p["kind"] == "intent"
            && p["subject"] == statecraft_run::review::JUDGE_INTENT_SUBJECT
            && p["run_id"] == run_id
    }) else {
        return Vec::new();
    };
    let Some(span) = context::span_id("judge", &intent.record_hash) else {
        return Vec::new();
    };
    ctx.child_environment(&span)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}

/// What a verb notes before it runs, so that afterwards it sends exactly the
/// spans the records it appended closed (section 3.2, "When the export
/// runs").
pub struct Watch {
    armed: Option<(Otlp, PathBuf, PathBuf, usize)>,
}

/// Note the chain's length for `root` before a verb, when export is
/// configured. A configuration that cannot be used is reported now, once.
pub fn watch(home: &Path, root: &Path, stderr: &mut dyn Write) -> Watch {
    let otlp = match configured(home, root) {
        Ok(Some(otlp)) => otlp,
        Ok(None) => return Watch { armed: None },
        Err(line) => {
            let _ = writeln!(stderr, "statecraft-cli: span export is off: {line}");
            return Watch { armed: None };
        }
    };
    let from = Chain::open(home, root).map_or(0, |(c, _)| c.records().len());
    Watch {
        armed: Some((otlp, home.to_path_buf(), root.to_path_buf(), from)),
    }
}

/// [`watch`] for the target a verb was typed, keyed as its records are. A
/// path that names no registration has no chain to watch, and the verb
/// answers that itself.
pub fn watch_typed(
    home: &Path,
    registry: &statecraft_environment::registry::Registry,
    typed: &Path,
    stderr: &mut dyn Write,
) -> Watch {
    match crate::application::registered(registry, typed) {
        Ok(root) => watch(home, &root, stderr),
        Err(_) => Watch { armed: None },
    }
}

impl Watch {
    /// Send, once, the spans closed by a record appended since [`watch`].
    pub fn send(self, stderr: &mut dyn Write) {
        let Some((otlp, home, root, from)) = self.armed else {
            return;
        };
        let Ok((chain, _)) = Chain::open(&home, &root) else {
            return;
        };
        let records = chain.records();
        let appended: BTreeSet<&str> = records
            .iter()
            .skip(from)
            .map(|r| r.record_hash.as_str())
            .collect();
        if appended.is_empty() {
            return;
        }
        let views: Vec<projection::Record<'_>> = records
            .iter()
            .map(|r| projection::Record {
                record_hash: &r.record_hash,
                timestamp: &r.timestamp,
                payload: &r.payload,
            })
            .collect();
        let spans = projection::project(&views);
        let closed: Vec<&projection::Span> = spans
            .iter()
            .filter(|s| s.closing_record().is_some_and(|h| appended.contains(h)))
            .collect();
        if closed.is_empty() {
            return;
        }
        if !otlp.headers.is_empty() {
            // Section 3.1 names a header value by a secret in spec 046's
            // store, and spec 046 defines a type, not a store: no value can
            // be read, so nothing is sent rather than sent without it.
            let _ = writeln!(
                stderr,
                "statecraft-cli: span export to {} failed: {} span(s) not sent: header secrets \
                 cannot be read",
                statecraft_trace::config::host_of(&otlp.endpoint),
                closed.len()
            );
            return;
        }
        export::send_reporting(&otlp, &[], &closed, stderr);
    }
}
