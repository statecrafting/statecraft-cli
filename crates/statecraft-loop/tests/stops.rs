//! Spec 083 section 3.8: every invocation ends in exactly one stop from the
//! closed set, with its reason and its exit code, and a stop invokes nothing
//! further.

mod support;

use statecraft_loop::driver::{RunRef, drive};
use statecraft_loop::stop::{Stop, Word};
use statecraft_loop::table::{Next, Step};
use support::{Fake, options, turn};

fn delivered(next: Next, script: Vec<(Step, support::Turn)>) -> Fake {
    let mut world = Fake::default()
        .existing("010-a", "run-1", next)
        .script(script);
    world.delivered = vec![RunRef {
        run: "run-1".into(),
        spec: "010-a".into(),
    }];
    world
}

#[test]
fn the_exit_code_of_every_stop_word_is_section_3_13s() {
    for (word, before, after) in [
        (Word::Idle, 0, 0),
        (Word::Bound, 0, 0),
        (Word::Waiting, 1, 1),
        (Word::OperatorRequired, 1, 1),
        (Word::DeliveryFailed, 1, 1),
        (Word::Halted, 2, 1),
        (Word::NotArmed, 2, 2),
        (Word::NotConfigured, 2, 2),
        (Word::Refused, 2, 1),
        (Word::Failed, 4, 4),
    ] {
        assert_eq!(Stop::new(word).exit(false), before, "{}", word.word());
        assert_eq!(Stop::new(word).exit(true), after, "{}", word.word());
    }
}

#[test]
fn stop_idle_when_no_admitted_row_is_ready() {
    let mut world = Fake::with_ready(&[]);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Idle);
    assert_eq!(outcome.exit(), 0);
    assert!(world.steps().is_empty());
    assert!(world.closings.is_empty());
}

#[test]
fn stop_bound_after_max_runs_iterations_and_the_next_spec_is_not_started() {
    let script = vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(0).to(Next::Judge)),
        (Step::Judge, turn(0).to(Next::Decide)),
        (Step::Decide, turn(0).to(Next::Deliver)),
        (Step::Deliver, turn(0).to(Next::Land)),
        (Step::LandRecord, turn(0).to(Next::Done)),
    ];
    let mut world = Fake::with_ready(&["010-a", "011-b"]).script(script);
    let outcome = drive(&mut world, &options(1));
    assert_eq!(outcome.stop.word, Word::Bound);
    assert_eq!(outcome.exit(), 0);
    assert_eq!(world.closings.len(), 1);
    assert!(!world.runs.contains_key("011-b"));
}

#[test]
fn stop_operator_required_carries_next_reason_and_the_second_ready_spec_is_not_started() {
    for reason in [
        "mode-operator",
        "hold-not-reworkable",
        "rework-bound",
        "attempt-not-completed",
        "authority-change",
        "not-accepted",
    ] {
        let mut world =
            Fake::with_ready(&["010-a", "011-b"]).existing("010-a", "run-1", Next::Operator);
        world.next_reason = Some(reason.to_string());
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, Word::OperatorRequired);
        assert_eq!(outcome.stop.reason.as_deref(), Some(reason));
        assert_eq!(outcome.stop.spec.as_deref(), Some("010-a"));
        assert_eq!(outcome.stop.run.as_deref(), Some("run-1"));
        assert_eq!(outcome.exit(), 1);
        // Nothing was invoked for it, and nothing for the spec behind it.
        assert!(world.steps().is_empty());
        assert!(!world.runs.contains_key("011-b"));
        assert_eq!(world.closings[0].ended.word, "operator-required");
    }
}

