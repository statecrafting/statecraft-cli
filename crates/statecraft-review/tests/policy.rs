//! Spec 082 sections 3.6 and 3.7: the policy's values are read from the
//! committed block, and the fixed rule lands only on the full condition and
//! otherwise holds, naming what failed.

use serde_json::json;
use statecraft_review::decision::{self, Binding, Decider, Disposition, Value};
use statecraft_review::policy::{
    Condition, DEFAULTED, Facts, Mode, PROJECT_LAYER, Policy, Standing, Tamper, evaluate, parse,
};
use statecraft_review::verdict::{Finding, Independence, Severity, Word, finding_id};

fn policy(decision: serde_json::Value) -> Policy {
    parse(Some(&json!({ "decision": decision })), &[]).unwrap()
}

fn requires_conformance() -> Policy {
    policy(json!({"mode": "policy", "requires": ["spec-conformance"]}))
}

fn finding(path: &str, severity: Severity) -> Finding {
    Finding {
        id: finding_id(path, None, "wrong"),
        path: path.into(),
        line: None,
        severity,
        summary: "wrong".into(),
    }
}

fn standing(id: &str, check: &str, slot: u8, verdict: Word) -> Standing {
    Standing {
        id: id.into(),
        check: check.into(),
        slot,
        verdict,
        findings: Vec::new(),
        independence: Some(Independence::SeparateSession),
        counts: true,
        holds: false,
    }
}

fn found(id: &str, check: &str, slot: u8, findings: Vec<Finding>) -> Standing {
    Standing {
        findings,
        holds: true,
        ..standing(id, check, slot, Word::Findings)
    }
}

fn facts<'a>(standings: &'a [Standing]) -> Facts<'a> {
    Facts {
        tamper: Tamper::Clean,
        authority_change: false,
        standings,
        waived: &[],
    }
}

fn conditions(policy: &Policy, facts: &Facts<'_>) -> Vec<Condition> {
    evaluate(policy, facts)
        .unmet
        .iter()
        .map(|u| u.condition)
        .collect()
}

#[test]
fn an_absent_member_is_mode_operator_with_every_value_defaulted() {
    let p = parse(None, &[]).unwrap();
    assert_eq!(p.mode.value, Mode::Operator);
    assert_eq!(p.mode.layer, DEFAULTED);
    assert_eq!(p.judges.value, 1);
    assert_eq!(p.independence.value, Independence::SeparateSession);
    assert_eq!(p.blocking.value, Severity::Low);
    assert_eq!(p.max_attempts.value, 3);
    assert!(p.requires.value.is_empty());
}

#[test]
fn a_supplied_value_records_the_project_layer_and_the_digest_follows_the_block() {
    let block = json!({
        "decision": {"mode": "policy", "requires": ["spec-conformance", "coverage"], "judges": 2,
                     "independence": "separate-model", "blocking": "medium"},
        "rework": {"max_attempts": 2}
    });
    let p = parse(Some(&block), &[]).unwrap();
    assert_eq!(p.mode.value, Mode::Policy);
    assert_eq!(p.mode.layer, PROJECT_LAYER);
    assert_eq!(p.requires.value, ["spec-conformance", "coverage"]);
    assert_eq!((p.judges.value, p.max_attempts.value), (2, 2));
    assert_eq!(p.blocking.value, Severity::Medium);
    assert_eq!(p.independence.layer, PROJECT_LAYER);
    assert_ne!(p.digest, parse(None, &[]).unwrap().digest);
}

