//! The loop driver's step table, stop vocabulary and records.
//!
//! This crate is the implementation of
//! [spec 083](../../../specs/083-loop-driver/spec.md) that sequences and
//! decides nothing. It launches no process and reads no GitHub:
//! `statecraft-run` owns the loop records' fold, and `statecraft-cli` binds
//! each step to the entry point of the verb it invokes.
//!
//! The crate is established empty (spec 083 section 5, 2026-12-03). Its
//! dependency lines and then its modules arrive in their own changes, because
//! a dependency change is reviewed apart from the code that needs it (spec
//! 044 section 3.3).

#![forbid(unsafe_code)]