/// Spec 109 sections 3.2 and 3.3: the detail the record gives beside
/// `nextReason` is the operator stop's detail and the iteration's ending's;
/// with none, the stop has none.
#[test]
fn stop_detail_is_the_accounts_and_absent_when_the_record_gives_none() {
    for detail in [Some("question-expired: question-000001"), None] {
        let mut world = Fake::with_ready(&["010-a"]).existing("010-a", "run-1", Next::Operator);
        world.next_reason = Some("attempt-not-completed".into());
        world.next_detail = detail.map(str::to_string);
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, Word::OperatorRequired);
        assert_eq!(
            outcome.stop.reason.as_deref(),
            Some("attempt-not-completed")
        );
        assert_eq!(outcome.stop.detail.as_deref(), detail);
        assert_eq!(world.closings[0].ended.detail.as_deref(), detail);
        assert!(world.steps().is_empty());
    }
}

#[test]
fn stop_operator_required_when_accept_reports_a_finding_and_accept_is_not_run_again() {
    let script = vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(1).to(Next::Operator)),
    ];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    world.next_reason = Some("not-accepted".into());
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.reason.as_deref(), Some("not-accepted"));
    assert_eq!(world.steps(), [Step::Run, Step::Accept]);

    // A later invocation reads `operator` and invokes nothing.
    let mut later = Fake::with_ready(&["010-a"]).existing("010-a", "run-1", Next::Operator);
    later.next_reason = Some("not-accepted".into());
    drive(&mut later, &options(5));
    assert!(later.steps().is_empty());
}

#[test]
fn stop_operator_required_closed_and_still_ready_start_no_new_run() {
    for (next, reason) in [(Next::Closed, "closed"), (Next::Done, "still-ready")] {
        let mut world = Fake::with_ready(&["010-a"]).existing("010-a", "run-1", next);
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, Word::OperatorRequired);
        assert_eq!(outcome.stop.reason.as_deref(), Some(reason));
        assert!(world.steps().is_empty());
    }
}

#[test]
fn stop_in_the_land_stage_names_the_action_and_arms_approves_and_pushes_nothing() {
    for (action, word, reason) in [
        ("approve", Word::OperatorRequired, "review-exception"),
        ("fix", Word::DeliveryFailed, "fix"),
        ("hazard", Word::DeliveryFailed, "hazard"),
        ("update", Word::OperatorRequired, "land-update"),
        ("retarget", Word::OperatorRequired, "land-retarget"),
        ("stacked", Word::OperatorRequired, "land-stacked"),
        ("draft", Word::OperatorRequired, "land-draft"),
    ] {
        let mut world = delivered(
            Next::Land,
            vec![
                (Step::LandRecord, turn(1)),
                (Step::LandStatus, turn(1).action(action)),
            ],
        );
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, word, "{action}");
        assert_eq!(outcome.stop.reason.as_deref(), Some(reason));
        // Section 3.8: the detail is the one the verb that caused it gave.
        assert_eq!(
            outcome.stop.detail,
            Some(format!("{action}, as land status gave it"))
        );
        assert_eq!(outcome.exit(), 1);
        // No rework, no arm, no wait: the two reads and nothing else.
        assert_eq!(world.steps(), [Step::LandRecord, Step::LandStatus]);
    }
}

#[test]
fn stop_waiting_when_the_wait_is_spent_and_the_pull_request_is_still_in_flight() {
    let mut world = delivered(
        Next::Land,
        vec![
            (Step::LandRecord, turn(1)),
            (Step::LandStatus, turn(0).action("merging")),
            (Step::LandWait, turn(1).takes(3600)),
            (Step::LandRecord, turn(1)),
            (Step::LandStatus, turn(0).action("merging")),
        ],
    );
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Waiting);
    assert_eq!(outcome.stop.reason.as_deref(), Some("merging"));
    assert_eq!(outcome.exit(), 1);
    assert!(world.script.is_empty());
}

