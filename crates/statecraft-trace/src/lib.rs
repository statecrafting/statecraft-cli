//! Run and loop records projected as OpenTelemetry spans.
//!
//! This crate is the implementation of
//! [spec 097](../../../specs/097-records-as-opentelemetry-spans/spec.md): a
//! lossy, one-way view of selected record fields, sent over OTLP/HTTP only
//! where the operator configured an endpoint. The records stay the authority,
//! and nothing a backend answers is read back.
//!
//! - [`config`]: the `telemetry.otlp` member of `home.json` (section 3.1).
//! - [`context`]: the trace context and `TRACEPARENT` (section 3.6).
//! - [`metadata`]: `--session-metadata` (section 3.7).
//! - [`projection`]: records to spans, a pure function (sections 3.2 to 3.5).
//! - [`otlp`]: the OTLP/HTTP JSON body.
//! - [`export`]: the one send and its one line on failure (section 3.8).
//!
//! The crate reads records and writes none, and depends on no crate of this
//! workspace but the secret type.

#![forbid(unsafe_code)]

pub mod config;
pub mod context;
pub mod export;
pub mod metadata;
pub mod otlp;
pub mod projection;
