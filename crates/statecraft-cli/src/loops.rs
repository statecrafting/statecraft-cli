//! The loop verbs (spec 083 section 3.1): `loop show` here; `loop run` is a
//! later change.
//!
//! `loop show <path>` folds the loop records of section 3.9 out of the
//! repository's chain and writes nothing. The fold is the run crate's
//! (`statecraft_run::loop_record::fold`); what this module adds is the
//! grouping a person reads it in: each invocation, in the order the chain
//! first names it, then its iterations by number, then their steps in chain
//! order, each with how it ended.
//!
//! It infers no stop the record does not hold. An iteration is closed when a
//! `loop` record names it; one with no such record is reported `open`, which
//! is what a killed invocation leaves, and what an invocation still running
//! shows. A step is `closed` with its exit code, `abandoned` when a later
//! invocation closed it (section 3.10 rule 1), or `open`.

use crate::application::{Context, Response, failed, registered};
use crate::exit::Exit;
use crate::render::Answer;
use serde::Serialize;
use statecraft_run::loop_record::{self, Ending, LoopRecord, StepIntent, StepOutcome};
use statecraft_run::record::Chain;
use std::path::Path;

/// One step as `loop show` reports it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    /// `loop-step-NNNNNN`.
    pub id: String,
    /// `closed`, `abandoned` or `open`.
    pub state: &'static str,
    /// The intent, as recorded.
    pub intent: StepIntent,
    /// The outcome, or `None` while the step is open.
    pub outcome: Option<StepOutcome>,
}

/// Whether a stop is settled, by the rule that closes its `loop-stopped` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settled {
    /// `open` or `settled`; `unknown` when the records could not be read as
    /// the publisher reads them.
    pub state: &'static str,
    /// The identity of the record that settled it.
    pub by: Option<String>,
}

/// One iteration: its steps and, when a `loop` record closed it, that record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IterationView {
    /// The iteration's number within its invocation.
    pub iteration: u32,
    /// `closed` when a `loop` record names it, otherwise `open`.
    pub state: &'static str,
    /// The spec, from the closing record or else the last step that named one.
    pub spec: String,
    /// The run, likewise.
    pub run: String,
    /// The closing record's identity, `loop-NNNNNN`.
    pub loop_record: Option<String>,
    /// How the iteration ended, from the closing record.
    pub ended: Option<Ending>,
    /// The closing record, whole.
    pub record: Option<LoopRecord>,
    /// Whether the stop that closed it is settled. `None` when it ended in a
    /// way that raises no `loop-stopped` item (spec 129 section 3.3).
    pub settled: Option<Settled>,
    /// The steps the record names for this iteration, in chain order.
    pub steps: Vec<StepView>,
}

/// One invocation of `loop run`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvocationView {
    /// The invocation's identity.
    pub invocation: String,
    /// Who started it, as its closing records name them, or else as its step
    /// intents do (spec 106 section 3.2). An invocation that closed nothing
    /// and whose intents predate that spec has none.
    pub operator: Option<String>,
    /// Its iterations, by number.
    pub iterations: Vec<IterationView>,
}

/// What `loop show` answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopShowView {
    /// Every invocation the chain names, in the order of its first step.
    pub invocations: Vec<InvocationView>,
    /// The steps with an intent and no outcome, by identity.
    pub open_steps: Vec<String>,
}

fn step_state(outcome: Option<&StepOutcome>) -> &'static str {
    match outcome {
        None => "open",
        Some(o) if o.abandoned => "abandoned",
        Some(_) => "closed",
    }
}

fn iteration_of<'a>(
    invocations: &'a mut Vec<InvocationView>,
    invocation: &str,
    number: u32,
) -> &'a mut IterationView {
    let at = match invocations.iter().position(|i| i.invocation == invocation) {
        Some(at) => at,
        None => {
            invocations.push(InvocationView {
                invocation: invocation.to_string(),
                operator: None,
                iterations: Vec::new(),
            });
            invocations.len() - 1
        }
    };
    let iterations = &mut invocations[at].iterations;
    let at = match iterations.iter().position(|i| i.iteration == number) {
        Some(at) => at,
        None => {
            iterations.push(IterationView {
                iteration: number,
                state: "open",
                spec: String::new(),
                run: loop_record::NO_RUN.to_string(),
                loop_record: None,
                ended: None,
                record: None,
                settled: None,
                steps: Vec::new(),
            });
            iterations.len() - 1
        }
    };
    &mut iterations[at]
}

