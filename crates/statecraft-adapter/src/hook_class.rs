//! Every hook event the product delivers or reads, in one closed table, with
//! the class that decides what its failure does (spec 099 sections 3.1 and
//! 3.2).
//!
//! A **gate** decides whether an operation proceeds, and refuses it on every
//! failure: a non-zero exit it did not write as its answer, the provider
//! ending it at a timeout, an input or decision it cannot read or parse, a
//! program it needs that is absent. An **observation** decides nothing and
//! records what happened; its operation proceeds, and the supervisor records a
//! lost observation as evidence. An **advisory** event reports to the session
//! and never blocks.
//!
//! The table is shared: the harness checks its adopted hooks against it, the
//! launcher checks the hooks it registers for an attempt against it, and the
//! launch reads the events of the provider stream it decides on by it. An
//! event the table does not name is a [`HookClass::Gate`] (section 5,
//! 2026-12-04): a new event starts closed and is opened by the change that
//! names it.

use serde::{Deserialize, Serialize};

/// What a hook's failure does (spec 099 section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookClass {
    /// Decides whether an operation proceeds; every failure refuses it.
    Gate,
    /// Records what happened; its failure lets the operation proceed and is
    /// recorded as a lost observation.
    Observation,
    /// Reports to the session, including that its check could not run, and
    /// never blocks.
    Advisory,
}

impl HookClass {
    /// The class as the table and a record spell it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            HookClass::Gate => "gate",
            HookClass::Observation => "observation",
            HookClass::Advisory => "advisory",
        }
    }

    /// Whether a failure of a hook of this class withholds its operation.
    #[must_use]
    pub fn refuses_on_failure(self) -> bool {
        self == HookClass::Gate
    }
}

/// Who writes a hook into a session's configuration, or reads its event from
/// the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The global harness's adopted event behaviors (spec 008 section 3.23).
    Harness,
    /// The hooks the launcher registers for one run attempt, and the events
    /// of them the launch reads back from the attempt's stream (spec 015).
    Attempt,
}

/// One row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassedEvent {
    /// Who writes or reads it.
    pub source: Source,
    /// The provider's hook event.
    pub event: &'static str,
    /// Its class.
    pub class: HookClass,
    /// Why, in one line, naming the spec that settles it.
    pub why: &'static str,
}

/// Every hook event the product delivers to a session or reads from one
/// (spec 099 section 3.1), and nothing else.
pub const TABLE: [ClassedEvent; 6] = [
    ClassedEvent {
        source: Source::Harness,
        event: "SessionStart",
        class: HookClass::Advisory,
        why: "reports the project's state to the session (spec 008 section 3.23)",
    },
    ClassedEvent {
        source: Source::Harness,
        event: "PostToolUse",
        class: HookClass::Advisory,
        why: "reports a check after an edit and never withholds it (spec 008 section 3.23)",
    },
    ClassedEvent {
        source: Source::Harness,
        event: "PreToolUse",
        class: HookClass::Gate,
        why: "the push gate and the pull-request gate (spec 008 section 3.23, contract 6)",
    },
    ClassedEvent {
        source: Source::Harness,
        event: "Stop",
        class: HookClass::Advisory,
        why: "the advisory Stop policy of 2026-09-21 (spec 008 section 3.23)",
    },
    ClassedEvent {
        source: Source::Attempt,
        event: "SessionStart",
        class: HookClass::Gate,
        why: "the startup decision, which fails closed (spec 015 rule 26, spec 092)",
    },
    ClassedEvent {
        source: Source::Attempt,
        event: "PreToolUse",
        class: HookClass::Gate,
        why: "the admission gate on every tool call (spec 015 rule 26, spec 080)",
    },
];

/// The class of a hook event, by who writes or reads it. An event the table
/// does not name is a gate.
#[must_use]
pub fn class_of(source: Source, event: &str) -> HookClass {
    class_in(&TABLE, source, event)
}

