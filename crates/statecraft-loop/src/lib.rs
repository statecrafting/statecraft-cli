//! The loop driver (spec 083).
//!
//! One verb takes the next ready spec from a run to a merged pull request,
//! repeats, and stops in a named state when a person is needed. This crate
//! holds what that verb is made of and none of what it calls:
//!
//! - [`table`]: the closed words the driver reads (`review show`'s `next`,
//!   `land status`'s action) and the steps they select;
//! - [`stop`]: the closed stop vocabulary and its exit codes;
//! - [`record`]: the shape of the two loop records;
//! - `driver`, which arrives with its tests in a later change: the sequencing,
//!   over a world that performs a step.
//!
//! The driver adds no judgement of its own (obligation R-1). Every decision
//! is one an existing verb already makes; this crate only orders them.
#![forbid(unsafe_code)]

pub mod record;
pub mod stop;
pub mod table;
