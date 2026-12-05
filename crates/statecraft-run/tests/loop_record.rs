//! Spec 083 section 3.9 and 3.10: the loop records and their fold. Every
//! test folds a chain re-opened from disk, so what it asserts is what the
//! record holds.

use serde_json::json;
use statecraft_run::loop_record::{self, Ending, LoopRecord, NO_RUN, StepIntent, StepOutcome};
use statecraft_run::record::{Chain, Entry, Identity, Kind};

const TS: &str = "2026-12-03T00:00:00Z";
const RUN: &str = "run-1";

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
        }
    }
    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }
}

fn intent(run: &str, step: &str) -> StepIntent {
    StepIntent {
        invocation: "loop-inv-1".into(),
        iteration: 1,
        spec: "010-a".into(),
        run: run.into(),
        step: step.into(),
        selected_by: "accept".into(),
        run_version: 3,
        argv: vec!["accept".into(), "/target".into(), run.into()],
        operator: Some("bart".into()),
    }
}

fn about(chain: &mut Chain, kind: Kind, subject: &str, detail: serde_json::Value) {
    let id = format!("{RUN}/1/{subject}/{}", chain.records().len());
    chain
        .append(
            &id,
            TS,
            &Entry {
                kind,
                run_id: RUN.into(),
                attempt: 1,
                subject: subject.into(),
                idempotency_key: None,
                detail,
                effect_id: Identity::Absent,
            },
        )
        .unwrap();
}

#[test]
fn a_step_is_an_intent_durable_before_the_verb_and_an_outcome_naming_exit_and_last_record() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    let id = loop_record::append_step_intent(&mut chain, TS, &intent(RUN, "accept")).unwrap();
    assert_eq!(id, "loop-step-000001");

    // Re-opened before any outcome: the step is open, which is what a killed
    // invocation leaves.
    let fold = loop_record::fold(&fixture.chain());
    assert_eq!(fold.open_steps().len(), 1);
    assert_eq!(fold.steps[0].intent, intent(RUN, "accept"));

    about(
        &mut chain,
        Kind::Evidence,
        "acceptance",
        json!({"word": "accepted"}),
    );
    let last = loop_record::last_record(&chain, RUN).unwrap();
    let outcome = StepOutcome {
        exit: Some(0),
        last_record: Some(last.clone()),
        ..StepOutcome::default()
    };
    loop_record::append_step_outcome(&mut chain, TS, &id, RUN, &outcome).unwrap();

    let fold = loop_record::fold(&fixture.chain());
    assert!(fold.open_steps().is_empty());
    assert_eq!(fold.steps[0].outcome.as_ref(), Some(&outcome));
    assert!(last.id.contains("acceptance"));
    assert!(!last.digest.is_empty());

    let second = loop_record::append_step_intent(&mut chain, TS, &intent(RUN, "judge")).unwrap();
    assert_eq!(second, "loop-step-000002");
}

#[test]
fn the_loops_own_records_do_not_move_a_runs_version_or_its_last_record() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    about(&mut chain, Kind::Evidence, "acceptance", json!({}));
    let before = (
        loop_record::run_version(&chain, RUN),
        loop_record::last_record(&chain, RUN),
    );
    let id = loop_record::append_step_intent(&mut chain, TS, &intent(RUN, "judge")).unwrap();
    loop_record::append_step_outcome(&mut chain, TS, &id, RUN, &StepOutcome::default()).unwrap();
    assert_eq!(before.0, 1);
    assert_eq!(
        before,
        (
            loop_record::run_version(&chain, RUN),
            loop_record::last_record(&chain, RUN)
        )
    );
}

#[test]
fn an_open_step_is_closed_abandoned_with_no_exit_code_and_only_once() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    loop_record::append_step_intent(&mut chain, TS, &intent(NO_RUN, "run")).unwrap();
    drop(chain);

    let mut chain = fixture.chain();
    assert_eq!(loop_record::close_abandoned(&mut chain, TS).unwrap(), 1);
    assert_eq!(loop_record::close_abandoned(&mut chain, TS).unwrap(), 0);
    let fold = loop_record::fold(&fixture.chain());
    let outcome = fold.steps[0].outcome.as_ref().unwrap();
    assert!(outcome.abandoned);
    assert_eq!(outcome.exit, None);
}

fn record(human_acts: Vec<loop_record::HumanAct>) -> LoopRecord {
    LoopRecord {
        invocation: "loop-inv-1".into(),
        operator: "ana".into(),
        iteration: 1,
        spec: "010-a".into(),
        picked_from: "registry plan: ready".into(),
        run: RUN.into(),
        origin: "started".into(),
        loop_digest: "sha256:aa".into(),
        loop_layer: "project".into(),
        work_order_digest: Some("sha256:bb".into()),
        steps: vec!["loop-step-000001".into()],
        ended: Ending {
            word: "done".into(),
            reason: None,
            detail: None,
        },
        pull_request: Some(41),
        merge_commit: Some("abc".into()),
        human_acts,
    }
}

