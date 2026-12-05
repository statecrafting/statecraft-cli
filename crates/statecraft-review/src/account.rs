//! The next step (spec 082 section 3.11).
//!
//! `review show` answers one word from a closed set, and a driver branches on
//! it. The word is computed from what the record holds and nothing else.

use serde::{Deserialize, Serialize};

/// What a caller does next.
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
    /// Delivered and open: spec 063's verbs.
    Land,
    /// Delivered, and the end of the pull request is not recorded.
    Record,
    /// Merged and recorded.
    Done,
    /// The pull request was closed unmerged.
    Closed,
}

/// Why a person is needed: present exactly when the word is
/// [`Next::Operator`] (spec 083 section 3.14, amending section 3.11). Of that
/// closed set, the words for states this account places at `operator`.
/// `attempt-unresolved` is not a word of the set: spec 109 section 3.1
/// withdrew it, since the record alone cannot tell a live attempt from an
/// unresolved one and `loop run`'s admission refuses both as `live-attempt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// Every slot returned and `decision.mode` is `operator`.
    ModeOperator,
    /// Held, and the decision carries no finding.
    HoldNotReworkable,
    /// Held with findings, at the attempt bound.
    ReworkBound,
    /// The latest attempt ended `failed`, `refused`, `interrupted` or
    /// `cancelled` (spec 106 section 3.1).
    AttemptNotCompleted,
    /// The acceptance in force records that the candidate touches the
    /// authority set.
    AuthorityChange,
    /// The acceptance in force reads anything but `accepted`, for any other
    /// cause.
    NotAccepted,
    /// The outer gate failed the delivered head and only an operator holds
    /// it (spec 087 section 3.8).
    DeliveryFailed,
    /// The hosted review of the delivered head did not run or was skipped.
    DeliveryUnreviewed,
}

/// The acceptance in force, as far as the next step depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptance {
    /// None is recorded, or the candidate it names is no longer the branch's.
    Absent,
    /// Recorded, and its word is `accepted`.
    Accepted,
    /// Recorded with any other word.
    NotAccepted,
}

/// The decision in force, as far as the next step depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decided {
    /// Nothing is decided for the candidate and acceptance in force.
    Undecided,
    /// `land`.
    Land,
    /// `hold`, and whether it carries a finding a rework can act on.
    Hold {
        /// At least one finding is `carried`.
        carries: bool,
    },
}

/// How far delivery has gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Not begun.
    None,
    /// Begun, and the pull request is not recorded opened.
    Begun,
    /// The pull request is opened and its end is not recorded.
    Opened,
    /// Recorded merged.
    Merged,
    /// Recorded closed unmerged.
    Closed,
}

/// What the outer gate said of the delivered head (spec 087 section 3.2),
/// as far as the next step depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outer {
    /// No result is recorded for the delivered head.
    None,
    /// `passed`.
    Passed,
    /// `unreviewed`.
    Unreviewed,
    /// `failed`, and the hold recorded on it, if any: whether it carries a
    /// finding.
    Failed {
        /// `None` while no decision has been recorded since the result.
        held: Option<bool>,
    },
}

/// Everything the word is computed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Situation {
    /// The acceptance in force.
    pub acceptance: Acceptance,
    /// Whether a judge slot is owed.
    pub slot_owed: bool,
    /// Whether the committed policy decides (`false` also when it does not
    /// read).
    pub policy_decides: bool,
    /// The decision in force.
    pub decided: Decided,
    /// How many of the run's attempts count against the bound: those that
    /// produced a candidate (spec 108 section 3.1), not every attempt.
    pub attempts: u32,
    /// The attempt bound in force.
    pub max_attempts: u32,
    /// How far delivery has gone.
    pub delivery: Delivery,
    /// The caller read the pull request and it is no longer open, while the
    /// record does not yet say how it ended. Only a caller that reads the
    /// remote can know this; the record alone never does, so a caller that
    /// folds the record and nothing else passes `false`.
    pub ended_unrecorded: bool,
    /// The acceptance in force records an authority change.
    pub authority_change: bool,
    /// The outer result for the delivered head, for an opened pull request.
    pub outer: Outer,
    /// Whether the committed `redelivery.mode` is `policy`.
    pub redelivery_decides: bool,
    /// The latest attempt ended `completed`, or has no outcome yet. `false`
    /// for an attempt that ended any other way (spec 106 section 3.1).
    pub attempt_completed: bool,
}

/// The one word.
#[must_use]
pub fn next(s: &Situation) -> Next {
    answer(s).0
}

