//! What the supervisor does when a hook failed where it could not answer
//! (spec 099 sections 3.2 and 3.4).
//!
//! A gate refuses its own failures, and [`crate::launch::GATE_SCRIPT`] does
//! for every failure it can see. What it cannot see is a failure that stops it
//! from running: a provider that ends it at its timeout, or a command that
//! never starts, and then runs the call anyway. This module is the check made
//! after the fact. At the attempt's end every governed tool call in the
//! provider stream is matched, by its identity, to a `call` line in the gate
//! log; a governed call with none is **gate-bypassed**, recorded as evidence
//! naming the call and its tool, and the attempt is refused under that guard.
//! A call the gate log answered is never gate-bypassed, whatever the answer.
//!
//! An observation's failure lets its operation proceed and is not silent:
//! [`observe`] reads what an observation was expected to leave, and a missing
//! or unreadable one is appended as an `observation-lost` record by
//! [`record_observation_lost`]. A lost observation is never recorded as one
//! that was made.

use serde::{Deserialize, Serialize};
use statecraft_adapter::capabilities::{ToolClass, ToolClasses};
use statecraft_adapter::hook_class::{Call, PreHookRule};
use statecraft_run::record::{Chain, Entry, Identity, Kind, RecordError};
use std::collections::BTreeSet;
use std::path::Path;

/// The guard an attempt with a gate-bypassed call is refused under, and the
/// subject of the evidence record naming each such call.
pub const GATE_BYPASSED: &str = "gate-bypassed";

/// The subject of the evidence record of an observation that was expected
/// and is missing or unreadable.
pub const OBSERVATION_LOST: &str = "observation-lost";

/// How a gate log line that records an answer begins: `call <identity>
/// <admitted|refused>`.
pub const CALL_LINE: &str = "call ";

/// What a `gate-bypassed` record says of a call whose result the stream
/// does not carry: somebody looked, and there was none.
pub const NO_RESULT: &str = "none";

/// The identity a gate logs when the provider gave it none it could read.
pub const NO_IDENTITY: &str = "-";

/// The subject of the evidence record of a governed call the provider
/// rejected before its hooks (spec 115 section 3.2).
pub const PRE_HOOK_REJECTED: &str = "pre-hook-rejected";

/// Whether a gate log line records an answer for a call identity, rather
/// than a consultation word.
#[must_use]
pub fn is_call_line(line: &str) -> bool {
    line.starts_with(CALL_LINE)
}

/// The identity a `call` line answers, where it is one of a call the gate
/// identified.
fn answer_of(rest: &str) -> Option<&str> {
    let mut words = rest.split_whitespace();
    let id = words.next()?;
    let word = words.next()?;
    (id != NO_IDENTITY && matches!(word, "admitted" | "refused") && words.next().is_none())
        .then_some(id)
}

/// The identities the gate log answered, whatever the answer.
#[must_use]
pub fn answered(lines: &[String]) -> BTreeSet<String> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(CALL_LINE))
        .filter_map(answer_of)
        .map(str::to_string)
        .collect()
}

/// Whether the gate log holds a `call` line that is not an answer for a call
/// the gate identified: a `call -` answer, or one that does not read. Either
/// may be the answer of a call that has none of its own, so no call of the
/// attempt is exempted (spec 115 section 3.1 rule 2).
#[must_use]
pub fn unattributed(lines: &[String]) -> bool {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(CALL_LINE))
        .any(|rest| answer_of(rest).is_none())
}

/// Which calls the gate governs (spec 099 section 3.4): a call the adapter's
/// tool classes (spec 089) mark as writing or executing, or any call in `ask`
/// mode. Without classes every tool is executing, so every call is governed.
#[derive(Debug, Clone, Copy)]
pub struct Governance<'a> {
    /// The adapter's tool classes, where it declares them.
    pub classes: Option<&'a ToolClasses>,
    /// Whether the attempt runs in `ask` mode.
    pub asking: bool,
    /// The adapter's rules for calls its provider rejects before its hooks
    /// (spec 115 section 3.1); empty where it lists none, so nothing is
    /// exempted.
    pub pre_hook: &'a [PreHookRule],
}