/// [`class_of`] over a given table.
#[must_use]
pub fn class_in(table: &[ClassedEvent], source: Source, event: &str) -> HookClass {
    table
        .iter()
        .find(|row| row.source == source && row.event == event)
        .map_or(HookClass::Gate, |row| row.class)
}

/// Whether the table names an event for a source.
#[must_use]
pub fn named(source: Source, event: &str) -> bool {
    TABLE
        .iter()
        .any(|row| row.source == source && row.event == event)
}

/// The exit code a gate answers "withheld" with: the blocking code of the
/// provider's tool-call hook, which every gate this product writes uses.
pub const BLOCKING_EXIT: i32 = 2;

/// The command a hook of `class` is registered with, around the command that
/// starts it (spec 099 sections 3.2 and 3.3).
///
/// A gate's failure that the provider's shell can see, its program not
/// starting (126, 127) or a non-zero exit other than its answer, becomes the
/// blocking code, whatever the provider does with a failed hook. An
/// observation's or an advisory's failure becomes a success, so its operation
/// proceeds whatever the provider does: the supervisor, not the provider,
/// records that the observation was lost.
#[must_use]
pub fn registered_command(class: HookClass, command: &str) -> String {
    match class {
        HookClass::Gate => format!("{command} || exit {BLOCKING_EXIT}"),
        HookClass::Observation | HookClass::Advisory => format!("{command} || exit 0"),
    }
}

/// One tool call the provider stream names, by the identity every later
/// event about it carries (spec 099 section 3.4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    /// The tool call identity.
    pub id: String,
    /// The tool it calls.
    pub tool: String,
    /// What the stream shows about the call besides its request, where the
    /// adapter read it (spec 099 section 5, 2026-12-06). Evidence only: the
    /// comparison of section 3.4 never reads it, so nothing here exempts a
    /// call from needing a verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<CallSeen>,
}

/// What the provider stream shows about one call besides its request.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallSeen {
    /// The first tool result the stream carries for the call's identity, or
    /// `None` when it carries none.
    pub result: Option<CallResult>,
    /// Whether the event that requested the call names a parent tool call,
    /// which is how the provider marks a subagent's call.
    pub subagent: bool,
    /// Whether the session's init event offered the tool, or `None` when the
    /// stream carried no init event with a tool list.
    pub offered: Option<bool>,
    /// Whether a `system` event of the stream names the call's identity
    /// (spec 115 section 3.4), or `None` where the adapter did not read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_event: Option<bool>,
    /// Whether the stream requests the call's identity, or answers it, more
    /// than once (spec 115 section 3.4), or `None` where not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeated: Option<bool>,
    /// Where the result's error line is a [`case_hint`] line, whether the
    /// session's init event offered the tool it names (spec 163 section
    /// 3.3); `None` otherwise, or where the stream carried no tool list.
    /// Read by the case-hint shape alone and never written: the record of
    /// spec 115 section 3.2 is unchanged (spec 163 section 3.4).
    #[serde(skip)]
    pub hint_offered: Option<bool>,
}

/// One tool result, as far as its shape says what it is. Never its content:
/// a result carries what the tool read or printed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallResult {
    /// The result's error flag.
    pub is_error: bool,
    /// What kind of result it is, as far as its shape says.
    pub kind: ResultKind,
    /// For [`ResultKind::ProviderError`], which of the provider's own errors
    /// it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_class: Option<ErrorClass>,
    /// For [`ResultKind::ProviderError`], the first line of the error as
    /// [`error_line`] leaves it: capped, with paths and token-like words
    /// replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_line: Option<String>,
    /// The shape of the provider's structured detail beside the result.
    pub detail: DetailShape,
    /// Whether the provider recorded a permission decision for the call.
    pub permission_decision: bool,
    /// The provider's own notes beside the result, as [`note`] writes each,
    /// sorted (spec 115 section 3.1 rule 5), or `None` where not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}

