//! The closed vocabularies of spec 083, read as data: a word is spelled one
//! way in code, in JSON and in a record, and a word outside a set reads as
//! nothing. The driver's own tests (`step_table`, `stops`) arrive with the
//! driver; these hold without it.

use statecraft_loop::stop::{Stop, Word};
use statecraft_loop::table::{Action, Landing, Next, Selected, Step, landing, select};

#[test]
fn every_next_word_is_spelled_one_way() {
    for next in Next::ALL {
        assert_eq!(Next::parse(next.word()), Some(next));
        let json = serde_json::to_string(&next).unwrap();
        assert_eq!(json, format!("\"{}\"", next.word()));
        assert_eq!(serde_json::from_str::<Next>(&json).unwrap(), next);
    }
    for unknown in ["", "Accept", "merge", "accept "] {
        assert_eq!(Next::parse(unknown), None, "{unknown:?}");
    }
    assert!(serde_json::from_str::<Next>("\"merge\"").is_err());
}

#[test]
fn every_action_word_is_spelled_one_way() {
    for action in Action::ALL {
        assert_eq!(Action::parse(action.word()), Some(action));
        let json = serde_json::to_string(&action).unwrap();
        assert_eq!(json, format!("\"{}\"", action.word()));
        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), action);
    }
    assert_eq!(Action::parse("merge"), None);
    assert!(serde_json::from_str::<Action>("\"merge\"").is_err());
}

#[test]
fn the_step_table_is_section_three_five() {
    for (next, want) in [
        (Next::Accept, Selected::Invoke(Step::Accept)),
        (Next::Judge, Selected::Invoke(Step::Judge)),
        (Next::Decide, Selected::Invoke(Step::Decide)),
        (Next::Rework, Selected::Invoke(Step::Rework)),
        (Next::Deliver, Selected::Invoke(Step::Deliver)),
        (Next::Land, Selected::LandStage),
        (Next::Record, Selected::LandStage),
        (Next::Done, Selected::Done),
        (Next::Closed, Selected::Closed),
        (Next::Operator, Selected::Operator),
    ] {
        assert_eq!(select(next), want, "{}", next.word());
    }
}

#[test]
fn the_landing_table_is_section_three_six() {
    for (action, want) in [
        (Action::Arm, Landing::Arm),
        (Action::Running, Landing::Wait("changed")),
        (Action::Merging, Landing::Wait("landed")),
        (Action::Approve, Landing::ReviewException),
        (Action::Fix, Landing::DeliveryFailed),
        (Action::Hazard, Landing::DeliveryFailed),
        (Action::Update, Landing::Operator),
        (Action::Retarget, Landing::Operator),
        (Action::Stacked, Landing::Operator),
        (Action::Draft, Landing::Operator),
    ] {
        assert_eq!(landing(action), want, "{}", action.word());
    }
}

#[test]
fn a_stop_word_decides_the_exit_code() {
    for (word, before_any_step, after_a_step) in [
        (Word::Idle, 0, 0),
        (Word::Bound, 0, 0),
        (Word::Waiting, 1, 1),
        (Word::OperatorRequired, 1, 1),
        (Word::DeliveryFailed, 1, 1),
        (Word::NotArmed, 2, 2),
        (Word::NotConfigured, 2, 2),
        (Word::Halted, 2, 1),
        (Word::Refused, 2, 1),
        (Word::Failed, 4, 4),
    ] {
        let stop = Stop::new(word);
        assert_eq!(stop.exit(false), before_any_step, "{}", word.word());
        assert_eq!(stop.exit(true), after_a_step, "{}", word.word());
        let json = serde_json::to_string(&word).unwrap();
        assert_eq!(json, format!("\"{}\"", word.word()));
    }
}
