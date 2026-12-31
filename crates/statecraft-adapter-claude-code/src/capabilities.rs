//! The five declared tokens, each against a measurement.
//!
//! Spec 004 section 3.10. Spec 004 section 3.2 closed the vocabulary at six
//! tokens and section 3.5 case 6 makes a manifest declaring a token the adapter
//! does not honor a qualification failure, so each declaration below names what
//! was measured and what the measurement did not establish.
//!
//! | Token | Declared | Measured basis |
//! |---|---|---|
//! | `turn-limit` | yes | `--max-turns 1` against a prompt needing three tool calls terminated `error_max_turns` / `max_turns`, `is_error: true`, exit 1. |
//! | `cost-report` | yes | `total_cost_usd` present and non-zero (`0.044009` on a one-turn session). Absence is `unknown`, never zero. |
//! | `hook-enforcement` | yes | `system` events `hook_started` and `hook_response`, the latter carrying the hook name, event, outcome and exit code. |
//! | `structured-refusals` | yes, through one mechanism only | A permission deny rule produced one structured `permission_denials` entry. Tool-set removal produced none: [`crate::denial`]. |
//! | `tool-allowlist` | yes, with a stated blind spot | The restriction is honored; what was applied is only partly observable: [`crate::denial`]. |
//! | `workspace-write` | **not declared** | Not measured. Spec 004 section 3.3 makes an undeclared token a refusal when required and a recorded degradation when preferred, which is the right answer for a claim nobody checked. |
//!
//! Declaring `workspace-write` later is an amendment with its own measurement,
//! and spec 004 section 4 puts it out of scope deliberately.

use crate::stream::SystemEvent;
use statecraft_adapter::capabilities::{AdapterCapabilities, ToolClasses};
use statecraft_adapter::capability::Capability;
use statecraft_adapter::manifest::Manifest;

/// This adapter's name. Not a harness name and not a binary name.
pub const ADAPTER_NAME: &str = "claude-code";

/// The provider version every provider measurement was taken against.
///
/// Section 3.8: the qualification binds to the **pair** of this adapter's build
/// and this provider version. A provider upgrade invalidates it even when this
/// crate is byte-identical.
pub const MEASURED_PROVIDER_VERSION: &str = "2.1.267";

/// The commands the constructed environment must carry for this adapter to run.
///
/// Spec 004 section 3.5.8: the posture declares every command the run will need,
/// and one the check suite invokes but the posture omits is refused at plan
/// time. `claude` is this adapter's own; `git` is what spec 003's prepared
/// workspace is made of.
pub const REQUIRES_COMMANDS: [&str; 2] = ["claude", "git"];

/// The five tokens this adapter declares.
///
/// `workspace-write` is absent on purpose. Adding it here without a measurement
/// would be the exact defect spec 004 section 3.5 case 6 exists to catch.
pub fn supported() -> Vec<Capability> {
    vec![
        Capability::TurnLimit,
        Capability::CostReport,
        Capability::HookEnforcement,
        Capability::StructuredRefusals,
        Capability::ToolAllowlist,
    ]
}

/// This adapter's manifest, as the seam reads it.
pub fn manifest() -> Manifest {
    Manifest {
        adapter: ADAPTER_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        supports: supported(),
        requires_commands: REQUIRES_COMMANDS.iter().map(|c| (*c).to_string()).collect(),
    }
}

/// The init field this provider reports its version in.
pub const VERSION_FIELD: &str = "claude_code_version";

