//! Spec 161: `AdmissionPolicy` version 2 (platform spec 017 B-4 to B-6).
//!
//! A policy written today keeps its bytes and digest; absent and `1` read as
//! version 1, evaluated as version 2 with `delegator_may_approve: false`;
//! every other version is refused when read; under version 2 only a
//! `passkey` or `idp` act bound to the registration and made under no
//! delegation counts; and the submitter's own approval follows section 3.5's
//! truth table.

use statecraft_envelope::admission::{
    AdmissionInput, Assurance, Decision, Prescreen, evaluate, evaluate_traced, policy_eval_claim,
};
use statecraft_envelope::attestation::{AttestationId, Principal, PrincipalKind};
use statecraft_envelope::bundle::policy_digest;
use statecraft_envelope::cbor::encode;
use statecraft_envelope::dimensions::{Admission, AdmissionPolicy, PolicyVersion, RefusalCode};
use statecraft_envelope::hash::Hash;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Claimed, Execution, Submitter, Via};

fn human(id: &str) -> Principal {
    Principal::new(PrincipalKind::Human, id)
}

fn via() -> Via {
    Via {
        delegation: "dlg-1".into(),
        chain: "b3:chain".into(),
        execution: Execution {
            repository: "acme/widgets".into(),
            spec: "161".into(),
            run: "run-1".into(),
            attempt: "a1".into(),
            branch_prefix: "agent/161/".into(),
            host: "0f8fad5b-d9cb-469f-a165-70867728950e".into(),
            host_key: "b3:hostkey".into(),
        },
        branch: None,
        claimed: Claimed {
            provider: "anthropic".into(),
            account: "work".into(),
            model: None,
        },
    }
}

fn registration() -> Hash {
    Hash::of(b"the revision.registered record")
}

fn direct(sub: &str) -> Submitter {
    Submitter::new(human(sub), None).unwrap()
}

fn delegated(sub: &str) -> Submitter {
    Submitter::new(human(sub), Some(via())).unwrap()
}

/// A decision recorded as a strong human act bound to the registration.
fn bound(n: u8, reviewer: &str, assurance: Assurance) -> Decision {
    Decision {
        assurance: Some(assurance),
        submission: Some(registration()),
        ..Decision::new(AttestationId(Hash::of(&[n])), true, human(reviewer))
    }
}

fn read(json: &str) -> Result<AdmissionPolicy, serde_json::Error> {
    serde_json::from_str(json)
}

fn v2(min_approvals: u32, approver_may_not_be_submitter: bool, dma: bool) -> AdmissionPolicy {
    AdmissionPolicy {
        policy_version: Some(2),
        min_approvals,
        approver_may_not_be_submitter,
        delegator_may_approve: dma,
        ..AdmissionPolicy::default()
    }
}

fn run(policy: &AdmissionPolicy, submitter: &Submitter, decisions: &[Decision]) -> Admission {
    evaluate(
        policy,
        &AdmissionInput {
            erased_evidence: &[],
            verdicts: &[],
            decisions,
            submitter,
            registration: registration(),
            prescreen: Prescreen::Missing,
        },
    )
}

