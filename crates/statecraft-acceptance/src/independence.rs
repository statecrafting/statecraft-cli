//! Independence: the suite is run by this product, and a claim is only a claim.
//!
//! Spec 005 section 3.2. Three consequences, all of them types here:
//!
//! 1. An agent's statement that it finished is recorded as a **claim**, in a
//!    field named for a claim, and is never read as a result.
//! 2. Where a tool emits a structured report, **that report is what is read**. A
//!    zero exit code is not substituted for one.
//! 3. A check that did not run is `unknown`. It is never a pass, and **the count
//!    of checks that did not run is part of the outcome**.

use serde::{Deserialize, Serialize};

/// What one check did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum CheckState {
    /// It ran and passed.
    Passed,
    /// It ran and failed.
    Failed,
    /// It did not run. **Never a pass.**
    Unknown {
        /// Why it did not run.
        reason: String,
    },
}

/// One check in the ordered suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// The command, as it was run.
    pub command: String,
    /// Its exit code, when it ran.
    pub exit_code: Option<i32>,
    /// The structured report's verdict, when the tool emits one.
    ///
    /// `Some(false)` with an exit code of zero is the case section 3.10 names:
    /// **the report wins**.
    pub structured_pass: Option<bool>,
    /// What this check amounts to.
    pub state: CheckState,
    /// Spec 138: the tails of the output of a check that ran to an exit and
    /// did not pass. Never serialized: the bytes go to a file on the host.
    #[serde(skip)]
    pub streams: Option<statecraft_run::review::Streams>,
}

impl Check {
    /// A check that ran, judged the way section 3.2 requires.
    ///
    /// The structured report is read where one exists; the exit code is the
    /// fallback, not the authority.
    pub fn ran(command: &str, exit_code: i32, structured_pass: Option<bool>) -> Self {
        let passed = match structured_pass {
            Some(report) => report,
            None => exit_code == 0,
        };
        Self {
            command: command.to_string(),
            exit_code: Some(exit_code),
            structured_pass,
            state: if passed {
                CheckState::Passed
            } else {
                CheckState::Failed
            },
            streams: None,
        }
    }

    /// A check that did not run.
    pub fn did_not_run(command: &str, reason: &str) -> Self {
        Self {
            command: command.to_string(),
            exit_code: None,
            structured_pass: None,
            state: CheckState::Unknown {
                reason: reason.to_string(),
            },
            streams: None,
        }
    }

    /// A check whose tool should have emitted a structured report and did not.
    ///
    /// Section 3.10: `unknown` for what the report would have carried, and the
    /// missing report is named. The exit code is retained but does not decide.
    pub fn missing_report(command: &str, exit_code: i32) -> Self {
        Self {
            command: command.to_string(),
            exit_code: Some(exit_code),
            structured_pass: None,
            state: CheckState::Unknown {
                reason: format!(
                    "{command} emitted no structured report where one was expected; \
                     its exit code {exit_code} is recorded and is not read as the verdict"
                ),
            },
            streams: None,
        }
    }

    /// Whether this check passed.
    pub fn passed(&self) -> bool {
        matches!(self.state, CheckState::Passed)
    }

    /// Keep the tails of this check's output, when it did not pass and ran to
    /// an exit (spec 138 section 3.2).
    #[must_use]
    pub fn with_streams(mut self, stdout: &[u8], stderr: &[u8]) -> Self {
        if !self.passed() && self.exit_code.is_some() {
            self.streams = Some(statecraft_run::review::Streams::of(stdout, stderr));
        }
        self
    }

    /// This check as the acceptance record names it (spec 138 section 3.1).
    pub fn entry(&self) -> statecraft_run::review::SuiteEntry {
        use statecraft_run::review::DeliveryCheckState as State;
        let (state, reason) = match &self.state {
            CheckState::Passed => (State::Passed, None),
            CheckState::Failed => (State::Failed, None),
            CheckState::Unknown { reason } => (State::Unknown, Some(reason.clone())),
        };
        statecraft_run::review::SuiteEntry {
            command: self.command.clone(),
            state,
            exit_code: self.exit_code,
            reason,
            output: self
                .streams
                .as_ref()
                .map(statecraft_run::review::Streams::output),
        }
    }

    /// Whether this check did not run.
    pub fn unknown(&self) -> bool {
        matches!(self.state, CheckState::Unknown { .. })
    }
}

