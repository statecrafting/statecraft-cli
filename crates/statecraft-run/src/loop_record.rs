//! The loop records (spec 083 section 3.9).
//!
//! Two evidence subjects join the repository's chain. A `loop-step` intent is
//! durable before the driver invokes a verb and its outcome follows the verb;
//! a `loop` record closes an iteration. Both are `Evidence`, which no earlier
//! fold reads, so the run fold and a run's version are unchanged by them.
//!
//! The driver keeps no state: everything it needs on a later invocation is
//! folded from these records and the run's own (section 3.10). The shapes
//! are the loop crate's; this module appends and folds them.

use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde::Serialize;
use serde_json::Value;
pub use statecraft_loop::record::{
    BaseMove, Ending, HumanAct, LoopRecord, NO_RUN, RecordRef, StepIntent, StepOutcome,
};

/// The subject of a step's intent and outcome.
pub const STEP_SUBJECT: &str = "loop-step";
/// The subject of the record that closes an iteration.
pub const LOOP_SUBJECT: &str = "loop";

fn is_loop_subject(entry: &Entry) -> bool {
    entry.kind == Kind::Evidence && (entry.subject == STEP_SUBJECT || entry.subject == LOOP_SUBJECT)
}

fn phase(entry: &Entry) -> Option<&str> {
    entry.detail.get("phase").and_then(Value::as_str)
}

fn identity(entry: &Entry) -> Option<&str> {
    entry.detail.get("id").and_then(Value::as_str)
}

fn evidence(run: &str, subject: &str, detail: Value) -> Entry {
    Entry {
        kind: Kind::Evidence,
        run_id: run.to_string(),
        attempt: 0,
        subject: subject.to_string(),
        idempotency_key: None,
        detail,
        effect_id: Identity::Absent,
    }
}

fn next_identity(chain: &Chain, subject: &str, phase_word: Option<&str>) -> String {
    let count = chain
        .entries()
        .iter()
        .filter(|e| {
            e.kind == Kind::Evidence
                && e.subject == subject
                && (phase_word.is_none() || phase(e) == phase_word)
        })
        .count();
    format!("{subject}-{:06}", count + 1)
}

fn with_members(content: &impl Serialize, members: &[(&str, Value)]) -> Value {
    let mut value = serde_json::to_value(content).unwrap_or(Value::Null);
    if let Some(object) = value.as_object_mut() {
        for (key, member) in members {
            object.insert((*key).to_string(), member.clone());
        }
    }
    value
}

/// Append a step's intent and return its identity, `loop-step-NNNNNN`.
///
/// # Errors
///
/// The chain could not be written. The caller stops before the step.
pub fn append_step_intent(
    chain: &mut Chain,
    timestamp: &str,
    intent: &StepIntent,
) -> Result<String, RecordError> {
    let id = next_identity(chain, STEP_SUBJECT, Some("intent"));
    let detail = with_members(
        intent,
        &[("phase", "intent".into()), ("id", id.clone().into())],
    );
    let record = format!("{id}/intent/{}", chain.records().len());
    chain.append(
        &record,
        timestamp,
        &evidence(&intent.run, STEP_SUBJECT, detail),
    )?;
    Ok(id)
}

/// Append the outcome of the step `id`.
///
/// # Errors
///
/// The chain could not be written.
pub fn append_step_outcome(
    chain: &mut Chain,
    timestamp: &str,
    id: &str,
    run: &str,
    outcome: &StepOutcome,
) -> Result<(), RecordError> {
    let detail = with_members(outcome, &[("phase", "outcome".into()), ("id", id.into())]);
    let record = format!("{id}/outcome/{}", chain.records().len());
    chain.append(&record, timestamp, &evidence(run, STEP_SUBJECT, detail))
}

/// Append the record that closes an iteration and return its identity,
/// `loop-NNNNNN`.
///
/// # Errors
///
/// The chain could not be written.
pub fn append_loop(
    chain: &mut Chain,
    timestamp: &str,
    record: &LoopRecord,
) -> Result<String, RecordError> {
    let id = next_identity(chain, LOOP_SUBJECT, None);
    let detail = with_members(record, &[("id", id.clone().into())]);
    let name = format!("{id}/{}", chain.records().len());
    chain.append(
        &name,
        timestamp,
        &evidence(&record.run, LOOP_SUBJECT, detail),
    )?;
    Ok(id)
}

/// The run's version: the count of records about it (spec 048 section 3.3),
/// leaving the loop's own records out, so that a step's bracket does not read
/// as the progress the step is checked for.
#[must_use]
pub fn run_version(chain: &Chain, run: &str) -> u64 {
    chain
        .entries()
        .iter()
        .filter(|e| e.run_id == run && !is_loop_subject(e))
        .count() as u64
}

/// The last record about the run, leaving the loop's own records out.
#[must_use]
pub fn last_record(chain: &Chain, run: &str) -> Option<RecordRef> {
    chain
        .positioned_entries()
        .into_iter()
        .rev()
        .find(|(_, e)| e.run_id == run && !is_loop_subject(e))
        .map(|(position, _)| {
            let record = &chain.records()[position];
            RecordRef {
                id: record.id.clone(),
                digest: record.record_hash.clone(),
            }
        })
}