#[test]
fn a_malformed_policy_is_refused_naming_the_entry() {
    for (block, names) in [
        (json!({"decision": {"mode": "auto"}}), "decision.mode"),
        (json!({"decision": {"mode": "policy"}}), "requires"),
        (
            json!({"decision": {"mode": "policy", "requires": []}}),
            "requires",
        ),
        (
            json!({"decision": {"mode": "policy", "requires": ["acceptance"]}}),
            "requires[0]",
        ),
        (
            json!({"decision": {"mode": "policy", "requires": ["security"]}}),
            "requires[0]",
        ),
        (json!({"decision": {"judges": 4}}), "decision.judges"),
        (json!({"decision": {"judges": 0}}), "decision.judges"),
        (
            json!({"decision": {"blocking": "critical"}}),
            "decision.blocking",
        ),
        (
            json!({"decision": {"independence": "any"}}),
            "decision.independence",
        ),
        (
            json!({"decision": {"auto_land": true}}),
            "decision.auto_land",
        ),
        // No policy value raises the bound past 3.
        (
            json!({"rework": {"max_attempts": 4}}),
            "rework.max_attempts",
        ),
        (
            json!({"rework": {"max_attempts": 0}}),
            "rework.max_attempts",
        ),
        (json!({"merge": true}), "review.merge"),
        (json!([]), "not an object"),
    ] {
        let error = parse(Some(&block), &[]).unwrap_err();
        assert!(error.contains(names), "{block}: {error}");
    }
}

#[test]
fn the_full_condition_lands() {
    let p = requires_conformance();
    let standings = [standing(
        "verdict-000001",
        "spec-conformance",
        1,
        Word::NoFindings,
    )];
    let evaluation = evaluate(&p, &facts(&standings));
    assert!(evaluation.land, "{evaluation:?}");
    let d = decision::by_policy(&p, evaluation, Binding::default(), &standings);
    assert_eq!(d.value, Value::Land);
    assert!(matches!(&d.by, Decider::Policy { digest, .. } if *digest == p.digest));
    assert_eq!(d.considered.len(), 1);
    assert!(d.considered[0].counted);
}

/// Section 3.13: under `policy` before any judge ran the decision is `hold`,
/// `verdict-missing`.
#[test]
fn before_any_judge_ran_the_policy_holds_verdict_missing() {
    let p = requires_conformance();
    let evaluation = evaluate(&p, &facts(&[]));
    assert!(!evaluation.land);
    assert_eq!(evaluation.unmet[0].condition, Condition::VerdictMissing);
    assert_eq!(
        evaluation.unmet[0].check.as_deref(),
        Some("spec-conformance")
    );
    let d = decision::by_policy(&p, evaluation, Binding::default(), &[]);
    assert_eq!(d.value, Value::Hold);
    assert_eq!(d.carried().count(), 0);
}

#[test]
fn a_no_verdict_is_never_counted_as_no_findings() {
    let p = requires_conformance();
    let standings = [standing("v1", "spec-conformance", 1, Word::NoVerdict)];
    assert_eq!(conditions(&p, &facts(&standings)), [Condition::NoVerdict]);
    // A later reading of the same slot replaces the earlier no-verdict.
    let rerun = [
        standing("v1", "spec-conformance", 1, Word::NoVerdict),
        standing("v2", "spec-conformance", 1, Word::NoFindings),
    ];
    assert!(evaluate(&p, &facts(&rerun)).land);
    // One slot read `findings` and the other gave no reading: the check
    // reads `no-verdict`, the word for a slot that is run again, beside the
    // finding that holds.
    let two = policy(json!({"mode": "policy", "requires": ["spec-conformance"], "judges": 2}));
    let mixed = [
        found(
            "v1",
            "spec-conformance",
            1,
            vec![finding("a.rs", Severity::High)],
        ),
        standing("v2", "spec-conformance", 2, Word::NoVerdict),
    ];
    assert_eq!(
        conditions(&two, &facts(&mixed)),
        [Condition::NoVerdict, Condition::Findings]
    );
}

#[test]
fn tamper_and_an_unchecked_attempt_each_hold() {
    let p = requires_conformance();
    let standings = [standing("v1", "spec-conformance", 1, Word::NoFindings)];
    let with = |tamper| Facts {
        tamper,
        ..facts(&standings)
    };
    assert_eq!(conditions(&p, &with(Tamper::Found)), [Condition::Tamper]);
    assert_eq!(
        conditions(&p, &with(Tamper::Unchecked)),
        [Condition::TamperUnchecked]
    );
}

