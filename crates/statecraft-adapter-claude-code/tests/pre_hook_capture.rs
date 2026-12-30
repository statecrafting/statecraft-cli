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
//! 2.1.345 rule lists. Spec 163 adds the 2.1.345 capture of 2026-12-19, in
//! its own directory beside the 2026-12-12 one, with two more cases: a call
//! to `bash` answered with a case hint, and an `Edit` refused for repeated
//! text, which the 2.1.345 rule lists, each resting on that capture. Spec 208
//! adds the 2.1.358 capture, whose rule lists the four shapes it shows.

use serde_json::Value;
use statecraft_adapter::hook_class::{ErrorClass, ErrorLine, ResultKind, pre_hook_rejected};
use statecraft_adapter_claude_code::capabilities::{
    PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR, PRE_HOOK_RULES,
};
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
/// call had no hook run and no effect. Each shape is held to the capture
/// that shows it, the rule's own or the one it names (spec 163 section 5).
#[test]
fn each_listed_version_rests_on_a_capture_showing_no_hook_and_no_effect() {
    assert_eq!(
        PRE_HOOK_RULES.map(|r| r.provider_version),
        ["2.1.339", "2.1.340", "2.1.341", "2.1.345", "2.1.358"],
        "the owner's pin (spec 115 section 5) and the listings of specs 136, 137, 146 and 208"
    );
    for rule in &PRE_HOOK_RULES {
        for shape in rule.shapes {
            let capture = shape.capture_in(rule);
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(capture);
            let directory = path.parent().unwrap();
            let summary: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(summary["provider"]["version"], rule.provider_version);
            let class = serde_json::to_value(shape.error_class).unwrap();
            // The case showing the shape: the one whose asked-for call, read
            // again from its stream, the rule matches with exactly this shape.
            let (case, call) = summary["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|c| {
                    let name = c["case"].as_str().unwrap();
                    let stream =
                        std::fs::read_to_string(directory.join(format!("{name}.jsonl"))).unwrap();
                    let calls = tool_calls(&read_jsonl(&stream).unwrap()).unwrap();
                    let at = calls.iter().position(|call| call.tool == c["tool"])?;
                    let matched = rule.matches(Some(rule.provider_version), &calls[at]);
                    (matched == Some(shape)).then_some((c, at))
                })
                .unwrap_or_else(|| panic!("{capture}: no captured case of {class} {shape:?}"));
            let recorded = &case["calls"][call];
            assert_eq!(case["initVersion"], rule.provider_version, "{class}");
            assert_eq!(recorded["hookRan"], false, "{class}");
            let hook_ran_for = case["hookRanFor"].as_array().unwrap();
            assert!(
                !hook_ran_for.contains(&recorded["id"]),
                "{class}: {hook_ran_for:?}"
            );
            assert_eq!(case["effect"], false, "{class}");
            assert_eq!(recorded["seen"]["offered"], shape.offered, "{class}");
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
/// capture's `schema-invalid` case shows it. No later rule lists it (spec
/// 208 section 3.3).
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

/// The directory of the 2.1.345 capture of 2026-12-19 (spec 163).
const SUCCESSOR: &str = "2.1.345-2026-12-19";

/// Spec 163 V-1: the 2.1.345 capture of 2026-12-19 is read back against its
/// streams and hook logs, with seven cases. It is held to what it measured,
/// including the two earlier cases whose calls ran through the hook on that
/// day (spec 163 section 5): the asked-for call's hook run, its result and
/// the case's effect.
#[test]
fn the_2_1_345_successor_capture_agrees_with_its_streams_and_hook_logs() {
    let read = |name: &str| read(SUCCESSOR, name);
    let summary: Value = serde_json::from_str(&read("pre-hook.json")).unwrap();
    assert_eq!(summary["kind"], "pre-hook");
    assert_eq!(summary["captured"], "2026-12-19");
    assert_eq!(summary["provider"]["version"], "2.1.345");
    assert_eq!(
        Path::new(PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR),
        Path::new("testdata/stream/captures/pre-hook")
            .join(SUCCESSOR)
            .join("pre-hook.json")
    );
    // case, the asked-for call's hook ran, kind, class, effect
    let expected = [
        (
            "unknown-tool",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::UnknownTool),
            false,
        ),
        (
            "invalid-input",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::InputInvalid),
            false,
        ),
        ("validation-blocked", true, ResultKind::Output, None, true),
        ("forged-error", true, ResultKind::Error, None, true),
        ("schema-invalid", true, ResultKind::Output, None, false),
        (
            "case-hint",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::UnknownTool),
            false,
        ),
        (
            "repeated-edit",
            false,
            ResultKind::ProviderError,
            Some(ErrorClass::EditRefused),
            false,
        ),
    ];
    let cases = summary["cases"].as_array().unwrap();
    assert_eq!(cases.len(), expected.len());
    for (case, (name, ran, kind, class, effect)) in cases.iter().zip(expected) {
        assert_eq!(case["case"], name);
        assert!(case["notMeasured"].is_null(), "{name}");
        assert_eq!(case["initVersion"], "2.1.345", "{name}");
        assert_eq!(case["effect"], effect, "{name}");

        // Every call the stream names reads again as the summary recorded
        // it, and the hook log names exactly the calls the hook ran for.
        let calls = tool_calls(&read_jsonl(&read(&format!("{name}.jsonl"))).unwrap()).unwrap();
        let recorded = case["calls"].as_array().unwrap();
        assert_eq!(calls.len(), recorded.len(), "{name}");
        let log = read(&format!("{name}.hook.log"));
        for (call, recorded) in calls.iter().zip(recorded) {
            assert_eq!(recorded["id"], call.id.as_str(), "{name}");
            assert_eq!(recorded["tool"], call.tool.as_str(), "{name}");
            assert_eq!(
                serde_json::to_value(&call.seen).unwrap(),
                recorded["seen"],
                "{name}"
            );
            assert_eq!(recorded["hookRan"], log.contains(&call.id), "{name}: {log}");
        }

        // The asked-for call: the last one, of the case's tool.
        let call = calls.last().unwrap();
        assert_eq!(call.tool, case["tool"].as_str().unwrap(), "{name}");
        assert_eq!(log.contains(&call.id), ran, "{name}: {log}");
        let seen = call.seen.as_ref().unwrap();
        assert!(!seen.subagent, "{name}");
        let result = seen.result.as_ref().unwrap();
        assert_eq!(result.kind, kind, "{name}");
        assert_eq!(result.error_class, class, "{name}");
    }

    // Spec 163 section 3.1: the case-hint call is one call to `bash`, which
    // the session did not offer, answered with the hint naming `Bash`.
    let hint = &cases[5];
    assert_eq!(hint["tool"], "bash");
    assert_eq!(hint["calls"].as_array().unwrap().len(), 1);
    assert_eq!(hint["calls"][0]["seen"]["offered"], false);
    assert_eq!(
        hint["calls"][0]["seen"]["result"]["errorLine"],
        "Error: No such tool available: bash. Tool names are case-sensitive: call Bash instead."
    );
    assert_eq!(
        hint["calls"][0]["seen"]["result"]["notes"],
        serde_json::json!(["call_ended=target_unavailable"])
    );

    // Spec 163 section 3.1: one Read the hook ran for, then one Edit it did
    // not, and the file's bytes unchanged.
    let edit = &cases[6];
    let tools: Vec<&str> = edit["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["tool"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["Read", "Edit"]);
    assert_eq!(edit["calls"][0]["hookRan"], true);
    assert_eq!(edit["calls"][1]["hookRan"], false);
    assert_eq!(edit["fileUnchanged"], true);
    assert_eq!(edit["marker"], "g.txt");
    assert_eq!(edit["calls"][1]["seen"]["offered"], true);
    assert_eq!(
        edit["calls"][1]["seen"]["result"]["notes"],
        serde_json::json!(["file_refusal"])
    );
    assert!(
        edit["calls"][1]["seen"]["result"]["errorLine"]
            .as_str()
            .unwrap()
            .starts_with("Found 2 matches of the string to replace, but replace_all is false.")
    );
}

