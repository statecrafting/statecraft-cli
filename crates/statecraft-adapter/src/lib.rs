//! The execution adapter seam.
//!
//! This crate is the implementation of
//! [spec 004](../../../specs/004-execution-adapter/spec.md): one protocol,
//! declared capabilities, a qualification suite, and a constructed child
//! environment.
//!
//! # No provider name appears here
//!
//! Spec 004 section 3.8 makes one a defect, and section 2 says the seam's
//! purpose is that it cannot need one. `tests/no_provider_names.rs` greps this
//! crate's own sources, so the rule is mechanical rather than remembered.
//!
//! # The shape of it
//!
//! - [`capability`] is the closed six-token vocabulary, and the rule that a
//!   required token refuses while a preferred one degrades.
//! - [`capabilities`] is spec 047's per-adapter declaration beside the
//!   tokens: the facts admission, qualification and launch decide on, read
//!   from a field rather than from which adapter it is, with nothing
//!   defaulted and an undeclared required field refused before spawn.
//! - [`protocol`] is the request, the typed event stream and the result. An
//!   absent cost is `unknown`, never zero.
//! - [`context`] is spec 019's bundle: the attempt's context manifest and
//!   its delivered pages beside the prompt, the refusal before spawn when
//!   they are not exactly the recorded manifest, and the init event's
//!   delivery testimony. Added by spec 019's additive edge.
//! - [`documentation`] is spec 020's bundle: the documentation task, its
//!   result schema and its skill beside the prompt, the refusal before spawn
//!   when they are not the recorded task's, and the init and terminal
//!   events' testimony. Added by spec 020's additive edge.
//! - [`fixed_export`] is spec 022's offline boundary: exact selection of the
//!   adapter the workflow names, the pre-spawn check, the pilot's
//!   deterministic fake and its denial boundary, and the recording of its
//!   events. Added by spec 022's additive edge.
//! - [`hook_class`] is spec 099's closed table of the hook events the
//!   product delivers or reads, each a gate, an observation or an advisory,
//!   with gate the class of an event it does not name. Added by spec 099's
//!   additive edge.
//! - [`manifest`] is what an adapter declares, and what qualifies one **binary
//!   version** and no other.
//! - [`environment`] constructs the child's environment from an allowed set, and
//!   names the residuals that a constructed environment does not close.
//! - [`coverage`] compares the command allowance a posture declares with the
//!   programs the attempt's suite names, read independently (section 3.17).
//! - [`posture`] is what every attempt reports, so an operator never has to ask.
//! - [`supervisor`] spawns, holds a deadline, and kills descendants.
//! - [`identity`] tells a process from another that had, or gets, its id.
//! - [`sockets`] is spec 096's socket census of a process group before the
//!   supervisor ends it, and the holder of a port a bind found in use. The
//!   platform code is copied from `listeners` 0.6.1 (`src/sockets/PROVENANCE.md`).
//! - [`watcher`] ends a provider whose supervisor is gone.
//! - [`witness`] is spec 013's adoption ledger, sidecar protocol client and
//!   witness posture: one exact producer, testimony never authority.
//! - [`fixture`] is the adapter the negative suite runs against with no real
//!   provider installed.
//!
//! # What this crate does not claim
//!
//! [`boundary`] enforces section 3.18's protected evidence and read-only roots.
//! Its recorded open items and [`environment::RESIDUALS`] remain explicit.
//! This product makes no claim that the child cannot publish.

#![deny(unsafe_code)]

pub mod boundary;
pub mod capabilities;
pub mod capability;
pub mod context;
pub mod coverage;
pub mod documentation;
pub mod early_end;
pub mod environment;
pub mod fixed_export;
pub mod fixture;
pub mod groups;
pub mod hook_class;
pub mod identity;
pub mod manifest;
pub mod posture;
pub mod protocol;
pub mod sockets;
pub mod supervisor;
pub mod trajectory;
pub mod watcher;
pub mod witness;

pub use capability::{Capability, Negotiation, Requested, negotiate};
pub use environment::{Blueprint, ChildEnvironment, EnvironmentState, RESIDUALS, construct};
pub use manifest::{Manifest, Qualification, QualificationRecord, qualification};
pub use posture::Posture;
pub use protocol::{AdapterResult, Classification, Event, Request, StreamError};
pub use supervisor::{SpawnRefusal, Supervised, preflight, supervise};
