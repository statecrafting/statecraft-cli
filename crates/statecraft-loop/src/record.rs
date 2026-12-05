//! The shape of the loop records (spec 083 section 3.9).
//!
//! `statecraft-run` appends and folds them; this module is only what they
//! hold. Every string a record carries is an identifier, a number, a digest
//! or a word from a closed set, and the operator's name: nothing a session
//! wrote is in one.

use serde::{Deserialize, Serialize};

/// What a step names as its run before one exists.
pub const NO_RUN: &str = "none";

/// A record named by its identity and digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordRef {
    /// The record's identity in the chain.
    pub id: String,
    /// Its record digest.
    pub digest: String,
}

/// What a step intent holds: which verb was about to be invoked, with which
/// arguments, and what selected it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepIntent {
    /// The invocation of `loop run` that performed the step.
    pub invocation: String,
    /// The iteration's number within the invocation, from 1.
    pub iteration: u32,
    /// The spec the iteration is for, or empty before a pick.
    pub spec: String,
    /// The run, or [`NO_RUN`].
    pub run: String,
    /// The step word of sections 3.5 to 3.7.
    pub step: String,
    /// The `next` word or `land status` action that selected the step.
    pub selected_by: String,
    /// The run's version when the step was selected.
    pub run_version: u64,
    /// The verb's argument vector.
    pub argv: Vec<String>,
    /// Who invoked the `loop run` that performed the step (spec 106 section
    /// 3.2). `None` for an intent appended before that spec, which named
    /// nobody; a reader renders it as not recorded and supplies no name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
}

/// The default branch's head before and after a base step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseMove {
    /// The head before.
    pub before: String,
    /// The head after.
    pub after: String,
}

/// What a step outcome adds to its intent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    /// The verb's exit code. Absent for an abandoned step.
    pub exit: Option<i32>,
    /// The verb's reason word when it refused.
    pub reason: Option<String>,
    /// A later invocation closed a step an earlier one left open. Nothing is
    /// inferred from it: what the verb did is in the run record.
    #[serde(default)]
    pub abandoned: bool,
    /// The last record about the run after the step.
    pub last_record: Option<RecordRef>,
    /// The base step's heads, in the last record's place.
    pub base: Option<BaseMove>,
}

/// A record a person caused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanAct {
    /// `decision`, `answer`, `input`, `reconciliation`, `override` or
    /// `outside-loop`.
    pub kind: String,
    /// The record's identity.
    pub record: String,
}

/// How an iteration ended: `done`, or a stop word with its reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ending {
    /// `done` or the stop word.
    pub word: String,
    /// The stop's reason, where it has one.
    pub reason: Option<String>,
    /// The detail the verb that caused the stop returned.
    pub detail: Option<String>,
}

/// The record that closes an iteration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopRecord {
    /// The invocation.
    pub invocation: String,
    /// Who started it.
    pub operator: String,
    /// The iteration's number.
    pub iteration: u32,
    /// The spec.
    pub spec: String,
    /// The report row the spec was picked from, or `delivered` for a run
    /// carried to its end before anything was picked.
    pub picked_from: String,
    /// The run, or [`NO_RUN`].
    pub run: String,
    /// `started` or `continued`.
    pub origin: String,
    /// The digest of the `loop` member the invocation ran under.
    pub loop_digest: String,
    /// The layer that supplied it.
    pub loop_layer: String,
    /// The digest of the run's work order, where the run has one.
    pub work_order_digest: Option<String>,
    /// The identities of the iteration's step records, in order.
    pub steps: Vec<String>,
    /// How the iteration ended.
    pub ended: Ending,
    /// The pull request, when the delivery records name one.
    pub pull_request: Option<u64>,
    /// The merge commit, when they name one.
    pub merge_commit: Option<String>,
    /// Every record about the run that a person caused. Empty on an iteration
    /// that ended `done` is the evidence that no local human step occurred.
    pub human_acts: Vec<HumanAct>,
}
