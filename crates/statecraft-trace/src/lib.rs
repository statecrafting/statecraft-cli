//! Run and loop records projected as OpenTelemetry spans.
//!
//! This crate is the implementation of
//! [spec 097](../../../specs/097-records-as-opentelemetry-spans/spec.md): a
//! lossy, one-way view of selected record fields, sent over OTLP/HTTP only
//! where the operator configured an endpoint. The records stay the authority,
//! and nothing a backend answers is read back.
//!
//! The crate is established empty (spec 097 section 5, 2026-12-05). Its
//! dependency lines and then its modules arrive in their own changes, because
//! a dependency change is reviewed apart from the code that needs it (spec
//! 044 section 3.3).

#![forbid(unsafe_code)]
