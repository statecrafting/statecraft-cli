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
}