/// The longest key, and the longest word value, a note keeps.
pub const NOTE_WORD_CHARS: usize = 32;

/// One of the provider's notes beside a result, as a record may carry it
/// (spec 115 section 3.1 rule 5): its key, and `key=value` when the value is
/// a boolean or a word of lowercase letters and underscores of at most
/// [`NOTE_WORD_CHARS`]; a key of any other form is `other`. Never a string
/// the provider copied from the call.
#[must_use]
pub fn note(key: &str, value: &serde_json::Value) -> String {
    let word = |s: &str| {
        !s.is_empty()
            && s.len() <= NOTE_WORD_CHARS
            && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    };
    if !word(key) {
        return "other".to_string();
    }
    match value {
        serde_json::Value::Bool(b) => format!("{key}={b}"),
        serde_json::Value::String(s) if word(s) => format!("{key}={s}"),
        _ => key.to_string(),
    }
}

/// One kind of call a provider rejects before its `PreToolUse` stage, as a
/// committed capture shows it (spec 115 section 3.1 rule 5). Every column
/// must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreHookShape {
    /// The error class of the provider's wrapper.
    pub error_class: ErrorClass,
    /// Whether the session's init event offered the tool.
    pub offered: bool,
    /// The provider's notes beside the result, exactly, sorted.
    pub notes: &'static [&'static str],
    /// The only tool the shape holds for, or `None` for any.
    pub tool: Option<&'static str>,
    /// What the redacted error line must be.
    pub line: ErrorLine,
    /// The committed capture that shows the shape, relative to the adapter
    /// crate's directory, where it is not the rule's own (spec 163 section
    /// 5): `None` for the rule's capture.
    pub capture: Option<&'static str>,
}

impl PreHookShape {
    /// The committed capture that shows this shape under `rule`.
    #[must_use]
    pub fn capture_in(&self, rule: &PreHookRule) -> &'static str {
        self.capture.unwrap_or(rule.capture)
    }
}

/// What a [`PreHookShape`]'s error line must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorLine {
    /// Exactly these words and then the call's tool name.
    EndsWithTool(&'static str),
    /// These words, the call's tool name, and a space.
    NamesTool(&'static str),
    /// The first words, the call's tool name, and then the second words, at
    /// the line's start (spec 148 section 3.2).
    NamesToolThen(&'static str, &'static str),
    /// It begins with these words.
    Begins(&'static str),
    /// Exactly an unknown tool's line with the case hint, naming the call's
    /// tool and then a tool equal to it ignoring ASCII case and not equal to
    /// it ([`case_hint`], spec 163 section 3.3). Whether the session offered
    /// the hinted tool is the call's [`CallSeen::hint_offered`].
    CaseHint,
    /// An `Edit` refused for text that occurs more than once
    /// ([`edit_refused`], spec 163 section 3.2).
    EditRefused,
}

/// The words an unknown tool's line with a case hint begins with, before
/// the call's tool (spec 163 section 3.3).
pub const CASE_HINT_PREFIX: &str = "Error: No such tool available: ";
/// The words between the call's tool and the hinted one.
pub const CASE_HINT_MIDDLE: &str = ". Tool names are case-sensitive: call ";
/// The words after the hinted tool, which end the line.
pub const CASE_HINT_SUFFIX: &str = " instead.";

/// The tool a case-hint line written of a call of `tool` names, where
/// `line` is exactly `Error: No such tool available: <tool>. Tool names are
/// case-sensitive: call <offered> instead.` and `<offered>` equals `tool`
/// ignoring ASCII case and is not equal to it; `None` otherwise (spec 163
/// section 3.3).
#[must_use]
pub fn case_hint<'l>(tool: &str, line: &'l str) -> Option<&'l str> {
    let offered = line
        .strip_prefix(CASE_HINT_PREFIX)?
        .strip_prefix(tool)?
        .strip_prefix(CASE_HINT_MIDDLE)?
        .strip_suffix(CASE_HINT_SUFFIX)?;
    (offered.eq_ignore_ascii_case(tool) && offered != tool).then_some(offered)
}