/// R-1: the member is skipped at its default, so every policy written today
/// keeps its bytes and the digest that pins it.
#[test]
fn a_policy_written_today_serializes_and_digests_unchanged() {
    let today = [
        r#"{"require_integrity":false,"require_signature":false,"require_issuer_trust":false}"#,
        r#"{"require_integrity":true,"require_signature":true,"require_issuer_trust":true}"#,
        r#"{"require_integrity":true,"require_signature":false,"require_issuer_trust":false,"policy_version":1,"require_artifacts":["receipt"],"require_subject_binding":true,"min_approvals":2,"approvers_distinct":true,"approver_may_not_be_submitter":true,"refuse_on_prescreen_findings":true}"#,
    ];
    for json in today {
        let p = read(json).unwrap();
        assert!(!p.delegator_may_approve);
        assert_eq!(serde_json::to_string(&p).unwrap(), json);
        let as_written =
            Value::from_json(&serde_json::from_str::<serde_json::Value>(json).unwrap()).unwrap();
        assert_eq!(policy_digest(&p), Hash::of(&encode(&as_written)));
        assert_eq!(p.digest(), policy_digest(&p));
    }
    assert_eq!(
        serde_json::to_string(&AdmissionPolicy::strict()).unwrap(),
        today[1]
    );
    // A version 2 policy carries the member when it is set, and only then.
    let set = v2(1, true, true);
    let json = serde_json::to_string(&set).unwrap();
    assert!(json.contains(r#""policy_version":2"#), "{json}");
    assert!(json.contains(r#""delegator_may_approve":true"#), "{json}");
    assert_eq!(read(&json).unwrap(), set);
    assert!(
        !serde_json::to_string(&v2(1, true, false))
            .unwrap()
            .contains("delegator")
    );
}

/// R-2: absent and `1` read as version 1, `2` as version 2, any other
/// version is refused when read with an error naming it; and a version 1
/// policy cannot say `true` and be evaluated as `false`.
#[test]
fn a_version_is_read_and_an_unknown_one_is_refused_naming_it() {
    let base =
        r#""require_integrity":false,"require_signature":false,"require_issuer_trust":false"#;
    let absent = read(&format!("{{{base}}}")).unwrap();
    let one = read(&format!("{{{base},\"policy_version\":1}}")).unwrap();
    let two = read(&format!("{{{base},\"policy_version\":2}}")).unwrap();
    assert_eq!(absent.version().unwrap(), PolicyVersion::V1);
    assert_eq!(one.version().unwrap(), PolicyVersion::V1);
    assert_eq!(two.version().unwrap(), PolicyVersion::V2);
    for n in [0, 4, 7, 4_000_000_000u32] {
        let e = read(&format!("{{{base},\"policy_version\":{n}}}")).unwrap_err();
        let text = e.to_string();
        assert!(text.contains("validation"), "{text}");
        assert!(
            text.contains(&format!("admission policy version {n} ")),
            "{text}"
        );
    }
    for version in ["", ",\"policy_version\":1"] {
        let e = read(&format!(
            "{{{base}{version},\"delegator_may_approve\":true}}"
        ))
        .unwrap_err();
        assert!(e.to_string().contains("delegator_may_approve"), "{e}");
    }
    let ok = read(&format!(
        "{{{base},\"policy_version\":2,\"delegator_may_approve\":true}}"
    ))
    .unwrap();
    assert!(ok.delegator_may_approve);
    // A value built in code is judged by the same rule.
    let built = AdmissionPolicy {
        policy_version: Some(4),
        ..AdmissionPolicy::default()
    };
    assert!(built.version().is_err());
}

/// A policy built in code with a version no reader knows is never evaluated.
#[test]
#[should_panic(expected = "an evaluated policy is readable")]
fn a_policy_naming_an_unknown_version_is_never_evaluated() {
    let built = AdmissionPolicy {
        policy_version: Some(4),
        ..AdmissionPolicy::default()
    };
    run(&built, &direct("sam"), &[]);
}

/// R-2 and R-3: a version 1 policy is evaluated with `delegator_may_approve:
/// false`, and neither the delegation nor the digest changes a check, so a
/// delegated self-approval is refused and every decision counts as before.
#[test]
fn a_version_1_policy_is_evaluated_with_delegator_may_approve_false() {
    for version in [None, Some(1)] {
        let policy = AdmissionPolicy {
            policy_version: version,
            min_approvals: 1,
            approver_may_not_be_submitter: true,
            ..AdmissionPolicy::default()
        };
        let own = [Decision::new(
            AttestationId(Hash::of(b"o")),
            true,
            human("sam"),
        )];
        let refused = Admission::refuse(vec![
            RefusalCode::ApproverIsSubmitter,
            RefusalCode::ApprovalsInsufficient { have: 0, need: 1 },
        ]);
        assert_eq!(run(&policy, &direct("sam"), &own), refused);
        assert_eq!(run(&policy, &delegated("sam"), &own), refused);
        // Under version 1 an act's absence, a session act and another digest
        // each change nothing: the decision counts.
        let other = [
            Decision::new(AttestationId(Hash::of(b"1")), true, human("rae")),
            Decision {
                assurance: Some(Assurance::Session),
                submission: Some(Hash::of(b"another record")),
                ..Decision::new(AttestationId(Hash::of(b"2")), true, human("lee"))
            },
        ];
        for submitter in [direct("sam"), delegated("sam")] {
            let input = AdmissionInput {
                erased_evidence: &[],
                verdicts: &[],
                decisions: &other,
                submitter: &submitter,
                registration: registration(),
                prescreen: Prescreen::Missing,
            };
            let plain = AdmissionInput {
                erased_evidence: &[],
                decisions: &other[..1],
                ..input.clone()
            };
            assert_eq!(evaluate(&policy, &input), Admission::Admit);
            assert_eq!(evaluate(&policy, &plain), Admission::Admit);
            let traced = evaluate_traced(&policy, &input);
            assert_eq!(
                serde_json::to_value(&traced.checks).unwrap(),
                serde_json::to_value(&evaluate_traced(&policy, &plain).checks).unwrap()
            );
        }
    }
}

/// Spec 184 R-8: under version 1 a decision made under a delegation is no
/// decision and refuses nothing by itself, whatever the submission's own
/// delegation; without the delegation the same decision counts.
#[test]
fn a_version_1_policy_counts_no_decision_made_under_a_delegation() {
    for version in [None, Some(1)] {
        for submitter in [direct("sam"), delegated("sam")] {
            for reviewer in ["lee", "sam"] {
                let mut policy = AdmissionPolicy {
                    policy_version: version,
                    min_approvals: 1,
                    ..AdmissionPolicy::default()
                };
                let mut decision =
                    Decision::new(AttestationId(Hash::of(b"d")), true, human(reviewer));
                let counted = [decision.clone()];
                assert_eq!(run(&policy, &submitter, &counted), Admission::Admit);
                decision.delegation = Some(via());
                let decision = [decision];
                assert_eq!(
                    run(&policy, &submitter, &decision),
                    Admission::refuse(vec![RefusalCode::ApprovalsInsufficient {
                        have: 0,
                        need: 1
                    }])
                );
                policy.min_approvals = 0;
                policy.approver_may_not_be_submitter = true;
                assert_eq!(run(&policy, &submitter, &decision), Admission::Admit);
            }
        }
    }
}

/// R-5: the four rows of section 3.5, where the approver is the submitter.
#[test]
fn the_four_rows_of_the_truth_table() {
    let own = [bound(1, "sam", Assurance::Passkey)];
    let refused = Admission::refuse(vec![
        RefusalCode::ApproverIsSubmitter,
        RefusalCode::ApprovalsInsufficient { have: 0, need: 1 },
    ]);
    // Row 1: direct, forbidden, either: refused.
    for dma in [false, true] {
        assert_eq!(
            run(&v2(1, true, dma), &direct("sam"), &own),
            refused,
            "{dma}"
        );
    }
    // Row 2: delegated, forbidden, false: refused.
    assert_eq!(run(&v2(1, true, false), &delegated("sam"), &own), refused);
    // Row 3: delegated, forbidden, true: passes, and the approval counts.
    assert_eq!(
        run(&v2(1, true, true), &delegated("sam"), &own),
        Admission::Admit
    );
    let traced = evaluate_traced(
        &v2(1, true, true),
        &AdmissionInput {
            erased_evidence: &[],
            verdicts: &[],
            decisions: &own,
            submitter: &delegated("sam"),
            registration: registration(),
            prescreen: Prescreen::Missing,
        },
    );
    assert_eq!(
        serde_json::to_value(&traced.checks).unwrap(),
        serde_json::json!([
            {"id": "approver-is-submitter", "result": "allow"},
            {"id": "approval-count", "result": "allow"},
        ])
    );
    // Row 4: not forbidden: the flag is inert, and the approval counts.
    for submitter in [direct("sam"), delegated("sam")] {
        for dma in [false, true] {
            assert_eq!(
                run(&v2(1, false, dma), &submitter, &own),
                Admission::Admit,
                "{dma}"
            );
        }
    }
}

/// R-4: a `session` act, an act without `submission`, an act bound to
/// another record and a decision under a delegation each count as none,
/// refusing with the code a missing approval refuses with; `passkey` and
/// `idp` acts bound to the registration count.
#[test]
fn only_a_strong_act_bound_to_the_registration_and_undelegated_counts() {
    let policy = v2(1, true, false);
    let none = Admission::refuse(vec![RefusalCode::ApprovalsInsufficient {
        have: 0,
        need: 1,
    }]);
    let cases = [
        (
            "no recorded act",
            Decision::new(AttestationId(Hash::of(b"n")), true, human("rae")),
        ),
        ("a session act", bound(1, "rae", Assurance::Session)),
        (
            "an act without submission",
            Decision {
                submission: None,
                ..bound(2, "rae", Assurance::Passkey)
            },
        ),
        (
            "an act bound to another record",
            Decision {
                submission: Some(Hash::of(b"another revision.registered record")),
                ..bound(3, "rae", Assurance::Idp)
            },
        ),
        (
            "a decision under a delegation",
            Decision {
                delegation: Some(via()),
                ..bound(4, "rae", Assurance::Passkey)
            },
        ),
    ];
    for (what, d) in &cases {
        assert!(!d.counts_under_v2(registration()), "{what}");
        assert_eq!(
            run(&policy, &direct("sam"), std::slice::from_ref(d)),
            none,
            "{what}"
        );
    }
    // An uncounted act by the submitter is absent, so it is no
    // approver-is-submitter refusal either.
    let own_session = [bound(5, "sam", Assurance::Session)];
    assert_eq!(run(&policy, &direct("sam"), &own_session), none);
    for assurance in [Assurance::Passkey, Assurance::Idp] {
        let d = bound(6, "rae", assurance);
        assert!(d.counts_under_v2(registration()));
        assert_eq!(run(&policy, &direct("sam"), &[d]), Admission::Admit);
    }
    // A change request is never an approval, whatever its act.
    let request = Decision {
        approves: false,
        ..bound(7, "rae", Assurance::Passkey)
    };
    assert_eq!(run(&policy, &direct("sam"), &[request]), none);
}

/// I-1: the policy-eval claim is the same function of the admission under
/// both versions, and the evaluation is deterministic.
#[test]
fn the_policy_eval_claim_and_determinism_are_unchanged() {
    let own = [bound(1, "sam", Assurance::Passkey)];
    let policy = v2(1, true, true);
    let a = run(&policy, &delegated("sam"), &own);
    let b = run(&policy, &delegated("sam"), &own);
    assert_eq!(a, b);
    let claim = policy_eval_claim(policy_digest(&policy), &[], &a, None);
    assert_eq!(
        encode(&claim),
        encode(&policy_eval_claim(
            policy_digest(&policy),
            &[],
            &Admission::Admit,
            None
        ))
    );
}
