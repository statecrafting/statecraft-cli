//! The question a run asks, and the answer an operator gives once (spec 080).
//!
//! A governed call the work order does not cover is held by the admission
//! gate. The supervisor records it as a **question** before it does anything
//! else with it (section 3.4), an operator allows or denies that one call
//! (section 3.5), and the answer is durable here before anything tells the
//! gate (I-1). Nothing about a question lives only in memory: [`fold`] reads
//! them back from the chain and nothing else.
//!
//! # The states (section 3.4)
//!
//! `open`, then exactly one of `allowed`, `denied` or `expired`. An answer
//! moves an open question to `allowed` or `denied`; the supervisor moves it
//! to `expired` when its expiry passes or its attempt ends first. That an
//! answer was **delivered** is not a state: it is read from the gate's log,
//! which the gate writes inside the confinement, so it is recorded beside the
//! state with the attestation [`CHILD_ATTESTED`], as spec 053 records an
//! acknowledgement.
//!
//! # Evidence, not an effect bracket
//!
//! Every record this module writes is [`Kind::Evidence`], as spec 053's are
//! and for the same reason: a question is not an effect this product performs
//! on the target, so neither spec 003's effect fold nor its reconciliation
//! reads one, and an open question never blocks a retry.
//!
//! # How an answer reaches a live attempt
//!
//! The supervisor holds the repository lock for the whole attempt, and a
//! question is only ever open while it does. `run answer` therefore writes
//! its answer as a request file in the product home ([`queue`]), published
//! as spec 050's and spec 053's are, and the supervisor, at its poll, records
//! it ([`apply_pending`]) and only then writes the file the gate waits for.

use crate::input::Origin;
use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The subject of the record that raises a question.
pub const QUESTION_SUBJECT: &str = "question";
/// The subject of an operator's answer.
pub const ANSWER_SUBJECT: &str = "question-answer";
/// The subject of a question's expiry, and of its answer's delivery.
pub const STATE_SUBJECT: &str = "question-state";
/// The subject of a held call that could not become a question.
pub const DEFECT_SUBJECT: &str = "question-defect";
/// The subject of what a question judge's session came to (spec 100 section
/// 3.5): recorded whether or not it answered, so an operator who answers
/// sees what the judge said and why it did not count.
pub const JUDGE_SUBJECT: &str = "question-judge";

/// The most bytes a question judge's reason may hold; a longer one is no
/// answer (spec 100 section 3.3).
pub const JUDGE_REASON_LIMIT: usize = 500;

/// Why a question judge gave no answer: spec 082 section 3.4's closed set.
pub use statecraft_review::verdict::Reason as NoAnswer;

/// The attestation a held call's content and an answer's delivery carry: both
/// are the gate's testimony from inside the confinement (spec 004 section
/// 3.18 rule 5).
pub const CHILD_ATTESTED: &str = crate::input::CHILD_ATTESTED;

/// How much of a held call's input a question records, in bytes (section
/// 3.4's fixed bound). The digest covers the whole input.
pub const INPUT_LIMIT: usize = 64 * 1024;

/// The guard an attempt ended by an unanswered question is interrupted under
/// (section 3.6).
pub const EXPIRED_GUARD: &str = "question-expired";

/// Why the supervisor expired a question: its expiry passed.
pub const EXPIRY_PASSED: &str = "expiry-passed";
/// Why the supervisor expired a question: its attempt ended first.
pub const ATTEMPT_ENDED: &str = "attempt-ended";

/// An answer's expected attempt is not the question's (spec 188).
pub const STALE_ATTEMPT: &str = "stale-attempt";
/// An answer's expected question record is not the question's.
pub const STALE_QUESTION: &str = "stale-question";
/// An answer's expected input digest is not the held call's.
pub const STALE_INPUT: &str = "stale-input";

/// The call the gate holds, as its question file states it. Child-attested.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeldCall {
    /// The name the gate published the call under in the exchange directory.
    pub call: String,
    /// SHA-256 of the whole call as the gate received it.
    pub call_digest: String,
    /// The tool's name.
    pub tool_name: String,
    /// The tool call identity the provider gave it.
    pub tool_use_id: String,
    /// SHA-256 of the call's input.
    pub input_digest: String,
    /// The input itself, up to [`INPUT_LIMIT`] bytes.
    pub input: String,
    /// Whether the input was longer than the bound.
    pub input_truncated: bool,
}

/// Where a question stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Recorded, and waiting for an answer.
    Open,
    /// An operator allowed the held call.
    Allowed,
    /// An operator denied the held call.
    Denied,
    /// Nobody answered before its expiry, or before its attempt ended.
    Expired,
}

impl State {
    /// The word a state is recorded and shown as.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Allowed => "allowed",
            State::Denied => "denied",
            State::Expired => "expired",
        }
    }
}

/// What an operator decided about one held call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    /// Admit the held call, and no other.
    Allow,
    /// Refuse the held call; the session continues.
    Deny,
}

impl Decision {
    /// The word a decision is typed and recorded as.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
        }
    }

    /// Read a decision from its word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Decision> {
        [Decision::Allow, Decision::Deny]
            .into_iter()
            .find(|d| d.word() == word)
    }

    fn state(self) -> State {
        match self {
            Decision::Allow => State::Allowed,
            Decision::Deny => State::Denied,
        }
    }
}