/// A candidate that touches the authority set is never landed by policy,
/// whatever the judges return.
#[test]
fn an_authority_path_holds_whatever_the_verdicts() {
    let p = requires_conformance();
    let standings = [standing("v1", "spec-conformance", 1, Word::NoFindings)];
    let f = Facts {
        authority_change: true,
        ..facts(&standings)
    };
    assert_eq!(conditions(&p, &f), [Condition::AuthorityChange]);
}

#[test]
fn the_required_count_and_the_required_independence_are_both_needed() {
    let two = policy(json!({"mode": "policy", "requires": ["spec-conformance"], "judges": 2}));
    let one = [standing("v1", "spec-conformance", 1, Word::NoFindings)];
    assert_eq!(conditions(&two, &facts(&one)), [Condition::VerdictMissing]);
    let both = [
        standing("v1", "spec-conformance", 1, Word::NoFindings),
        standing("v2", "spec-conformance", 2, Word::NoFindings),
    ];
    assert!(evaluate(&two, &facts(&both)).land);

    let model = policy(json!({"mode": "policy", "requires": ["spec-conformance"],
                              "independence": "separate-model"}));
    assert_eq!(conditions(&model, &facts(&one)), [Condition::Independence]);
    let not_independent = [Standing {
        independence: None,
        ..standing("v1", "spec-conformance", 1, Word::NoFindings)
    }];
    assert_eq!(
        conditions(&requires_conformance(), &facts(&not_independent)),
        [Condition::Independence]
    );
}

#[test]
fn a_verdict_that_does_not_count_satisfies_nothing() {
    let p = requires_conformance();
    let superseded = [Standing {
        counts: false,
        ..standing("v1", "spec-conformance", 1, Word::NoFindings)
    }];
    assert_eq!(
        conditions(&p, &facts(&superseded)),
        [Condition::VerdictMissing]
    );
}

/// Section 3.13: accepting the same bytes again stops the earlier
/// `no-findings` counting, and the finding still holds.
#[test]
fn a_finding_bound_to_the_candidate_holds_under_a_new_acceptance() {
    let p = policy(json!({"mode": "policy", "requires": ["spec-conformance", "coverage"]}));
    let standings = [
        Standing {
            counts: false,
            ..standing("v1", "spec-conformance", 1, Word::NoFindings)
        },
        Standing {
            counts: false,
            ..found("v2", "coverage", 1, vec![finding("a.rs", Severity::Medium)])
        },
    ];
    let evaluation = evaluate(&p, &facts(&standings));
    assert!(
        evaluation
            .unmet
            .iter()
            .any(|u| u.condition == Condition::Findings)
    );
    assert_eq!(evaluation.findings[0].disposition, Disposition::Carried);
    // Until an operator's decision waives it.
    let waived = [finding("a.rs", Severity::Medium).id];
    let f = Facts {
        waived: &waived,
        ..facts(&standings)
    };
    let evaluation = evaluate(&p, &f);
    assert!(
        !evaluation
            .unmet
            .iter()
            .any(|u| u.condition == Condition::Findings)
    );
    assert_eq!(evaluation.findings[0].disposition, Disposition::Waived);
}

