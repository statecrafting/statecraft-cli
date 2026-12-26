//! Spec 194 sections 3.4 and 3.5 and spec 200: what a pane's hooks read and
//! print, over an input that a live session sent.

use serde_json::{Value, json};
use statecraft_adapter_claude_code::pane_hook::{Event, MEASURED, answer, event, settings};
use statecraft_environment::digest::digest_bytes;

fn recorded() -> Value {
    serde_json::from_str(include_str!(
        "../testdata/pane-hook/permission-request-2.1.358.json"
    ))
    .unwrap()
}

fn read(document: &Value) -> Option<Event> {
    event(document.to_string().as_bytes())
}

fn with(member: &str, value: Value) -> Value {
    let mut document = recorded();
    document[member] = value;
    document
}

#[test]
fn a_recorded_request_gives_the_tool_and_the_digest_of_its_input() {
    let document = recorded();
    let input = document["tool_input"].to_string();
    let expected = ("Bash".to_owned(), digest_bytes(input.as_bytes()));
    assert_eq!(read(&document), Some(Event::Asked(expected.clone())));

    let mut other = document;
    other["tool_input"]["command"] = json!("true");
    let Some(Event::Asked(other)) = read(&other) else {
        panic!("no question");
    };
    assert_ne!(other.1, expected.1);

    // The same call gives the same digest once it has ended.
    for ended in ["PostToolUse", "PostToolUseFailure"] {
        let found = read(&with("hook_event_name", json!(ended)));
        assert_eq!(found, Some(Event::Finished(expected.clone())));
    }
}

#[test]
fn a_turns_end_and_a_typed_prompt_name_no_call() {
    for name in ["Stop", "UserPromptSubmit"] {
        let document = json!({ "hook_event_name": name, "prompt": "text" });
        assert_eq!(read(&document), Some(Event::Over));
    }
}

#[test]
fn a_subagents_event_says_nothing() {
    for name in [
        "PermissionRequest",
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "UserPromptSubmit",
    ] {
        let mut document = with("hook_event_name", json!(name));
        document["agent_id"] = json!("a1");
        assert_eq!(read(&document), None, "{name}");
    }
}

#[test]
fn what_is_no_permission_question_asks_nothing() {
    for document in [
        with("hook_event_name", json!("PreToolUse")),
        with("tool_name", json!("AskUserQuestion")),
        with("tool_name", json!("ExitPlanMode")),
        with("tool_name", json!("")),
        with("tool_name", json!(1)),
        with("tool_input", json!("text")),
        with("tool_input", Value::Null),
        json!([]),
    ] {
        assert_eq!(read(&document), None, "{document}");
    }
    assert_eq!(event(b""), None);
    assert_eq!(event(b"{"), None);
}

#[test]
fn an_answer_is_for_one_call_and_changes_nothing_else() {
    let decision = |allow| answer(allow)["hookSpecificOutput"]["decision"].clone();
    assert_eq!(decision(true), json!({ "behavior": "allow" }));
    let denied = decision(false);
    assert_eq!(denied["behavior"], "deny");
    assert_eq!(denied.as_object().unwrap().len(), 2);
}

#[test]
fn the_settings_hold_the_five_hooks_and_nothing_else() {
    let document = settings("'/a b/statecraft-cli' hook", 1860);
    let hook = |timeout: u64| {
        json!([{ "matcher": "*", "hooks": [{
            "type": "command", "command": "'/a b/statecraft-cli' hook", "timeout": timeout,
        }] }])
    };
    assert_eq!(
        document,
        json!({ "hooks": {
            "PermissionRequest": hook(1860),
            "PostToolUse": hook(10),
            "PostToolUseFailure": hook(10),
            "Stop": hook(10),
            "UserPromptSubmit": hook(10),
        } })
    );
}

#[test]
fn no_measured_version_ends_the_hook_on_a_yes_in_the_terminal() {
    let measured: Value =
        serde_json::from_str(include_str!("../testdata/pane-hook/measured.json")).unwrap();
    let versions = measured["versions"].as_object().unwrap();
    assert!(!versions.is_empty());
    for (version, found) in versions {
        assert_eq!(found["terminalYes"], "hook-keeps-waiting", "{version}");
    }
}

/// Spec 200 section 3.3: a version is trusted when every condition has its
/// word, and no other version is.
#[test]
fn a_trusted_version_is_one_whose_every_condition_was_measured() {
    let measured: Value =
        serde_json::from_str(include_str!("../testdata/pane-hook/measured.json")).unwrap();
    let conditions = [
        ("hookPrintsNothing", "prompt-stays-usable"),
        ("terminalNo", "hook-ended-by-sigterm"),
        ("afterTerminalYes", "post-tool-use-follows"),
        ("afterFailedCall", "post-tool-use-failure-follows"),
        ("lateDecision", "ignored"),
        ("withdrawnAfterYes", "nothing-disturbed"),
        ("subagent", "marked-by-agent-id"),
    ];
    let trusted: Vec<&str> = measured["versions"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, found)| conditions.iter().all(|(c, word)| found[c] == *word))
        .map(|(version, _)| version.as_str())
        .collect();
    assert_eq!(trusted, MEASURED);
}