/// An answer, recorded whole (section 3.5). Also the request `run answer`
/// queues: its identity is its whole content.
///
/// An operator's answer names the operator and its origin and no
/// `answerer`, exactly as spec 080 records it. An answer the supervisor gives
/// under the project's question policy (spec 100 section 3.4) names no
/// operator and no origin, and its `answerer` says what gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    /// The run the question belongs to.
    pub run_id: String,
    /// The question, `question-NNNNNN`.
    pub question_id: String,
    /// Allow or deny.
    pub decision: Decision,
    /// Who decided: an operator's name, and empty for a policy's answer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub operator: String,
    /// Why.
    pub reason: String,
    /// What a denied session is shown, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Where an operator's answer was submitted from; spec 053 section 3.5
    /// has no third. `None` for a policy's answer, which nobody submitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// When it was asked to be recorded, RFC 3339 UTC.
    pub at: String,
    /// What gave a policy's answer (spec 100 section 3.4); `None` for an
    /// operator's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answerer: Option<Answerer>,
}

impl Answer {
    /// The answerer's kind as spec 100 section 3.4's table names it:
    /// `operator`, `rule` or `judge`.
    #[must_use]
    pub fn answerer_kind(&self) -> &'static str {
        match &self.answerer {
            None => "operator",
            Some(Answerer::Rule { .. }) => "rule",
            Some(Answerer::Judge { .. }) => "judge",
        }
    }
}

/// The state an answer was given for (spec 188 section 3.1), each compared as
/// an exact string with the question's record. They travel in the request and
/// never in the answer's own record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Expected {
    /// The attempt the question holds, in decimal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<String>,
    /// The hash of the question's record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    /// The digest of the held call's input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

impl Expected {
    /// Compare with the recorded question `answer` names, in section 3.1's
    /// order. A question that is not recorded for the run is left to the
    /// answer's own refusal.
    fn compare(&self, chain: &Chain, answer: &Answer) -> Result<(), AnswerError> {
        if *self == Self::default() {
            return Ok(());
        }
        let folded = fold(chain);
        let Some(question) = folded
            .get(&answer.question_id)
            .filter(|q| q.run_id == answer.run_id)
        else {
            return Ok(());
        };
        let current = [
            (STALE_ATTEMPT, &self.attempt, question.attempt.to_string()),
            (
                STALE_QUESTION,
                &self.question,
                raised_hash(chain, &question.id).unwrap_or_default(),
            ),
            (STALE_INPUT, &self.input, question.call.input_digest.clone()),
        ];
        for (reason, expected, current) in current {
            if let Some(expected) = expected
                && *expected != current
            {
                return Err(AnswerError::Stale {
                    reason,
                    expected: expected.clone(),
                    current,
                });
            }
        }
        Ok(())
    }
}

/// The hash of the record that raised question `id`: the first that does, as
/// [`fold`] reads it.
fn raised_hash(chain: &Chain, id: &str) -> Option<String> {
    chain
        .positioned_entries()
        .into_iter()
        .find(|(_, entry)| {
            entry.kind == Kind::Evidence
                && entry.subject == QUESTION_SUBJECT
                && serde_json::from_value::<Raised>(entry.detail.clone()).is_ok_and(|r| r.id == id)
        })
        .and_then(|(position, _)| chain.records().get(position))
        .map(|r| r.record_hash.clone())
}

/// What gave an answer that is not an operator's (spec 100 section 3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Answerer {
    /// A rule of the committed question policy.
    Rule {
        /// The digest of the policy the run read at its base.
        policy_digest: String,
        /// The rule's position in `rules`, from 0.
        rule_index: usize,
    },
    /// A judge session the policy named.
    Judge {
        /// The digest of the policy the run read at its base.
        policy_digest: String,
        /// The rule's position in `rules`, from 0.
        rule_index: usize,
        /// The session identity its init event reported.
        session: Option<String>,
        /// The adapter the policy named.
        adapter: String,
        /// The model its init event reported.
        model: Option<String>,
        /// The reason its answer gave.
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Raised {
    id: String,
    call: HeldCall,
    attestation: String,
    raised_at: i64,
    expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Moved {
    Expired,
    AnswerDelivered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StateRecord {
    id: String,
    state: Moved,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attestation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

/// One question, folded from the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    /// Its identity, `question-NNNNNN`.
    pub id: String,
    /// The run it was raised in.
    pub run_id: String,
    /// The attempt it is for.
    pub attempt: u32,
    /// The held call. Child-attested.
    pub call: HeldCall,
    /// The attestation of `call`.
    pub attestation: String,
    /// When the supervisor recorded it, in seconds since the Unix epoch: the
    /// supervisor's own observation.
    pub raised_at: i64,
    /// When it expires.
    pub expires_at: i64,
    /// Where it stands.
    pub state: State,
    /// The answer, once one is recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// When the gate's log said the answer reached the gate. Child-attested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer_delivered_at: Option<String>,
    /// When and why it expired, where it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expired: Option<Expired>,
    /// What a question judge's session came to, where one ran (spec 100
    /// section 3.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judged: Option<JudgeReading>,
}

/// A question's expiry, as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Expired {
    /// The record's timestamp.
    pub at: String,
    /// [`EXPIRY_PASSED`] or [`ATTEMPT_ENDED`].
    pub why: String,
}

impl Question {
    /// How long it has been open at `now`, in seconds; `None` once it is not.
    #[must_use]
    pub fn age(&self, now: i64) -> Option<i64> {
        (self.state == State::Open).then(|| (now - self.raised_at).max(0))
    }
}

/// Every question in a chain, and every record that could not be read as one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fold {
    /// The questions, in the order they were raised.
    pub questions: Vec<Question>,
    /// A held call recorded as a defect, a record that does not decode, and
    /// a move the states forbid. Reported, never applied.
    pub defects: Vec<String>,
}

impl Fold {
    /// One question by identity.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Question> {
        self.questions.iter().find(|q| q.id == id)
    }

    /// Every question raised for one attempt.
    pub fn for_attempt<'a>(
        &'a self,
        run_id: &'a str,
        attempt: u32,
    ) -> impl Iterator<Item = &'a Question> + 'a {
        self.questions
            .iter()
            .filter(move |q| q.run_id == run_id && q.attempt == attempt)
    }

    /// The question open on an attempt, if one is: at most one (section 3.4).
    #[must_use]
    pub fn open_for(&self, run_id: &str, attempt: u32) -> Option<&Question> {
        self.questions
            .iter()
            .find(|q| q.run_id == run_id && q.attempt == attempt && q.state == State::Open)
    }
}