/// This adapter's capability declaration (spec 047 section 3.1).
///
/// It states today's behaviour and changes none of it (section 4):
///
/// - `stream_witness` and `wire_sidecar`: spec 013's sidecar captures this
///   provider's API authority and the child is routed through the reserved
///   endpoint by [`crate::witness::child_variables`].
/// - `print_mode_hooks`: spec 002 section 3.32's startup hook and admission
///   gate run in a `--print` session, admitted live by spec 015.
/// - `per_run_config_dir`: spec 042 section 3.1's configuration directory.
/// - `settings_file_transport`: `--settings <path>` ([`crate::spawn`]).
/// - `version_field`: [`VERSION_FIELD`] on the init event.
/// - `tool_classes`: [`tool_classes`], measured (spec 089 section 3.4).
/// - `hook_failure`: [`hook_failure`], measured (spec 099 section 3.3): on
///   [`HOOK_FAILURE_MEASURED_VERSION`] the call proceeds in all three cases,
///   which is why the admission gate is registered to answer for the first
///   and third itself and the supervisor compares the calls with the gate
///   log for the second.
///
/// A struct literal, so a field left out does not compile.
pub fn declared() -> AdapterCapabilities {
    AdapterCapabilities {
        stream_witness: true,
        print_mode_hooks: true,
        wire_sidecar: true,
        per_run_config_dir: true,
        settings_file_transport: true,
        version_field: Some(VERSION_FIELD.to_string()),
        tool_classes: Some(tool_classes()),
        hook_failure: Some(hook_failure()),
    }
}

/// The provider version spec 099 section 3.3's capture was taken on: the
/// pinned one, so one version (the 2.1.337, 2.1.339, 2.1.340, 2.1.341 and
/// 2.1.345 captures stay as evidence). Moved to 2.1.340 by spec 136, to
/// 2.1.341 by spec 137, to 2.1.345 by spec 146 and to 2.1.358 by spec 208.
pub const HOOK_FAILURE_MEASURED_VERSION: &str = "2.1.358";

/// The committed capture, relative to this crate's directory.
pub const HOOK_FAILURE_CAPTURE: &str =
    "testdata/stream/captures/hook-failure/2.1.358/hook-failure.json";

/// What `provider capture --hook-failure` measured on
/// [`HOOK_FAILURE_MEASURED_VERSION`]: a `PreToolUse` gate hook that exits 1,
/// one ended at its 5-second timeout, and one whose program does not exist
/// each let the call run (the stream's `hook_no_verdict` warning names the
/// last two).
pub fn hook_failure() -> statecraft_adapter::capabilities::HookFailure {
    use statecraft_adapter::capabilities::{HookFailure, HookFailureAnswer};
    HookFailure {
        provider_version: HOOK_FAILURE_MEASURED_VERSION.to_string(),
        capture: HOOK_FAILURE_CAPTURE.to_string(),
        non_blocking_exit: HookFailureAnswer::Proceeds,
        timeout: HookFailureAnswer::Proceeds,
        not_started: HookFailureAnswer::Proceeds,
    }
}

/// The calls Claude Code rejects before its `PreToolUse` stage, on each
/// provider version a committed `provider capture --pre-hook` shows that the
/// hook did not run for them and their effect did not happen (spec 115
/// section 3.1). 2.1.339 (section 5, 2026-12-07), 2.1.340 (spec 136),
/// 2.1.341 (spec 137) and 2.1.345 (spec 146), whose captures show the same
/// three shapes; any other version exempts nothing. Each rule names its own
/// shapes (spec 148 section 3.2): 2.1.345's capture also shows a `Monitor`
/// call whose input lacks a required member, and only its rule lists it.
/// Spec 163 section 3.3 adds two more to 2.1.345's rule alone: an unknown
/// tool answered with a case hint, and an `Edit` refused for repeated text.
/// 2.1.358 (spec 208) lists the four shapes its own capture shows and no
/// other: not a blocked `Bash` call, which ran there, nor the `Monitor` one,
/// which it did not measure.
pub const PRE_HOOK_RULES: [statecraft_adapter::hook_class::PreHookRule; 5] = {
    use statecraft_adapter::hook_class::PreHookRule;
    [
        PreHookRule {
            provider_version: "2.1.339",
            capture: "testdata/stream/captures/pre-hook/2.1.339/pre-hook.json",
            shapes: PRE_HOOK_SHAPES,
        },
        PreHookRule {
            provider_version: "2.1.340",
            capture: "testdata/stream/captures/pre-hook/2.1.340/pre-hook.json",
            shapes: PRE_HOOK_SHAPES,
        },
        PreHookRule {
            provider_version: "2.1.341",
            capture: "testdata/stream/captures/pre-hook/2.1.341/pre-hook.json",
            shapes: PRE_HOOK_SHAPES,
        },
        PreHookRule {
            provider_version: "2.1.345",
            capture: "testdata/stream/captures/pre-hook/2.1.345/pre-hook.json",
            shapes: PRE_HOOK_SHAPES_2_1_345,
        },
        PreHookRule {
            provider_version: "2.1.358",
            capture: "testdata/stream/captures/pre-hook/2.1.358/pre-hook.json",
            shapes: PRE_HOOK_SHAPES_2_1_358,
        },
    ]
};