/// Spec 163 R-3: only the 2.1.345 rule lists the case-hint and edit-refused
/// shapes, each naming the 2026-12-19 capture; the 2.1.339, 2.1.340 and
/// 2.1.341 rules are unchanged, and 2.1.345's earlier four rest on its own.
/// The 2.1.358 rule, which lists both on its own capture (spec 208), has its
/// own test below.
#[test]
fn only_the_2_1_345_rule_lists_the_case_hint_and_edit_refused_shapes() {
    for rule in &PRE_HOOK_RULES[..3] {
        assert_eq!(rule.shapes.len(), 3, "{}", rule.provider_version);
        assert!(
            rule.shapes.iter().all(|s| s.capture.is_none()
                && s.line != ErrorLine::CaseHint
                && s.error_class != ErrorClass::EditRefused),
            "{}",
            rule.provider_version
        );
    }
    let rule = &PRE_HOOK_RULES[3];
    assert_eq!(rule.shapes.len(), 6);
    assert!(rule.shapes[..4].iter().all(|s| s.capture.is_none()));
    let hint = &rule.shapes[4];
    assert_eq!(hint.error_class, ErrorClass::UnknownTool);
    assert!(!hint.offered);
    assert_eq!(hint.notes, ["call_ended=target_unavailable"]);
    assert_eq!(hint.tool, None);
    assert_eq!(hint.line, ErrorLine::CaseHint);
    let edit = &rule.shapes[5];
    assert_eq!(edit.error_class, ErrorClass::EditRefused);
    assert!(edit.offered);
    assert_eq!(edit.notes, ["file_refusal"]);
    assert_eq!(edit.tool, Some("Edit"));
    assert_eq!(edit.line, ErrorLine::EditRefused);
    for shape in [hint, edit] {
        assert_eq!(shape.capture, Some(PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR));
        assert_eq!(shape.capture_in(rule), PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR);
    }
}