/// Fold every question out of the chain.
#[must_use]
pub fn fold(chain: &Chain) -> Fold {
    let mut out = Fold::default();
    let records = chain.records();
    for (position, entry) in chain.positioned_entries() {
        if entry.kind != Kind::Evidence {
            continue;
        }
        let at = records
            .get(position)
            .map(|r| r.timestamp.clone())
            .unwrap_or_default();
        match entry.subject.as_str() {
            QUESTION_SUBJECT => match serde_json::from_value::<Raised>(entry.detail.clone()) {
                Ok(r) if out.get(&r.id).is_none() => out.questions.push(Question {
                    id: r.id,
                    run_id: entry.run_id.clone(),
                    attempt: entry.attempt,
                    call: r.call,
                    attestation: r.attestation,
                    raised_at: r.raised_at,
                    expires_at: r.expires_at,
                    state: State::Open,
                    answer: None,
                    answer_delivered_at: None,
                    expired: None,
                    judged: None,
                }),
                Ok(r) => out
                    .defects
                    .push(format!("record {position} raises question {} again", r.id)),
                Err(e) => out
                    .defects
                    .push(format!("record {position} is not a question: {e}")),
            },
            ANSWER_SUBJECT => match serde_json::from_value::<Answer>(entry.detail.clone()) {
                Ok(a) => match out.questions.iter_mut().find(|q| q.id == a.question_id) {
                    Some(q) if q.state == State::Open => {
                        q.state = a.decision.state();
                        q.answer = Some(a);
                    }
                    Some(q) => out.defects.push(format!(
                        "record {position} answers question {}, which is {}",
                        q.id,
                        q.state.word()
                    )),
                    None => out.defects.push(format!(
                        "record {position} answers question {}, which is not recorded",
                        a.question_id
                    )),
                },
                Err(e) => out
                    .defects
                    .push(format!("record {position} is not an answer: {e}")),
            },
            STATE_SUBJECT => {
                let moved = match serde_json::from_value::<StateRecord>(entry.detail.clone()) {
                    Ok(m) => m,
                    Err(e) => {
                        out.defects
                            .push(format!("record {position} is not a question state: {e}"));
                        continue;
                    }
                };
                let Some(q) = out.questions.iter_mut().find(|q| q.id == moved.id) else {
                    out.defects.push(format!(
                        "record {position} moves question {}, which is not recorded",
                        moved.id
                    ));
                    continue;
                };
                match moved.state {
                    Moved::Expired if q.state == State::Open => {
                        q.state = State::Expired;
                        q.expired = Some(Expired {
                            at,
                            why: moved.why.unwrap_or_default(),
                        });
                    }
                    Moved::AnswerDelivered
                        if q.answer.is_some() && q.answer_delivered_at.is_none() =>
                    {
                        q.answer_delivered_at = Some(at);
                    }
                    _ => out.defects.push(format!(
                        "record {position} moves question {}, which is {}, in a way its states \
                         forbid",
                        q.id,
                        q.state.word()
                    )),
                }
            }
            JUDGE_SUBJECT => match serde_json::from_value::<JudgeReading>(entry.detail.clone()) {
                Ok(r) => match out.questions.iter_mut().find(|q| q.id == r.id) {
                    Some(q) if q.judged.is_none() => q.judged = Some(r),
                    Some(q) => out.defects.push(format!(
                        "record {position} records a second judge for question {}",
                        q.id
                    )),
                    None => out.defects.push(format!(
                        "record {position} judges question {}, which is not recorded",
                        r.id
                    )),
                },
                Err(e) => out
                    .defects
                    .push(format!("record {position} is not a judge reading: {e}")),
            },
            DEFECT_SUBJECT => out.defects.push(format!(
                "record {position}: {}",
                entry
                    .detail
                    .get("why")
                    .and_then(Value::as_str)
                    .unwrap_or("a held call was recorded as a defect")
            )),
            _ => {}
        }
    }
    out
}

fn append(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    subject: &str,
    detail: Value,
    timestamp: &str,
) -> Result<(), RecordError> {
    let id = format!("{run_id}/{attempt}/{subject}/{}", chain.records().len());
    chain.append(
        &id,
        timestamp,
        &Entry {
            kind: Kind::Evidence,
            run_id: run_id.to_string(),
            attempt,
            subject: subject.to_string(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        },
    )
}

/// What recording a held call came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Raise {
    /// It is a question, open, under this identity.
    Question(String),
    /// A question is already open on the attempt (section 3.4): this call was
    /// recorded as a defect, and the caller denies it.
    Defect(String),
}