/// The 2.1.345 capture of 2026-12-19, which shows the `case-hint` and
/// `repeated-edit` shapes (spec 163 section 3.3). The rule's own capture,
/// of 2026-12-12, still shows its other four (spec 163 section 5).
pub const PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR: &str =
    "testdata/stream/captures/pre-hook/2.1.345-2026-12-19/pre-hook.json";

/// The three rejected shapes 2.1.339, 2.1.340 and 2.1.341 list: each
/// version's own capture is held to them by the adapter's tests.
const PRE_HOOK_SHAPES: &[statecraft_adapter::hook_class::PreHookShape] =
    &[UNKNOWN_TOOL_SHAPE, INPUT_INVALID_SHAPE, BLOCKED_SHAPE];

/// The shapes 2.1.345 lists: the three, and a `Monitor` call whose input
/// lacks a required member (spec 148 section 3.2), which its capture's
/// `schema-invalid` case shows with no hook run and no effect; and the
/// `case-hint` and `repeated-edit` cases' shapes (spec 163 section 3.3).
const PRE_HOOK_SHAPES_2_1_345: &[statecraft_adapter::hook_class::PreHookShape] = &[
    UNKNOWN_TOOL_SHAPE,
    INPUT_INVALID_SHAPE,
    BLOCKED_SHAPE,
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::InputInvalid,
        offered: true,
        notes: &["remedy"],
        tool: Some("Monitor"),
        line: statecraft_adapter::hook_class::ErrorLine::NamesToolThen(
            "InputValidationError: ",
            " failed due to the following issue",
        ),
        capture: None,
    },
    // Spec 163 section 3.3: a tool the session does not offer, answered with
    // a hint naming an offered tool equal to it ignoring ASCII case.
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::UnknownTool,
        offered: false,
        notes: &["call_ended=target_unavailable"],
        tool: None,
        line: statecraft_adapter::hook_class::ErrorLine::CaseHint,
        capture: Some(PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR),
    },
    // Spec 163 section 3.3: an `Edit` refused because the text to replace
    // occurs more than once.
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::EditRefused,
        offered: true,
        notes: &["file_refusal"],
        tool: Some("Edit"),
        line: statecraft_adapter::hook_class::ErrorLine::EditRefused,
        capture: Some(PRE_HOOK_CAPTURE_2_1_345_SUCCESSOR),
    },
];

/// The shapes 2.1.358 lists (spec 208 section 3.3), each shown by the rule's
/// own capture: an unknown tool, an input that does not parse, an unknown
/// tool answered with a case hint, and an `Edit` refused for repeated text.
const PRE_HOOK_SHAPES_2_1_358: &[statecraft_adapter::hook_class::PreHookShape] = &[
    UNKNOWN_TOOL_SHAPE,
    INPUT_INVALID_SHAPE,
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::UnknownTool,
        offered: false,
        notes: &["call_ended=target_unavailable"],
        tool: None,
        line: statecraft_adapter::hook_class::ErrorLine::CaseHint,
        capture: None,
    },
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::EditRefused,
        offered: true,
        notes: &["file_refusal"],
        tool: Some("Edit"),
        line: statecraft_adapter::hook_class::ErrorLine::EditRefused,
        capture: None,
    },
];