#[test]
fn an_iteration_closes_with_one_loop_record_the_fold_returns_whole() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    let id = loop_record::append_loop(&mut chain, TS, &record(Vec::new())).unwrap();
    assert_eq!(id, "loop-000001");
    let fold = loop_record::fold(&fixture.chain());
    assert_eq!(fold.loops, [(id, record(Vec::new()))]);
}

#[test]
fn a_run_driven_only_by_the_loop_has_no_human_act() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    for (step, subject, detail) in [
        ("accept", "acceptance", json!({"word": "accepted"})),
        ("judge", "review-verdict", json!({"verdict": "no-findings"})),
        (
            "decide",
            "review-decision",
            json!({"value": "land", "by": {"kind": "policy", "digest": "d", "layer": "project"}}),
        ),
        ("deliver", "delivery", json!({"pullRequest": 41})),
    ] {
        let id = loop_record::append_step_intent(&mut chain, TS, &intent(RUN, step)).unwrap();
        about(&mut chain, Kind::Evidence, subject, detail);
        loop_record::append_step_outcome(&mut chain, TS, &id, RUN, &StepOutcome::default())
            .unwrap();
    }
    assert!(loop_record::human_acts(&fixture.chain(), RUN).is_empty());
}

#[test]
fn each_record_a_person_caused_is_named_with_its_kind() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    // Inside a step's bracket: an operator answered a question during `run`,
    // and sent an input.
    let id = loop_record::append_step_intent(&mut chain, TS, &intent(NO_RUN, "run")).unwrap();
    about(
        &mut chain,
        Kind::Evidence,
        "question-answer",
        json!({"decision": "allow"}),
    );
    about(
        &mut chain,
        Kind::Evidence,
        "operator-input",
        json!({"text": "x"}),
    );
    loop_record::append_step_outcome(&mut chain, TS, &id, NO_RUN, &StepOutcome::default()).unwrap();
    // Between invocations: an operator landed the run by hand, and something
    // else was appended by a verb nobody's step invoked.
    about(
        &mut chain,
        Kind::Evidence,
        "review-decision",
        json!({"value": "land", "by": {"kind": "operator", "name": "ana"}}),
    );
    about(
        &mut chain,
        Kind::Evidence,
        "acceptance",
        json!({"word": "accepted"}),
    );

    let acts = loop_record::human_acts(&fixture.chain(), RUN);
    let kinds: Vec<&str> = acts.iter().map(|a| a.kind.as_str()).collect();
    assert_eq!(kinds, ["answer", "input", "decision", "outside-loop"]);
    assert!(acts.iter().all(|a| !a.record.is_empty()));

    // A decision whose record does not say the policy made it is a person's.
    about(
        &mut chain,
        Kind::Evidence,
        "review-decision",
        json!({"value": "hold"}),
    );
    assert_eq!(
        loop_record::human_acts(&chain, RUN).last().unwrap().kind,
        "decision"
    );
}

/// Spec 106 sections 3.2 and 3.3: an intent records its operator, and one
/// appended before that spec, with no `operator` member, still folds, with
/// none.
#[test]
fn step_operator_is_recorded_and_an_older_intent_without_it_still_reads() {
    let fixture = Fixture::new();
    let mut chain = fixture.chain();
    loop_record::append_step_intent(&mut chain, TS, &intent(RUN, "accept")).unwrap();
    let mut older = serde_json::to_value(intent(RUN, "judge")).unwrap();
    older.as_object_mut().unwrap().remove("operator");
    older["phase"] = json!("intent");
    older["id"] = json!("loop-step-000002");
    let id = format!("loop-step-000002/intent/{}", chain.records().len());
    chain
        .append(
            &id,
            TS,
            &Entry {
                kind: Kind::Evidence,
                run_id: RUN.into(),
                attempt: 0,
                subject: loop_record::STEP_SUBJECT.into(),
                idempotency_key: None,
                detail: older,
                effect_id: Identity::Absent,
            },
        )
        .unwrap();

    let fold = loop_record::fold(&fixture.chain());
    assert_eq!(fold.steps.len(), 2);
    assert_eq!(fold.steps[0].intent.operator.as_deref(), Some("bart"));
    assert_eq!(fold.steps[1].intent.step, "judge");
    assert_eq!(fold.steps[1].intent.operator, None);
    // Written back, the older intent still has no member to read.
    let shown = serde_json::to_value(&fold.steps[1].intent).unwrap();
    assert!(shown.get("operator").is_none(), "{shown}");
}