/// Record a held call as a question, durable before this returns, expiring
/// `expiry_seconds` after `now` (section 3.6). A second held call while one
/// is open is recorded as a defect instead.
///
/// # Errors
///
/// [`RecordError`]; nothing was recorded.
pub fn raise(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    call: &HeldCall,
    now: i64,
    expiry_seconds: u64,
    timestamp: &str,
) -> Result<Raise, RecordError> {
    let folded = fold(chain);
    if let Some(open) = folded.open_for(run_id, attempt) {
        let why = format!(
            "the gate held call {} of tool {} while question {} is open; a session makes one \
             governed call at a time, so it is denied",
            call.call, call.tool_name, open.id
        );
        record_defect(chain, run_id, attempt, &call.call, &why, timestamp)?;
        return Ok(Raise::Defect(why));
    }
    let id = format!("question-{:06}", folded.questions.len() + 1);
    let detail = serde_json::to_value(Raised {
        id: id.clone(),
        call: call.clone(),
        attestation: CHILD_ATTESTED.to_string(),
        raised_at: now,
        expires_at: now.saturating_add(i64::try_from(expiry_seconds).unwrap_or(i64::MAX)),
    })
    .unwrap_or(Value::Null);
    append(chain, run_id, attempt, QUESTION_SUBJECT, detail, timestamp)?;
    Ok(Raise::Question(id))
}

/// Record a held call that cannot be a question, and why. The caller denies
/// the call.
///
/// # Errors
///
/// [`RecordError`]; nothing was recorded.
pub fn record_defect(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    call: &str,
    why: &str,
    timestamp: &str,
) -> Result<(), RecordError> {
    append(
        chain,
        run_id,
        attempt,
        DEFECT_SUBJECT,
        serde_json::json!({ "call": call, "why": why, "attestation": CHILD_ATTESTED }),
        timestamp,
    )
}

/// Why an answer was not recorded. Nothing was appended.
#[derive(Debug, thiserror::Error)]
pub enum AnswerError {
    /// The question is not recorded, belongs to another run, or is no longer
    /// `open`.
    #[error("question {id} of run {run_id} is not open: {why}")]
    NotOpen {
        /// The question.
        id: String,
        /// The run the answer named.
        run_id: String,
        /// What the record says instead.
        why: String,
    },
    /// A cockpit session answered with no live control grant (spec 053
    /// section 3.4).
    #[error("the cockpit session `{session}` holds no live control grant")]
    ControlNotGranted {
        /// The session.
        session: String,
    },
    /// The attempt the question was raised in has ended.
    #[error("attempt {attempt} of run {run_id} has ended, so question {id} cannot be answered")]
    AttemptEnded {
        /// The question.
        id: String,
        /// The run.
        run_id: String,
        /// The attempt.
        attempt: u32,
    },
    /// The answer was given for another state (spec 188 section 3.1).
    #[error("{reason}: expected {expected}; the record holds {current}")]
    Stale {
        /// [`STALE_ATTEMPT`], [`STALE_QUESTION`] or [`STALE_INPUT`].
        reason: &'static str,
        /// What the answer expected.
        expected: String,
        /// What the record holds.
        current: String,
    },
    /// The operator or the reason is empty.
    #[error("{0}")]
    Invalid(String),
    /// The chain refused the append.
    #[error(transparent)]
    Record(#[from] RecordError),
}

impl AnswerError {
    /// The closed refusal word, for an answer's `reason`. A record that
    /// could not be written is a failure and not a refusal (spec 006 section
    /// 3.10), so it has no word.
    #[must_use]
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            AnswerError::NotOpen { .. } => Some("question-not-open"),
            AnswerError::ControlNotGranted { .. } => Some("control-not-granted"),
            AnswerError::AttemptEnded { .. } => Some("attempt-ended"),
            AnswerError::Stale { reason, .. } => Some(reason),
            AnswerError::Invalid(_) => Some("invalid-answer"),
            AnswerError::Record(_) => None,
        }
    }
}

impl AnswerError {
    /// The refusal as it is reported: the reason and its detail, and for a
    /// stale expectation what was expected and what the record holds.
    #[must_use]
    pub fn refusal(&self) -> Value {
        let mut value = serde_json::json!({
            "reason": self.reason(),
            "detail": self.to_string(),
        });
        if let AnswerError::Stale {
            expected, current, ..
        } = self
        {
            value["expected"] = Value::from(expected.as_str());
            value["current"] = Value::from(current.as_str());
        }
        value
    }
}

/// Decide whether an answer may be recorded, appending nothing (section 3.5's
/// three refusals). `run answer` asks this before it queues a request, and
/// [`record_answer`] before it appends.
///
/// # Errors
///
/// [`AnswerError`], never [`AnswerError::Record`].
pub fn check_answer(
    chain: &Chain,
    answer: &Answer,
    expected: &Expected,
    now: i64,
) -> Result<(), AnswerError> {
    expected.compare(chain, answer)?;
    answerable(chain, answer, now).map(|_| ())
}

