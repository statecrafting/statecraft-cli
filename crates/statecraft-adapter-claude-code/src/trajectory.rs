//! Mapping Claude Code's retained stream to trajectory steps (spec 102
//! section 3.4).
//!
//! A function of the retained bytes alone. The stream is read as JSON lines
//! up to and including the terminal `result` event, as the supervisor read it;
//! whatever follows was drained, not decoded, and is not mapped. A line before
//! the terminal event that is not a JSON object is refused naming its physical
//! line number.
//!
//! One provider message is one step: Claude Code streams a message as one
//! `assistant` event per content block, all carrying the message's id, so the
//! stream gives per-inference boundaries and each such step is
//! `llm_call_count` 1. A call is denied on the same evidence
//! [`crate::execution`] uses: a `permission_denied` system event, a
//! `tool_result_meta` entry with a non-execution kind, or the terminal
//! event's `permission_denials`.

use crate::capabilities::ADAPTER_NAME;
use serde_json::Value;
use statecraft_adapter::trajectory::{
    Mapped, Metrics, Source, Step, ToolCall, ToolResult, Unreadable,
};
use std::collections::{BTreeMap, BTreeSet};

/// The name this adapter's trajectories carry: the adapter's own.
pub const AGENT_NAME: &str = ADAPTER_NAME;

/// Map a retained stream.
///
/// # Errors
///
/// [`Unreadable`] naming the first line before the terminal event that is not
/// a JSON object, or a tool result that names a call no turn made.
pub fn map(stream: &[u8]) -> Result<Mapped, Unreadable> {
    let mut mapped = Mapped::default();
    let mut denied: BTreeSet<String> = BTreeSet::new();
    // The id of the provider message the last step came from.
    let mut last_message: Option<String> = None;
    // Each call's step, by call id.
    let mut call_step: BTreeMap<String, usize> = BTreeMap::new();

    for (index, raw) in stream.split(|b| *b == b'\n').enumerate() {
        let line = index + 1;
        if raw.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let event: Value = serde_json::from_slice(raw).map_err(|e| Unreadable {
            line,
            detail: e.to_string(),
        })?;
        if !event.is_object() {
            return Err(Unreadable {
                line,
                detail: "the line is not a JSON object".into(),
            });
        }
        let parent = event["parent_tool_use_id"].as_str().map(String::from);
        let timestamp = event["timestamp"].as_str().map(String::from);
        match event["type"].as_str() {
            Some("system") => match event["subtype"].as_str() {
                Some("init") => {
                    // An empty version is no version: the export refuses
                    // it rather than write one (spec 102 section 5).
                    mapped.agent_version = event[crate::capabilities::VERSION_FIELD]
                        .as_str()
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(String::from);
                    mapped.model = event["model"].as_str().map(String::from);
                }
                Some("permission_denied") => {
                    if let Some(id) = event["tool_use_id"].as_str() {
                        denied.insert(id.to_string());
                    }
                }
                _ => {}
            },
            Some("assistant") => {
                let message = &event["message"];
                let id = message["id"].as_str().map(String::from);
                if id.is_none() || id != last_message {
                    let mut step = Step::new(Source::Agent, "");
                    step.timestamp = timestamp;
                    step.model = message["model"].as_str().map(String::from);
                    step.parent_call = parent;
                    step.llm_call_count = id.as_ref().map(|_| 1);
                    mapped.steps.push(step);
                }
                last_message = id;
                let at = mapped.steps.len() - 1;
                let step = &mut mapped.steps[at];
                for block in message["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("text") => {
                            append(
                                &mut step.message,
                                block["text"].as_str().unwrap_or_default(),
                            );
                        }
                        Some("thinking") => {
                            let reasoning = step.reasoning.get_or_insert_with(String::new);
                            append(reasoning, block["thinking"].as_str().unwrap_or_default());
                        }
                        Some("tool_use") => {
                            let call_id = block["id"].as_str().unwrap_or_default().to_string();
                            if call_id.is_empty() {
                                return Err(Unreadable {
                                    line,
                                    detail: "a tool call without an id".into(),
                                });
                            }
                            step.calls.push(ToolCall {
                                id: call_id.clone(),
                                name: block["name"].as_str().unwrap_or_default().to_string(),
                                arguments: if block["input"].is_object() {
                                    block["input"].clone()
                                } else {
                                    Value::Object(serde_json::Map::new())
                                },
                            });
                            call_step.insert(call_id, at);
                        }
                        _ => {}
                    }
                }
                // Every event of a message carries its usage; the last is final.
                if let Some(metrics) = usage(&message["usage"]) {
                    step.metrics = Some(metrics);
                }
            }
            Some("user") => {
                last_message = None;
                for meta in event["tool_result_meta"].as_array().into_iter().flatten() {
                    if !meta["non_execution_kind"].is_null()
                        && let Some(id) = meta["id"].as_str()
                    {
                        denied.insert(id.to_string());
                    }
                }
                let content = &event["message"]["content"];
                let mut text = content.as_str().unwrap_or_default().to_string();
                for block in content.as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("tool_result") => {
                            let call_id = block["tool_use_id"].as_str().unwrap_or_default();
                            let Some(at) = call_step.get(call_id) else {
                                return Err(Unreadable {
                                    line,
                                    detail: format!(
                                        "a tool result names {call_id:?}, a call no earlier turn made"
                                    ),
                                });
                            };
                            mapped.steps[*at].results.push(ToolResult {
                                call_id: call_id.to_string(),
                                content: Some(block_text(&block["content"])),
                                denied: false,
                            });
                        }
                        Some("text") => {
                            append(&mut text, block["text"].as_str().unwrap_or_default());
                        }
                        _ => {}
                    }
                }
                if !text.is_empty() {
                    let mut step = Step::new(Source::User, &text);
                    step.timestamp = timestamp;
                    step.parent_call = parent;
                    mapped.steps.push(step);
                }
            }
            Some("result") => {
                for d in event["permission_denials"].as_array().into_iter().flatten() {
                    if let Some(id) = d["tool_use_id"].as_str() {
                        denied.insert(id.to_string());
                    }
                }
                mapped.totals = totals(&event);
                break;
            }
            _ => {}
        }
    }
    // A denied call is an observation result marked denied, whether or not
    // the stream carried a result for it.
    for (call, at) in &call_step {
        if !denied.contains(call) {
            continue;
        }
        let results = &mut mapped.steps[*at].results;
        if !results.iter().any(|r| &r.call_id == call) {
            results.push(ToolResult {
                call_id: call.clone(),
                content: None,
                denied: true,
            });
        }
        for r in results.iter_mut().filter(|r| &r.call_id == call) {
            r.denied = true;
        }
    }
    Ok(mapped)
}