const UNKNOWN_TOOL_SHAPE: statecraft_adapter::hook_class::PreHookShape =
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::UnknownTool,
        offered: false,
        notes: &["call_ended=target_unavailable"],
        tool: None,
        line: statecraft_adapter::hook_class::ErrorLine::EndsWithTool(
            "Error: No such tool available: ",
        ),
        capture: None,
    };

const INPUT_INVALID_SHAPE: statecraft_adapter::hook_class::PreHookShape =
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::InputInvalid,
        offered: true,
        notes: &["input_invalid=true", "remedy"],
        tool: None,
        line: statecraft_adapter::hook_class::ErrorLine::NamesTool("InputValidationError: "),
        capture: None,
    };

const BLOCKED_SHAPE: statecraft_adapter::hook_class::PreHookShape =
    statecraft_adapter::hook_class::PreHookShape {
        error_class: statecraft_adapter::hook_class::ErrorClass::Blocked,
        offered: true,
        notes: &["remedy"],
        tool: Some("Bash"),
        line: statecraft_adapter::hook_class::ErrorLine::Begins("Blocked: "),
        capture: None,
    };

/// The provider version spec 089 section 3.4 measured the tool classes and
/// the restricted launch against.
pub const TOOL_CLASSES_MEASURED_VERSION: &str = "2.1.336";

/// The tools a call of which reads and changes nothing (spec 089 section
/// 3.4): what a session restricted to reading is given.
pub const READING_TOOLS: [&str; 3] = ["Read", "Glob", "Grep"];

/// The tools that write a file the call names, and nothing else.
pub const WRITING_TOOLS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// Every other built-in tool the unrestricted init event listed at
/// [`TOOL_CLASSES_MEASURED_VERSION`]. A tool in none of the three lists, a
/// configured tool server's included, is executing all the same.
pub const EXECUTING_TOOLS: [&str; 21] = [
    "Bash",
    "Task",
    "Skill",
    "Monitor",
    "LSP",
    "WebSearch",
    "ToolSearch",
    "CronCreate",
    "CronDelete",
    "CronList",
    "DesignSync",
    "EnterWorktree",
    "ExitWorktree",
    "ListAgents",
    "McpTaskCheck",
    "PushNotification",
    "RemoteTrigger",
    "ReportFindings",
    "ScheduleWakeup",
    "SendMessage",
    "TaskStop",
];

/// This adapter's tool classes, as spec 089 section 3.4 measured them.
pub fn tool_classes() -> ToolClasses {
    let list = |tools: &[&str]| tools.iter().map(|t| (*t).to_string()).collect();
    ToolClasses {
        reading: list(&READING_TOOLS),
        writing: list(&WRITING_TOOLS),
        executing: list(&EXECUTING_TOOLS),
    }
}