/// The words an `Edit` refused for repeated text begins with, before its
/// count (spec 163 section 3.2).
pub const EDIT_REFUSED_PREFIX: &str = "Found ";
/// The words after the count.
pub const EDIT_REFUSED_SUFFIX: &str =
    " matches of the string to replace, but replace_all is false.";

/// Whether `line` begins `Found <n> matches of the string to replace, but
/// replace_all is false.`, `<n>` a decimal of 2 or more with no leading zero
/// (spec 163 section 3.2). What follows that sentence is not read.
#[must_use]
pub fn edit_refused(line: &str) -> bool {
    let Some(rest) = line.strip_prefix(EDIT_REFUSED_PREFIX) else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (n, rest) = rest.split_at(digits);
    let counted = !matches!(n.as_bytes(), [] | [b'0', ..] | [b'1']);
    counted && rest.starts_with(EDIT_REFUSED_SUFFIX)
}

impl ErrorLine {
    /// Whether `line`, written of a call of `tool`, is this.
    #[must_use]
    pub fn matches(self, tool: &str, line: &str) -> bool {
        match self {
            ErrorLine::EndsWithTool(p) => line.strip_prefix(p) == Some(tool),
            ErrorLine::NamesTool(p) => line
                .strip_prefix(p)
                .and_then(|r| r.strip_prefix(tool))
                .is_some_and(|r| r.starts_with(' ')),
            ErrorLine::NamesToolThen(p, then) => line
                .strip_prefix(p)
                .and_then(|r| r.strip_prefix(tool))
                .is_some_and(|r| r.starts_with(then)),
            ErrorLine::Begins(p) => line.starts_with(p),
            ErrorLine::CaseHint => case_hint(tool, line).is_some(),
            ErrorLine::EditRefused => edit_refused(line),
        }
    }
}

/// The calls a provider version rejects before its hooks, as its committed
/// capture shows them (spec 115 section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreHookRule {
    /// The provider version the capture was taken on, exactly as the init
    /// event reports it.
    pub provider_version: &'static str,
    /// The committed capture, relative to the adapter crate's directory,
    /// that shows each shape naming no capture of its own.
    pub capture: &'static str,
    /// The shapes the capture shows.
    pub shapes: &'static [PreHookShape],
}

impl PreHookRule {
    /// The shape `call` matches on `version`, where every condition of spec
    /// 115 section 3.1 rules 1, 3, 4 and 5 holds; `None` otherwise. Rule 2,
    /// the gate log, is the caller's.
    #[must_use]
    pub fn matches(&self, version: Option<&str>, call: &Call) -> Option<&PreHookShape> {
        if version != Some(self.provider_version) {
            return None;
        }
        let seen = call.seen.as_ref()?;
        let result = seen.result.as_ref()?;
        let clean = !seen.subagent
            && seen.hook_event == Some(false)
            && seen.repeated == Some(false)
            && result.is_error
            && result.kind == ResultKind::ProviderError
            && !result.permission_decision
            && result.detail == DetailShape::Text;
        if !clean {
            return None;
        }
        let notes = result.notes.as_ref()?;
        let line = result.error_line.as_deref()?;
        self.shapes.iter().find(|s| {
            result.error_class == Some(s.error_class)
                && seen.offered == Some(s.offered)
                && notes.iter().map(String::as_str).eq(s.notes.iter().copied())
                && s.tool.is_none_or(|t| t == call.tool)
                && s.line.matches(&call.tool, line)
                && (s.line != ErrorLine::CaseHint || seen.hint_offered == Some(true))
        })
    }
}

