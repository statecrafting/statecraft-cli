//! Spec 083 sections 3.4 to 3.6: the pick, the step table and the land
//! stage, against a scripted world. Each test states the whole sequence of
//! verbs the driver may invoke; an extra, missing or reordered verb fails it.

mod support;

use statecraft_loop::driver::{RunRef, drive};
use statecraft_loop::stop::Word;
use statecraft_loop::table::{Action, Landing, Next, Selected, Step, landing, select};
use support::{Fake, options, turn};

fn through_delivery() -> Vec<(Step, support::Turn)> {
    vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(0).to(Next::Judge)),
        (Step::Judge, turn(0).to(Next::Decide)),
        (Step::Decide, turn(0).to(Next::Deliver)),
        (Step::Deliver, turn(0).to(Next::Land)),
    ]
}

fn landed() -> Vec<(Step, support::Turn)> {
    vec![
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("running")),
        (Step::LandWait, turn(0).takes(120)),
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("arm")),
        (Step::LandArm, turn(0)),
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("merging")),
        (Step::LandWait, turn(0).takes(300)),
        (Step::LandRecord, turn(0).to(Next::Done)),
    ]
}

#[test]
fn every_next_word_selects_exactly_what_section_3_5_names() {
    for next in Next::ALL {
        let expected = match next {
            Next::Accept => Selected::Invoke(Step::Accept),
            Next::Judge => Selected::Invoke(Step::Judge),
            Next::Decide => Selected::Invoke(Step::Decide),
            Next::Rework => Selected::Invoke(Step::Rework),
            Next::Deliver => Selected::Invoke(Step::Deliver),
            Next::Land | Next::Record => Selected::LandStage,
            Next::Done => Selected::Done,
            Next::Closed => Selected::Closed,
            Next::Operator => Selected::Operator,
        };
        assert_eq!(select(next), expected);
        assert_eq!(Next::parse(next.word()), Some(next));
    }
    assert_eq!(Next::parse("merge"), None);
}

#[test]
fn every_land_action_selects_exactly_what_section_3_6_names() {
    for action in Action::ALL {
        let expected = match action {
            Action::Arm => Landing::Arm,
            Action::Running => Landing::Wait("changed"),
            Action::Merging => Landing::Wait("landed"),
            Action::Approve => Landing::ReviewException,
            Action::Fix | Action::Hazard => Landing::DeliveryFailed,
            Action::Update | Action::Retarget | Action::Stacked | Action::Draft => {
                Landing::Operator
            }
        };
        assert_eq!(landing(action), expected);
        assert_eq!(Action::parse(action.word()), Some(action));
    }
    assert_eq!(Action::parse("merge"), None);
}

#[test]
fn a_ready_spec_goes_from_run_to_a_merged_and_recorded_pull_request_and_the_next_is_taken() {
    let mut script = through_delivery();
    script.extend(landed());
    script.extend(through_delivery());
    script.extend(landed());
    let mut world = Fake::with_ready(&["010-a", "011-b"]).script(script);
    let outcome = drive(&mut world, &options(5));

    assert_eq!(outcome.stop.word, Word::Idle);
    assert_eq!(outcome.exit(), 0);
    assert!(world.script.is_empty());
    assert_eq!(outcome.iterations.len(), 2);
    assert_eq!(world.closings[0].spec, "010-a");
    assert_eq!(world.closings[0].origin, "started");
    assert_eq!(world.closings[0].ended.word, "done");
    assert_eq!(world.closings[1].spec, "011-b");

    // The run is dispatched with the committed flags and the operator, and
    // every later verb names the run.
    let (_, run) = &world.invoked[1];
    assert_eq!(
        run,
        &[
            "run",
            "/target",
            "010-a",
            "--mode",
            "worktree",
            "--operator",
            "ana"
        ]
    );
    let argv = |step: Step| {
        world
            .invoked
            .iter()
            .find(|(s, _)| *s == step)
            .map(|(_, a)| a.join(" "))
            .unwrap()
    };
    assert_eq!(argv(Step::Accept), "accept /target run-1");
    assert_eq!(argv(Step::Judge), "review run /target run-1");
    assert_eq!(argv(Step::Decide), "review decide /target run-1");
    assert_eq!(argv(Step::Deliver), "land open /target run-1");
    assert_eq!(argv(Step::LandRecord), "land record /target run-1");
    // The delivered head is the delivery record's, never a guess.
    assert_eq!(argv(Step::LandArm), "land arm 41 --head abc123");
    assert_eq!(
        argv(Step::LandWait),
        "land wait 41 --until changed --timeout 3600s"
    );

    // Every step was bracketed: an intent before it and an outcome after it.
    assert_eq!(world.intents.len(), world.invoked.len());
    assert_eq!(world.outcomes.len(), world.invoked.len());
    assert!(world.outcomes.iter().all(|(_, o)| o.exit.is_some()));
    // Three iterations began: each with a base step, the third found nothing.
    assert_eq!(
        world
            .invoked
            .iter()
            .filter(|(s, _)| *s == Step::Base)
            .count(),
        3
    );
}

