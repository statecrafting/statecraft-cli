//! The stop vocabulary (spec 083 section 3.8).
//!
//! Every invocation ends in exactly one stop: a word from a closed set, a
//! reason from that word's set, and the detail the verb that caused it
//! returned. A stop changes nothing: the run is where the last verb left it.

use serde::{Deserialize, Serialize};

/// The stop word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Word {
    /// No admitted ready row.
    Idle,
    /// The bound on iterations was reached.
    Bound,
    /// A delivered pull request was still in flight when the wait was spent.
    Waiting,
    /// The record names a state only a person moves.
    OperatorRequired,
    /// The delivered pull request's check or hosted review failed it.
    DeliveryFailed,
    /// A halt denies run admission or dispatch.
    Halted,
    /// The project is not armed.
    NotArmed,
    /// The base holds no well-formed `loop` member.
    NotConfigured,
    /// Admission, the base step or an invoked verb refused.
    Refused,
    /// A verb failed, the record could not be written, or nothing progressed.
    Failed,
}

impl Word {
    /// The word as it is printed and recorded.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Word::Idle => "idle",
            Word::Bound => "bound",
            Word::Waiting => "waiting",
            Word::OperatorRequired => "operator-required",
            Word::DeliveryFailed => "delivery-failed",
            Word::Halted => "halted",
            Word::NotArmed => "not-armed",
            Word::NotConfigured => "not-configured",
            Word::Refused => "refused",
            Word::Failed => "failed",
        }
    }
}

/// `failed`'s reason when a step returned and neither the run's version nor
/// `next` moved (section 3.5 rule 2).
pub const NO_PROGRESS: &str = "no-progress";
/// `failed`'s reason when a loop record could not be written.
pub const RECORD_UNWRITABLE: &str = "record-unwritable";
/// `failed`'s reason when the base step's fetch failed.
pub const FETCH_FAILED: &str = "fetch-failed";
/// The reason a base step refuses with when the declaration it left at
/// `HEAD` carries no well-formed `loop` member; the driver stops
/// `not-configured`, naming the member the step's detail gives.
pub const NOT_CONFIGURED: &str = "not-configured";
/// `operator-required` when the merged spec is still offered as ready.
pub const STILL_READY: &str = "still-ready";
/// `operator-required` when the pull request was closed unmerged.
pub const CLOSED: &str = "closed";
/// `operator-required` when a run waits on the owner's Environment.
pub const REVIEW_EXCEPTION: &str = "review-exception";
/// `operator-required` where `land arm` would act on a delegated run's pull
/// request (spec 154 section 3.12).
pub const LAND_ARM_DELEGATED: &str = "land-arm-delegated";
/// `operator-required` when another run of the spec has not ended (spec 154
/// section 5 item 9).
pub const OTHER_RUN_OPEN: &str = "other-run-open";

/// Spec 154 section 3.12: the stop for a word that kept an attempt under a
/// delegation from starting or ended one, and for this product's own
/// [`OTHER_RUN_OPEN`]; `None` for every word that is a refusal.
#[must_use]
pub fn of_delegation(word: &str) -> Option<Word> {
    match word {
        "delegation-lease-held" | "rate-limited" => Some(Word::Waiting),
        "delegation-host-unbound"
        | "delegation-revoked"
        | "delegation-expired"
        | OTHER_RUN_OPEN => Some(Word::OperatorRequired),
        _ => None,
    }
}

/// A stop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// The word.
    pub word: Word,
    /// The reason, from the word's closed set.
    pub reason: Option<String>,
    /// The detail the verb that caused the stop returned.
    pub detail: Option<String>,
    /// The run the stop concerns.
    pub run: Option<String>,
    /// The spec the stop concerns.
    pub spec: Option<String>,
}

impl Stop {
    /// A stop with a word and nothing else.
    #[must_use]
    pub fn new(word: Word) -> Self {
        Self {
            word,
            reason: None,
            detail: None,
            run: None,
            spec: None,
        }
    }

    /// With a reason.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// With a detail.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The exit code, in spec 006 section 3.3's vocabulary (section 3.13).
    ///
    /// 2 says nothing was done, so `halted` and `refused` reached after at
    /// least one step are a finding, 1, and the caller reads the word.
    #[must_use]
    pub fn exit(&self, any_step: bool) -> i32 {
        match self.word {
            Word::Idle | Word::Bound => 0,
            Word::Waiting | Word::OperatorRequired | Word::DeliveryFailed => 1,
            Word::NotArmed | Word::NotConfigured => 2,
            Word::Halted | Word::Refused => {
                if any_step {
                    1
                } else {
                    2
                }
            }
            Word::Failed => 4,
        }
    }
}