/// The attempt of the open question `answer` may be recorded against, or the
/// reason it may not be.
fn answerable(chain: &Chain, answer: &Answer, now: i64) -> Result<u32, AnswerError> {
    // Spec 100 section 3.4: only the supervisor records a policy's answer,
    // through [`record_policy_answer`]; an answer submitted as an operator's
    // that claims another answerer is refused, not recorded as that one.
    if answer.answerer.is_some() {
        return Err(AnswerError::Invalid(
            "an operator's answer names no other answerer".to_string(),
        ));
    }
    match &answer.origin {
        None => {
            return Err(AnswerError::Invalid(
                "an answer needs an origin".to_string(),
            ));
        }
        Some(Origin::Cockpit { session })
            if crate::input::live_grant(chain, session, now).is_none() =>
        {
            return Err(AnswerError::ControlNotGranted {
                session: session.clone(),
            });
        }
        Some(_) => {}
    }
    for (field, value) in [("operator", &answer.operator), ("reason", &answer.reason)] {
        if value.trim().is_empty() {
            return Err(AnswerError::Invalid(format!("an answer needs a {field}")));
        }
    }
    open_attempt(chain, answer)
}

/// The attempt of the open question `answer` names, while that attempt is
/// live, or why it may not be answered.
fn open_attempt(chain: &Chain, answer: &Answer) -> Result<u32, AnswerError> {
    let not_open = |why: String| AnswerError::NotOpen {
        id: answer.question_id.clone(),
        run_id: answer.run_id.clone(),
        why,
    };
    let folded = fold(chain);
    let Some(question) = folded
        .get(&answer.question_id)
        .filter(|q| q.run_id == answer.run_id)
    else {
        return Err(not_open("it is not recorded for that run".to_string()));
    };
    if question.state != State::Open {
        return Err(not_open(format!("it is {}", question.state.word())));
    }
    let live = crate::session::runs(chain)
        .iter()
        .find(|r| r.id == question.run_id)
        .and_then(|r| r.attempts.iter().find(|a| a.number == question.attempt))
        .is_some_and(crate::attempt::Attempt::live);
    if !live {
        return Err(AnswerError::AttemptEnded {
            id: question.id.clone(),
            run_id: question.run_id.clone(),
            attempt: question.attempt,
        });
    }
    Ok(question.attempt)
}

/// Record an operator's answer, durable before this returns (I-1): only then
/// may the caller write the file the gate waits for.
///
/// # Errors
///
/// [`AnswerError`]; nothing was appended.
pub fn record_answer(
    chain: &mut Chain,
    answer: &Answer,
    now: i64,
    timestamp: &str,
) -> Result<(), AnswerError> {
    let attempt = answerable(chain, answer, now)?;
    let detail = serde_json::to_value(answer).map_err(|e| AnswerError::Invalid(e.to_string()))?;
    append(
        chain,
        &answer.run_id,
        attempt,
        ANSWER_SUBJECT,
        detail,
        timestamp,
    )?;
    Ok(())
}

/// Record an answer the question policy gave, by a rule or by a judge (spec
/// 100 section 3.4), durable before this returns: only then may the caller
/// write the file the gate waits for. The question must be open and its
/// attempt live, as for an operator's answer; the answer names no operator
/// and no origin, and its `answerer` must be present.
///
/// # Errors
///
/// [`AnswerError`]; nothing was appended.
pub fn record_policy_answer(
    chain: &mut Chain,
    answer: &Answer,
    timestamp: &str,
) -> Result<(), AnswerError> {
    if answer.answerer.is_none() || !answer.operator.is_empty() || answer.origin.is_some() {
        return Err(AnswerError::Invalid(
            "a policy's answer names its answerer and no operator".to_string(),
        ));
    }
    if answer.reason.trim().is_empty() {
        return Err(AnswerError::Invalid("an answer needs a reason".to_string()));
    }
    let attempt = open_attempt(chain, answer)?;
    let detail = serde_json::to_value(answer).map_err(|e| AnswerError::Invalid(e.to_string()))?;
    append(
        chain,
        &answer.run_id,
        attempt,
        ANSWER_SUBJECT,
        detail,
        timestamp,
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// A question judge's reading (spec 100 sections 3.3 and 3.5).
// ---------------------------------------------------------------------------

/// What a question judge's answer reads as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JudgeWord {
    /// Admit the held call, and no other.
    Allow,
    /// Refuse the held call.
    Deny,
    /// Not an answer: the question stays an operator's.
    NoAnswer,
}

impl JudgeWord {
    /// The decision it is, where it is one.
    #[must_use]
    pub fn decision(self) -> Option<Decision> {
        match self {
            JudgeWord::Allow => Some(Decision::Allow),
            JudgeWord::Deny => Some(Decision::Deny),
            JudgeWord::NoAnswer => None,
        }
    }
}

/// What one question judge's session came to, recorded under
/// [`JUDGE_SUBJECT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JudgeReading {
    /// The question it was asked about.
    pub id: String,
    /// What its answer reads as.
    pub answer: JudgeWord,
    /// Why it is no answer, from spec 082's closed set; `None` for an answer,
    /// and for a judge that itself said `no-answer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<NoAnswer>,
    /// The reason its block gave, where it gave one that reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The session identity its init event reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The adapter the policy named.
    pub adapter: String,
    /// The model its init event reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Why the session failed to launch or was stopped, where it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

/// How a question judge's session ended, as its supervisor observed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JudgeEnd<'a> {
    /// The supervisor counted a refusal, or a tamper finding, for it.
    pub refused: bool,
    /// Its deadline ended it.
    pub timed_out: bool,
    /// It ended with a completed turn.
    pub completed: bool,
    /// The text of its final message, where it sent one.
    pub final_message: Option<&'a str>,
}

