//! Work selection, workspace preparation, the run record, and recovery.
//!
//! This crate is the implementation of
//! [spec 003](../../../specs/003-work-and-run-semantics/spec.md), the core
//! loop's semantics.
//!
//! # The shape of it
//!
//! - [`report`] reads spec-spine's structured output. Readiness is read, never
//!   computed here, and a report missing a field is a refusal that names the
//!   field and the version rather than a local substitute.
//! - [`policy`] decides which statuses a repository schedules. The answer
//!   belongs to the target, not to this product's state.
//! - [`work`] joins the two: every ready spec is either eligible or excluded
//!   with a reason, and nothing is silently dropped.
//! - [`workspace`] prepares an isolated git worktree. The operator's checkout is
//!   never edited, and the workspace is also the concurrency lock.
//! - [`record`] is the append-only hash-linked chain, fsynced before it
//!   acknowledges, kept in the product home so the supervised process cannot
//!   reach it.
//! - [`repository`] is the one key a repository's records in the product home
//!   are filed under: the registration's stored root, never the typed spelling.
//! - [`attempt`] holds the closed outcome set and the rule that a retry appends.
//! - [`refusal`] is the supervisor's own accounting, which no exit code can
//!   overrule.
//! - [`tamper`] is section 3.5.1's evidence: a request to write a protected
//!   path, and a change to the record while the process ran.
//! - [`recovery`] folds the record, reconciles every intent with no outcome, and
//!   blocks a retry it cannot resolve.
//! - [`wire`] is spec 014's run-record half of wire-evidence admission: the
//!   sidecar effect's binding, the attempt's wire-evidence policy, the
//!   append-only admission records and their per-attempt projection. Added
//!   by spec 014's additive edge.
//! - [`context`] is spec 019's run-record half of context-packet
//!   consumption: the task manifest written into the intent, the custody of
//!   the exact packet bytes, their bounds, and intended beside
//!   adapter-observed delivery. Added by spec 019's additive edge.
//! - [`documentation`] is spec 020's run-record half of the documentation
//!   lane: the closed task written into the intent, the closed result kept
//!   as raw bytes before decoding, their binding, and the `run show`
//!   projection. Added by spec 020's additive edge.
//! - [`session`] is one run from intent to outcome, and the fold that reads runs
//!   back out of the record. Added by spec 006's additive edge, because a
//!   command may not be a second implementation and a binding needs an entry
//!   point.
//! - [`operation`] is spec 048's typed run operations: the controller lease,
//!   the idempotency key and version rules, their brackets in the record, the
//!   fold that reads them back and the event cursor. Added by spec 048's
//!   additive edge.
//! - [`halt`] is spec 050's local halt record: the halt and resume entries in
//!   the run record, their fold, and the pre-launch check that fails closed.
//!   Added by spec 050's additive edge.
//! - [`input`] is spec 053's operator input record: a note or command written
//!   to the run record before delivery, its states, the cockpit's control
//!   grants, and the supervisor's desk that delivers and expires notes. Added
//!   by spec 053's additive edge.
//! - [`work_order`] is spec 080's work order: the adapter, the authority mode,
//!   the budget, the question expiry and the review list a run is dispatched
//!   under, written into the intent, and the rule that a retry copies it.
//!   Added by spec 080's additive edge.
//! - [`question`] is spec 080's question and answer record: a held call
//!   recorded as a question, the operator's answer durable before the gate
//!   learns of it, their fold, the answer queue and the budget clock that
//!   leaves question time out. Added by spec 080's additive edge.
//! - [`review`] is spec 082's run-record half of review: the acceptance,
//!   verdict, decision and delivery records, and the fold that says which of
//!   them is in force. Added by spec 082's additive edge.
//! - [`loop_record`] and [`base`] are spec 083's: the loop records and their
//!   fold, and the base step that fast-forwards a clean default branch. The
//!   loop lock is in [`lock`]. Added by spec 083's additive edge.
//! - [`socket_census`] is spec 096's `socket-census` evidence record: the
//!   sockets an attempt's process group held when the supervisor ended it.
//!   Added by spec 096's edge.
//! - [`outcome_report`] is spec 164's read-only fold of the run record into
//!   cost per landed change, acceptance and rework rates and the tokens on
//!   runs that never landed. Added by spec 164's edge.
//!
//! - [`spec_return`] is spec 131's run-crate half: a draft spec returned with
//!   findings bound to its bytes, the record in the product home, the
//!   admission of a revise work order and the judgments of its acceptance.
//!   Added by spec 131's amendment.
//!
//! # What it does not do
//!
//! No binary, for the reason spec 002's crate has none: the operator verbs
//! belong to spec 006. No adapter protocol, which is 004. No acceptance, which
//! is 005: an attempt that `completed` has said nothing about whether its work
//! is any good.

#![forbid(unsafe_code)]

// Spec 157 section 3.1: the test modules obtain git only through the
// constructor the integration tests share.
#[cfg(test)]
#[path = "../tests/support/hermetic_git.rs"]
mod hermetic_git;

pub mod attempt;
pub mod base;
pub mod candidate;
pub mod context;
pub mod contract;
pub mod documentation;
pub mod halt;
pub mod host_signature;
pub mod input;
pub mod lock;
pub mod loop_record;
pub mod operation;
pub mod outcome_report;
pub mod overrides;
pub mod policy;
pub mod question;
pub mod ratification;
pub mod reconcile;
pub mod record;
pub mod recovery;
pub mod refusal;
pub mod report;
pub mod repository;
pub mod review;
pub mod rework;
pub mod session;
pub mod socket_census;
pub mod spec_return;
pub mod stream;
pub mod tamper;
pub mod usage;
pub mod wire;
pub mod work;
pub mod work_order;
pub mod workspace;

pub use attempt::{Attempt, Outcome, Run};
pub use policy::{Overrides, Policy, PolicySource};
pub use record::{Chain, EffectId, Entry, Identity, Kind};
pub use recovery::{
    EffectFold, EffectKey, FoldDefect, UnmatchedEffect, Verdict, fold_effects, reconcile,
};
pub use report::{CorpusReport, ReportError};
pub use session::{Concluded, Session, SessionError, begin, conclude, runs};
pub use work::{WorkItem, WorkList, select};
pub use workspace::Workspace;

pub mod trusted_git;