/// Group the run crate's fold by invocation and iteration.
#[must_use]
pub fn view(fold: &loop_record::Fold) -> LoopShowView {
    let mut invocations: Vec<InvocationView> = Vec::new();
    // The fold keeps each kind in chain order. Steps are placed first, so an
    // invocation is listed where its first step is: an iteration's intents
    // precede the record that closes it.
    for step in &fold.steps {
        let it = iteration_of(
            &mut invocations,
            &step.intent.invocation,
            step.intent.iteration,
        );
        if !step.intent.spec.is_empty() {
            it.spec.clone_from(&step.intent.spec);
        }
        if step.intent.run != loop_record::NO_RUN {
            it.run.clone_from(&step.intent.run);
        }
        it.steps.push(StepView {
            id: step.id.clone(),
            state: step_state(step.outcome.as_ref()),
            intent: step.intent.clone(),
            outcome: step.outcome.clone(),
        });
    }
    for (id, record) in &fold.loops {
        let it = iteration_of(&mut invocations, &record.invocation, record.iteration);
        // A second record for one iteration is not absorbed: the first closed it.
        if it.record.is_some() {
            continue;
        }
        it.state = "closed";
        it.spec.clone_from(&record.spec);
        it.run.clone_from(&record.run);
        it.loop_record = Some(id.clone());
        it.ended = Some(record.ended.clone());
        it.record = Some(record.clone());
    }
    for invocation in &mut invocations {
        invocation.iterations.sort_by_key(|i| i.iteration);
        invocation.operator = invocation
            .iterations
            .iter()
            .find_map(|i| i.record.as_ref().map(|r| r.operator.clone()))
            .or_else(|| {
                invocation
                    .iterations
                    .iter()
                    .flat_map(|i| &i.steps)
                    .find_map(|s| s.intent.operator.clone())
            });
    }
    LoopShowView {
        invocations,
        open_steps: fold.open_steps().iter().map(|s| s.id.clone()).collect(),
    }
}

fn summary(view: &LoopShowView) -> String {
    if view.invocations.is_empty() {
        return "no loop records\n".to_string();
    }
    let mut out = String::new();
    for invocation in &view.invocations {
        out.push_str(&format!(
            "invocation {} by {}\n",
            invocation.invocation,
            invocation.operator.as_deref().unwrap_or("(not recorded)")
        ));
        for it in &invocation.iterations {
            let spec = if it.spec.is_empty() {
                "(no spec)"
            } else {
                &it.spec
            };
            let ended = match &it.ended {
                Some(e) => {
                    let mut word = e.word.clone();
                    if let Some(reason) = &e.reason {
                        word.push_str(&format!(", {reason}"));
                    }
                    // Spec 109 section 3.2: the ending's detail, after its
                    // reason.
                    if let Some(detail) = &e.detail {
                        word.push_str(&format!(", {detail}"));
                    }
                    let settled = match &it.settled {
                        Some(s) => match &s.by {
                            Some(by) => format!(", settled by {by}"),
                            None => format!(", settled: {}", s.state),
                        },
                        None => String::new(),
                    };
                    format!(
                        "ended {word} ({}){settled}",
                        it.loop_record.as_deref().unwrap_or("")
                    )
                }
                None => "not closed".to_string(),
            };
            out.push_str(&format!(
                "  iteration {}  spec {spec}  run {}  {ended}\n",
                it.iteration, it.run
            ));
            if let Some(acts) = it.record.as_ref().map(|r| &r.human_acts)
                && !acts.is_empty()
            {
                let named: Vec<String> = acts
                    .iter()
                    .map(|a| format!("{} {}", a.kind, a.record))
                    .collect();
                out.push_str(&format!("    human acts  {}\n", named.join(", ")));
            }
            for step in &it.steps {
                let how = match &step.outcome {
                    None => "open".to_string(),
                    Some(o) if o.abandoned => "abandoned".to_string(),
                    Some(o) => {
                        let mut how = format!(
                            "exit {}",
                            o.exit.map_or_else(|| "none".to_string(), |e| e.to_string())
                        );
                        if let Some(reason) = &o.reason {
                            how.push_str(&format!(", {reason}"));
                        }
                        how
                    }
                };
                out.push_str(&format!(
                    "    {}  {:<8} selected by {}  {how}\n",
                    step.id, step.intent.step, step.intent.selected_by
                ));
            }
        }
    }
    if !view.open_steps.is_empty() {
        out.push_str(&format!("open steps: {}\n", view.open_steps.join(", ")));
    }
    out
}

/// Say of each stop whether it is settled, from the publisher's own fold, so
/// that no reader has to repeat spec 129's rules.
fn settle(view: &mut LoopShowView, chain: &Chain) {
    let events = statecraft_run::operation::record_events(chain, None, usize::MAX)
        .ok()
        .and_then(|read| serde_json::to_value(read.events).ok());
    let stops = events
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .and_then(|events| statecraft_host::publish::settled(events));
    // The publisher names a record by its envelope's identity; the loop's own
    // fold names it by the `loop-NNNNNN` in its detail.
    let envelope = |record: &str| {
        let events = events.as_ref()?.as_array()?;
        let of = |e: &&serde_json::Value| {
            e["entry"]["subject"] == "loop" && e["entry"]["detail"]["id"] == record
        };
        events.iter().find(of)?["id"].as_str()
    };
    let iterations = view.invocations.iter_mut().flat_map(|i| &mut i.iterations);
    for it in iterations {
        let Some(record) = &it.loop_record else {
            continue;
        };
        it.settled = match &stops {
            None => Some(Settled {
                state: "unknown",
                by: None,
            }),
            Some(stops) => envelope(record)
                .and_then(|id| stops.get(id))
                .map(|by| Settled {
                    state: if by.is_some() { "settled" } else { "open" },
                    by: by.clone(),
                }),
        };
    }
}

/// `loop show <path>`: the fold of section 3.9. Writes nothing.
///
/// Exit 0 with the fold; 2 when the target is not registered; 4 when the
/// chain cannot be read (section 3.13).
pub fn show(ctx: &Context<'_>, path: &Path) -> Response {
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return answer,
    };
    let chain = match Chain::open(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return failed(&e.to_string()),
    };
    let mut view = view(&loop_record::fold(&chain));
    settle(&mut view, &chain);
    let summary = summary(&view);
    Answer::new(view, Exit::Ok, summary).erase()
}