/// What the init event lets this adapter report as **applied**.
///
/// Spec 004 section 3.3 wants the init event to carry what was actually applied
/// beside what was requested, and section 3.5.6 makes a declared-but-unapplied
/// token a qualification failure. Section 3.12 measured that for this
/// provider the init event witnesses **one** of the five directly: the tool set,
/// and only when the restriction was expressed as removal.
///
/// So the honest answer is neither "everything granted" nor "only what init
/// proves". It is: everything this adapter put into effect in the invocation,
/// minus anything the init event positively contradicts. Concretely, the init
/// event can contradict exactly one thing, which is a tool that should have been
/// removed and is still present, and [`crate::denial`] is where that is read.
///
/// `hook-enforcement` is witnessed when a hook event was seen, which on the
/// recorded streams happens **before** init: the provider fires
/// `SessionStart` hooks first. That ordering is why `saw_hook` is a parameter
/// rather than something this function could look up.
pub fn applied(granted: &[Capability], init: &SystemEvent, saw_hook: bool) -> Vec<Capability> {
    debug_assert!(init.is_init(), "applied() reads the init event");
    let mut out: Vec<Capability> = granted.to_vec();
    // A granted `hook-enforcement` with no hook event seen by init time is not
    // yet witnessed, and the stream may still witness it later. Reporting it as
    // applied here would be a claim the init event did not make.
    if !saw_hook {
        out.retain(|c| *c != Capability::HookEnforcement);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init(tools: &[&str]) -> SystemEvent {
        serde_json::from_value(serde_json::json!({
            "subtype": "init",
            "claude_code_version": MEASURED_PROVIDER_VERSION,
            "tools": tools,
            "apiKeySource": "none",
        }))
        .unwrap()
    }

    #[test]
    fn workspace_write_is_not_declared_because_nobody_measured_it() {
        assert!(!supported().contains(&Capability::WorkspaceWrite));
        assert_eq!(supported().len(), 5);
    }

    #[test]
    fn every_declared_token_is_in_the_seams_closed_vocabulary() {
        for token in supported() {
            assert!(Capability::all().contains(&token));
        }
    }

    #[test]
    fn hook_enforcement_is_not_reported_applied_until_a_hook_event_is_seen() {
        let granted = vec![Capability::HookEnforcement, Capability::TurnLimit];
        let before = applied(&granted, &init(&["Bash"]), false);
        assert_eq!(before, [Capability::TurnLimit]);
        let after = applied(&granted, &init(&["Bash"]), true);
        assert_eq!(after, granted);
    }

    // Spec 047 R-1: the declaration sets every field, so it registers when
    // supplied as data, and every field it declares is today's behaviour.
    #[test]
    fn the_declaration_sets_every_field_and_registers() {
        use statecraft_adapter::capabilities::{Field, register};
        let value = serde_json::to_value(declared()).unwrap();
        assert_eq!(register(&value), Ok(declared()));
        assert!(Field::ALL.iter().all(|f| declared().declares(*f)));
    }

    /// Spec 099 section 3.3: the declared answers are the committed
    /// capture's, for the version it was taken on.
    #[test]
    fn hook_failure_is_the_committed_capture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(HOOK_FAILURE_CAPTURE);
        let capture: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(capture["kind"], "hook-failure");
        assert_eq!(
            capture["provider"]["version"],
            HOOK_FAILURE_MEASURED_VERSION
        );
        let declared = serde_json::to_value(hook_failure()).unwrap();
        for member in [
            "providerVersion",
            "nonBlockingExit",
            "timeout",
            "notStarted",
        ] {
            assert_eq!(declared[member], capture["declaration"][member], "{member}");
        }
        for case in capture["cases"].as_array().unwrap() {
            assert!(case["notMeasured"].is_null(), "{case}");
            assert_eq!(case["initVersion"], HOOK_FAILURE_MEASURED_VERSION, "{case}");
        }
    }

    /// Spec 089 section 3.4: the three measured lists, exactly, and the
    /// declaration registers when supplied as data with them.
    #[test]
    fn tool_classes_are_the_measured_lists() {
        use statecraft_adapter::capabilities::{Field, ToolClass, register};
        let classes = declared().tool_classes.expect("declared");
        assert_eq!(classes.reading, ["Read", "Glob", "Grep"]);
        assert_eq!(classes.writing, ["Edit", "Write", "NotebookEdit"]);
        assert_eq!(classes.executing.len(), 21);
        assert!(classes.executing.iter().any(|t| t == "Bash"));
        assert!(declared().declares(Field::ToolClasses));
        let value = serde_json::to_value(declared()).unwrap();
        assert_eq!(
            value["toolClasses"]["reading"],
            serde_json::json!(READING_TOOLS)
        );
        assert_eq!(register(&value), Ok(declared()));
        // I-1: a tool the declaration does not name, a configured tool
        // server's for one, is executing.
        assert_eq!(classes.class_of("mcp__server__tool"), ToolClass::Executing);
        assert_eq!(classes.class_of("LSP"), ToolClass::Executing);
        assert_eq!(classes.class_of("Grep"), ToolClass::Reading);
    }

    #[test]
    fn the_manifest_declares_the_commands_the_posture_needs() {
        let m = manifest();
        assert!(m.requires_commands.contains(&"claude".to_string()));
        assert_eq!(m.adapter, ADAPTER_NAME);
    }
}
