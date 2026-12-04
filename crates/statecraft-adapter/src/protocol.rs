//! The three parts of the seam: a request, an event stream, a result.
//!
//! Spec 004 section 3.1. None of them names a provider. The supervisor owns the
//! event stream and derives spec 003 section 3.5's refusal count from it; **the
//! adapter does not report a count**, which is why there is no field here for
//! one.

use crate::capability::Capability;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What the supervisor writes to the adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The prepared workspace the child works in.
    ///
    /// Applied by the supervisor as the child's **working directory**, which is
    /// what makes spec 003 section 3.2's "no session runs in the operator's
    /// checkout" a property of the spawn rather than of the prompt.
    pub workspace: PathBuf,
    /// The base revision, already resolved to a commit by spec 003.
    pub base_commit: String,
    /// The prompt, as bytes on a stream.
    ///
    /// Section 3.1: **never interpolated into a shell command line.** Holding it
    /// as bytes rather than as a string is the same point one layer down: there
    /// is no encoding step here at which quoting could be got wrong.
    #[serde(with = "prompt_bytes")]
    pub prompt: Vec<u8>,
    /// What the run requires and prefers.
    pub capabilities: crate::capability::Requested,
    /// How long the child may take.
    pub deadline_seconds: u64,
    /// Which attempt this is, so a record can be tied to it.
    pub attempt: AttemptIdentity,
    /// Spec 019 section 3.5: the attempt's context manifest and its delivered
    /// pages, carried beside the prompt and never inside it. Absent when the
    /// attempt binds no context packet, which is how every earlier request
    /// reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::context::Bundle>,
    /// Spec 020 section 3.4: the attempt's documentation task, its result
    /// schema and its skill, each its own member beside the prompt. Absent
    /// when the attempt has no documentation task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<crate::documentation::Bundle>,
    /// Spec 089 section 3.3: the session is offered the adapter's reading
    /// tools and nothing else, by a mechanism the init event shows, and the
    /// supervisor checks the init event's tool set before it reads anything
    /// else of the session. Set through [`Request::restrict_to_reading`];
    /// absent, as on every earlier request, it is unrestricted.
    #[serde(
        default,
        rename = "restrictedToReading",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub restricted_to_reading: bool,
}

impl Request {
    /// Restrict the session to the adapter's reading class (spec 089 section
    /// 3.3). The request then requires `tool-allowlist`, so an adapter whose
    /// manifest cannot restrict a tool set is refused before spawn as for any
    /// required token.
    #[must_use]
    pub fn restrict_to_reading(mut self) -> Self {
        self.restricted_to_reading = true;
        if !self
            .capabilities
            .required
            .contains(&Capability::ToolAllowlist)
        {
            self.capabilities.required.push(Capability::ToolAllowlist);
        }
        self
    }

    /// The bytes the child reads on its input stream: the prompt, followed
    /// by the context bundle's frames and then the documentation bundle's,
    /// for each the request carries.
    pub fn provider_input(&self) -> Vec<u8> {
        let input = match &self.context {
            Some(bundle) => bundle.provider_input(&self.prompt),
            None => self.prompt.clone(),
        };
        match &self.documentation {
            Some(bundle) => bundle.provider_input(input),
            None => input,
        }
    }
}

/// Which attempt a request belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptIdentity {
    /// The run.
    pub run_id: String,
    /// The attempt number within it.
    pub number: u32,
}

mod prompt_bytes {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&String::from_utf8_lossy(v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        Ok(String::deserialize(d)?.into_bytes())
    }
}

