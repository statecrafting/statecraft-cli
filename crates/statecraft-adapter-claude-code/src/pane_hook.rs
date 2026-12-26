//! The hooks of a pane (spec 194 sections 3.4 and 3.5, spec 200): the settings
//! that register them, what they read and what one may print.
//!
//! The hook of a permission request runs while the terminal's own prompt is on
//! the screen. One that prints nothing leaves that prompt in charge, so every
//! answer here that is not a decision is no output at all. What each measured
//! version does with it is in `testdata/pane-hook/`.

use serde_json::{Value, json};
use statecraft_environment::digest::digest_bytes;

/// The versions that meet every condition of spec 200 section 3.3.
pub const MEASURED: [&str; 1] = ["2.1.358"];

/// The event a permission prompt raises.
const EVENT: &str = "PermissionRequest";

/// A call that succeeded, and one that failed.
const FINISHED: [&str; 2] = ["PostToolUse", "PostToolUseFailure"];

/// The turn ended, and the person typed the next prompt.
const OVER: [&str; 2] = ["Stop", "UserPromptSubmit"];

/// How long a hook that only signals may run, in seconds.
const SIGNAL_TIMEOUT: u64 = 10;

/// The tools whose prompt offers choices. They are answered at the desk.
const CHOICES: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// What a person who denied from elsewhere tells the agent.
const DENIED: &str = "The person who runs this session denied this call.";

/// The settings document for `--settings`. `command` is shell text; a question
/// may wait for `timeout` seconds.
pub fn settings(command: &str, timeout: u64) -> Value {
    let hook = |timeout: u64| {
        json!([{
            "matcher": "*",
            "hooks": [{ "type": "command", "command": command, "timeout": timeout }],
        }])
    };
    let mut hooks = json!({ EVENT: hook(timeout) });
    for event in FINISHED.into_iter().chain(OVER) {
        hooks[event] = hook(SIGNAL_TIMEOUT);
    }
    json!({ "hooks": hooks })
}

/// A tool's name and the SHA-256 of a call's input.
pub type Call = (String, String);

/// What a hook has to say to the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Permission is asked for this call.
    Asked(Call),
    /// This call ended.
    Finished(Call),
    /// No question of the session is open any more.
    Over,
}

/// What the document a hook reads says. `None` when that is nothing: another
/// event, a prompt that offers choices, a subagent's call (spec 200 section
/// 3.5), or a document of another form.
pub fn event(document: &[u8]) -> Option<Event> {
    let document: Value = serde_json::from_slice(document).ok()?;
    let event = document.get("hook_event_name")?.as_str()?;
    if document.get("agent_id").is_some() {
        return None;
    }
    if OVER.contains(&event) {
        return Some(Event::Over);
    }
    let call = call(&document)?;
    match event {
        EVENT => Some(Event::Asked(call)),
        _ if FINISHED.contains(&event) => Some(Event::Finished(call)),
        _ => None,
    }
}

/// The digest is over the input as this product serializes it, as a held
/// call's is (spec 080).
fn call(document: &Value) -> Option<Call> {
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