impl Governance<'_> {
    /// Whether a call of `tool` must have a verdict.
    #[must_use]
    pub fn governs(&self, tool: &str) -> bool {
        self.asking
            || self
                .classes
                .is_none_or(|classes| classes.class_of(tool) != ToolClass::Reading)
    }
}

/// The governed calls an attempt made without a verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bypassed {
    /// Each governed call with no `call` line, in stream order, once.
    pub calls: Vec<Call>,
    /// Whether the gate log was longer than the supervisor reads, so a verdict
    /// past its end could not be seen.
    pub log_truncated: bool,
    /// Why the stream's tool calls could not be read, where they could not.
    /// No call can then be shown to have had a verdict, so the attempt is
    /// refused as though every one of them ran without one: a comparison
    /// that could not be made is not a comparison that passed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<String>,
}

impl Bypassed {
    /// The refusal's detail, naming each call.
    #[must_use]
    pub fn reason(&self) -> String {
        if let Some(why) = &self.unreadable {
            return format!(
                "{GATE_BYPASSED}: the stream's tool calls could not be read ({why}), so no \
                 governed call can be shown to have had a gate verdict (spec 099 section 3.4)"
            );
        }
        let named: Vec<String> = self
            .calls
            .iter()
            .map(|c| format!("{} ({})", c.id, c.tool))
            .collect();
        let mut why = format!(
            "{GATE_BYPASSED}: {} governed tool call(s) have no gate verdict: {}; the run cannot \
             show that its gate saw them (spec 099 section 3.4)",
            self.calls.len(),
            named.join(", ")
        );
        if self.log_truncated {
            why.push_str("; the gate log was longer than the supervisor reads");
        }
        why
    }
}

/// Match every governed call to a verdict in the gate log. `None` when each
/// has one.
#[must_use]
pub fn compare(
    calls: &[Call],
    governance: Governance<'_>,
    log: &[String],
    log_truncated: bool,
) -> Option<Bypassed> {
    let answered = answered(log);
    let mut seen = BTreeSet::new();
    let bypassed: Vec<Call> = calls
        .iter()
        .filter(|c| governance.governs(&c.tool))
        .filter(|c| !answered.contains(&c.id))
        .filter(|c| seen.insert(c.id.clone()))
        .cloned()
        .collect();
    (!bypassed.is_empty()).then_some(Bypassed {
        calls: bypassed,
        log_truncated,
        unreadable: None,
    })
}

/// The governed calls without a verdict that the provider rejected before
/// its hooks (spec 115 section 3.2): their own class, never a verdict and
/// never a pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreHookRejected {
    /// How many calls were exempted.
    pub count: usize,
    /// The provider version the exempting rule was captured on.
    pub provider_version: String,
    /// The committed capture the rule rests on.
    pub capture: String,
    /// Each exempted call, in stream order, with what the stream showed about
    /// it.
    pub calls: Vec<Call>,
}

/// What the comparison of a gated attempt found (spec 099 section 3.4, spec
/// 115 section 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Judged {
    /// The governed calls with no verdict that were not exempted, or why the
    /// calls could not be read; the attempt is refused when present.
    pub bypassed: Option<Bypassed>,
    /// The governed calls with no verdict that were exempted.
    pub rejected: Option<PreHookRejected>,
}

/// The gate log, as the supervisor read it.
#[derive(Debug, Clone, Copy)]
pub struct GateLogRead<'a> {
    /// Its lines.
    pub lines: &'a [String],
    /// Whether it was longer than the supervisor reads.
    pub truncated: bool,
    /// Whether it was read at all: `false` when it was gone or unreadable.
    pub read: bool,
}