/// The word with its reason, which is present exactly when the word is
/// [`Next::Operator`].
#[must_use]
pub fn answer(s: &Situation) -> (Next, Option<Reason>) {
    let operator = |reason| (Next::Operator, Some(reason));
    match s.delivery {
        Delivery::Merged => return (Next::Done, None),
        Delivery::Closed => return (Next::Closed, None),
        Delivery::Opened if s.ended_unrecorded => return (Next::Record, None),
        Delivery::Opened => {
            return match s.outer {
                Outer::Failed { held: Some(true) } if s.attempts >= s.max_attempts => {
                    operator(Reason::ReworkBound)
                }
                Outer::Failed { held: Some(true) } => (Next::Rework, None),
                Outer::Failed { held: Some(false) } => operator(Reason::HoldNotReworkable),
                Outer::Failed { held: None } if s.redelivery_decides => (Next::Decide, None),
                Outer::Failed { held: None } => operator(Reason::DeliveryFailed),
                Outer::Unreviewed => operator(Reason::DeliveryUnreviewed),
                Outer::None | Outer::Passed => (Next::Land, None),
            };
        }
        Delivery::Begun => return (Next::Deliver, None),
        Delivery::None => {}
    }
    // Spec 106 section 3.1: an attempt that did not complete has no
    // candidate, so no acceptance or decision word applies to it.
    if !s.attempt_completed {
        return operator(Reason::AttemptNotCompleted);
    }
    match s.decided {
        Decided::Land if s.acceptance == Acceptance::Accepted => return (Next::Deliver, None),
        Decided::Hold { carries: false } => return operator(Reason::HoldNotReworkable),
        Decided::Hold { carries: true } if s.attempts >= s.max_attempts => {
            return operator(Reason::ReworkBound);
        }
        Decided::Hold { carries: true } => return (Next::Rework, None),
        _ => {}
    }
    match s.acceptance {
        Acceptance::Absent => (Next::Accept, None),
        Acceptance::NotAccepted if s.authority_change => operator(Reason::AuthorityChange),
        Acceptance::NotAccepted => operator(Reason::NotAccepted),
        Acceptance::Accepted if s.slot_owed => (Next::Judge, None),
        Acceptance::Accepted if s.policy_decides => (Next::Decide, None),
        Acceptance::Accepted => operator(Reason::ModeOperator),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Situation {
        Situation {
            acceptance: Acceptance::Accepted,
            slot_owed: false,
            policy_decides: true,
            decided: Decided::Undecided,
            attempts: 1,
            max_attempts: 3,
            delivery: Delivery::None,
            ended_unrecorded: false,
            authority_change: false,
            outer: Outer::None,
            redelivery_decides: false,
            attempt_completed: true,
        }
    }

    #[test]
    fn attempt_not_completed_needs_an_operator_before_any_acceptance_word() {
        let not_completed = |f: fn(&mut Situation)| {
            let mut s = base();
            s.attempt_completed = false;
            f(&mut s);
            answer(&s)
        };
        let stop = (Next::Operator, Some(Reason::AttemptNotCompleted));
        // No acceptance, a hand acceptance either way, a decision in force
        // or a bound reached: none of them is read for such an attempt.
        assert_eq!(not_completed(|s| s.acceptance = Acceptance::Absent), stop);
        assert_eq!(not_completed(|_| {}), stop);
        assert_eq!(
            not_completed(|s| s.acceptance = Acceptance::NotAccepted),
            stop
        );
        assert_eq!(not_completed(|s| s.slot_owed = true), stop);
        assert_eq!(not_completed(|s| s.decided = Decided::Land), stop);
        assert_eq!(
            not_completed(|s| {
                s.decided = Decided::Hold { carries: true };
                s.attempts = 3;
            }),
            stop
        );
        // A recorded delivery still answers for itself.
        assert_eq!(
            not_completed(|s| s.delivery = Delivery::Merged),
            (Next::Done, None)
        );
        assert_eq!(
            not_completed(|s| s.delivery = Delivery::Begun),
            (Next::Deliver, None)
        );
        // A completed attempt with no acceptance is still `accept`.
        let mut s = base();
        s.acceptance = Acceptance::Absent;
        assert_eq!(answer(&s), (Next::Accept, None));
    }

    #[test]
    fn a_failed_delivery_is_placed_by_section_3_3() {
        let at = |outer, decides, attempts| {
            let mut s = base();
            s.delivery = Delivery::Opened;
            s.outer = outer;
            s.redelivery_decides = decides;
            s.attempts = attempts;
            answer(&s)
        };
        let operator = |r| (Next::Operator, Some(r));
        assert_eq!(at(Outer::None, true, 1), (Next::Land, None));
        assert_eq!(at(Outer::Passed, true, 1), (Next::Land, None));
        let failed = Outer::Failed { held: None };
        assert_eq!(at(failed, true, 1), (Next::Decide, None));
        assert_eq!(at(failed, false, 1), operator(Reason::DeliveryFailed));
        assert_eq!(
            at(Outer::Unreviewed, true, 1),
            operator(Reason::DeliveryUnreviewed)
        );
        let carried = Outer::Failed { held: Some(true) };
        assert_eq!(at(carried, false, 1), (Next::Rework, None));
        assert_eq!(at(carried, true, 3), operator(Reason::ReworkBound));
        let bare = Outer::Failed { held: Some(false) };
        assert_eq!(at(bare, true, 1), operator(Reason::HoldNotReworkable));
    }

    #[test]
    fn each_state_has_exactly_one_next_word() {
        let with = |f: fn(&mut Situation)| {
            let mut s = base();
            f(&mut s);
            next(&s)
        };
        assert_eq!(with(|s| s.acceptance = Acceptance::Absent), Next::Accept);
        assert_eq!(
            with(|s| s.acceptance = Acceptance::NotAccepted),
            Next::Operator
        );
        assert_eq!(with(|s| s.slot_owed = true), Next::Judge);
        assert_eq!(next(&base()), Next::Decide);
        assert_eq!(with(|s| s.policy_decides = false), Next::Operator);
        assert_eq!(with(|s| s.decided = Decided::Land), Next::Deliver);
        assert_eq!(
            with(|s| s.decided = Decided::Hold { carries: true }),
            Next::Rework
        );
        assert_eq!(
            with(|s| s.decided = Decided::Hold { carries: false }),
            Next::Operator
        );
        assert_eq!(
            with(|s| {
                s.decided = Decided::Hold { carries: true };
                s.attempts = 3;
            }),
            Next::Operator
        );
        assert_eq!(with(|s| s.delivery = Delivery::Begun), Next::Deliver);
        assert_eq!(with(|s| s.delivery = Delivery::Opened), Next::Land);
        assert_eq!(
            with(|s| {
                s.delivery = Delivery::Opened;
                s.ended_unrecorded = true;
            }),
            Next::Record
        );
        // What the remote says matters only for an opened pull request, and
        // never overrides what the record already holds.
        for (delivery, word) in [
            (Delivery::None, Next::Decide),
            (Delivery::Begun, Next::Deliver),
            (Delivery::Merged, Next::Done),
            (Delivery::Closed, Next::Closed),
        ] {
            let mut s = base();
            s.delivery = delivery;
            s.ended_unrecorded = true;
            assert_eq!(next(&s), word);
        }
        assert_eq!(with(|s| s.delivery = Delivery::Merged), Next::Done);
        assert_eq!(with(|s| s.delivery = Delivery::Closed), Next::Closed);
    }

    #[test]
    fn a_reason_is_given_exactly_when_a_person_is_needed() {
        let reason = |f: fn(&mut Situation)| {
            let mut s = base();
            f(&mut s);
            let (word, reason) = answer(&s);
            assert_eq!(word == Next::Operator, reason.is_some(), "{word:?}");
            reason
        };
        assert_eq!(
            reason(|s| s.policy_decides = false),
            Some(Reason::ModeOperator)
        );
        assert_eq!(
            reason(|s| s.decided = Decided::Hold { carries: false }),
            Some(Reason::HoldNotReworkable)
        );
        assert_eq!(
            reason(|s| {
                s.decided = Decided::Hold { carries: true };
                s.attempts = 3;
            }),
            Some(Reason::ReworkBound)
        );
        assert_eq!(
            reason(|s| s.acceptance = Acceptance::NotAccepted),
            Some(Reason::NotAccepted)
        );
        assert_eq!(
            reason(|s| {
                s.acceptance = Acceptance::NotAccepted;
                s.authority_change = true;
            }),
            Some(Reason::AuthorityChange)
        );
        for f in [
            (|s: &mut Situation| s.acceptance = Acceptance::Absent) as fn(&mut Situation),
            |s| s.slot_owed = true,
            |_| {},
            |s| s.decided = Decided::Land,
            |s| s.decided = Decided::Hold { carries: true },
            |s| s.delivery = Delivery::Opened,
            |s| s.delivery = Delivery::Merged,
        ] {
            assert_eq!(reason(f), None);
        }
    }
}