/// Read a question judge's end (spec 100 section 3.3), as spec 082 section
/// 3.4 reads a verdict: the supervisor's observations come first and each
/// makes it no answer, whatever the session said; only then is the last
/// fenced JSON block of the final message read. `allow` and `deny` with a
/// reason of at most [`JUDGE_REASON_LIMIT`] bytes are answers; anything else
/// is no answer, `malformed`.
#[must_use]
pub fn read_judge(end: &JudgeEnd<'_>) -> (JudgeWord, Option<NoAnswer>, Option<String>) {
    let none = |why: NoAnswer| (JudgeWord::NoAnswer, Some(why), None);
    if end.refused {
        return none(NoAnswer::JudgeRefused);
    }
    if end.timed_out {
        return none(NoAnswer::Deadline);
    }
    if !end.completed {
        return none(NoAnswer::SessionFailed);
    }
    let Some(message) = end.final_message else {
        return none(NoAnswer::Missing);
    };
    let Some(block) = statecraft_review::verdict::last_block(message)
        .and_then(|block| serde_json::from_str::<Value>(&block).ok())
        .filter(Value::is_object)
    else {
        return none(NoAnswer::Malformed);
    };
    // Spec 116 section 3.3: the block's form is closed. A member other than
    // `answer` and `reason`, one that claims an operator, a scope, another
    // call or a later answer, is a block that does not read, so the question
    // stays a person's rather than half of the block being believed.
    if block
        .as_object()
        .is_some_and(|members| members.keys().any(|k| k != "answer" && k != "reason"))
    {
        return none(NoAnswer::Malformed);
    }
    // The reason is read before the word, on purpose: section 3.3 makes a
    // reason longer than the limit, or one that is not a string, a block that
    // does not read, whatever word it carries. So a `no-answer` with such a
    // reason is `malformed`, exactly as an `allow` with one is; section 5's
    // "carries its reason and no reason from spec 082's set" is about a
    // `no-answer` in a block that reads.
    // A reason that is empty once trimmed is no reason, for every word: an
    // `allow` or `deny` without one is malformed, and a `no-answer` without
    // one is still the judge's own `no-answer`, carrying none.
    let reason = match block.get("reason") {
        Some(Value::String(r)) if r.len() <= JUDGE_REASON_LIMIT => {
            Some(r.trim().to_string()).filter(|r| !r.is_empty())
        }
        None | Some(Value::Null) => None,
        Some(_) => return none(NoAnswer::Malformed),
    };
    let word = match block.get("answer").and_then(Value::as_str) {
        Some("allow") => JudgeWord::Allow,
        Some("deny") => JudgeWord::Deny,
        Some("no-answer") => return (JudgeWord::NoAnswer, None, reason),
        _ => return none(NoAnswer::Malformed),
    };
    match reason {
        Some(reason) => (word, None, Some(reason)),
        None => none(NoAnswer::Malformed),
    }
}

/// The detail of a record under `subject`. A value that does not serialize
/// is an error, never a null detail: a chain entry that says nothing would
/// read as recorded.
fn detail_of<T: Serialize>(subject: &str, value: &T) -> Result<Value, RecordError> {
    serde_json::to_value(value).map_err(|e| RecordError::Unreadable {
        path: subject.to_string(),
        line: 0,
        detail: e.to_string(),
    })
}

/// Record what a question judge's session came to. Answers `false`,
/// appending nothing, for a question that is not recorded or already has a
/// judge reading.
///
/// # Errors
///
/// [`RecordError`], also for a reading that does not serialize; nothing was
/// recorded.
pub fn record_judge(
    chain: &mut Chain,
    reading: &JudgeReading,
    timestamp: &str,
) -> Result<bool, RecordError> {
    let folded = fold(chain);
    let Some(q) = folded.get(&reading.id).filter(|q| q.judged.is_none()) else {
        return Ok(false);
    };
    let detail = detail_of(JUDGE_SUBJECT, reading)?;
    let (run_id, attempt) = (q.run_id.clone(), q.attempt);
    append(chain, &run_id, attempt, JUDGE_SUBJECT, detail, timestamp)?;
    Ok(true)
}

fn moved(
    chain: &mut Chain,
    id: &str,
    state: Moved,
    attestation: Option<&str>,
    why: Option<&str>,
    timestamp: &str,
) -> Result<bool, RecordError> {
    let folded = fold(chain);
    let Some(q) = folded.get(id) else {
        return Ok(false);
    };
    let legal = match state {
        Moved::Expired => q.state == State::Open,
        Moved::AnswerDelivered => q.answer.is_some() && q.answer_delivered_at.is_none(),
    };
    if !legal {
        return Ok(false);
    }
    let detail = serde_json::to_value(StateRecord {
        id: id.to_string(),
        state,
        attestation: attestation.map(str::to_string),
        why: why.map(str::to_string),
    })
    .unwrap_or(Value::Null);
    let (run_id, attempt) = (q.run_id.clone(), q.attempt);
    append(chain, &run_id, attempt, STATE_SUBJECT, detail, timestamp)?;
    Ok(true)
}

/// Record an open question `expired`, and why ([`EXPIRY_PASSED`] or
/// [`ATTEMPT_ENDED`]). Answers `false`, appending nothing, for a question
/// that is not open.
///
/// # Errors
///
/// [`RecordError`]; nothing was recorded.
pub fn expire(
    chain: &mut Chain,
    id: &str,
    why: &str,
    timestamp: &str,
) -> Result<bool, RecordError> {
    moved(chain, id, Moved::Expired, None, Some(why), timestamp)
}