#[test]
fn a_hold_with_findings_is_followed_by_one_rework_and_a_finding_is_not_a_stop() {
    let mut script = vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(0).to(Next::Judge)),
        (Step::Judge, turn(1).to(Next::Decide)),
        (Step::Decide, turn(1).to(Next::Rework)),
        (Step::Rework, turn(0).to(Next::Accept)),
        (Step::Accept, turn(0).to(Next::Judge)),
        (Step::Judge, turn(0).to(Next::Decide)),
        (Step::Decide, turn(0).to(Next::Deliver)),
        (Step::Deliver, turn(0).to(Next::Land)),
    ];
    script.extend(landed());
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Idle);
    let rework = world
        .invoked
        .iter()
        .find(|(s, _)| *s == Step::Rework)
        .unwrap();
    assert_eq!(rework.1.join(" "), "run /target 010-a --rework run-1");
}

#[test]
fn a_delivered_run_is_carried_to_its_end_before_anything_is_picked() {
    let mut script = landed();
    script.extend(through_delivery());
    script.extend(landed());
    let mut world = Fake::with_ready(&["011-b"])
        .existing("010-a", "run-0", Next::Land)
        .script(script);
    world.delivered = vec![RunRef {
        run: "run-0".into(),
        spec: "010-a".into(),
    }];
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Idle);
    assert_eq!(world.closings[0].run, "run-0");
    assert_eq!(world.closings[0].picked_from, "delivered");
    assert_eq!(world.closings[0].origin, "continued");
    assert_eq!(world.closings[1].spec, "011-b");
}

#[test]
fn an_unended_run_is_continued_from_next_and_no_second_run_is_started() {
    let mut script = vec![
        (Step::Decide, turn(0).to(Next::Deliver)),
        (Step::Deliver, turn(0).to(Next::Land)),
    ];
    script.extend(landed());
    let mut world = Fake::with_ready(&["010-a"])
        .existing("010-a", "run-7", Next::Decide)
        .script(script);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Idle);
    assert!(!world.steps().contains(&Step::Run));
    assert_eq!(world.closings[0].origin, "continued");
    assert_eq!(world.closings[0].run, "run-7");
}

#[test]
fn the_pick_is_the_first_admitted_row_and_spec_restricts_it() {
    let mut script = through_delivery();
    script.extend(landed());
    let mut world = Fake::with_ready(&["010-a", "011-b"]).script(script);
    let mut opts = options(5);
    opts.specs = vec!["011-b".into()];
    let outcome = drive(&mut world, &opts);
    assert_eq!(outcome.stop.word, Word::Idle);
    assert_eq!(world.closings.len(), 1);
    assert_eq!(world.closings[0].spec, "011-b");
}

#[test]
fn a_refused_arm_is_followed_by_one_more_read_and_the_table_decides_when_the_action_moved() {
    let script = vec![
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("arm")),
        (Step::LandArm, turn(2).reason("review-pending")),
        (Step::LandStatus, turn(0).action("merging")),
        (Step::LandWait, turn(0).takes(10)),
        (Step::LandRecord, turn(0).to(Next::Done)),
    ];
    let mut world = Fake::default()
        .existing("010-a", "run-1", Next::Land)
        .script(script);
    world.delivered = vec![RunRef {
        run: "run-1".into(),
        spec: "010-a".into(),
    }];
    let outcome = drive(&mut world, &options(1));
    assert_eq!(outcome.stop.word, Word::Bound);
    assert!(world.script.is_empty());
}

#[test]
fn land_status_is_read_at_most_once_a_minute_for_one_pull_request() {
    let script = vec![
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("arm")),
        (Step::LandArm, turn(0)),
        (Step::LandRecord, turn(1)),
        (Step::LandStatus, turn(0).action("merging")),
        (Step::LandWait, turn(0).takes(5)),
        (Step::LandRecord, turn(0).to(Next::Done)),
    ];
    let mut world = Fake::default()
        .existing("010-a", "run-1", Next::Land)
        .script(script);
    world.delivered = vec![RunRef {
        run: "run-1".into(),
        spec: "010-a".into(),
    }];
    drive(&mut world, &options(1));
    assert_eq!(world.slept, 60);
}

/// Spec 109 section 3.4: the `run` step's outcome names the last record
/// about the run it started; its own run stays the intent's, `none`.
#[test]
fn run_step_last_record_names_the_run_the_step_started() {
    let script = vec![(Step::Run, turn(0).to(Next::Operator))];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    world.next_reason = Some("attempt-not-completed".into());
    let outcome = drive(&mut world, &options(1));
    assert_eq!(outcome.stop.word, Word::OperatorRequired);
    let run = world.intents.iter().position(|i| i.step == "run").unwrap();
    assert_eq!(world.intents[run].run, "none");
    let last = world.outcomes[run].1.last_record.clone().unwrap();
    assert_eq!(last.id, "run-1/1");
}