/// The ordered suite, and what the agent claimed about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteResult {
    /// Every check, in order.
    pub checks: Vec<Check>,
    /// Exact boundary used by this suite; absent in pre-boundary records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confinement: Option<statecraft_adapter::boundary::Record>,
    /// What the agent said, kept in a field named for a claim.
    ///
    /// Never read as a result. Its only role in any decision is that it is
    /// retained beside one.
    pub agent_claim: Option<String>,
    /// Spec 107: the repository's declared delivery check, run after every
    /// check above passed. Absent when none was declared or none was run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_check: Option<statecraft_run::review::DeliveryCheck>,
}

impl SuiteResult {
    /// The suite as run, with whatever the agent claimed.
    pub fn new(checks: Vec<Check>, agent_claim: Option<String>) -> Self {
        Self {
            checks,
            agent_claim,
            confinement: None,
            delivery_check: None,
        }
    }

    /// How many checks did not run. Part of the outcome, not a footnote.
    pub fn unrun_count(&self) -> u32 {
        self.checks.iter().filter(|c| c.unknown()).count() as u32
    }

    /// Whether every check ran and passed.
    ///
    /// An unrun check makes this false, because `unknown` is never a pass.
    pub fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(Check::passed)
    }

    /// Whether the suite ran at all.
    pub fn ran(&self) -> bool {
        self.checks.iter().any(|c| !c.unknown())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_structured_report_beats_a_zero_exit_code() {
        let c = Check::ran("spec-spine verify 001", 0, Some(false));
        assert!(!c.passed(), "the report wins");
        assert_eq!(c.exit_code, Some(0), "and the exit code is still recorded");
    }

    #[test]
    fn with_no_structured_report_the_exit_code_is_the_fallback() {
        assert!(Check::ran("make gate", 0, None).passed());
        assert!(!Check::ran("make gate", 1, None).passed());
    }

    #[test]
    fn a_missing_expected_report_is_unknown_and_names_the_omission() {
        let c = Check::missing_report("spec-spine verify 001", 0);
        assert!(c.unknown());
        match &c.state {
            CheckState::Unknown { reason } => assert!(reason.contains("no structured report")),
            other => panic!("expected unknown, got {other:?}"),
        }
    }

    #[test]
    fn an_unrun_check_is_never_a_pass_and_is_counted() {
        let suite = SuiteResult::new(
            vec![
                Check::ran("a", 0, None),
                Check::did_not_run("b", "the runner never reached it"),
            ],
            None,
        );
        assert!(!suite.passed());
        assert_eq!(suite.unrun_count(), 1);
    }

    #[test]
    fn the_agents_claim_is_retained_and_changes_nothing() {
        let suite = SuiteResult::new(
            vec![Check::ran("a", 1, None)],
            Some("I finished the work and it all passes".into()),
        );
        assert!(!suite.passed());
        assert!(suite.agent_claim.is_some(), "retained");
        let json = serde_json::to_string(&suite).unwrap();
        assert!(json.contains("agent_claim"), "in a field named for a claim");
    }

    #[test]
    fn suite_detail_three_commands_whose_second_fails_are_three_entries_in_order() {
        use statecraft_run::review::DeliveryCheckState as State;
        let long: Vec<u8> = (0..20_000u32).map(|n| (n % 200) as u8).collect();
        let checks = [
            Check::ran("one", 0, None).with_streams(b"fine", b""),
            Check::ran("two", 101, None).with_streams(&long, b"boom"),
            Check::ran("three", 0, None),
            Check::did_not_run("four", "suite deadline").with_streams(b"x", b"y"),
        ];
        let entries: Vec<_> = checks.iter().map(Check::entry).collect();
        let states: Vec<_> = entries.iter().map(|e| e.state).collect();
        assert_eq!(
            states,
            [State::Passed, State::Failed, State::Passed, State::Unknown]
        );
        assert_eq!(entries[1].exit_code, Some(101));
        let output = entries[1].output.as_ref().expect("a failure keeps tails");
        assert_eq!(output.stdout.bytes, 20_000);
        assert_eq!(output.stdout.kept, 16_384);
        assert_eq!((output.stderr.bytes, output.stderr.kept), (4, 4));
        assert!(entries[0].output.is_none() && entries[2].output.is_none());
        assert!(entries[3].output.is_none(), "an unknown check keeps none");
        assert!(entries[3].reason.is_some());
        let text = serde_json::to_string(&entries).unwrap();
        assert!(!text.contains("boom"), "no tail byte in the record");
    }

    #[test]
    fn a_suite_of_only_unrun_checks_did_not_run() {
        let suite = SuiteResult::new(vec![Check::did_not_run("a", "never started")], None);
        assert!(!suite.ran());
        assert!(!suite.passed());
    }
}