/// One step as the fold reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// `loop-step-NNNNNN`.
    pub id: String,
    /// The intent.
    pub intent: StepIntent,
    /// The outcome, or `None` while the step is open.
    pub outcome: Option<StepOutcome>,
    /// The chain positions of the intent and the outcome.
    #[serde(skip)]
    pub span: (usize, Option<usize>),
}

/// Everything the loop records hold, in chain order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Fold {
    /// Every step.
    pub steps: Vec<Step>,
    /// Every closed iteration, with its identity.
    pub loops: Vec<(String, LoopRecord)>,
}

impl Fold {
    /// The steps with an intent and no outcome: what a killed invocation left
    /// (section 3.10 rule 1).
    #[must_use]
    pub fn open_steps(&self) -> Vec<&Step> {
        self.steps.iter().filter(|s| s.outcome.is_none()).collect()
    }
}

/// Fold the loop records of a chain.
#[must_use]
pub fn fold(chain: &Chain) -> Fold {
    let mut out = Fold::default();
    for (position, entry) in chain.positioned_entries() {
        if !is_loop_subject(&entry) {
            continue;
        }
        let Some(id) = identity(&entry).map(str::to_string) else {
            continue;
        };
        if entry.subject == LOOP_SUBJECT {
            if let Ok(record) = serde_json::from_value(entry.detail.clone()) {
                out.loops.push((id, record));
            }
            continue;
        }
        match phase(&entry) {
            Some("intent") => {
                if let Ok(intent) = serde_json::from_value(entry.detail.clone()) {
                    out.steps.push(Step {
                        id,
                        intent,
                        outcome: None,
                        span: (position, None),
                    });
                }
            }
            Some("outcome") => {
                // The first outcome closes a step; a second is not absorbed.
                if let Some(step) = out
                    .steps
                    .iter_mut()
                    .find(|s| s.id == id && s.outcome.is_none())
                    && let Ok(outcome) = serde_json::from_value(entry.detail.clone())
                {
                    step.outcome = Some(outcome);
                    step.span.1 = Some(position);
                }
            }
            _ => {}
        }
    }
    out
}

/// Close every open step as abandoned, with no exit code (section 3.10 rule
/// 1), and return how many were closed.
///
/// # Errors
///
/// The chain could not be written.
pub fn close_abandoned(chain: &mut Chain, timestamp: &str) -> Result<usize, RecordError> {
    let open: Vec<(String, String)> = fold(chain)
        .open_steps()
        .iter()
        .map(|s| (s.id.clone(), s.intent.run.clone()))
        .collect();
    for (id, run) in &open {
        let outcome = StepOutcome {
            abandoned: true,
            ..StepOutcome::default()
        };
        append_step_outcome(chain, timestamp, id, run, &outcome)?;
    }
    Ok(open.len())
}

fn decided_by_policy(entry: &Entry) -> bool {
    entry
        .detail
        .get("by")
        .or_else(|| entry.detail.get("decision").and_then(|d| d.get("by")))
        .and_then(|by| by.get("kind"))
        .and_then(Value::as_str)
        == Some("policy")
}

/// Every record about the run that a person caused (section 3.9).
///
/// A decision counts unless its record says the policy made it, so a shape
/// this build does not read is reported as a person's and never passed over.
/// A record that lies inside no step's bracket is a verb somebody invoked by
/// hand, whatever it is.
#[must_use]
pub fn human_acts(chain: &Chain, run: &str) -> Vec<HumanAct> {
    let spans: Vec<(usize, usize)> = fold(chain)
        .steps
        .iter()
        .filter(|s| s.intent.run == run || s.intent.run == NO_RUN)
        .map(|s| (s.span.0, s.span.1.unwrap_or(usize::MAX)))
        .collect();
    let mut out = Vec::new();
    for (position, entry) in chain.positioned_entries() {
        if entry.run_id != run || is_loop_subject(&entry) {
            continue;
        }
        let kind = if entry.subject == "review-decision" {
            (!decided_by_policy(&entry)).then_some("decision")
        } else if entry.subject == crate::question::ANSWER_SUBJECT {
            Some("answer")
        } else if entry.subject == crate::input::INPUT_SUBJECT {
            Some("input")
        } else if crate::reconcile::read(&entry).is_some() {
            Some("reconciliation")
        } else if entry.kind == Kind::Intent
            && entry.subject == crate::session::INTENT_SUBJECT
            && matches!(
                entry
                    .detail
                    .get("admission")
                    .and_then(|v| serde_json::from_value::<crate::work::Admission>(v.clone()).ok()),
                Some(crate::work::Admission::Override(_))
            )
        {
            Some("override")
        } else {
            None
        };
        let inside = spans
            .iter()
            .any(|(from, to)| position > *from && position < *to);
        let kind = kind.or((!inside).then_some("outside-loop"));
        if let Some(kind) = kind {
            out.push(HumanAct {
                kind: kind.to_string(),
                record: chain.records()[position].id.clone(),
            });
        }
    }
    out
}
