//! The committed `provider capture --pre-hook` measurements on Claude Code
//! 2.1.337 (spec 099 section 5, 2026-12-06), 2.1.339 (spec 115), 2.1.340
//! (spec 136), 2.1.341 (spec 137) and 2.1.345 (spec 146), read back.
//!
//! This test holds each summary to its own streams and hook logs, and pins
//! what they show, so a later change to how a call's result is read cannot
//! silently disagree with what was measured. Spec 115 exempts the three
//! rejected calls on 2.1.339, spec 136 on 2.1.340, spec 137 on 2.1.341 and
//! spec 146 on 2.1.345: each of the adapter's rules is held to the capture
//! it names, and matches the rejected calls of that capture and nothing of
//! the unlisted one.

use serde_json::Value;
use statecraft_adapter::hook_class::{ErrorClass, ResultKind, pre_hook_rejected};
use statecraft_adapter_claude_code::capabilities::PRE_HOOK_RULES;
use statecraft_adapter_claude_code::execution::tool_calls;
use statecraft_adapter_claude_code::stream::read_jsonl;
use std::path::{Path, PathBuf};

const VERSIONS: [&str; 5] = ["2.1.337", "2.1.339", "2.1.340", "2.1.341", "2.1.345"];

fn dir(version: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/stream/captures/pre-hook")
        .join(version)
}

fn read(version: &str, name: &str) -> String {
    std::fs::read_to_string(dir(version).join(name)).unwrap()
}

#[test]
fn the_pre_hook_captures_agree_with_their_streams_and_hook_logs() {
    for version in VERSIONS {
        check(version);
    }
}

fn check(version: &str) {
    let read = |name: &str| read(version, name);
    let summary: Value = serde_json::from_str(&read("pre-hook.json")).unwrap();
    assert_eq!(summary["kind"], "pre-hook");
    assert_eq!(summary["provider"]["version"], version);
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
        assert_eq!(case["initVersion"], version, "{name}");
        assert_eq!(case["effect"], effect, "{name}");

        // The stream, read again, names exactly the one asked-for call, and
        // what the adapter reads of it is what the summary recorded.
        let events = read_jsonl(&read(&format!("{name}.jsonl"))).unwrap();
        let calls = tool_calls(&events).unwrap();
        assert_eq!(calls.len(), 1, "{name}");
        let call = &calls[0];
        assert_eq!(call.tool, case["tool"].as_str().unwrap(), "{name}");
        // A summary written since spec 115 (2.1.340 and later) carries the
        // members that spec added and is compared whole. The earlier two
        // were written before them: there the members are taken off and
        // held to the summary below.
        let mut seen = serde_json::to_value(&call.seen).unwrap();
        let recorded = &case["calls"][0]["seen"];
        if recorded.get("hookEvent").is_some() {
            assert_eq!(&seen, recorded, "{name}");
        }
        let added = seen.as_object_mut().unwrap();
        assert_eq!(
            added.remove("hookEvent"),
            Some(Value::Bool(false)),
            "{name}"
        );
        assert_eq!(added.remove("repeated"), Some(Value::Bool(false)), "{name}");
        let notes = seen["result"].as_object_mut().unwrap().remove("notes");
        if recorded.get("hookEvent").is_none() {
            assert_eq!(&seen, recorded, "{name}");
        }

        // The notes are the provider's own keys beside the result, as the
        // summary's structure lists them.
        let keys: Vec<String> = notes
            .and_then(|n| serde_json::from_value::<Vec<String>>(n).ok())
            .unwrap()
            .iter()
            .map(|n| n.split('=').next().unwrap().to_string())
            .collect();
        let mut listed: Vec<String> = case["calls"][0]["structure"]["metaKeys"]
            .as_array()
            .map(|k| k.iter().map(|k| k.as_str().unwrap().to_string()).collect())
            .unwrap_or_default();
        listed.retain(|k| k != "id");
        listed.sort();
        assert_eq!(keys, listed, "{name}");

        // Spec 115: the adapter's rule exempts exactly the rejected calls of
        // the listed version's capture, on the version the stream reports.
        let reported = case["initVersion"].as_str();
        let rule = pre_hook_rejected(&PRE_HOOK_RULES, reported, call);
        assert_eq!(
            rule.map(|(_, shape)| shape.error_class),
            if version == "2.1.337" { None } else { class },
            "{version} {name}"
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

/// Spec 115 section 3.1 rule 1: every version the adapter lists has a
/// committed pre-hook capture taken on it, and in it each listed shape's
/// call had no hook run and no effect.
#[test]
fn each_listed_version_rests_on_a_capture_showing_no_hook_and_no_effect() {
    assert_eq!(
        PRE_HOOK_RULES.map(|r| r.provider_version),
        ["2.1.339", "2.1.340", "2.1.341", "2.1.345"],
        "the owner's pin (spec 115 section 5) and the listings of specs 136, 137 and 146"
    );
    for rule in PRE_HOOK_RULES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rule.capture);
        let summary: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(summary["provider"]["version"], rule.provider_version);
        for shape in rule.shapes {
            let class = serde_json::to_value(shape.error_class).unwrap();
            let case = summary["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["calls"][0]["seen"]["result"]["errorClass"] == class)
                .unwrap_or_else(|| panic!("no captured case of {class}"));
            assert_eq!(case["initVersion"], rule.provider_version, "{class}");
            assert_eq!(case["calls"][0]["hookRan"], false, "{class}");
            assert_eq!(case["hookRanFor"], serde_json::json!([]), "{class}");
            assert_eq!(case["effect"], false, "{class}");
            assert_eq!(
                case["calls"][0]["seen"]["offered"], shape.offered,
                "{class}"
            );
        }
        assert!(
            !rule
                .shapes
                .iter()
                .any(|s| matches!(s.error_class, ErrorClass::NotStarted | ErrorClass::Other)),
            "never listed"
        );
    }
}
