//! The `telemetry.otlp` member of `home.json` (spec 097 section 3.1).
//!
//! Only the operator's layer may supply it: where a repository's records are
//! sent is the operator's consent. This module validates the member's shape;
//! the home crate reads it from `home.json` and refuses it in a project block.

use serde_json::Value;
use std::collections::BTreeMap;

/// `timeoutMs` when the member gives none.
pub const DEFAULT_TIMEOUT_MS: u64 = 3000;
/// The largest `timeoutMs`.
pub const MAX_TIMEOUT_MS: u64 = 10_000;

/// The one encoding sent today. `protobuf` is reserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// OTLP/HTTP JSON.
    Json,
}

/// A validated `telemetry.otlp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Otlp {
    /// The endpoint, an `http` or `https` URL, with no trailing `/`.
    pub endpoint: String,
    /// The encoding.
    pub encoding: Encoding,
    /// Header name to the name of a secret in the store of spec 046. A value
    /// is never written here.
    pub headers: BTreeMap<String, String>,
    /// The send's whole timeout, in milliseconds.
    pub timeout_ms: u64,
}

/// Why `telemetry` was refused. Each names the member, never a value that
/// could be a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The member's path, for example `telemetry.otlp.encoding`.
    pub member: &'static str,
    /// What is wrong with it.
    pub detail: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.member, self.detail)
    }
}

impl std::error::Error for Refusal {}

fn refuse(member: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        member,
        detail: detail.into(),
    }
}

fn only(
    object: &serde_json::Map<String, Value>,
    member: &'static str,
    known: &[&str],
) -> Result<(), Refusal> {
    match object.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(refuse(member, format!("unknown member {k:?}"))),
        None => Ok(()),
    }
}

/// The endpoint's host, for the one line an export failure prints: never
/// the scheme, the user information, the path or the query.
#[must_use]
pub fn host_of(endpoint: &str) -> &str {
    let rest = endpoint.split_once("://").map_or(endpoint, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(inner) = host_port.strip_prefix('[') {
        return inner.split(']').next().unwrap_or(inner);
    }
    host_port.split(':').next().unwrap_or(host_port)
}

fn is_token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Read the `telemetry` member. `None` when it has no `otlp`, which means
/// nothing is sent and nothing is projected.
///
/// # Errors
///
/// The member is not an object, has an unknown member, or a value outside
/// section 3.1's table.
pub fn parse(telemetry: &Value) -> Result<Option<Otlp>, Refusal> {
    let object = telemetry
        .as_object()
        .ok_or_else(|| refuse("telemetry", "is not an object"))?;
    only(object, "telemetry", &["otlp"])?;
    let Some(otlp) = object.get("otlp") else {
        return Ok(None);
    };
    let otlp = otlp
        .as_object()
        .ok_or_else(|| refuse("telemetry.otlp", "is not an object"))?;
    only(
        otlp,
        "telemetry.otlp",
        &["endpoint", "encoding", "headers", "timeoutMs"],
    )?;

    let endpoint = otlp
        .get("endpoint")
        .and_then(Value::as_str)
        .ok_or_else(|| refuse("telemetry.otlp.endpoint", "is required and is a string"))?;
    let scheme_ok = ["http://", "https://"].iter().any(|s| {
        endpoint
            .get(..s.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(s))
    });
    if !scheme_ok || host_of(endpoint).is_empty() || endpoint.chars().any(char::is_whitespace) {
        return Err(refuse(
            "telemetry.otlp.endpoint",
            "is not an http or https URL with a host",
        ));
    }

    let encoding = match otlp.get("encoding").and_then(Value::as_str) {
        Some("json") => Encoding::Json,
        Some("protobuf") => {
            return Err(refuse(
                "telemetry.otlp.encoding",
                "protobuf is reserved and not sent yet; use json",
            ));
        }
        _ => {
            return Err(refuse("telemetry.otlp.encoding", "is required and is json"));
        }
    };

    let mut headers = BTreeMap::new();
    if let Some(given) = otlp.get("headers") {
        let given = given
            .as_object()
            .ok_or_else(|| refuse("telemetry.otlp.headers", "is not an object"))?;
        for (name, secret) in given {
            if !is_token(name) {
                return Err(refuse(
                    "telemetry.otlp.headers",
                    format!("{name:?} is not a header name"),
                ));
            }
            let secret = secret.as_str().filter(|s| !s.is_empty()).ok_or_else(|| {
                refuse(
                    "telemetry.otlp.headers",
                    format!("{name:?} does not name a secret"),
                )
            })?;
            headers.insert(name.clone(), secret.to_string());
        }
    }

    let timeout_ms = match otlp.get("timeoutMs") {
        None => DEFAULT_TIMEOUT_MS,
        Some(v) => v
            .as_u64()
            .filter(|ms| (1..=MAX_TIMEOUT_MS).contains(ms))
            .ok_or_else(|| refuse("telemetry.otlp.timeoutMs", "is not 1 to 10000"))?,
    };

    Ok(Some(Otlp {
        endpoint: endpoint.trim_end_matches('/').to_string(),
        encoding,
        headers,
        timeout_ms,
    }))
}

impl Otlp {
    /// Where spans are posted: `<endpoint>/v1/traces`.
    #[must_use]
    pub fn traces_url(&self) -> String {
        format!("{}/v1/traces", self.endpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn r1_no_otlp_member_configures_nothing() {
        assert_eq!(parse(&json!({})).unwrap(), None);
    }

    #[test]
    fn a_full_member_parses_with_its_default_timeout() {
        let otlp = parse(&json!({ "otlp": {
            "endpoint": "https://otel.example:4318/",
            "encoding": "json",
            "headers": { "Authorization": "otel-token" },
        }}))
        .unwrap()
        .unwrap();
        assert_eq!(otlp.traces_url(), "https://otel.example:4318/v1/traces");
        assert_eq!(otlp.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert_eq!(otlp.headers["Authorization"], "otel-token");
    }

    #[test]
    fn each_rule_of_the_table_refuses() {
        let cases = [
            (json!([]), "telemetry"),
            (json!({ "otlp": {}, "x": 1 }), "telemetry"),
            (
                json!({ "otlp": { "encoding": "json" } }),
                "telemetry.otlp.endpoint",
            ),
            (
                json!({ "otlp": { "endpoint": "ftp://h", "encoding": "json" } }),
                "telemetry.otlp.endpoint",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "protobuf" } }),
                "telemetry.otlp.encoding",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h" } }),
                "telemetry.otlp.encoding",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "json", "timeoutMs": 0 } }),
                "telemetry.otlp.timeoutMs",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "json", "timeoutMs": 10001 } }),
                "telemetry.otlp.timeoutMs",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "json", "headers": { "A": 1 } } }),
                "telemetry.otlp.headers",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "json", "headers": { "a b": "s" } } }),
                "telemetry.otlp.headers",
            ),
            (
                json!({ "otlp": { "endpoint": "http://h", "encoding": "json", "value": "x" } }),
                "telemetry.otlp",
            ),
        ];
        for (value, member) in cases {
            assert_eq!(parse(&value).unwrap_err().member, member, "{value}");
        }
    }

    #[test]
    fn the_host_is_all_a_failure_names() {
        assert_eq!(
            host_of("https://u:p@otel.example:4318/x?q=1"),
            "otel.example"
        );
        assert_eq!(host_of("http://[::1]:4318"), "::1");
        assert_eq!(host_of("http://127.0.0.1"), "127.0.0.1");
    }
}