/// The rule of the first of `rules` that `call` matches on `version`, and
/// the shape it matched.
#[must_use]
pub fn pre_hook_rejected<'r>(
    rules: &'r [PreHookRule],
    version: Option<&str>,
    call: &Call,
) -> Option<(&'r PreHookRule, &'r PreHookShape)> {
    rules
        .iter()
        .find_map(|r| r.matches(version, call).map(|s| (r, s)))
}

/// What kind of result a tool result is, from its shape (spec 099 section 5,
/// 2026-12-06). A closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResultKind {
    /// Not flagged as an error.
    Output,
    /// Flagged as an error, and not in the provider's own error wrapper.
    Error,
    /// Flagged as an error, and the whole content is the provider's own error
    /// wrapper, as the adapter recognises it. The shape alone does not
    /// show who wrote the text inside it.
    ProviderError,
}

/// Which of the provider's own errors a [`ResultKind::ProviderError`] is, by
/// how its text begins. A closed list; anything else is `other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorClass {
    /// The provider has no tool of that name.
    UnknownTool,
    /// The input did not match the tool's schema, or the tool was not loaded.
    InputInvalid,
    /// The tool's own validation blocked the input.
    Blocked,
    /// The tool did not start the command.
    NotStarted,
    /// An `Edit` was refused because the text to replace occurs more than
    /// once and `replace_all` is false (spec 163 section 3.2).
    EditRefused,
    /// Any other text.
    Other,
}

/// The shape of the provider's structured detail beside a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DetailShape {
    /// A string.
    Text,
    /// An object.
    Structured,
    /// Absent, or not attributable to one result.
    Absent,
}

/// The most characters [`error_line`] keeps.
pub const ERROR_LINE_CHARS: usize = 160;

/// A word [`error_line`] at least this long that holds a digit is replaced.
pub const TOKEN_LIKE_CHARS: usize = 16;

