//! Checks, verdicts, the decision policy and the decision.
//!
//! This crate is the implementation of
//! [spec 082](../../../specs/082-judges-and-decision/spec.md) that judges
//! nothing by running anything. It launches no process, reads no file and
//! appends no record: `statecraft-run` owns the records and their fold,
//! `statecraft-home` owns the judge session, and both call what is here.
//!
//! The crate is established empty (spec 082 section 5, 2026-12-03). Its
//! dependency lines and then its modules arrive in their own changes, because
//! a dependency change is reviewed apart from the code that needs it (spec
//! 044 section 3.3).

#![forbid(unsafe_code)]
