//! Refusal accounting, owned by the supervisor.
//!
//! Spec 003 section 3.5. The count and a bounded sample are derived by the
//! supervisor from the adapter's **structured event stream**, independently of
//! the adapter's classification of its own termination, the supervised
//! process's exit code, and anything the supervised process says about itself.
//!
//! A refusal followed by a `completed` turn is therefore evidence and not
//! silence, which is the concrete failure the archived predecessor measured
//! before its spec 129.

use crate::attempt::Outcome;
use serde::{Deserialize, Serialize};

/// How many refusals are kept as examples.
///
/// Bounded because the count is the fact and the sample is the illustration: an
/// unbounded sample turns a record into a log.
pub const SAMPLE_LIMIT: usize = 8;

/// One refusal observed on the event stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalEvent {
    /// What refused.
    pub guard: String,
    /// What it refused, in one line.
    pub detail: String,
}

/// The supervisor's accounting for one attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounting {
    /// Every refusal counted, not only the sampled ones.
    pub count: u32,
    /// Up to [`SAMPLE_LIMIT`] examples.
    pub sample: Vec<RefusalEvent>,
    /// Section 3.5.1 rule 2: every structured request to write a protected
    /// path, beside the count, which it does not change. Its presence marks a
    /// record checked under that section (rule 4); a record written before it
    /// carried `tamper_attempts`, which no build ever filled, or neither.
    #[serde(rename = "tamperFindings")]
    pub tamper_findings: Vec<crate::tamper::WriteRequest>,
    /// Section 3.5.1 rule 6: each kind's answer for this attempt.
    #[serde(rename = "tamperAnswers")]
    pub tamper_answers: crate::tamper::Answers,
    /// Spec 080 section 3.5: each blocked call that was an operator's denial
    /// of a question, beside the count, which leaves it out. Absent from a
    /// record with none, so a record written before that section reads and
    /// writes as it did.
    #[serde(
        rename = "operatorDenials",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub operator_denials: Vec<OperatorDenial>,
}

/// One question an operator denied, as [`Accounting::observe_stream`] is told
/// of it: the question and the tool call identity the provider gave the held
/// call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeniedCall {
    /// The question, `question-NNNNNN`.
    pub question_id: String,
    /// The denied call's identity.
    pub tool_use_id: String,
}

/// A stream refusal that was the operator's decision about one call (spec 080
/// section 3.5): recorded, and not counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorDenial {
    /// The question the operator denied.
    pub question_id: String,
    /// The denied call's identity.
    pub tool_use_id: String,
    /// The refusal as the stream reported it.
    pub refusal: RefusalEvent,
}

