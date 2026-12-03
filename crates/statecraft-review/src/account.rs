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
}

/// The one word.
#[must_use]
pub fn next(s: &Situation) -> Next {
    match s.delivery {
        Delivery::Merged => return Next::Done,
        Delivery::Closed => return Next::Closed,
        Delivery::Opened if s.ended_unrecorded => return Next::Record,
        Delivery::Opened => return Next::Land,
        Delivery::Begun => return Next::Deliver,
        Delivery::None => {}
    }
    match s.decided {
        Decided::Land if s.acceptance == Acceptance::Accepted => return Next::Deliver,
        Decided::Hold { carries } => {
            return if carries && s.attempts < s.max_attempts {
                Next::Rework
            } else {
                Next::Operator
            };
        }
        _ => {}
    }
    match s.acceptance {
        Acceptance::Absent => Next::Accept,
        Acceptance::NotAccepted => Next::Operator,
        Acceptance::Accepted if s.slot_owed => Next::Judge,
        Acceptance::Accepted if s.policy_decides => Next::Decide,
        Acceptance::Accepted => Next::Operator,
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
}
