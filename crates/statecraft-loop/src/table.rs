//! The two closed vocabularies the driver follows, and the steps they select
//! (spec 083 sections 3.5 and 3.6).
//!
//! The driver owns neither vocabulary. `next` is spec 082 section 3.11's and
//! the action is spec 063 section 3.6's; a word outside either set is not
//! guessed at, and the driver stops `failed` on it.

use serde::{Deserialize, Serialize};

/// `review show`'s `next` word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Next {
    /// No acceptance in force.
    Accept,
    /// Accepted, and a slot is owed.
    Judge,
    /// Every slot returned and nothing is decided.
    Decide,
    /// A person is needed.
    Operator,
    /// Held with findings, under the bound.
    Rework,
    /// Decided `land`, not delivered.
    Deliver,
    /// Delivered and open.
    Land,
    /// Delivered, and the end of the pull request is not recorded.
    Record,
    /// Merged and recorded.
    Done,
    /// The pull request was closed unmerged.
    Closed,
}

impl Next {
    /// Every word, in spec 082's order.
    pub const ALL: [Next; 10] = [
        Next::Accept,
        Next::Judge,
        Next::Decide,
        Next::Operator,
        Next::Rework,
        Next::Deliver,
        Next::Land,
        Next::Record,
        Next::Done,
        Next::Closed,
    ];

    /// The word as `review show` spells it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Next::Accept => "accept",
            Next::Judge => "judge",
            Next::Decide => "decide",
            Next::Operator => "operator",
            Next::Rework => "rework",
            Next::Deliver => "deliver",
            Next::Land => "land",
            Next::Record => "record",
            Next::Done => "done",
            Next::Closed => "closed",
        }
    }

    /// Read a word; `None` for anything outside the set.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|n| n.word() == word)
    }

    /// Whether the run has ended: nothing more is done for it by anyone's
    /// step table.
    #[must_use]
    pub fn ended(self) -> bool {
        matches!(self, Next::Done | Next::Closed)
    }

    /// Whether the run is in the land stage of section 3.6.
    #[must_use]
    pub fn delivered(self) -> bool {
        matches!(self, Next::Land | Next::Record)
    }
}

/// `land status`'s action for one pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// Retarget onto the default branch.
    Retarget,
    /// The owner's approval is waiting.
    Approve,
    /// A check or the review failed it.
    Fix,
    /// Behind the default branch.
    Update,
    /// The review passed: enable auto-merge.
    Arm,
    /// Armed, and something failed.
    Hazard,
    /// A check or the review is still running.
    Running,
    /// Armed and waiting to merge.
    Merging,
    /// Stacked on another pull request.
    Stacked,
    /// A draft.
    Draft,
}

impl Action {
    /// Every action, in spec 063's order.
    pub const ALL: [Action; 10] = [
        Action::Retarget,
        Action::Approve,
        Action::Fix,
        Action::Update,
        Action::Arm,
        Action::Hazard,
        Action::Running,
        Action::Merging,
        Action::Stacked,
        Action::Draft,
    ];

    /// The action as `land status` spells it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Action::Retarget => "retarget",
            Action::Approve => "approve",
            Action::Fix => "fix",
            Action::Update => "update",
            Action::Arm => "arm",
            Action::Hazard => "hazard",
            Action::Running => "running",
            Action::Merging => "merging",
            Action::Stacked => "stacked",
            Action::Draft => "draft",
        }
    }

    /// Read a word; `None` for anything outside the set.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.word() == word)
    }
}

/// A step: one verb the driver invokes, or the base step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Section 3.7: fetch, and fast-forward a clean default branch.
    Base,
    /// `run <path> <spec-id>` with the committed work order's flags.
    Run,
    /// `accept` for the run's latest attempt.
    Accept,
    /// `review run`.
    Judge,
    /// `review decide`.
    Decide,
    /// `run --rework`.
    Rework,
    /// `land open`.
    Deliver,
    /// `land record`.
    LandRecord,
    /// `land status`.
    LandStatus,
    /// `land arm`.
    LandArm,
    /// `land wait`.
    LandWait,
}

impl Step {
    /// The step word the record carries.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Step::Base => "base",
            Step::Run => "run",
            Step::Accept => "accept",
            Step::Judge => "judge",
            Step::Decide => "decide",
            Step::Rework => "rework",
            Step::Deliver => "deliver",
            Step::LandRecord => "land-record",
            Step::LandStatus => "land-status",
            Step::LandArm => "land-arm",
            Step::LandWait => "land-wait",
        }
    }
}

impl Step {
    /// The verb the step invokes, as an operator types it.
    #[must_use]
    pub fn verb(self) -> &'static str {
        match self {
            Step::Base => "git fetch",
            Step::Run => "run",
            Step::Accept => "accept",
            Step::Judge => "review run",
            Step::Decide => "review decide",
            Step::Rework => "run --rework",
            Step::Deliver => "land open",
            Step::LandRecord => "land record",
            Step::LandStatus => "land status",
            Step::LandArm => "land arm",
            Step::LandWait => "land wait",
        }
    }
}

/// What the driver does for a `next` word (section 3.5's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selected {
    /// Invoke this verb.
    Invoke(Step),
    /// Enter the land stage of section 3.6.
    LandStage,
    /// The iteration ends `done`.
    Done,
    /// Stop `operator-required`, `closed`.
    Closed,
    /// Stop `operator-required`, with `review show`'s `nextReason`.
    Operator,
}

/// Section 3.5's table, whole.
#[must_use]
pub fn select(next: Next) -> Selected {
    match next {
        Next::Accept => Selected::Invoke(Step::Accept),
        Next::Judge => Selected::Invoke(Step::Judge),
        Next::Decide => Selected::Invoke(Step::Decide),
        Next::Rework => Selected::Invoke(Step::Rework),
        Next::Deliver => Selected::Invoke(Step::Deliver),
        Next::Land | Next::Record => Selected::LandStage,
        Next::Done => Selected::Done,
        Next::Closed => Selected::Closed,
        Next::Operator => Selected::Operator,
    }
}

/// What the driver does for a delivered pull request's action (section 3.6
/// rule 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// `land arm` at the delivered head.
    Arm,
    /// `land wait --until <event>`.
    Wait(&'static str),
    /// Stop `operator-required`, `review-exception`.
    ReviewException,
    /// Stop `delivery-failed`, with the action.
    DeliveryFailed,
    /// Stop `operator-required`, `land-<action>`.
    Operator,
}

/// Section 3.6 rule 2's table, whole.
#[must_use]
pub fn landing(action: Action) -> Landing {
    match action {
        Action::Arm => Landing::Arm,
        Action::Running => Landing::Wait("changed"),
        Action::Merging => Landing::Wait("landed"),
        Action::Approve => Landing::ReviewException,
        Action::Fix | Action::Hazard => Landing::DeliveryFailed,
        Action::Update | Action::Retarget | Action::Stacked | Action::Draft => Landing::Operator,
    }
}
