//! The OTLP/HTTP JSON encoding (spec 097 sections 3.1 and 3.4).
//!
//! One `ExportTraceServiceRequest` with one resource and one scope. Ids are
//! lowercase hex and 64-bit numbers are decimal strings, as the OTLP JSON
//! mapping requires. The resource names the service and the semantic
//! convention version, and nothing about the host, the user or a path.

use crate::projection::{AttrValue, Kind, Span, Status};
use serde_json::{Value, json};

/// The GenAI semantic conventions the attributes follow (section 3.4).
pub const SEMCONV_GEN_AI: &str = "v0.1.0";
/// `service.name`.
pub const SERVICE_NAME: &str = "statecraft-cli";
/// The instrumentation scope.
pub const SCOPE_NAME: &str = "statecraft-trace";

fn attribute(key: &str, value: &AttrValue) -> Value {
    let value = match value {
        AttrValue::Str(s) => json!({ "stringValue": s }),
        AttrValue::Int(i) => json!({ "intValue": i.to_string() }),
    };
    json!({ "key": key, "value": value })
}

fn span(s: &Span) -> Value {
    let mut out = json!({
        "traceId": s.trace_id,
        "spanId": s.span_id,
        "name": s.name,
        "kind": match s.kind { Kind::Internal => 1, Kind::Client => 3 },
        "startTimeUnixNano": s.start_unix_nano.to_string(),
        "endTimeUnixNano": s.end_unix_nano.to_string(),
        "attributes": s.attributes.iter().map(|(k, v)| attribute(k, v)).collect::<Vec<_>>(),
        "status": match &s.status {
            Status::Unset => json!({}),
            Status::Ok => json!({ "code": 1 }),
            Status::Error(word) => json!({ "code": 2, "message": word }),
        },
    });
    if let Some(parent) = &s.parent_span_id {
        out["parentSpanId"] = Value::from(parent.as_str());
    }
    out
}

/// The request body for `spans`.
#[must_use]
pub fn encode(spans: &[&Span]) -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let body = json!({
        "resourceSpans": [{
            "resource": { "attributes": [
                attribute("service.name", &AttrValue::Str(SERVICE_NAME.into())),
                attribute("service.version", &AttrValue::Str(version.into())),
                attribute("statecraft.semconv.gen_ai", &AttrValue::Str(SEMCONV_GEN_AI.into())),
            ]},
            "scopeSpans": [{
                "scope": { "name": SCOPE_NAME, "version": version },
                "spans": spans.iter().map(|s| span(s)).collect::<Vec<_>>(),
            }],
        }],
    });
    serde_json::to_vec(&body).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn a_span_encodes_in_the_otlp_json_mapping() {
        let s = Span {
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".into(),
            span_id: "00f067aa0ba902b7".into(),
            parent_span_id: None,
            name: "attempt",
            kind: Kind::Client,
            start_unix_nano: 1,
            end_unix_nano: 2,
            attributes: BTreeMap::from([("statecraft.attempt.number".into(), AttrValue::Int(1))]),
            status: Status::Error("failed".into()),
        };
        let body: Value = serde_json::from_slice(&encode(&[&s])).unwrap();
        let resource = &body["resourceSpans"][0];
        let keys: Vec<&str> = resource["resource"]["attributes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            keys,
            [
                "service.name",
                "service.version",
                "statecraft.semconv.gen_ai"
            ]
        );
        let out = &resource["scopeSpans"][0]["spans"][0];
        assert_eq!(out["kind"], 3);
        assert_eq!(out["startTimeUnixNano"], "1");
        assert_eq!(out["status"], json!({ "code": 2, "message": "failed" }));
        assert_eq!(out["attributes"][0]["value"], json!({ "intValue": "1" }));
        assert!(out.get("parentSpanId").is_none());
    }
}