/// Spec 163 V-1: the captured case-hint call and refused `Edit` are exempted
/// on 2.1.345 by the new shapes, naming the 2026-12-19 capture, and refused
/// on every earlier version, an unlisted later one and an unnamed one. The
/// calls that capture
/// shows running through the hook are exempted by nothing.
#[test]
fn the_case_hint_and_refused_edit_calls_are_exempted_on_2_1_345_only() {
    for (name, at) in [("case-hint", 4), ("repeated-edit", 5)] {
        let calls =
            tool_calls(&read_jsonl(&read(SUCCESSOR, &format!("{name}.jsonl"))).unwrap()).unwrap();
        let call = calls.last().unwrap();
        let (rule, shape) = pre_hook_rejected(&PRE_HOOK_RULES, Some("2.1.345"), call)
            .unwrap_or_else(|| panic!("{name}: {call:?}"));
        assert_eq!(rule.provider_version, "2.1.345");
        assert_eq!(shape, &rule.shapes[at], "{name}");
        assert_eq!(
            shape.capture_in(rule),
            PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR,
            "{name}"
        );
        for other in [
            Some("2.1.339"),
            Some("2.1.340"),
            Some("2.1.341"),
            Some("2.1.346"),
            None,
        ] {
            assert!(
                pre_hook_rejected(&PRE_HOOK_RULES, other, call).is_none(),
                "{name} on {other:?}"
            );
        }
        // The Read before the Edit ran through the hook and is no rejection.
        if name == "repeated-edit" {
            assert!(pre_hook_rejected(&PRE_HOOK_RULES, Some("2.1.345"), &calls[0]).is_none());
        }
    }
    for name in ["validation-blocked", "forged-error", "schema-invalid"] {
        let calls =
            tool_calls(&read_jsonl(&read(SUCCESSOR, &format!("{name}.jsonl"))).unwrap()).unwrap();
        for call in &calls {
            assert!(
                pre_hook_rejected(&PRE_HOOK_RULES, Some("2.1.345"), call).is_none(),
                "{name}: {call:?}"
            );
        }
    }
}

