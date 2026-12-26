//! The permission hook of a pane (spec 194 sections 3.4 and 3.5): the settings
//! that register it, what it reads and what it may print.
//!
//! The hook of a permission request runs while the terminal's own prompt is on
//! the screen. One that prints nothing leaves that prompt in charge, so every
//! answer here that is not a decision is no output at all. What each measured
//! version does with it is in `testdata/pane-hook/`.

use serde_json::{Value, json};
use statecraft_environment::digest::digest_bytes;

/// The event a permission prompt raises.
const EVENT: &str = "PermissionRequest";

/// The tools whose prompt offers choices. They are answered at the desk.
const CHOICES: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// What a person who denied from elsewhere tells the agent.
const DENIED: &str = "The person who runs this session denied this call.";

/// The settings document for `--settings`. `command` is shell text and runs
/// for at most `timeout` seconds.
pub fn settings(command: &str, timeout: u64) -> Value {
    json!({ "hooks": { EVENT: [{
        "matcher": "*",
        "hooks": [{ "type": "command", "command": command, "timeout": timeout }],
    }]}})
}

/// The tool's name and its input's SHA-256, from what the hook reads. `None`
/// when it is no permission question: another event, a prompt that offers
/// choices, or a document of another form.
///
/// The digest is over the input as this product serializes it, as a held
/// call's is (spec 080).
pub fn asked(document: &[u8]) -> Option<(String, String)> {
    let document: Value = serde_json::from_slice(document).ok()?;
    if document.get("hook_event_name")?.as_str()? != EVENT {
        return None;
    }
    let tool = document.get("tool_name")?.as_str()?;
    let input = document.get("tool_input").filter(|i| i.is_object())?;
    if tool.is_empty() || CHOICES.contains(&tool) {
        return None;
    }
    let input = serde_json::to_string(input).ok()?;
    Some((tool.to_owned(), digest_bytes(input.as_bytes())))
}

/// What the hook prints to allow or deny this one call. It changes no input
/// and adds no rule.
pub fn answer(allow: bool) -> Value {
    let decision = if allow {
        json!({ "behavior": "allow" })
    } else {
        json!({ "behavior": "deny", "message": DENIED })
    };
    json!({ "hookSpecificOutput": { "hookEventName": EVENT, "decision": decision } })
}
