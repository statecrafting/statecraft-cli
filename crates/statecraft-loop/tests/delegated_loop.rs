//! Spec 154 section 3.12: what a delegation changes in the driver.

mod support;

use statecraft_loop::driver::{RunRef, drive};
use statecraft_loop::stop::Word;
use statecraft_loop::table::{Next, Step};
use support::{Fake, options, turn};

/// Waiting words stop the loop `waiting`, a person's words stop it
/// `operator-required`, at a first attempt and at a rework. It does not sleep,
/// and the next ready spec is not taken.
#[test]
fn delegated_loop_stops_on_the_words_of_a_mint() {
    for (word, stop) in [
        ("delegation-lease-held", Word::Waiting),
        ("rate-limited", Word::Waiting),
        ("delegation-host-unbound", Word::OperatorRequired),
        ("delegation-revoked", Word::OperatorRequired),
        ("delegation-expired", Word::OperatorRequired),
    ] {
        for step in [Step::Run, Step::Rework] {
            let mut world =
                Fake::with_ready(&["010-a", "020-b"]).script(vec![(step, turn(2).reason(word))]);
            if step == Step::Rework {
                world = world.existing("010-a", "run-1", Next::Rework);
            }
            let outcome = drive(&mut world, &options(5));
            assert_eq!(outcome.stop.word, stop, "{word}");
            assert_eq!(outcome.stop.reason.as_deref(), Some(word));
            assert_eq!(outcome.stop.spec.as_deref(), Some("010-a"));
            assert_eq!(outcome.exit(), 1);
            assert_eq!(world.steps(), [step]);
            assert_eq!(world.slept, 0);
        }
    }
}

/// Item 5: every other word is a refusal, as any is today, and a word of a
/// verb that starts no attempt is the verb's own.
#[test]
fn delegated_loop_is_refused_by_every_other_word() {
    for (step, next, word) in [
        (Step::Run, None, "hub-required"),
        (Step::Run, None, "delegation-scope"),
        (Step::Deliver, Some(Next::Deliver), "branch-outside-prefix"),
        (
            Step::Deliver,
            Some(Next::Deliver),
            "github-token-unavailable",
        ),
        (Step::Accept, Some(Next::Accept), "rate-limited"),
    ] {
        let mut world = Fake::with_ready(&["010-a"]).script(vec![(step, turn(2).reason(word))]);
        if let Some(next) = next {
            world = world.existing("010-a", "run-1", next);
        }
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, Word::Refused, "{word}");
        let reason = format!("{}: {word}", step.verb());
        assert_eq!(outcome.stop.reason, Some(reason));
    }
}

/// Section 5 item 4: nothing is armed, and the stop names the pull request.
#[test]
fn delegated_loop_leaves_the_arming_to_a_person() {
    let mut world = Fake::default()
        .existing("010-a", "run-1", Next::Land)
        .script(vec![
            (Step::LandRecord, turn(0)),
            (Step::LandStatus, turn(0).action("arm")),
        ]);
    world.delegated = true;
    world.delivered = vec![RunRef {
        run: "run-1".into(),
        spec: "010-a".into(),
    }];
    let outcome = drive(&mut world, &options(5));
    assert_eq!(outcome.stop.word, Word::OperatorRequired);
    assert_eq!(outcome.stop.reason.as_deref(), Some("land-arm-delegated"));
    assert_eq!(outcome.stop.detail.as_deref(), Some("pull request 41"));
    assert_eq!(world.steps(), [Step::LandRecord, Step::LandStatus]);
}

/// Section 5 item 9: another open run of the spec stops the loop before it
/// starts or continues one, and is named.
#[test]
fn delegated_loop_stops_on_another_open_run_of_the_spec() {
    for own in [false, true] {
        let mut world = Fake::with_ready(&["010-a", "020-b"]);
        if own {
            world = world.existing("010-a", "run-1", Next::Accept);
        }
        world.others.insert("010-a".into(), "run-9".into());
        let outcome = drive(&mut world, &options(5));
        assert_eq!(outcome.stop.word, Word::OperatorRequired);
        assert_eq!(outcome.stop.reason.as_deref(), Some("other-run-open"));
        assert_eq!(outcome.stop.detail.as_deref(), Some("run-9"));
        assert!(world.steps().is_empty());
    }
}
