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
/// closed set, the words for states this account places at `operator`;
/// `attempt-not-completed` and `attempt-unresolved` are the loop driver's
/// further states and are not produced here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// Every slot returned and `decision.mode` is `operator`.
    ModeOperator,
    /// Held, and the decision carries no finding.
    HoldNotReworkable,
    /// Held with findings, at the attempt bound.
    ReworkBound,
    /// The acceptance in force records that the candidate touches the
    /// authority set.
    AuthorityChange,
    /// The acceptance in force reads anything but `accepted`, for any other
    /// cause.
    NotAccepted,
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
    /// How many attempts the run has.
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
        Delivery::Opened => return (Next::Land, None),
        Delivery::Begun => return (Next::Deliver, None),
        Delivery::None => {}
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
        }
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