/// What an evidence record may carry of a provider's error text: its first
/// non-empty line, cut at [`ERROR_LINE_CHARS`], with every word that names a
/// path (begins with `/` or `~`, or holds `://`) replaced by `<path>` and
/// every word of [`TOKEN_LIKE_CHARS`] or more that holds a digit replaced by
/// `<redacted>`. So no home path, no address and no token-like value
/// survives, and a later line, where a tool would put what it read, is never
/// kept.
#[must_use]
pub fn error_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty());
    let line: String = line
        .unwrap_or_default()
        .chars()
        .take(ERROR_LINE_CHARS)
        .collect();
    let bare = |w: &str| {
        w.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | ':'
            )
        })
        .to_string()
    };
    line.split(' ')
        .map(|word| {
            let b = bare(word);
            if b.is_empty() {
                word.to_string()
            } else if b.starts_with('/') || b.starts_with('~') || word.contains("://") {
                word.replace(&b, "<path>")
            } else if b.chars().count() >= TOKEN_LIKE_CHARS && b.chars().any(|c| c.is_ascii_digit())
            {
                word.replace(&b, "<redacted>")
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_the_table_does_not_name_is_a_gate() {
        assert_eq!(
            class_of(Source::Harness, "UserPromptSubmit"),
            HookClass::Gate
        );
        assert_eq!(class_of(Source::Attempt, "Stop"), HookClass::Gate);
        assert_eq!(class_in(&[], Source::Harness, "Stop"), HookClass::Gate);
    }

    #[test]
    fn each_row_is_named_once() {
        for (i, row) in TABLE.iter().enumerate() {
            assert!(
                TABLE[i + 1..]
                    .iter()
                    .all(|other| (other.source, other.event) != (row.source, row.event)),
                "{} {:?} is named twice",
                row.event,
                row.source
            );
        }
    }

    /// Spec 099 section 5, 2026-12-06: an evidence record keeps one capped
    /// line of a provider's error, with no path and no token-like word.
    #[test]
    fn an_error_line_keeps_no_path_no_token_and_no_later_line() {
        assert_eq!(
            error_line("\n  Error: No such tool available: bash_placeholder\nsecond"),
            "Error: No such tool available: bash_placeholder"
        );
        // The token-like word is assembled at run time so that the secret
        // scanner does not read this fixture as a committed key.
        let token = ["sk", "x", "0123456789abcdef"].join("-");
        let got = error_line(&format!(
            "Blocked: sleep 30 followed by: cat /Users/someone/.ssh/id (`~/x`) \
             key={token} https://host/a"
        ));
        assert!(!got.contains("someone") && !got.contains("~/x"), "{got}");
        assert!(
            !got.contains("0123456789") && !got.contains("host"),
            "{got}"
        );
        assert!(
            got.contains("<path>") && got.contains("<redacted>"),
            "{got}"
        );
        assert!(
            got.starts_with("Blocked: sleep 30 followed by: cat"),
            "{got}"
        );
        let long = "x".repeat(ERROR_LINE_CHARS * 2);
        assert_eq!(error_line(&long).chars().count(), ERROR_LINE_CHARS);
        assert_eq!(error_line(""), "");
        assert_eq!(error_line("a `` b"), "a `` b");
    }

    /// Spec 115 I-2: a note keeps a key and at most a boolean or a short
    /// lowercase word, never text the provider copied from the call.
    #[test]
    fn pre_hook_a_note_keeps_no_copied_text() {
        use serde_json::json;
        assert_eq!(note("input_invalid", &json!(true)), "input_invalid=true");
        assert_eq!(
            note("call_ended", &json!("target_unavailable")),
            "call_ended=target_unavailable"
        );
        assert_eq!(note("remedy", &json!({"kind": "advice"})), "remedy");
        assert_eq!(note("x", &json!("/Users/someone/.ssh")), "x");
        assert_eq!(note("x", &json!("Has Caps")), "x");
        assert_eq!(note("x", &json!("a".repeat(NOTE_WORD_CHARS + 1))), "x");
        assert_eq!(note("/Users/someone", &json!(true)), "other");
        assert_eq!(note("", &json!(true)), "other");
    }

    #[test]
    fn pre_hook_an_error_line_matches_only_its_form() {
        let unknown = ErrorLine::EndsWithTool("Error: No such tool available: ");
        assert!(unknown.matches("x_tool", "Error: No such tool available: x_tool"));
        assert!(!unknown.matches("x_tool", "Error: No such tool available: x_tool2"));
        assert!(!unknown.matches("x", "Error: No such tool available: <redacted>"));
        let invalid = ErrorLine::NamesTool("InputValidationError: ");
        assert!(invalid.matches("Bash", "InputValidationError: Bash was called"));
        assert!(!invalid.matches("Bash", "InputValidationError: Bashful was called"));
        assert!(!invalid.matches("Write", "InputValidationError: Bash was called"));
        let schema = ErrorLine::NamesToolThen(
            "InputValidationError: ",
            " failed due to the following issue",
        );
        assert!(schema.matches(
            "Monitor",
            "InputValidationError: Monitor failed due to the following issue:"
        ));
        assert!(!schema.matches(
            "Monitor",
            "InputValidationError: Monitorx failed due to the following issue:"
        ));
        assert!(!schema.matches(
            "Bash",
            "InputValidationError: Monitor failed due to the following issue:"
        ));
        assert!(!schema.matches("Monitor", "InputValidationError: Monitor was called"));
        assert!(!schema.matches("Monitor", "InputValidationError: ["));
        let blocked = ErrorLine::Begins("Blocked: ");
        assert!(blocked.matches("Bash", "Blocked: sleep 30"));
        assert!(!blocked.matches("Bash", "Exit code 1"));
    }

    /// Spec 163 section 3.3: the case-hint line names the call's tool and
    /// then a tool equal to it ignoring ASCII case and not equal to it, and
    /// is nothing wider.
    #[test]
    fn pre_hook_a_case_hint_line_names_the_tool_in_another_case() {
        let line = |called: &str, offered: &str| {
            format!(
                "Error: No such tool available: {called}. Tool names are case-sensitive: \
                 call {offered} instead."
            )
        };
        let hint = ErrorLine::CaseHint;
        assert_eq!(case_hint("bash", &line("bash", "Bash")), Some("Bash"));
        assert!(hint.matches("bash", &line("bash", "Bash")));
        assert!(hint.matches("READ", &line("READ", "Read")));
        // The hinted tool is the called one, another tool, or another word.
        assert!(!hint.matches("Bash", &line("Bash", "Bash")));
        assert!(!hint.matches("bash", &line("bash", "Write")));
        assert!(!hint.matches("bash", &line("bash", "Bashx")));
        assert!(!hint.matches("bash", &line("bash", "BASH and Write")));
        // The line names another call, or is cut, or goes on.
        assert!(!hint.matches("sh", &line("bash", "Bash")));
        assert!(!hint.matches("bash", "Error: No such tool available: bash"));
        assert!(!hint.matches("bash", &format!("{} Then x.", line("bash", "Bash"))));
        assert!(!hint.matches("bash", &line("bash", "Bash").replace("Error", "error")));
        // The unknown tool's own form does not take the hint.
        let unknown = ErrorLine::EndsWithTool("Error: No such tool available: ");
        assert!(!unknown.matches("bash", &line("bash", "Bash")));
    }

    /// Spec 163 section 3.2: the repeated-text refusal begins with its
    /// sentence and a count of 2 or more with no leading zero.
    #[test]
    fn pre_hook_an_edit_refusal_needs_its_sentence_and_a_count_of_two_or_more() {
        let sentence = |n: &str| {
            format!("Found {n} matches of the string to replace, but replace_all is false.")
        };
        for n in ["2", "3", "10", "123"] {
            assert!(edit_refused(&sentence(n)), "{n}");
            assert!(
                edit_refused(&format!("{} To replace all", sentence(n))),
                "{n}"
            );
        }
        for n in ["", "0", "1", "02", "-2", "two", " 2", "2 "] {
            assert!(!edit_refused(&sentence(n)), "{n:?}");
        }
        assert!(!edit_refused(&format!(" {}", sentence("2"))));
        assert!(!edit_refused(
            "Found 2 matches of the string to replace, but replace_all is false"
        ));
        assert!(!edit_refused(
            "Found 2 match of the string to replace, but replace_all is false."
        ));
        assert!(!edit_refused("String to replace not found in file."));
        assert!(ErrorLine::EditRefused.matches("Edit", &sentence("3")));
    }

    /// A call recorded before the member reads as one with nothing seen, and
    /// one without it writes no member.
    #[test]
    fn a_call_without_stream_facts_round_trips_without_the_member() {
        let old: Call = serde_json::from_str(r#"{"id":"t1","tool":"Bash"}"#).unwrap();
        assert_eq!(old.seen, None);
        assert_eq!(
            serde_json::to_value(&old).unwrap(),
            serde_json::json!({"id": "t1", "tool": "Bash"})
        );
        let seen = Call {
            seen: Some(CallSeen {
                result: Some(CallResult {
                    is_error: true,
                    kind: ResultKind::ProviderError,
                    error_class: Some(ErrorClass::UnknownTool),
                    error_line: Some("Error: No such tool available: x".into()),
                    detail: DetailShape::Text,
                    permission_decision: false,
                    notes: None,
                }),
                subagent: false,
                offered: Some(false),
                hook_event: None,
                repeated: None,
                hint_offered: None,
            }),
            ..old
        };
        let json = serde_json::to_value(&seen).unwrap();
        assert_eq!(json["seen"]["result"]["kind"], "provider-error");
        assert_eq!(json["seen"]["result"]["errorClass"], "unknown-tool");
        assert_eq!(json["seen"]["result"]["detail"], "text");
        assert_eq!(serde_json::from_value::<Call>(json).unwrap(), seen);
    }
}
