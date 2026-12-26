//! Spec 194 sections 3.4 and 3.5: what a pane's permission hook reads and
//! prints, over an input that a live session sent.

use serde_json::{Value, json};
use statecraft_adapter_claude_code::pane_hook::{answer, asked, settings};
use statecraft_environment::digest::digest_bytes;

fn recorded() -> Value {
    serde_json::from_str(include_str!(
        "../testdata/pane-hook/permission-request-2.1.358.json"
    ))
    .unwrap()
}

fn read(document: &Value) -> Option<(String, String)> {
    asked(document.to_string().as_bytes())
}

#[test]
fn a_recorded_request_gives_the_tool_and_the_digest_of_its_input() {
    let document = recorded();
    let input = document["tool_input"].to_string();
    let expected = ("Bash".to_owned(), digest_bytes(input.as_bytes()));
    assert_eq!(read(&document), Some(expected.clone()));

    let mut other = document;
    other["tool_input"]["command"] = json!("true");
    assert_ne!(read(&other).unwrap().1, expected.1);
}

#[test]
fn what_is_no_permission_question_asks_nothing() {
    let with = |member: &str, value: Value| {
        let mut document = recorded();
        document[member] = value;
        document
    };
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
    assert_eq!(asked(b""), None);
    assert_eq!(asked(b"{"), None);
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
fn the_settings_hold_one_hook_and_nothing_else() {
    let document = settings("'/a b/statecraft-cli' hook", 1860);
    let hook = json!({
        "type": "command", "command": "'/a b/statecraft-cli' hook", "timeout": 1860,
    });
    assert_eq!(
        document,
        json!({ "hooks": { "PermissionRequest": [{ "matcher": "*", "hooks": [hook] }] } })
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