#[test]
fn stop_refused_when_arm_refuses_and_the_action_is_still_arm() {
    let mut world = delivered(
        Next::Land,
        vec![
            (Step::LandRecord, turn(1)),
            (Step::LandStatus, turn(0).action("arm")),
            (Step::LandArm, turn(2).reason("stale")),
            (Step::LandStatus, turn(0).action("arm")),
        ],
    );
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Refused);
    assert_eq!(outcome.stop.reason.as_deref(), Some("land arm: stale"));
    assert_eq!(
        world
            .steps()
            .iter()
            .filter(|s| **s == Step::LandArm)
            .count(),
        1
    );
}

#[test]
fn stop_refused_carries_the_verb_and_its_reason_and_is_a_finding_after_a_step() {
    let script = vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(0).to(Next::Judge)),
        (Step::Judge, turn(2).reason("judge-attempts-exhausted")),
    ];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Refused);
    assert_eq!(
        outcome.stop.reason.as_deref(),
        Some("review run: judge-attempts-exhausted")
    );
    assert_eq!(outcome.exit(), 1);
    // The verb's own bound was reached; the driver does not call it again.
    assert_eq!(world.steps().last(), Some(&Step::Judge));
}

#[test]
fn stop_refused_before_any_step_when_the_base_step_refuses_and_nothing_is_started() {
    let mut world = Fake::with_ready(&["010-a"]);
    world.base = Some(turn(2).reason("checkout-dirty"));
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Refused);
    assert_eq!(outcome.stop.reason.as_deref(), Some("checkout-dirty"));
    assert_eq!(outcome.exit(), 2);
    assert!(world.steps().is_empty());
}

#[test]
fn stop_failed_when_the_fetch_fails_and_no_run_is_started() {
    let mut world = Fake::with_ready(&["010-a"]);
    world.base = Some(turn(4).reason("fetch-failed"));
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Failed);
    assert_eq!(outcome.stop.reason.as_deref(), Some("fetch-failed"));
    assert_eq!(outcome.exit(), 4);
    assert!(world.steps().is_empty());
}

#[test]
fn stop_failed_when_a_verb_fails() {
    let script = vec![(Step::Run, turn(4))];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Failed);
    assert_eq!(outcome.stop.reason.as_deref(), Some("run: exit 4"));
    assert_eq!(outcome.exit(), 4);
}

#[test]
fn stop_failed_no_progress_when_a_verb_returns_and_nothing_moved() {
    let script = vec![
        (Step::Run, turn(0).to(Next::Accept)),
        (Step::Accept, turn(1)),
    ];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Failed);
    assert_eq!(outcome.stop.reason.as_deref(), Some("no-progress"));
    assert_eq!(outcome.exit(), 4);
    // Invoked once, and not again.
    assert_eq!(world.steps(), [Step::Run, Step::Accept]);
}

#[test]
fn stop_failed_before_the_step_when_its_record_cannot_be_written() {
    let mut world = Fake::with_ready(&["010-a"]);
    world.unwritable = true;
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Failed);
    assert_eq!(outcome.stop.reason.as_deref(), Some("record-unwritable"));
    assert!(world.invoked.is_empty());
}

#[test]
fn stop_halted_before_the_next_step_and_the_step_in_flight_is_not_cancelled() {
    // Engaged before anything: nothing is done, exit 2.
    let mut world = Fake::with_ready(&["010-a"]);
    world.halt_after = Some(0);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Halted);
    assert_eq!(outcome.stop.reason.as_deref(), Some("dispatch"));
    assert_eq!(outcome.exit(), 2);
    assert!(world.invoked.is_empty());

    // Engaged during the attempt: the run step ends as it ends, and the loop
    // stops before `accept`.
    let script = vec![(Step::Run, turn(0).to(Next::Accept))];
    let mut world = Fake::with_ready(&["010-a"]).script(script);
    world.halt_after = Some(2);
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::Halted);
    assert_eq!(outcome.exit(), 1);
    assert_eq!(world.steps(), [Step::Run]);
    assert_eq!(world.closings[0].ended.word, "halted");
}
