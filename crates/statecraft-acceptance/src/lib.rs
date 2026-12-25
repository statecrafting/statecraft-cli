//! Independent acceptance, the receipt, and the separately reported evidence.
//!
//! This crate is the implementation of
//! [spec 005](../../../specs/005-acceptance-and-evidence/spec.md).
//!
//! # The shape of it
//!
//! - [`judged`] identifies the candidate, the base and the policy, and says
//!   which attempt outcomes are even eligible for acceptance.
//! - [`independence`] runs the suite this product owns: a claim is a claim, a
//!   structured report beats an exit code, and an unrun check is `unknown`.
//! - [`authority`] applies the authority-set rule, and refuses to build the
//!   change classifier that belongs to spec-spine.
//! - [`delta`] reads spec-spine's change-classification report (its spec 071)
//!   and maps its structural classes onto the authority-set members `001`
//!   section 3.5 enumerates.
//! - [`receipt`] mints a receipt, or says precisely why it did not.
//! - [`dimensions`] is the four evidence dimensions and the admission decision
//!   kept apart from them.
//! - [`trust`] judges issuers against roots supplied independently of the
//!   evidence.
//! - [`evidence`] preserves bytes, digests and the construction that produced
//!   them.
//! - [`absence`] is the three names for absence, none of which reads as success.
//! - [`outcome`] folds the reviewable account.
//! - [`suite`] runs the declared acceptance and folds one run's account out of
//!   the record. Added by spec 006's additive edge: a command may not be a
//!   second implementation, so the entry point a binding needs lives here.
//! - [`context`] is spec 019's context-packet acceptance: delivery and five
//!   independent checks over the adopted producer's answers, and their
//!   eligibility under the attempt's recorded policy. Added by spec 019's
//!   additive edge.
//! - [`documentation`] is spec 020's documentation inputs: the recorded
//!   task, the delivery fold and the retained raw result, decoded and
//!   explained, with acceptance `not-declared` until a contract exists.
//!   Added by spec 020's additive edge.
//! - [`documentation_acceptance`] is spec 021's independent documentation
//!   acceptance: twelve dimensions reported separately, reviewer authority
//!   and quorum from the trusted-base policy, corrections, and `accepted`,
//!   `rejected` or `no-acceptance`. Added by spec 021's additive edge.
//! - [`fixed_export`] is spec 022's workflow judgment: spec 021's judgment
//!   of the current subject, never bettered by the workflow, withheld by any
//!   workflow finding, and the proposed patches read as data. Added by spec
//!   022's additive edge.
//! - [`delivery`] reads the repository's declared delivery check, which
//!   `accept` runs after the spec's Verification. Added by spec 107's additive
//!   edge.
//! - [`wire`] is spec 014's ordered wire-evidence admission and its section
//!   3.5 acceptance requirement. Added by spec 014's additive edge.
//!
//! # What it does not do
//!
//! **Nothing here publishes**, and nothing here authorizes a publication. A
//! receipt is evidence that a specific suite passed over specific bytes under a
//! specific policy; it is not a permission. Section 3.9 is explicit, and the
//! absence of any verb that acts is how this crate keeps to it.
//!
//! It also builds no change classifier. Classifying a change under the base's
//! rules is spec-spine's job; its spec 071 is released, the pin carries it, and
//! this product now **reads** that report rather than answering the question
//! itself. What it still does not do is obtain the report: `001` section 3.5
//! requires every authority-set member to be read at the trusted base revision,
//! and a candidate that chose its own classifier would classify itself, so the
//! bytes are handed in by the caller. Where there is no usable report the
//! corpus-side verdict reads `not-recorded` and acceptance is refused rather
//! than guessed. Refusing without the report is available; classifying without
//! it is not.

#![forbid(unsafe_code)]

pub mod absence;
pub mod authority;
pub mod context;
pub mod contract;
pub mod delivery;
pub mod delta;
pub mod dimensions;
pub mod documentation;
pub mod documentation_acceptance;
pub mod evidence;
pub mod fixed_export;
pub mod independence;
pub mod judged;
pub mod outcome;
pub mod receipt;
pub mod scope;
pub mod suite;
pub mod trust;
pub mod wire;

pub use absence::{Absence, Recorded, Statement};
pub use authority::{CorpusAnswer, Declared, DeltaReport, Verdict as AuthorityVerdict};
pub use delta::{ClassReading, SpecSpineDeltaReport, reading_of};
pub use dimensions::{Admission, AdmissionPolicy, Dimensions, admit};
pub use evidence::{Construction, Reference};
pub use independence::{Check, SuiteResult};
pub use judged::{Base, Candidate, Judged, NoAcceptance, NotAttemptedReason, Policy};
pub use outcome::{Acceptance, ReviewableOutcome};
pub use receipt::{NoReceipt, Receipt, mint};
pub use trust::{Anchor, RootSet, issuer_trust};