/// Record that the gate's log says an answered question's answer reached the
/// gate, labelled [`CHILD_ATTESTED`]. Answers `false`, appending nothing, for
/// a question with no answer or one already recorded delivered.
///
/// # Errors
///
/// [`RecordError`]; nothing was recorded.
pub fn delivered(chain: &mut Chain, id: &str, timestamp: &str) -> Result<bool, RecordError> {
    moved(
        chain,
        id,
        Moved::AnswerDelivered,
        Some(CHILD_ATTESTED),
        None,
        timestamp,
    )
}

/// The tool call identities of an attempt's questions an operator denied,
/// with each question's identity: what
/// [`crate::refusal::Accounting::observe_stream`] leaves out of the count
/// (section 3.5).
#[must_use]
pub fn denied_calls(chain: &Chain, run_id: &str, attempt: u32) -> Vec<crate::refusal::DeniedCall> {
    fold(chain)
        .for_attempt(run_id, attempt)
        .filter(|q| q.state == State::Denied)
        .map(|q| crate::refusal::DeniedCall {
            question_id: q.id.clone(),
            tool_use_id: q.call.tool_use_id.clone(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The budget clock (section 3.7).
// ---------------------------------------------------------------------------

/// The time an attempt spent with a question open, which its budget does not
/// count: an operator's delay is not charged to the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BudgetClock {
    closed: Duration,
    open_since: Option<Instant>,
}

impl BudgetClock {
    /// A clock that has waited for nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A question opened at `at`. A second opening while one is open changes
    /// nothing: only one question is open at a time.
    pub fn open(&mut self, at: Instant) {
        if self.open_since.is_none() {
            self.open_since = Some(at);
        }
    }

    /// The open question was answered or expired at `at`.
    pub fn close(&mut self, at: Instant) {
        if let Some(since) = self.open_since.take() {
            self.closed += at.saturating_duration_since(since);
        }
    }

    /// Whether a question is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open_since.is_some()
    }

    /// The time spent waiting as of `now`: every closed wait, and the open
    /// one so far.
    #[must_use]
    pub fn waiting(&self, now: Instant) -> Duration {
        self.closed
            + self
                .open_since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }

    /// The time the budget counts as of `now`, for an attempt spawned at
    /// `spawned`: wall-clock time less the time questions were open.
    #[must_use]
    pub fn used(&self, spawned: Instant, now: Instant) -> Duration {
        now.saturating_duration_since(spawned)
            .saturating_sub(self.waiting(now))
    }
}

// ---------------------------------------------------------------------------
// Answers queued while a live run holds the lock (section 3.5).
// ---------------------------------------------------------------------------

/// Where `run answer` requests wait for the supervisor: beside the chain and
/// the halt, operation and input queues, in the product home, outside any
/// target and the confinement.
#[must_use]
pub fn requests_dir(home: &std::path::Path, target: &std::path::Path) -> std::path::PathBuf {
    crate::record::chain_path(home, target).with_extension("answer-requests")
}

/// Why a request could not be queued, listed or removed.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    /// A request file, or its directory, could not be written, read or
    /// removed.
    #[error("the answer request {path} could not be {what}: {source}")]
    Io {
        /// The file or directory.
        path: String,
        /// `queued`, `read` or `removed after it was applied`.
        what: &'static str,
        /// Why.
        source: std::io::Error,
    },
    /// The record could not be written.
    #[error(transparent)]
    Record(#[from] RecordError),
}

fn io_error(
    path: &std::path::Path,
    what: &'static str,
) -> impl FnOnce(std::io::Error) -> QueueError {
    let path = path.display().to_string();
    move |source| QueueError::Io { path, what, source }
}

/// A request that carries expected state (spec 188 section 3.1 rule 3). One
/// without is the answer alone, as it always was. A binary older than the
/// operands does not read this form, and leaves the file unapplied.
#[derive(Serialize)]
struct Expecting<'a> {
    answer: &'a Answer,
    expected: &'a Expected,
}

/// [`Expecting`], read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectingRead {
    answer: Answer,
    expected: Expected,
}

/// One request file's bytes: the answer, and what it was given for.
fn read_request(bytes: &[u8]) -> Result<(Answer, Expected), serde_json::Error> {
    match serde_json::from_slice::<ExpectingRead>(bytes) {
        Ok(r) => Ok((r.answer, r.expected)),
        Err(_) => Ok((serde_json::from_slice(bytes)?, Expected::default())),
    }
}

/// Queue an answer for the supervisor holding the lock. Returns the request's
/// path once it and its directory entry are durable.
///
/// # Errors
///
/// [`QueueError::Io`]; nothing is queued.
pub fn queue(
    home: &std::path::Path,
    target: &std::path::Path,
    answer: &Answer,
) -> Result<std::path::PathBuf, QueueError> {
    queue_expecting(home, target, answer, &Expected::default())
}

/// [`queue`], with the state the answer was given for, which the supervisor
/// compares again before it appends (spec 188 section 3.1 rule 3).
///
/// # Errors
///
/// [`QueueError::Io`]; nothing is queued.
pub fn queue_expecting(
    home: &std::path::Path,
    target: &std::path::Path,
    answer: &Answer,
    expected: &Expected,
) -> Result<std::path::PathBuf, QueueError> {
    let mut bytes = if *expected == Expected::default() {
        serde_json::to_vec(answer)
    } else {
        serde_json::to_vec(&Expecting { answer, expected })
    }
    .unwrap_or_default();
    bytes.push(b'\n');
    crate::halt::publish_request(&requests_dir(home, target), &bytes)
        .map_err(|(path, e)| io_error(&path, "queued")(e))
}