/// [`judge`], and then each call it would refuse that the provider rejected
/// before its hooks, by the governance's rules on the stream's `version`, is
/// moved to [`Judged::rejected`] (spec 115 section 3.1). Nothing is exempted
/// from a stream whose calls could not be read, nor where the gate log was
/// not read whole or holds an answer it could not tie to a call.
#[must_use]
pub fn judge_exempting(
    calls: StreamCalls<'_>,
    log: GateLogRead<'_>,
    version: Option<&str>,
) -> Judged {
    let Some(mut bypassed) = judge(calls, log.lines, log.truncated) else {
        return Judged::default();
    };
    let StreamCalls::Read(_, governance) = calls else {
        return Judged {
            bypassed: Some(bypassed),
            rejected: None,
        };
    };
    if !log.read || log.truncated || unattributed(log.lines) {
        return Judged {
            bypassed: Some(bypassed),
            rejected: None,
        };
    }
    // The first exempted call's rule, and the capture that shows its shape
    // (spec 163 section 5).
    let mut rule = None;
    let (rejected, kept): (Vec<Call>, Vec<Call>) = std::mem::take(&mut bypassed.calls)
        .into_iter()
        .partition(|c| {
            statecraft_adapter::hook_class::pre_hook_rejected(governance.pre_hook, version, c)
                .map(|(r, s)| rule.get_or_insert((r, s.capture_in(r))))
                .is_some()
        });
    bypassed.calls = kept;
    Judged {
        rejected: rule.map(|(r, capture)| PreHookRejected {
            count: rejected.len(),
            provider_version: r.provider_version.to_string(),
            capture: capture.to_string(),
            calls: rejected,
        }),
        bypassed: (!bypassed.calls.is_empty()).then_some(bypassed),
    }
}

/// The tool calls a supervised stream requested, as the supervisor read them.
#[derive(Debug, Clone, Copy)]
pub enum StreamCalls<'a> {
    /// Every call the stream requested, and which of them the gate governs.
    Read(&'a [Call], Governance<'a>),
    /// The calls could not be read, and why.
    Unreadable(&'a str),
}

/// Judge a gated attempt's calls against its gate log: [`compare`] where the
/// calls were read, and a refusal naming why where they could not be, since
/// a governed call the supervisor could not see may have run without a
/// verdict. `None` when each governed call has one.
#[must_use]
pub fn judge(calls: StreamCalls<'_>, log: &[String], log_truncated: bool) -> Option<Bypassed> {
    match calls {
        StreamCalls::Read(calls, governance) => compare(calls, governance, log, log_truncated),
        StreamCalls::Unreadable(why) => Some(Bypassed {
            calls: Vec::new(),
            log_truncated,
            unreadable: Some(why.to_string()),
        }),
    }
}

fn evidence(run_id: &str, attempt: u32, subject: &str, detail: serde_json::Value) -> Entry {
    Entry {
        kind: Kind::Evidence,
        run_id: run_id.to_string(),
        attempt,
        subject: subject.to_string(),
        idempotency_key: None,
        detail,
        effect_id: Identity::Absent,
    }
}

fn append(chain: &mut Chain, timestamp: &str, entry: &Entry, key: &str) -> Result<(), RecordError> {
    let position = chain.records().len();
    chain.append(
        &format!(
            "{}/{}/{}/{key}/{position}",
            entry.run_id, entry.attempt, entry.subject
        ),
        timestamp,
        entry,
    )
}

/// What a `gate-bypassed` record says the stream showed about a call (spec
/// 099 section 5, 2026-12-06): its result, whether a subagent made it, and
/// whether the session offered its tool. `not-recorded` where the adapter
/// read none of it, or the stream carried no tool list; a result of `none`
/// where the stream carries no result for the call.
fn seen_detail(call: &Call) -> (serde_json::Value, serde_json::Value, serde_json::Value) {
    let not_recorded = || serde_json::Value::from(crate::home::NOT_RECORDED);
    let Some(seen) = &call.seen else {
        return (not_recorded(), not_recorded(), not_recorded());
    };
    let result = seen.result.as_ref().map_or_else(
        || serde_json::Value::from(NO_RESULT),
        |r| serde_json::to_value(r).unwrap_or_else(|_| not_recorded()),
    );
    let offered = seen
        .offered
        .map_or_else(not_recorded, serde_json::Value::from);
    (result, serde_json::Value::from(seen.subagent), offered)
}

