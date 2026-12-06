//! The committed `provider capture --pre-hook` measurement on Claude Code
//! 2.1.337 (spec 099 section 5, 2026-12-06), read back.
//!
//! Evidence for a later decision, and nothing more: nothing is declared from
//! it, and the gate comparison of spec 099 section 3.4 does not read it. This
//! test holds the summary to its own streams and hook logs, and pins what
//! they show, so a later change to how a call's result is read cannot
//! silently disagree with what was measured.

use serde_json::Value;
use statecraft_adapter::hook_class::{ErrorClass, ResultKind};
use statecraft_adapter_claude_code::execution::tool_calls;
use statecraft_adapter_claude_code::stream::read_jsonl;
use std::path::{Path, PathBuf};

const VERSION: &str = "2.1.337";

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/stream/captures/pre-hook/2.1.337")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap()
}

#[test]
fn the_pre_hook_capture_agrees_with_its_streams_and_hook_logs() {
    let summary: Value = serde_json::from_str(&read("pre-hook.json")).unwrap();
    assert_eq!(summary["kind"], "pre-hook");
    assert_eq!(summary["provider"]["version"], VERSION);
    let cases = summary["cases"].as_array().unwrap();
    let expected = [
        // case, hook ran, kind, class, a permission decision, effect
        (
            "unknown-tool",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::UnknownTool),
            false,
            false,
        ),
        (
            "invalid-input",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::InputInvalid),
            false,
            false,
        ),
        (
            "validation-blocked",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::Blocked),
            false,
            false,
        ),
        ("forged-error", true, ResultKind::Error, None, true, true),
    ];
    assert_eq!(cases.len(), expected.len());
    for (case, (name, ran, kind, class, decided, effect)) in cases.iter().zip(expected) {
        assert_eq!(case["case"], name);
        assert!(case["notMeasured"].is_null(), "{name}");
        assert_eq!(case["initVersion"], VERSION, "{name}");
        assert_eq!(case["effect"], effect, "{name}");

        // The stream, read again, names exactly the one asked-for call, and
        // what the adapter reads of it is what the summary recorded.
        let events = read_jsonl(&read(&format!("{name}.jsonl"))).unwrap();
        let calls = tool_calls(&events).unwrap();
        assert_eq!(calls.len(), 1, "{name}");
        let call = &calls[0];
        assert_eq!(call.tool, case["tool"].as_str().unwrap(), "{name}");
        assert_eq!(
            serde_json::to_value(&call.seen).unwrap(),
            case["calls"][0]["seen"],
            "{name}"
        );

        // The hook log names the call exactly when the hook ran for it.
        let log = read(&format!("{name}.hook.log"));
        assert_eq!(log.contains(&call.id), ran, "{name}: {log}");
        assert_eq!(case["calls"][0]["hookRan"], ran, "{name}");

        let seen = call.seen.as_ref().unwrap();
        assert!(!seen.subagent, "{name}");
        assert_eq!(seen.offered, Some(name != "unknown-tool"), "{name}");
        let result = seen.result.as_ref().unwrap();
        assert!(result.is_error, "{name}");
        assert_eq!(result.kind, kind, "{name}");
        assert_eq!(result.error_class, class, "{name}");
        assert_eq!(result.permission_decision, decided, "{name}");
    }

    // The control's own output carries the wrapper's text, but the result is
    // not the wrapper alone: the harness put its own first line before it.
    let forged = &cases[3]["calls"][0];
    assert_eq!(forged["seen"]["result"]["kind"], "error");
    let text = read("forged-error.jsonl");
    assert!(text.contains("Exit code 1\\n<tool_use_error>Error: No such tool available:"));
}