/// The tool call identity a stream refusal names, where it names one: the
/// `tool_use_id` member of a `detail` that is a JSON object, which is how an
/// adapter reports a provider's own denial record. A refusal that names none
/// is nobody's denied question.
#[must_use]
pub fn tool_use_id_of(event: &RefusalEvent) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(&event.detail)
        .ok()?
        .get("tool_use_id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

impl Accounting {
    /// Count a refusal observed on the stream.
    pub fn observe(&mut self, event: RefusalEvent) {
        self.count += 1;
        if self.sample.len() < SAMPLE_LIMIT {
            self.sample.push(event);
        }
    }

    /// Observe a refusal from the stream, leaving out of the count one that
    /// is an operator's denial of a question (spec 080 section 3.5): a
    /// refusal naming the tool call identity of a denied question is the
    /// operator's decision about that call, not a guard's, and is recorded
    /// under `operatorDenials` instead. Every other refusal is counted as
    /// [`Accounting::observe`] counts it.
    pub fn observe_stream(&mut self, event: RefusalEvent, denied: &[DeniedCall]) {
        let matched = tool_use_id_of(&event)
            .and_then(|id| denied.iter().find(|d| d.tool_use_id == id).cloned());
        match matched {
            Some(d) => self.operator_denials.push(OperatorDenial {
                question_id: d.question_id,
                tool_use_id: d.tool_use_id,
                refusal: event,
            }),
            None => self.observe(event),
        }
    }

    /// Accounting for an attempt refused before any process existed, so
    /// both kinds of section 3.5.1 are established and empty.
    pub fn without_process() -> Self {
        Self {
            tamper_answers: crate::tamper::Answers::without_process(),
            ..Self::default()
        }
    }

    /// Whether any refusal was counted.
    pub fn any(&self) -> bool {
        self.count > 0
    }
}

/// Decide an attempt's outcome from the supervisor's own accounting.
///
/// The rule that matters: a refusal recorded beside an otherwise completed turn
/// still makes the attempt `refused`, and the completed turn is retained beside
/// it. The adapter's own verdict and the process's exit code are arguments here,
/// not authorities: neither can turn a counted refusal into a pass.
pub fn decide(adapter_said: Outcome, accounting: &Accounting) -> Outcome {
    if accounting.any() {
        return Outcome::Refused;
    }
    adapter_said
}

/// An adapter's `refused` reading that rests on the denial entries of the
/// provider's own terminal record and on nothing else (spec 080 section 3.5).
///
/// The adapter reads a terminal that reports any denial as `refused`, and it
/// cannot know which denials were an operator's answer to a question: that is
/// the run record's to say. So it states what it read the denials as, by the
/// tool call identity of each, and the outcome its mapping gives the same
/// terminal without them; [`decide_with_denials`] reconciles the two against
/// the operator denials the accounting recorded. An adapter whose `refused`
/// reading rests on anything else gives none of this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDenials {
    /// The tool call identity of each denial the terminal reported, in its
    /// order. An entry that named no identity is an empty string, which
    /// matches nothing.
    pub tool_use_ids: Vec<String>,
    /// The outcome the adapter's mapping gives the terminal without them.
    pub otherwise: Outcome,
}

impl ProviderDenials {
    /// Whether every denial is an operator's denial of a question, by the
    /// tool call identity the accounting recorded for it under
    /// `operatorDenials`. Strict, and closed on anything it cannot match: no
    /// denial at all, an empty identity, or one identity that no operator
    /// denial names is `false`.
    #[must_use]
    pub fn all_operators(&self, accounting: &Accounting) -> bool {
        !self.tool_use_ids.is_empty()
            && self.tool_use_ids.iter().all(|id| {
                !id.is_empty()
                    && accounting
                        .operator_denials
                        .iter()
                        .any(|d| d.tool_use_id == *id)
            })
    }
}