/// The queued answers, oldest first, and the files that did not read.
#[derive(Debug, Default)]
pub struct Pending {
    /// Every request that reads, oldest first.
    pub requests: Vec<(std::path::PathBuf, Answer, Expected)>,
    /// Why each file that does not read was skipped. It is left in place and
    /// answers nothing.
    pub unreadable: Vec<String>,
}

/// Every queued answer, oldest first.
///
/// # Errors
///
/// [`QueueError::Io`] when the directory cannot be listed.
pub fn pending(home: &std::path::Path, target: &std::path::Path) -> Result<Pending, QueueError> {
    let dir = requests_dir(home, target);
    let paths = crate::halt::listed_requests(&dir).map_err(io_error(&dir, "read"))?;
    let mut out = Pending::default();
    for path in paths {
        let read = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| read_request(&bytes).map_err(|e| e.to_string()));
        match read {
            Ok((answer, expected)) => out.requests.push((path, answer, expected)),
            Err(why) => out.unreadable.push(format!(
                "the answer request {} does not read: {why}",
                path.display()
            )),
        }
    }
    Ok(out)
}

/// What taking one queued answer came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    /// Whether this take appended the answer.
    pub recorded: bool,
    /// Whether the record already held this exact answer, applied by a writer
    /// that could not then remove its file; nothing was appended.
    pub already_recorded: bool,
    /// Why the answer was not recorded: [`AnswerError::refusal`]. Nothing was
    /// appended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<Value>,
}

/// One queued answer taken, and what it came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// The answer.
    pub answer: Answer,
    /// What it came to.
    pub taken: Taken,
}

/// What [`apply_pending`] did.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drained {
    /// Each answer taken, oldest first.
    pub applied: Vec<Applied>,
    /// Why each file that does not read was skipped and left in place.
    pub unreadable: Vec<String>,
}

/// Record one answer, or say why not. The caller holds the repository lock.
///
/// # Errors
///
/// [`RecordError`] when the append fails.
pub fn take(
    chain: &mut Chain,
    answer: &Answer,
    now: i64,
    timestamp: &str,
) -> Result<Taken, RecordError> {
    take_expecting(chain, answer, &Expected::default(), now, timestamp)
}

/// [`take`], for an answer given for `expected`. The caller holds the
/// repository lock, so what is compared is what the append follows.
///
/// # Errors
///
/// [`RecordError`] when the append fails.
pub fn take_expecting(
    chain: &mut Chain,
    answer: &Answer,
    expected: &Expected,
    now: i64,
    timestamp: &str,
) -> Result<Taken, RecordError> {
    let mut taken = Taken {
        recorded: false,
        already_recorded: false,
        refused: None,
    };
    if fold(chain)
        .get(&answer.question_id)
        .is_some_and(|q| q.answer.as_ref() == Some(answer))
    {
        taken.already_recorded = true;
        return Ok(taken);
    }
    let recorded = expected
        .compare(chain, answer)
        .and_then(|()| record_answer(chain, answer, now, timestamp));
    match recorded {
        Ok(()) => taken.recorded = true,
        Err(AnswerError::Record(e)) => return Err(e),
        Err(e) => {
            taken.refused = Some(e.refusal());
        }
    }
    Ok(taken)
}

/// Take every queued answer, oldest first, and remove each file once what it
/// appended is durable. The caller holds the repository lock: the supervisor
/// of a live attempt at each poll, or `run answer` before it decides, so a
/// request no supervisor lived to apply is refused in the record's terms and
/// not left behind. A file that does not read is skipped, left in place and
/// reported.
///
/// # Errors
///
/// [`QueueError::Record`] when an append fails, and [`QueueError::Io`] when
/// the directory cannot be listed or a taken file cannot be removed; what was
/// appended stands, and taking it again appends nothing.
pub fn apply_pending(
    chain: &mut Chain,
    home: &std::path::Path,
    target: &std::path::Path,
    now: i64,
    timestamp: &str,
) -> Result<Drained, QueueError> {
    let pending = pending(home, target)?;
    let mut drained = Drained {
        unreadable: pending.unreadable,
        ..Drained::default()
    };
    for (path, answer, expected) in pending.requests {
        let taken = take_expecting(chain, &answer, &expected, now, timestamp)?;
        drained.applied.push(Applied { answer, taken });
        crate::halt::remove_request(&path)
            .map_err(io_error(&path, "removed after it was applied"))?;
    }
    Ok(drained)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A record's detail that does not serialize is an error naming its
    /// subject, so `record_judge` appends nothing rather than a null entry.
    #[test]
    fn a_detail_that_does_not_serialize_is_an_error_and_never_null() {
        // A JSON object's keys are strings, so this map has no JSON form.
        let unserializable = BTreeMap::from([((1_u8, 2_u8), 3_u8)]);
        let err = detail_of(JUDGE_SUBJECT, &unserializable).unwrap_err();
        assert!(
            matches!(&err, RecordError::Unreadable { path, .. } if path == JUDGE_SUBJECT),
            "{err}"
        );
        assert_eq!(
            detail_of(JUDGE_SUBJECT, &BTreeMap::from([("a", 1_u8)])).unwrap(),
            serde_json::json!({ "a": 1 })
        );
    }
}