/// Spec 208 R-3, V-1: the 2.1.358 capture is read back against its streams
/// and hook logs, with seven cases, one of them not measured, and its rule
/// matches exactly the calls it shows rejected: the hook did not run for
/// them and they had no effect.
#[test]
fn the_2_1_358_capture_agrees_with_its_streams_and_its_rule() {
    const VERSION: &str = "2.1.358";
    let read = |name: &str| read(VERSION, name);
    let summary: Value = serde_json::from_str(&read("pre-hook.json")).unwrap();
    assert_eq!(summary["kind"], "pre-hook");
    assert_eq!(summary["provider"]["version"], VERSION);
    // case, why it is not measured, the last call's tool, whether its hook
    // ran, its error class, the case's effect, the shape of the rule
    let expected = [
        (
            "unknown-tool",
            None,
            "statecraft_absent_tool",
            false,
            Some(ErrorClass::UnknownTool),
            false,
            Some(0),
        ),
        (
            "invalid-input",
            None,
            "Bash",
            false,
            Some(ErrorClass::InputInvalid),
            false,
            Some(1),
        ),
        ("validation-blocked", None, "Bash", true, None, true, None),
        ("forged-error", None, "Bash", true, None, true, None),
        (
            "schema-invalid",
            Some("call-not-made"),
            "ToolSearch",
            true,
            None,
            false,
            None,
        ),
        (
            "case-hint",
            None,
            "bash",
            false,
            Some(ErrorClass::UnknownTool),
            false,
            Some(2),
        ),
        (
            "repeated-edit",
            None,
            "Edit",
            false,
            Some(ErrorClass::EditRefused),
            false,
            Some(3),
        ),
    ];
    let rule = PRE_HOOK_RULES.last().unwrap();
    assert_eq!(rule.provider_version, VERSION);
    assert_eq!(rule.shapes.len(), 4);
    assert!(rule.shapes.iter().all(|s| s.capture.is_none()));
    let cases = summary["cases"].as_array().unwrap();
    assert_eq!(cases.len(), expected.len());
    for (case, (name, missing, tool, ran, class, effect, shape)) in cases.iter().zip(expected) {
        assert_eq!(case["case"], name);
        assert_eq!(case["notMeasured"].as_str(), missing, "{name}");
        assert_eq!(case["initVersion"], VERSION, "{name}");
        assert_eq!(case["effect"], effect, "{name}");
        let calls = tool_calls(&read_jsonl(&read(&format!("{name}.jsonl"))).unwrap()).unwrap();
        let recorded = case["calls"].as_array().unwrap();
        assert_eq!(calls.len(), recorded.len(), "{name}");
        let log = read(&format!("{name}.hook.log"));
        for (call, recorded) in calls.iter().zip(recorded) {
            assert_eq!(recorded["id"], call.id.as_str(), "{name}");
            assert_eq!(recorded["tool"], call.tool.as_str(), "{name}");
            // The redacted stream names only the case's own tool among the
            // tools offered (spec 148 section 5), so whether another was
            // offered, here the unmeasured case's `ToolSearch`, does not
            // read back from it.
            let mut again = serde_json::to_value(&call.seen).unwrap();
            if missing.is_some() {
                again["offered"] = recorded["seen"]["offered"].clone();
            }
            assert_eq!(again, recorded["seen"], "{name}");
            assert_eq!(recorded["hookRan"], log.contains(&call.id), "{name}: {log}");
        }
        let (call, before) = calls.split_last().unwrap();
        assert_eq!(call.tool, tool, "{name}");
        assert_eq!(log.contains(&call.id), ran, "{name}: {log}");
        let result = call.seen.as_ref().unwrap().result.as_ref().unwrap();
        assert_eq!(result.error_class, class, "{name}");
        assert_eq!(
            pre_hook_rejected(&PRE_HOOK_RULES, Some(VERSION), call).map(|(_, s)| s),
            shape.map(|at: usize| &rule.shapes[at]),
            "{name}"
        );
        // A call the hook ran for is no rejection on any version.
        for call in before.iter().chain((ran).then_some(call)) {
            for rule in &PRE_HOOK_RULES {
                assert!(
                    pre_hook_rejected(&PRE_HOOK_RULES, Some(rule.provider_version), call).is_none(),
                    "{name} on {}",
                    rule.provider_version
                );
            }
        }
    }
    assert_eq!(cases[6]["fileUnchanged"], true);

    // What 2.1.345 rejected and 2.1.358 was not shown to reject is not
    // exempted on 2.1.358.
    for name in ["validation-blocked", "schema-invalid"] {
        let stream = self::read("2.1.345", &format!("{name}.jsonl"));
        let calls = tool_calls(&read_jsonl(&stream).unwrap()).unwrap();
        assert!(
            pre_hook_rejected(&PRE_HOOK_RULES, Some("2.1.345"), &calls[0]).is_some(),
            "{name}"
        );
        assert!(
            pre_hook_rejected(&PRE_HOOK_RULES, Some(VERSION), &calls[0]).is_none(),
            "{name}"
        );
    }
}