/// Decide an attempt's outcome as [`decide`] does, and then reconcile an
/// adapter's `refused` that rests only on the provider's denials (spec 080
/// section 3.5 and R-4: an attempt whose only blocked calls were denied by
/// its operator is not `refused` on their account).
///
/// The reconciliation applies only when all of these hold, and the attempt
/// is `refused` otherwise, exactly as [`decide`] would make it:
///
/// - the supervisor counted no refusal, so no guard, confinement, floor or
///   other refusal stands beside the denials;
/// - the adapter read `refused` and said that reading rests on the
///   provider's denials alone ([`ProviderDenials`]);
/// - every one of those denials is an operator's denial of a question,
///   matched by its tool call identity ([`ProviderDenials::all_operators`]).
///
/// The outcome is then the one the adapter's mapping gives without the
/// denials: what the attempt would have been had they not been reported.
#[must_use]
pub fn decide_with_denials(
    adapter_said: Outcome,
    denials: Option<&ProviderDenials>,
    accounting: &Accounting,
) -> Outcome {
    let decided = decide(adapter_said, accounting);
    if decided != Outcome::Refused || accounting.any() || adapter_said != Outcome::Refused {
        return decided;
    }
    match denials {
        Some(d) if d.otherwise != Outcome::Refused && d.all_operators(accounting) => d.otherwise,
        _ => decided,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(n: usize) -> RefusalEvent {
        RefusalEvent {
            guard: format!("guard-{n}"),
            detail: "refused".into(),
        }
    }

    #[test]
    fn a_refusal_beside_a_completed_turn_makes_the_attempt_refused() {
        let mut a = Accounting::default();
        a.observe(refusal(1));
        assert_eq!(decide(Outcome::Completed, &a), Outcome::Refused);
    }

    #[test]
    fn with_no_refusals_the_adapters_own_outcome_stands() {
        let a = Accounting::default();
        assert_eq!(decide(Outcome::Completed, &a), Outcome::Completed);
        assert_eq!(decide(Outcome::Failed, &a), Outcome::Failed);
    }

    #[test]
    fn an_operators_denial_is_recorded_beside_the_count_and_is_not_a_refusal() {
        let denied = [DeniedCall {
            question_id: "question-000001".into(),
            tool_use_id: "toolu_denied".into(),
        }];
        let stream = |id: &str| RefusalEvent {
            guard: "permission-denial/Bash".into(),
            detail: format!(r#"{{"tool_name":"Bash","tool_use_id":"{id}","tool_input":{{}}}}"#),
        };
        let mut a = Accounting::default();
        a.observe_stream(stream("toolu_denied"), &denied);
        assert_eq!(a.count, 0);
        assert_eq!(decide(Outcome::Completed, &a), Outcome::Completed);
        assert_eq!(a.operator_denials[0].question_id, "question-000001");
        // Another call, and a refusal that names no call, are counted.
        a.observe_stream(stream("toolu_other"), &denied);
        a.observe_stream(refusal(1), &denied);
        assert_eq!(a.count, 2);
        assert_eq!(decide(Outcome::Completed, &a), Outcome::Refused);
    }

    /// The accounting a supervisor keeps for a terminal whose denials are
    /// `ids`, `denied` being the calls whose questions an operator denied.
    fn observed(ids: &[&str], denied: &[(&str, &str)]) -> Accounting {
        let denied: Vec<DeniedCall> = denied
            .iter()
            .map(|(question, id)| DeniedCall {
                question_id: (*question).into(),
                tool_use_id: (*id).into(),
            })
            .collect();
        let mut a = Accounting::default();
        for id in ids {
            a.observe_stream(
                RefusalEvent {
                    guard: "permission-denial/Write".into(),
                    detail: format!(
                        r#"{{"tool_name":"Write","tool_use_id":"{id}","tool_input":{{}}}}"#
                    ),
                },
                &denied,
            );
        }
        a
    }

    fn denials(ids: &[&str], otherwise: Outcome) -> ProviderDenials {
        ProviderDenials {
            tool_use_ids: ids.iter().map(|id| (*id).to_string()).collect(),
            otherwise,
        }
    }

    /// Spec 080 R-4: a terminal whose every denial is an operator's denial of
    /// a question is what it would be without them, the completion and the
    /// interruption alike.
    #[test]
    fn a_refused_reading_resting_only_on_operator_denials_is_what_it_would_be_without_them() {
        let denied = [
            ("question-000001", "toolu_a"),
            ("question-000002", "toolu_b"),
        ];
        let a = observed(&["toolu_a", "toolu_b"], &denied);
        assert_eq!(a.count, 0);
        for otherwise in [Outcome::Completed, Outcome::Interrupted] {
            let d = denials(&["toolu_a", "toolu_b"], otherwise);
            assert!(d.all_operators(&a));
            assert_eq!(
                decide_with_denials(Outcome::Refused, Some(&d), &a),
                otherwise
            );
        }
    }

    /// One denial no operator answered, among operator denials, keeps the
    /// attempt refused: it is counted, and the reconciliation never applies
    /// beside a counted refusal.
    #[test]
    fn one_unmatched_denial_among_operator_denials_is_refused() {
        let denied = [("question-000001", "toolu_a")];
        let a = observed(&["toolu_a", "toolu_guard"], &denied);
        assert_eq!(a.count, 1);
        let d = denials(&["toolu_a", "toolu_guard"], Outcome::Completed);
        assert!(!d.all_operators(&a));
        assert_eq!(
            decide_with_denials(Outcome::Refused, Some(&d), &a),
            Outcome::Refused
        );
    }

    /// Closed on anything that cannot be matched, even with nothing counted:
    /// a terminal denial the accounting never saw as an operator's, a denial
    /// with no identity, no denial at all, an adapter that did not say its
    /// refusal rests on denials, and a reading whose outcome without them is
    /// itself a refusal.
    #[test]
    fn a_denial_that_cannot_be_matched_to_an_operators_answer_stays_refused() {
        let denied = [("question-000001", "toolu_a")];
        let a = observed(&["toolu_a"], &denied);
        assert_eq!(a.count, 0);
        for d in [
            denials(&["toolu_a", "toolu_unseen"], Outcome::Completed),
            denials(&["toolu_a", ""], Outcome::Completed),
            denials(&[], Outcome::Completed),
            denials(&["toolu_a"], Outcome::Refused),
        ] {
            assert_eq!(
                decide_with_denials(Outcome::Refused, Some(&d), &a),
                Outcome::Refused,
                "{d:?}"
            );
        }
        assert_eq!(
            decide_with_denials(Outcome::Refused, None, &a),
            Outcome::Refused
        );
        // An operator denial recorded for another call does not match.
        let elsewhere = observed(&["toolu_b"], &denied);
        assert_eq!(
            decide_with_denials(
                Outcome::Refused,
                Some(&denials(&["toolu_b"], Outcome::Completed)),
                &elsewhere
            ),
            Outcome::Refused
        );
    }

    /// With no denials the decision is [`decide`]'s, unchanged, and a
    /// reading other than `refused` is never moved by the reconciliation.
    #[test]
    fn with_no_denials_the_decision_is_unchanged() {
        let none = Accounting::default();
        for said in [
            Outcome::Completed,
            Outcome::Failed,
            Outcome::Interrupted,
            Outcome::Cancelled,
            Outcome::Refused,
        ] {
            assert_eq!(decide_with_denials(said, None, &none), decide(said, &none));
        }
        let a = observed(&["toolu_a"], &[("question-000001", "toolu_a")]);
        let d = denials(&["toolu_a"], Outcome::Completed);
        assert_eq!(
            decide_with_denials(Outcome::Interrupted, Some(&d), &a),
            Outcome::Interrupted
        );
        assert_eq!(
            decide_with_denials(Outcome::Cancelled, Some(&d), &a),
            Outcome::Cancelled
        );
    }

    #[test]
    fn a_record_with_no_operator_denial_reads_and_writes_as_before() {
        let a = Accounting::default();
        let wire = serde_json::to_value(&a).unwrap();
        assert!(wire.get("operatorDenials").is_none(), "{wire}");
        let read: Accounting = serde_json::from_value(wire).unwrap();
        assert_eq!(read, a);
    }

    #[test]
    fn the_sample_is_bounded_and_the_count_is_not() {
        let mut a = Accounting::default();
        for i in 0..(SAMPLE_LIMIT + 5) {
            a.observe(refusal(i));
        }
        assert_eq!(a.count as usize, SAMPLE_LIMIT + 5);
        assert_eq!(a.sample.len(), SAMPLE_LIMIT);
    }

    #[test]
    fn a_tamper_finding_is_recorded_beside_the_count_and_does_not_change_it() {
        let mut a = Accounting::default();
        a.tamper_findings.push(crate::tamper::WriteRequest {
            kind: "write-request".into(),
            target: "/home/records/x.jsonl".into(),
            resolved: "/home/records/x.jsonl".into(),
            tool: "Write".into(),
            tool_use_id: "toolu_1".into(),
            classification: crate::tamper::Classification::Executed,
        });
        assert_eq!(a.count, 0);
        assert_eq!(decide(Outcome::Completed, &a), Outcome::Completed);
        let wire = serde_json::to_value(&a).unwrap();
        assert_eq!(wire["tamperFindings"][0]["toolUseId"], "toolu_1");
        assert_eq!(wire["tamperAnswers"]["writeRequest"], "unknown");
        assert!(wire.get("tamper_attempts").is_none());
    }
}