#[test]
fn a_finding_below_blocking_is_not_blocking_and_one_at_it_is_carried() {
    let p = policy(json!({"mode": "policy", "requires": ["spec-conformance"],
                          "blocking": "medium"}));
    let standings = [
        standing("v1", "spec-conformance", 1, Word::NoFindings),
        found(
            "v2",
            "coverage",
            1,
            vec![
                finding("low.rs", Severity::Low),
                finding("mid.rs", Severity::Medium),
            ],
        ),
    ];
    let evaluation = evaluate(&p, &facts(&standings));
    assert_eq!(evaluation.findings[0].disposition, Disposition::NotBlocking);
    assert_eq!(evaluation.findings[1].disposition, Disposition::Carried);
    assert_eq!(
        evaluation
            .unmet
            .iter()
            .map(|u| u.condition)
            .collect::<Vec<_>>(),
        [Condition::Findings]
    );
    let only_low = [
        standing("v1", "spec-conformance", 1, Word::NoFindings),
        found("v2", "coverage", 1, vec![finding("low.rs", Severity::Low)]),
    ];
    assert!(evaluate(&p, &facts(&only_low)).land);
    // With `blocking` defaulted, any finding holds.
    assert!(!evaluate(&requires_conformance(), &facts(&only_low)).land);
}

/// Section 3.13: an operator lands over two findings, both `waived`.
#[test]
fn an_operator_lands_over_findings_and_each_is_waived_under_their_name() {
    let standings = [found(
        "v1",
        "spec-conformance",
        1,
        vec![
            finding("a.rs", Severity::High),
            finding("b.rs", Severity::Low),
        ],
    )];
    let required = ["spec-conformance".to_string(), "coverage".to_string()];
    let d = decision::operator_land(
        "bart",
        "read both",
        Binding::default(),
        &standings,
        &required,
    );
    assert_eq!(d.value, Value::Land);
    assert!(matches!(&d.by, Decider::Operator { name } if name == "bart"));
    assert_eq!(d.findings.len(), 2);
    assert!(
        d.findings
            .iter()
            .all(|f| f.disposition == Disposition::Waived)
    );
    // The check no judge returned is named, not passed over.
    assert_eq!(d.not_returned, ["coverage"]);
}

#[test]
fn an_operator_hold_carries_the_named_findings_and_waives_the_rest() {
    let a = finding("a.rs", Severity::High);
    let b = finding("b.rs", Severity::Low);
    let standings = [found(
        "v1",
        "spec-conformance",
        1,
        vec![a.clone(), b.clone()],
    )];
    let all = decision::operator_hold("bart", "no", Binding::default(), &standings, &[]).unwrap();
    assert_eq!(all.carried().count(), 2);
    let one = decision::operator_hold(
        "bart",
        "no",
        Binding::default(),
        &standings,
        std::slice::from_ref(&a.id),
    )
    .unwrap();
    assert_eq!(
        one.carried().map(|d| &d.finding.id).collect::<Vec<_>>(),
        [&a.id]
    );
    assert_eq!(one.findings[1].disposition, Disposition::Waived);
    assert_eq!(
        decision::operator_hold(
            "bart",
            "no",
            Binding::default(),
            &standings,
            &["nope".into()]
        )
        .unwrap_err(),
        "nope"
    );
}

// Spec 087 sections 3.1 and 3.3: the `redelivery` member, and the hold on a
// failed delivery.

#[test]
fn redelivery_mode_is_read_from_the_committed_member_and_absent_is_operator() {
    let absent = requires_conformance();
    assert_eq!(absent.redelivery.value, Mode::Operator);
    assert_eq!(absent.redelivery.layer, DEFAULTED);
    let set = parse(
        Some(&json!({
            "decision": {"mode": "policy", "requires": ["spec-conformance"]},
            "redelivery": {"mode": "policy"}
        })),
        &[],
    )
    .unwrap();
    assert_eq!(set.redelivery.value, Mode::Policy);
    assert_eq!(set.redelivery.layer, PROJECT_LAYER);
    assert_ne!(set.digest, absent.digest);
}

