//! Checks, verdicts, the decision policy and the decision.
//!
//! This crate is the implementation of
//! [spec 082](../../../specs/082-judges-and-decision/spec.md) that judges
//! nothing by running anything. It launches no process, reads no file and
//! appends no record: `statecraft-run` owns the records and their fold,
//! `statecraft-home` owns the judge session, and both call what is here.
//!
//! - [`check`] names the checks a judge can be asked for and reads the ones a
//!   project declares.
//! - [`verdict`] reads a judge's final message into exactly one of three
//!   verdicts, and derives what a judge's independence was.
//! - [`policy`] reads the committed `project.review` block and evaluates the
//!   fixed rule of section 3.7 over the records in force.
//! - [`decision`] is the two-valued decision and who made it.
//! - [`account`] is the one word `review show` answers as the next step.
//! - [`inputs`] is what a judge session is given to read, and its digests.

#![forbid(unsafe_code)]

pub mod account;
pub mod check;
pub mod decision;
pub mod inputs;
pub mod policy;
pub mod verdict;