fn append(to: &mut String, text: &str) {
    if !to.is_empty() {
        to.push('\n');
    }
    to.push_str(text);
}

fn block_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .map(|b| match b["type"].as_str() {
                Some("text") => b["text"].as_str().unwrap_or_default().to_string(),
                Some(other) => format!("[{other}]"),
                None => b.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A provider usage object as counts; an absent member stays absent.
/// `prompt_tokens` is every input token, cached ones included, as the RFC
/// defines it: fresh, read from the cache, and written to it.
fn usage(usage: &Value) -> Option<Metrics> {
    if !usage.is_object() {
        return None;
    }
    let input = usage["input_tokens"].as_u64();
    let read = usage["cache_read_input_tokens"].as_u64();
    let created = usage["cache_creation_input_tokens"].as_u64();
    let prompt = (input.is_some() || read.is_some() || created.is_some())
        .then(|| input.unwrap_or(0) + read.unwrap_or(0) + created.unwrap_or(0));
    Some(Metrics {
        prompt_tokens: prompt,
        completion_tokens: usage["output_tokens"].as_u64(),
        cached_tokens: read,
        cache_creation_tokens: created,
        cost_usd: None,
    })
}

fn totals(result: &Value) -> Metrics {
    let mut metrics = usage(&result["usage"]).unwrap_or_default();
    metrics.cost_usd = result["total_cost_usd"].as_f64();
    metrics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/stream")
            .join(name);
        std::fs::read(path).unwrap()
    }

    #[test]
    fn a_success_stream_maps_to_one_agent_step_with_the_reported_totals() {
        let mapped = map(&fixture("success.jsonl")).unwrap();
        assert_eq!(mapped.steps.len(), 1);
        assert_eq!(mapped.steps[0].message, "OK");
        assert_eq!(mapped.steps[0].llm_call_count, Some(1));
        assert_eq!(mapped.totals.cost_usd, Some(0.044009));
        assert!(mapped.agent_version.is_some());
        assert!(mapped.model.is_some());
    }

    /// Spec 102 section 3.4: a denied call's result is marked denied, and the
    /// call and its result are one step.
    #[test]
    fn a_denied_call_is_marked_denied_on_its_result() {
        let mapped = map(&fixture("denied.jsonl")).unwrap();
        assert_eq!(mapped.steps.len(), 2);
        let first = &mapped.steps[0];
        assert_eq!(first.calls.len(), 1);
        assert_eq!(first.calls[0].name, "Bash");
        assert_eq!(first.results.len(), 1);
        assert_eq!(first.results[0].call_id, first.calls[0].id);
        assert!(first.results[0].denied);
        let metrics = first.metrics.as_ref().unwrap();
        assert_eq!(metrics.prompt_tokens, Some(10 + 5833 + 16042));
        assert_eq!(metrics.cached_tokens, Some(16042));
    }

    #[test]
    fn a_denied_call_without_a_result_still_has_one_marked_denied() {
        let stream = concat!(
            r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"c1","name":"Write","input":{}}]}}"#,
            "\n",
            r#"{"type":"result","permission_denials":[{"tool_use_id":"c1"}]}"#,
            "\n"
        );
        let mapped = map(stream.as_bytes()).unwrap();
        assert_eq!(mapped.steps[0].results.len(), 1);
        assert!(mapped.steps[0].results[0].denied);
        assert_eq!(mapped.steps[0].results[0].content, None);
    }

    #[test]
    fn one_message_streamed_as_several_events_is_one_step() {
        let stream = concat!(
            r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"thinking","thinking":"hmm"}]}}"#,
            "\n",
            r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"a"}]}}"#,
            "\n",
            r#"{"type":"assistant","parent_tool_use_id":"c0","message":{"id":"m2","content":[{"type":"text","text":"b"}]}}"#,
            "\n"
        );
        let mapped = map(stream.as_bytes()).unwrap();
        assert_eq!(mapped.steps.len(), 2);
        assert_eq!(mapped.steps[0].reasoning.as_deref(), Some("hmm"));
        assert_eq!(mapped.steps[0].message, "a");
        assert_eq!(mapped.steps[1].parent_call.as_deref(), Some("c0"));
    }

    #[test]
    fn a_malformed_line_before_the_result_names_its_number() {
        let mut stream = b"{\"type\":\"system\"}\nnot json\n".to_vec();
        stream.extend(fixture("success.jsonl"));
        assert_eq!(map(&stream).unwrap_err().line, 2);
    }

    #[test]
    fn a_result_for_a_call_no_turn_made_is_refused_naming_its_line() {
        let stream = concat!(
            "\n",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"x","content":"y"}]}}"#,
            "\n"
        );
        assert_eq!(map(stream.as_bytes()).unwrap_err().line, 2);
    }

    /// Spec 102 section 5: `agent.version` is never invented; an init event
    /// with no version, or an empty one, maps to none.
    #[test]
    fn an_init_event_without_a_version_gives_none() {
        for init in [
            r#"{"type":"system","subtype":"init","model":"m"}"#,
            &format!(
                r#"{{"type":"system","subtype":"init","model":"m","{}":" "}}"#,
                crate::capabilities::VERSION_FIELD
            ),
        ] {
            let stream = format!("{init}\n{{\"type\":\"result\"}}\n");
            assert_eq!(
                map(stream.as_bytes()).unwrap().agent_version,
                None,
                "{init}"
            );
        }
    }

    #[test]
    fn output_after_the_terminal_event_is_not_read() {
        let mut stream = fixture("success.jsonl");
        stream.extend_from_slice(b"not json at all\n");
        assert!(map(&stream).is_ok());
    }
}