#[test]
fn redelivery_policy_without_a_deciding_policy_and_any_other_value_are_malformed() {
    let refused = |review: serde_json::Value| parse(Some(&review), &[]).unwrap_err();
    for decision in [
        json!({}),
        json!({"mode": "operator"}),
        json!({"requires": ["spec-conformance"]}),
    ] {
        let why = refused(json!({"decision": decision, "redelivery": {"mode": "policy"}}));
        assert!(why.contains("project.review.redelivery.mode"), "{why}");
    }
    let why = refused(json!({"redelivery": {"mode": "always"}}));
    assert!(why.contains("project.review.redelivery.mode"), "{why}");
    let why = refused(json!({"redelivery": {"mode": "operator", "after": 1}}));
    assert!(why.contains("project.review.redelivery.after"), "{why}");
    // `operator` stated needs nothing.
    assert!(parse(Some(&json!({"redelivery": {"mode": "operator"}})), &[]).is_ok());
}

fn failed<'a>(
    findings: &'a [Finding],
    checks: &'a [decision::FailedCheck],
) -> decision::Failed<'a> {
    decision::Failed {
        result: "delivery-result-000001",
        findings,
        failed_checks: checks,
    }
}

#[test]
fn redelivery_hold_by_policy_carries_the_blocking_findings_and_names_the_result() {
    let policy = parse(
        Some(&json!({
            "decision": {"mode": "policy", "requires": ["spec-conformance"], "blocking": "medium"},
            "redelivery": {"mode": "policy"}
        })),
        &[],
    )
    .unwrap();
    let findings = [
        finding("a.rs", Severity::High),
        finding("b.rs", Severity::Low),
    ];
    let checks = [decision::FailedCheck {
        name: "ci-gate".into(),
        conclusion: "FAILURE".into(),
    }];
    let held = decision::delivery_hold(&policy, Binding::default(), &failed(&findings, &checks));
    assert_eq!(held.value, Value::Hold);
    assert!(matches!(&held.by, Decider::Policy { digest, layer }
        if *digest == policy.digest && layer == PROJECT_LAYER));
    assert_eq!(held.unmet.len(), 1);
    assert_eq!(held.unmet[0].condition, Condition::DeliveryFailed);
    let dispositions: Vec<_> = held
        .findings
        .iter()
        .map(|d| (d.check.as_str(), d.verdict.as_str(), d.disposition))
        .collect();
    assert_eq!(
        dispositions,
        [
            (
                "hosted-review",
                "delivery-result-000001",
                Disposition::Carried
            ),
            (
                "hosted-review",
                "delivery-result-000001",
                Disposition::NotBlocking
            ),
        ]
    );
    let outer = held.delivery.as_ref().unwrap();
    assert_eq!(outer.result, "delivery-result-000001");
    assert_eq!(outer.failed_checks, checks);
    assert!(held.considered.is_empty());

    // A failed check alone carries nothing.
    let bare = decision::delivery_hold(&policy, Binding::default(), &failed(&[], &checks));
    assert_eq!(bare.value, Value::Hold);
    assert_eq!(bare.carried().count(), 0);
}

#[test]
fn redelivery_hold_by_an_operator_selects_among_the_results_findings() {
    let findings = [
        finding("a.rs", Severity::High),
        finding("b.rs", Severity::Low),
    ];
    let all = decision::operator_delivery_hold(
        "bart",
        "fix",
        Binding::default(),
        &failed(&findings, &[]),
        &[],
    )
    .unwrap();
    assert_eq!(all.carried().count(), 2);
    assert!(all.unmet.is_empty() && all.by_operator());
    let one = decision::operator_delivery_hold(
        "bart",
        "fix a",
        Binding::default(),
        &failed(&findings, &[]),
        &[findings[0].id.clone()],
    )
    .unwrap();
    let dispositions: Vec<_> = one.findings.iter().map(|d| d.disposition).collect();
    assert_eq!(dispositions, [Disposition::Carried, Disposition::Waived]);
    let unknown = decision::operator_delivery_hold(
        "bart",
        "fix",
        Binding::default(),
        &failed(&findings, &[]),
        &["nope".into()],
    )
    .unwrap_err();
    assert_eq!(unknown, "nope");
}