/// Append one `gate-bypassed` evidence record per call, naming its identity
/// and its tool, and what the stream showed about it ([`seen_detail`]).
///
/// # Errors
///
/// [`RecordError`] when the chain could not be written; the records before
/// the failure stay appended.
pub fn record_bypassed(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    bypassed: &Bypassed,
    timestamp: &str,
) -> Result<(), RecordError> {
    if let Some(why) = &bypassed.unreadable {
        let detail = serde_json::json!({
            "unreadable": why,
            "logTruncated": bypassed.log_truncated,
        });
        append(
            chain,
            timestamp,
            &evidence(run_id, attempt, GATE_BYPASSED, detail),
            "unreadable",
        )?;
    }
    for call in &bypassed.calls {
        let (result, subagent, offered) = seen_detail(call);
        let detail = serde_json::json!({
            "callId": call.id,
            "tool": call.tool,
            "logTruncated": bypassed.log_truncated,
            "result": result,
            "subagent": subagent,
            "offered": offered,
        });
        append(
            chain,
            timestamp,
            &evidence(run_id, attempt, GATE_BYPASSED, detail),
            &call.id,
        )?;
    }
    Ok(())
}

/// Append one `pre-hook-rejected` evidence record per exempted call (spec
/// 115 section 3.2), naming its identity, its tool, its error class, the
/// rule's provider version and capture, and what the stream showed about it.
///
/// # Errors
///
/// [`RecordError`] when the chain could not be written; the records before
/// the failure stay appended.
pub fn record_rejected(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    rejected: &PreHookRejected,
    timestamp: &str,
) -> Result<(), RecordError> {
    for call in &rejected.calls {
        let (result, subagent, offered) = seen_detail(call);
        let seen = call.seen.as_ref();
        let detail = serde_json::json!({
            "callId": call.id,
            "tool": call.tool,
            "errorClass": seen
                .and_then(|s| s.result.as_ref())
                .and_then(|r| r.error_class),
            "providerVersion": rejected.provider_version,
            "capture": rejected.capture,
            "result": result,
            "subagent": subagent,
            "offered": offered,
            "hookEvent": seen.and_then(|s| s.hook_event),
            "repeated": seen.and_then(|s| s.repeated),
        });
        append(
            chain,
            timestamp,
            &evidence(run_id, attempt, PRE_HOOK_REJECTED, detail),
            &call.id,
        )?;
    }
    Ok(())
}

/// What an observation hook was expected to leave, as the supervisor found
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
    /// It is there and was read.
    Made(Vec<u8>),
    /// It is missing or could not be read, and why.
    Lost(String),
}

/// Read an observation an observation-class hook was expected to write, as
/// data only and no further than `limit` bytes. A missing or unreadable file
/// is [`Observed::Lost`], never an empty observation.
#[must_use]
pub fn observe(path: &Path, limit: u64) -> Observed {
    match crate::launch::read_child_file(path, limit) {
        Ok(Some((bytes, false))) => Observed::Made(bytes),
        Ok(Some((_, true))) => Observed::Lost(format!(
            "{} is longer than the {limit} bytes the supervisor reads",
            path.display()
        )),
        Ok(None) => Observed::Lost(format!("{} is absent", path.display())),
        Err(e) => Observed::Lost(format!("{} could not be read: {e}", path.display())),
    }
}

/// Append the `observation-lost` evidence record of one hook event's
/// observation, naming the event and why.
///
/// # Errors
///
/// [`RecordError`] when the chain could not be written.
pub fn record_observation_lost(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    event: &str,
    why: &str,
    timestamp: &str,
) -> Result<(), RecordError> {
    let detail = serde_json::json!({ "event": event, "why": why });
    append(
        chain,
        timestamp,
        &evidence(run_id, attempt, OBSERVATION_LOST, detail),
        event,
    )
}

