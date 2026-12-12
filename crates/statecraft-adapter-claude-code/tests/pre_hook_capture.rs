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
//! the unlisted one. Spec 148 adds a fifth case to the 2.1.345 capture, a
//! `Monitor` call whose input lacks a required member, which only the
//! 2.1.345 rule lists.

use serde_json::Value;
use statecraft_adapter::hook_class::{ErrorClass, ErrorLine, ResultKind, pre_hook_rejected};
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
    let mut expected = vec![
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
    // Spec 148 section 3.1: the 2.1.345 capture has a fifth case.
    if version == "2.1.345" {
        expected.push((
            "schema-invalid",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::InputInvalid),
            false,
            false,
        ));
    }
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
            // The case showing the shape: its class, its notes exactly as its
            // stream carries them (the 2.1.339 summary predates the member)
            // and, where the shape names one, its tool.
            let case = summary["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| {
                    let call = &c["calls"][0];
                    let stream = read(
                        rule.provider_version,
                        &format!("{}.jsonl", c["case"].as_str().unwrap()),
                    );
                    let calls = tool_calls(&read_jsonl(&stream).unwrap()).unwrap();
                    let notes = calls[0]
                        .seen
                        .as_ref()
                        .and_then(|s| s.result.as_ref())
                        .and_then(|r| r.notes.clone());
                    call["seen"]["result"]["errorClass"] == class
                        && notes.is_some_and(|n| {
                            n.iter().map(String::as_str).eq(shape.notes.iter().copied())
                        })
                        && shape.tool.is_none_or(|t| call["tool"] == t)
                })
                .unwrap_or_else(|| panic!("no captured case of {class} {:?}", shape.notes));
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

/// Spec 148 R-2, V-1: each rule names its own shapes. The 2.1.339, 2.1.340
/// and 2.1.341 rules keep the three; the 2.1.345 rule lists a fourth, the
/// `Monitor` call whose input lacks a required member, exactly as its
/// capture's `schema-invalid` case shows it.
#[test]
fn only_the_2_1_345_rule_lists_the_schema_invalid_shape() {
    for rule in &PRE_HOOK_RULES[..3] {
        assert_eq!(rule.shapes.len(), 3, "{}", rule.provider_version);
        assert!(
            rule.shapes.iter().all(|s| s.tool != Some("Monitor")),
            "{}",
            rule.provider_version
        );
    }
    let rule = &PRE_HOOK_RULES[3];
    assert_eq!(rule.provider_version, "2.1.345");
    assert_eq!(rule.shapes[..3], PRE_HOOK_RULES[2].shapes[..]);
    let shape = &rule.shapes[3];
    assert_eq!(shape.error_class, ErrorClass::InputInvalid);
    assert!(shape.offered);
    assert_eq!(shape.notes, ["remedy"]);
    assert_eq!(shape.tool, Some("Monitor"));
    assert_eq!(
        shape.line,
        ErrorLine::NamesToolThen(
            "InputValidationError: ",
            " failed due to the following issue"
        )
    );
}

/// Spec 148 V-1: the captured schema-invalid `Monitor` call is exempted on
/// 2.1.345 by the fourth shape, and refused on 2.1.341, on the other listed
/// versions and on an unnamed one, whose rules do not list that shape.
#[test]
fn the_schema_invalid_call_is_exempted_on_2_1_345_only() {
    let summary: Value = serde_json::from_str(&read("2.1.345", "pre-hook.json")).unwrap();
    let case = &summary["cases"][4];
    assert_eq!(case["case"], "schema-invalid");
    assert_eq!(case["hookRanFor"], serde_json::json!([]));
    assert_eq!(case["effect"], false);
    let events = read_jsonl(&read("2.1.345", "schema-invalid.jsonl")).unwrap();
    let calls = tool_calls(&events).unwrap();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.tool, "Monitor");
    let result = call.seen.as_ref().unwrap().result.as_ref().unwrap();
    assert_eq!(
        result.error_line.as_deref(),
        Some("InputValidationError: Monitor failed due to the following issue:")
    );
    assert_eq!(result.notes.as_deref(), Some(&["remedy".to_string()][..]));

    let (rule, shape) = pre_hook_rejected(&PRE_HOOK_RULES, Some("2.1.345"), call).unwrap();
    assert_eq!(rule.provider_version, "2.1.345");
    assert_eq!(shape, &rule.shapes[3]);
    for other in [
        Some("2.1.339"),
        Some("2.1.340"),
        Some("2.1.341"),
        Some("2.1.346"),
        None,
    ] {
        assert!(
            pre_hook_rejected(&PRE_HOOK_RULES, other, call).is_none(),
            "{other:?}"
        );
    }
}