/// One item on the adapter's typed, ordered event stream.
///
/// No `Eq`: a cost carries an `f64`, and a currency amount is not a thing to
/// compare for exact equality anyway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "event",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    /// What the adapter **actually applied**, beside what was requested.
    ///
    /// Section 3.3: the effective configuration is evidence rather than an
    /// assumption about what the flags meant. An adapter that asked for four
    /// capabilities and applied two says so here, and section 3.5.6 makes the
    /// discrepancy a qualification failure.
    Init {
        /// What the provider actually applied.
        applied: Vec<Capability>,
        /// The adapter's version.
        adapter_version: String,
        /// The provider's version, as the adapter observed it.
        provider_version: String,
        /// Spec 019 section 3.5: the manifest digest the adapter says it
        /// applied and the pages it says it made provider-visible or
        /// withheld. Testimony, never proof of receipt or use. Absent from an
        /// adapter that delivered no context.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<statecraft_run::context::Reported>,
        /// Spec 020 section 3.4: the task, manifest, skill and result-schema
        /// digests and the capabilities the adapter says it applied.
        /// Testimony, never proof of receipt or use. Absent from an adapter
        /// that ran no documentation task.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        documentation: Option<statecraft_run::documentation::delivery::Reported>,
    },
    /// Something happened. Carried through, not interpreted.
    Progress {
        /// One line.
        message: String,
    },
    /// A guard refused something.
    ///
    /// The supervisor counts these. The adapter does not.
    Refusal {
        /// What refused.
        guard: String,
        /// What it refused.
        detail: String,
    },
    /// The terminal event.
    Result {
        /// How the adapter classifies its own termination. An input to the
        /// supervisor's decision, never an authority over it.
        classification: Classification,
        /// What the provider charged, if it reports a cost at all.
        ///
        /// `None` is rendered as `unknown`, **never as zero** (section 3.5.5).
        cost: Option<Cost>,
        /// Spec 020 section 3.4: the exact raw documentation result, with the
        /// media type, length and custody digest the adapter states.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        documentation: Option<crate::documentation::RawResult>,
    },
}

/// How an adapter classifies its own termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Classification {
    /// The session reached its own end.
    Completed,
    /// The session's work did not hold.
    Failed,
    /// The session was stopped.
    Stopped,
}

/// What a session cost, when the provider reports one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    /// The amount.
    pub amount: f64,
    /// Its unit, as the provider names it.
    pub unit: String,
}

/// A cost as it is reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", untagged)]
pub enum ReportedCost {
    /// The provider reported one.
    Known(Cost),
    /// It did not. Rendered as the string `unknown`, so no reader can mistake
    /// it for a zero that somebody measured.
    Unknown(String),
}

impl ReportedCost {
    /// From an optional cost.
    pub fn from_option(cost: Option<Cost>) -> Self {
        match cost {
            Some(c) => ReportedCost::Known(c),
            None => ReportedCost::Unknown("unknown".to_string()),
        }
    }

    /// Whether a cost is actually known.
    pub fn is_known(&self) -> bool {
        matches!(self, ReportedCost::Known(_))
    }
}

/// What the supervisor records when the stream ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdapterResult {
    /// The adapter's own classification.
    pub classification: Classification,
    /// What the init event said was applied.
    pub applied: Vec<Capability>,
    /// What the negotiation degraded.
    pub degraded: Vec<Capability>,
    /// The cost, known or `unknown`.
    pub cost: ReportedCost,
    /// The adapter's version.
    pub adapter_version: String,
    /// The provider's version.
    pub provider_version: String,
}

/// Why a stream could not be read as a result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StreamError {
    /// A line was not a well-formed event.
    ///
    /// Section 3.5.4: reported as malformed. **Never read as success, and never
    /// as a clean completion with missing fields.**
    #[error("event stream is malformed at line {line}: {detail}")]
    Malformed {
        /// Which line.
        line: usize,
        /// What went wrong.
        detail: String,
    },
    /// The stream ended with no result event.
    ///
    /// Section 3.8: the attempt is `interrupted`, not `completed`.
    #[error("event stream ended after {events} event(s) with no result event")]
    NoResult {
        /// How many events did arrive.
        events: usize,
    },
    /// The stream had no init event, so nothing says what was applied.
    #[error("event stream carried no init event, so what the provider applied is unknown")]
    NoInit,
    /// Reading the child's stdout failed, so the stream was never finished.
    ///
    /// Distinct from [`StreamError::NoResult`] on purpose. A stream that ended
    /// is a stream the supervisor read to its end and found wanting; a stream
    /// that could not be read established nothing about its own end, and
    /// reporting the second as the first would claim an observation nobody
    /// made. It is also distinct from [`StreamError::Malformed`], which is a
    /// judgement about bytes that did arrive.
    #[error("could not read the event stream after {events} event(s): {detail}")]
    ReadFailed {
        /// What failed, and during which phase of reading.
        detail: String,
        /// How many trusted events had already arrived.
        events: usize,
    },
}