/// How many observations of an attempt were made and how many were lost,
/// side by side, as a fold that counts observations reports them (spec 099
/// section 3.2). `made` is what the caller counted; the lost ones are read
/// from the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservationCount {
    /// Observations read.
    pub made: usize,
    /// Observations recorded as lost.
    pub lost: usize,
}

/// The lost observations of one attempt beside the made ones.
#[must_use]
pub fn count_observations(
    chain: &Chain,
    run_id: &str,
    attempt: u32,
    made: usize,
) -> ObservationCount {
    let lost = chain
        .entries()
        .iter()
        .filter(|e| {
            e.kind == Kind::Evidence
                && e.subject == OBSERVATION_LOST
                && e.run_id == run_id
                && e.attempt == attempt
        })
        .count();
    ObservationCount { made, lost }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str, tool: &str) -> Call {
        Call {
            id: id.into(),
            tool: tool.into(),
            seen: None,
        }
    }

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|l| (*l).to_string()).collect()
    }

    #[test]
    fn a_call_line_is_told_from_a_consultation_word() {
        assert!(is_call_line("call toolu_1 admitted"));
        assert!(is_call_line(&format!("{CALL_LINE}{NO_IDENTITY} refused")));
        for word in [
            "admitted",
            "refused",
            "withheld: the call could not be held",
        ] {
            assert!(!is_call_line(word), "{word}");
        }
    }

    #[test]
    fn an_answer_of_either_kind_is_a_verdict_and_a_dash_is_none() {
        let log = lines(&[
            "admitted",
            "call t1 admitted",
            "refused",
            "call t2 refused",
            "call - admitted",
            "call t3 maybe",
        ]);
        let got = answered(&log);
        assert!(got.contains("t1") && got.contains("t2"));
        assert!(!got.contains("-") && !got.contains("t3"));
    }

    #[test]
    fn reading_calls_are_governed_only_when_asking() {
        let classes = ToolClasses {
            reading: vec!["Read".into()],
            writing: vec!["Write".into()],
            executing: vec!["Bash".into()],
        };
        let calls = [call("t1", "Read"), call("t2", "Write"), call("t3", "Other")];
        let plain = Governance {
            classes: Some(&classes),
            asking: false,
            pre_hook: &[],
        };
        let got = compare(&calls, plain, &[], false).unwrap();
        assert_eq!(got.calls, [call("t2", "Write"), call("t3", "Other")]);
        let asking = Governance {
            classes: Some(&classes),
            asking: true,
            pre_hook: &[],
        };
        assert_eq!(compare(&calls, asking, &[], false).unwrap().calls.len(), 3);
        let unclassed = Governance {
            classes: None,
            asking: false,
            pre_hook: &[],
        };
        assert_eq!(
            compare(&calls, unclassed, &[], false).unwrap().calls.len(),
            3
        );
        let all = lines(&["call t2 refused", "call t3 admitted"]);
        assert_eq!(compare(&calls, plain, &all, false), None);
        assert_eq!(judge(StreamCalls::Read(&calls, plain), &all, false), None);
    }

    /// A gated attempt whose stream's calls could not be read is refused:
    /// the comparison that could not be made never passes, whatever the log
    /// holds.
    #[test]
    fn calls_that_could_not_be_read_are_refused_not_passed() {
        let all = lines(&["call t1 admitted"]);
        let got = judge(StreamCalls::Unreadable("a tool use had no id"), &all, false).unwrap();
        assert!(got.calls.is_empty());
        assert_eq!(got.unreadable.as_deref(), Some("a tool use had no id"));
        let why = got.reason();
        assert!(
            why.starts_with(GATE_BYPASSED) && why.contains("a tool use had no id"),
            "{why}"
        );
        let json = serde_json::to_value(&got).unwrap();
        assert_eq!(json["unreadable"], "a tool use had no id");
        let back: Bypassed = serde_json::from_value(json).unwrap();
        assert_eq!(back, got);
        // A record written before the member reads as one with it absent.
        let old: Bypassed =
            serde_json::from_value(serde_json::json!({"calls": [], "logTruncated": false}))
                .unwrap();
        assert_eq!(old.unreadable, None);
    }
}
