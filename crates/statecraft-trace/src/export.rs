//! The send, and what a failed one prints (spec 097 sections 3.2 and 3.8).
//!
//! One POST, once: no queue, no retry, nothing persisted. Whatever the
//! endpoint answers is reduced to success or one closed error class, and a
//! failure is one line on standard error naming the endpoint's host, the
//! number of spans and the class. It never reaches a record, an exit code, an
//! outcome or a stop word, which is why [`send`] returns nothing a caller
//! could decide on beyond the line to print.

use crate::config::{self, Otlp};
use crate::otlp;
use crate::projection::Span;
use statecraft_secret::SecretString;
use std::time::Duration;

/// A send that did not succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The endpoint's host: no scheme, credential, path or query.
    pub host: String,
    /// How many spans were not delivered.
    pub spans: usize,
    /// The error class: `refused (HTTP <status>)`, `timed out`, `host not
    /// found`, `connection failed`, `TLS failure`, `transport` or `failed`.
    pub class: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "statecraft-cli: span export to {} failed: {} span(s) not sent: {}",
            self.host, self.spans, self.class
        )
    }
}

fn class(e: &ureq::Error) -> &'static str {
    match e {
        ureq::Error::Timeout(_) => "timed out",
        ureq::Error::HostNotFound => "host not found",
        ureq::Error::ConnectionFailed => "connection failed",
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "TLS failure",
        ureq::Error::Io(_) => "transport",
        _ => "failed",
    }
}

/// Post `spans` to `<endpoint>/v1/traces` once. `headers` are the
/// configured header names with the secret values read for them. Nothing
/// is sent for no spans.
///
/// # Errors
///
/// The [`Failure`] to print, and nothing else to act on.
pub fn send(
    config: &Otlp,
    headers: &[(String, SecretString)],
    spans: &[&Span],
) -> Result<(), Failure> {
    if spans.is_empty() {
        return Ok(());
    }
    let failure = |class: String| Failure {
        host: config::host_of(&config.endpoint).to_string(),
        spans: spans.len(),
        class,
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .save_redirect_history(false)
        .timeout_global(Some(Duration::from_millis(config.timeout_ms)))
        .user_agent(concat!("statecraft-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut request = agent
        .post(&config.traces_url())
        .header("Content-Type", "application/json");
    for (name, value) in headers {
        request = request.header(name.as_str(), value.expose());
    }
    let response = request
        .send(&otlp::encode(spans)[..])
        .map_err(|e| failure(class(&e).to_string()))?;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(failure(format!("refused (HTTP {status})")))
    }
}

/// [`send`], with a failure written as its one line to `stderr`.
pub fn send_reporting(
    config: &Otlp,
    headers: &[(String, SecretString)],
    spans: &[&Span],
    stderr: &mut dyn std::io::Write,
) {
    if let Err(failure) = send(config, headers, spans) {
        // A standard error that cannot be written to loses the line, and
        // still changes nothing else.
        let _ = writeln!(stderr, "{failure}");
    }
}