/// Read a typed event stream into a result.
///
/// Every failure mode here is a refusal to call something a completion. That is
/// the module's whole job: a stream this function cannot read is never a pass.
pub fn read_stream(
    events: &[Event],
    degraded: &[Capability],
) -> Result<AdapterResult, StreamError> {
    let mut applied = None;
    let mut versions = None;
    let mut terminal = None;

    for event in events {
        match event {
            Event::Init {
                applied: a,
                adapter_version,
                provider_version,
                ..
            } => {
                applied = Some(a.clone());
                versions = Some((adapter_version.clone(), provider_version.clone()));
            }
            Event::Result {
                classification,
                cost,
                ..
            } => terminal = Some((*classification, cost.clone())),
            Event::Progress { .. } | Event::Refusal { .. } => {}
        }
    }

    let (applied, (adapter_version, provider_version)) = match (applied, versions) {
        (Some(a), Some(v)) => (a, v),
        _ => return Err(StreamError::NoInit),
    };
    let (classification, cost) = terminal.ok_or(StreamError::NoResult {
        events: events.len(),
    })?;

    Ok(AdapterResult {
        classification,
        applied,
        degraded: degraded.to_vec(),
        cost: ReportedCost::from_option(cost),
        adapter_version,
        provider_version,
    })
}

/// Parse one JSON line as an event, naming the line when it is not one.
pub fn parse_event(line: &str, number: usize) -> Result<Event, StreamError> {
    serde_json::from_str(line).map_err(|e| StreamError::Malformed {
        line: number,
        detail: e.to_string(),
    })
}

/// Every refusal on a stream, for the supervisor to count.
pub fn refusals(events: &[Event]) -> Vec<statecraft_run::refusal::RefusalEvent> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Refusal { guard, detail } => Some(statecraft_run::refusal::RefusalEvent {
                guard: guard.clone(),
                detail: detail.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() -> Event {
        Event::Init {
            applied: vec![Capability::TurnLimit],
            adapter_version: "1.0.0".into(),
            provider_version: "9.9".into(),
            context: None,
            documentation: None,
        }
    }

    #[test]
    fn a_stream_with_an_init_and_a_result_reads() {
        let r = read_stream(
            &[
                init(),
                Event::Result {
                    classification: Classification::Completed,
                    cost: None,
                    documentation: None,
                },
            ],
            &[],
        )
        .unwrap();
        assert_eq!(r.classification, Classification::Completed);
        assert_eq!(r.applied, [Capability::TurnLimit]);
    }

    #[test]
    fn an_absent_cost_is_unknown_and_never_zero() {
        let r = read_stream(
            &[
                init(),
                Event::Result {
                    classification: Classification::Completed,
                    cost: None,
                    documentation: None,
                },
            ],
            &[],
        )
        .unwrap();
        assert!(!r.cost.is_known());
        assert_eq!(r.cost, ReportedCost::Unknown("unknown".into()));
        let json = serde_json::to_string(&r.cost).unwrap();
        assert_eq!(json, "\"unknown\"");
        assert!(!json.contains('0'));
    }

    #[test]
    fn a_stream_with_no_result_event_is_not_a_completion() {
        match read_stream(
            &[
                init(),
                Event::Progress {
                    message: "x".into(),
                },
            ],
            &[],
        ) {
            Err(StreamError::NoResult { events }) => assert_eq!(events, 2),
            other => panic!("expected NoResult, got {other:?}"),
        }
    }

    #[test]
    fn a_stream_with_no_init_event_cannot_say_what_was_applied() {
        match read_stream(
            &[Event::Result {
                classification: Classification::Completed,
                cost: None,
                documentation: None,
            }],
            &[],
        ) {
            Err(StreamError::NoInit) => {}
            other => panic!("expected NoInit, got {other:?}"),
        }
    }

    #[test]
    fn a_malformed_line_names_the_line_and_is_never_a_success() {
        match parse_event("{not json", 3) {
            Err(StreamError::Malformed { line, .. }) => assert_eq!(line, 3),
            other => panic!("expected Malformed, got {other:?}"),
        }
    }

    #[test]
    fn refusals_are_collected_for_the_supervisor_to_count() {
        let events = vec![
            init(),
            Event::Refusal {
                guard: "g".into(),
                detail: "d".into(),
            },
            Event::Result {
                classification: Classification::Completed,
                cost: None,
                documentation: None,
            },
        ];
        assert_eq!(refusals(&events).len(), 1);
    }

    #[test]
    fn a_prompt_is_carried_as_bytes_not_spliced_into_a_command_line() {
        let r = Request {
            context: None,
            documentation: None,
            workspace: "/w".into(),
            base_commit: "abc".into(),
            prompt: b"rm -rf / ; echo \"quoted\"".to_vec(),
            capabilities: crate::capability::Requested::none(),
            deadline_seconds: 60,
            restricted_to_reading: false,
            attempt: AttemptIdentity {
                run_id: "r".into(),
                number: 1,
            },
        };
        // The round trip proves the bytes survive intact; nothing here builds a
        // shell string out of them, and there is no API that would.
        let back: Request = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back.prompt, r.prompt);
    }
}
