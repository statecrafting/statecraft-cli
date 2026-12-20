//! Spec 170, R-1 through R-4: policy compatibility and delegated evidence.
//! Complete evidence reaches the deliberately unbuilt root check, never admission.

use statecraft_envelope::admission::{
    AcceptanceRecord, AdmissionInput, Assurance, CandidateTree, ChainRecord, Decision,
    DelegatedCount, DelegatedDecision, DelegatedEvidence, GrantRecord, JudgeRecord, JudgeVerdict,
    Prescreen, RecordOrigin, RecordSession, RecordSigner, Uncounted, assess, evaluate_traced,
    evaluate_traced_with, evaluate_with,
};
use statecraft_envelope::attestation::{AttestationId, Principal, PrincipalKind};
use statecraft_envelope::bundle::policy_digest;
use statecraft_envelope::cbor::encode;
use statecraft_envelope::dimensions::{
    Admission, AdmissionPolicy, DecisionKind, PolicyVersion, RefusalCode,
};
use statecraft_envelope::hash::{Hash, KeyId};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Claimed, Execution, Submitter, Via};

const BASE: &str =
    r#""require_integrity":false,"require_signature":false,"require_issuer_trust":false"#;

fn human(id: &str) -> Principal {
    Principal::new(PrincipalKind::Human, id)
}

fn registration() -> Hash {
    Hash::of(b"revision.registered")
}

fn via() -> Via {
    Via {
        delegation: "authoring-delegation".into(),
        chain: Hash::of(b"authoring-chain").to_hex(),
        execution: Execution {
            repository: "acme/widgets".into(),
            spec: "170".into(),
            run: "authoring-run".into(),
            attempt: "authoring-attempt".into(),
            branch_prefix: "agent/170/".into(),
            host: "authoring-host".into(),
            host_key: Hash::of(b"authoring-key").to_hex(),
        },
        branch: None,
        claimed: Claimed {
            provider: "anthropic".into(),
            account: "work".into(),
            model: None,
        },
    }
}

fn direct() -> Submitter {
    Submitter::new(human("sam"), None).unwrap()
}

fn bound(label: &[u8], reviewer: &str, assurance: Assurance) -> Decision {
    Decision {
        assurance: Some(assurance),
        submission: Some(registration()),
        ..Decision::new(AttestationId(Hash::of(label)), true, human(reviewer))
    }
}

fn origin(host: &str, run: &str, attempt: &str, session: &str) -> RecordOrigin {
    RecordOrigin {
        session: RecordSession {
            host: Some(host.into()),
            run: run.into(),
            attempt: attempt.into(),
            session: Some(session.into()),
        },
        cell: false,
        signer: RecordSigner::Host(host.into()),
    }
}

fn cell(origin: &mut RecordOrigin) {
    origin.session.host = None;
    origin.cell = true;
    origin.signer = RecordSigner::Issuer;
}

struct Fixture {
    policy: AdmissionPolicy,
    submitter: Submitter,
    decision: Decision,
    evidence: DelegatedEvidence,
}

impl Fixture {
    fn full() -> Self {
        let mut review_via = via();
        review_via.delegation = "review-delegation".into();
        review_via.chain = Hash::of(b"review-chain").to_hex();
        review_via.execution.run = "review-run".into();
        review_via.execution.attempt = "review-attempt".into();
        let decision = Decision {
            delegation: Some(review_via.clone()),
            ..bound(b"delegated-decision", "rae", Assurance::Session)
        };
        let tree = Some(CandidateTree {
            format: "sha256".into(),
            oid: Hash::of(b"candidate-tree").to_hex(),
        });
        let acceptance = AcceptanceRecord {
            digest: Hash::of(b"acceptance"),
            word: "accepted".into(),
            tree: tree.clone(),
            origin: origin(
                "acceptance-host",
                "acceptance-run",
                "a1",
                "acceptance-session",
            ),
        };
        let judge = JudgeRecord {
            acceptance: acceptance.digest,
            verdict: JudgeVerdict::NoFindings,
            in_force: true,
            tree: tree.clone(),
            origin: origin("judge-host", "judge-run", "a1", "judge-session"),
        };
        let own = DelegatedDecision {
            kind: DecisionKind::ReviewDecide,
            at: Some(Hlc::new(100, 0)),
            chain: Some(ChainRecord {
                digest: review_via.chain,
                depth: 1,
                root: KeyId(Hash::of(b"owner-root")),
            }),
            grant: Some(GrantRecord {
                id: review_via.delegation,
                sub: "rae".into(),
                not_after: 200,
                act: Some(Assurance::Passkey),
            }),
            revoked: false,
        };
        let evidence = DelegatedEvidence {
            tree,
            authoring: Some(origin(
                "authoring-host",
                "authoring-run",
                "authoring-attempt",
                "authoring-session",
            )),
            acceptance: Some(acceptance),
            judges: vec![judge],
            decisions: [(decision.id, own)].into(),
        };
        Self {
            policy: AdmissionPolicy {
                policy_version: Some(3),
                count_delegated_decisions: true,
                min_approvals: 1,
                ..AdmissionPolicy::default()
            },
            submitter: Submitter::new(human("sam"), Some(via())).unwrap(),
            decision,
            evidence,
        }
    }

    fn input<'a>(&'a self, decisions: &'a [Decision]) -> AdmissionInput<'a> {
        AdmissionInput {
            verdicts: &[],
            decisions,
            submitter: &self.submitter,
            registration: registration(),
            prescreen: Prescreen::Missing,
        }
    }

    fn own(&mut self) -> &mut DelegatedDecision {
        self.evidence.decisions.get_mut(&self.decision.id).unwrap()
    }

    fn acceptance(&mut self) -> &mut AcceptanceRecord {
        self.evidence.acceptance.as_mut().unwrap()
    }

    fn authoring(&mut self) -> &mut RecordOrigin {
        self.evidence.authoring.as_mut().unwrap()
    }

    fn check(&self, condition: &'static str, reason: &'static str) {
        let input = self.input(std::slice::from_ref(&self.decision));
        assert_eq!(
            assess(&self.policy, &input, &self.evidence, &self.decision),
            DelegatedCount {
                counted: false,
                failed: Some(Uncounted { condition, reason }),
                shared_host: false,
            },
            "{condition}/{reason}"
        );
        assert_eq!(
            evaluate_with(&self.policy, &input, &self.evidence),
            Admission::refuse(vec![RefusalCode::ApprovalsInsufficient {
                have: 0,
                need: 1
            }]),
            "{condition}/{reason} must not count"
        );
    }
}

fn changed(condition: &'static str, reason: &'static str, change: impl FnOnce(&mut Fixture)) {
    let mut fixture = Fixture::full();
    change(&mut fixture);
    fixture.check(condition, reason);
}

/// R-1, R-2: fixed legacy wire bytes, canonical digests and versions survive a round trip.
#[test]
fn legacy_policy_bytes_and_digests_are_unchanged() {
    let fixtures = [
        r#"{"require_integrity":false,"require_signature":false,"require_issuer_trust":false}"#,
        r#"{"require_integrity":true,"require_signature":true,"require_issuer_trust":true}"#,
        r#"{"require_integrity":false,"require_signature":false,"require_issuer_trust":false,"policy_version":1}"#,
        r#"{"require_integrity":false,"require_signature":false,"require_issuer_trust":false,"policy_version":2}"#,
        r#"{"require_integrity":false,"require_signature":false,"require_issuer_trust":false,"policy_version":2,"delegator_may_approve":true}"#,
        r#"{"require_integrity":true,"require_signature":false,"require_issuer_trust":false,"policy_version":1,"require_artifacts":["receipt"],"require_subject_binding":true,"min_approvals":2,"approvers_distinct":true,"approver_may_not_be_submitter":true,"refuse_on_prescreen_findings":true}"#,
    ];
    for json in fixtures {
        let policy: AdmissionPolicy = serde_json::from_str(json).unwrap();
        let written = serde_json::to_string(&policy).unwrap();
        assert_eq!(written, json);
        assert!(!written.contains("count_delegated_decisions"));
        assert!(!written.contains("critical_decision_kinds"));
        assert!(!policy.counts_delegated());
        assert_eq!(
            policy.version().unwrap(),
            if policy.policy_version == Some(2) {
                PolicyVersion::V2
            } else {
                PolicyVersion::V1
            }
        );
        let value = Value::from_json(&serde_json::from_str(json).unwrap()).unwrap();
        assert_eq!(policy.digest(), Hash::of(&encode(&value)));
        assert_eq!(policy.digest(), policy_digest(&policy));
        let reread: AdmissionPolicy = serde_json::from_str(&written).unwrap();
        assert_eq!(policy.digest(), reread.digest());
    }
    // Explicit false is accepted but omitted, as it was before v3.
    for version in ["", ",\"policy_version\":1", ",\"policy_version\":2"] {
        let json = format!("{{{BASE}{version},\"delegator_may_approve\":false}}");
        let policy: AdmissionPolicy = serde_json::from_str(&json).unwrap();
        assert_eq!(
            serde_json::to_string(&policy).unwrap(),
            format!("{{{BASE}{version}}}")
        );
    }
}

/// R-2: unknown versions are validation errors naming the version.
#[test]
fn unknown_versions_are_refused() {
    for version in [4, 0, 7] {
        let json = format!("{{{BASE},\"policy_version\":{version}}}");
        let error = serde_json::from_str::<AdmissionPolicy>(&json)
            .unwrap_err()
            .to_string();
        assert!(error.contains("validation"), "{error}");
        assert!(
            error.contains(&format!("admission policy version {version} ")),
            "{error}"
        );
    }
}

/// R-1: legacy versions refuse enabled v3 members on the wire and in code.
#[test]
fn legacy_versions_refuse_v3_members() {
    for version in [None, Some(1), Some(2)] {
        let version_json = version
            .map(|v| format!(",\"policy_version\":{v}"))
            .unwrap_or_default();
        for (member, value) in [
            ("count_delegated_decisions", "true"),
            ("critical_decision_kinds", r#"["run.decide"]"#),
        ] {
            let json = format!("{{{BASE}{version_json},\"{member}\":{value}}}");
            let error = serde_json::from_str::<AdmissionPolicy>(&json)
                .unwrap_err()
                .to_string();
            assert!(error.contains(member), "{error}");
            let built = AdmissionPolicy {
                policy_version: version,
                count_delegated_decisions: member == "count_delegated_decisions",
                critical_decision_kinds: if member == "critical_decision_kinds" {
                    vec![DecisionKind::RunDecide]
                } else {
                    vec![]
                },
                ..AdmissionPolicy::default()
            };
            let error = built.version().unwrap_err().to_string();
            assert!(error.contains(member), "{error}");
        }
        if version != Some(2) {
            let json = format!("{{{BASE}{version_json},\"delegator_may_approve\":true}}");
            assert!(
                serde_json::from_str::<AdmissionPolicy>(&json)
                    .unwrap_err()
                    .to_string()
                    .contains("delegator_may_approve")
            );
        }
    }
}

/// R-1: critical kinds are sorted, unique known words, omitted when empty.
#[test]
fn critical_kinds_have_a_canonical_wire_form() {
    for list in [
        r#"["run.decide","review.decide"]"#,
        r#"["review.decide","review.decide"]"#,
        r#"["merge.decide"]"#,
    ] {
        let json = format!("{{{BASE},\"policy_version\":3,\"critical_decision_kinds\":{list}}}");
        let error = serde_json::from_str::<AdmissionPolicy>(&json)
            .unwrap_err()
            .to_string();
        assert!(error.contains("critical_decision_kinds"), "{error}");
    }
    for list in [r#"["review.decide","run.decide"]"#, r#"["run.decide"]"#] {
        let json = format!("{{{BASE},\"policy_version\":3,\"critical_decision_kinds\":{list}}}");
        let policy: AdmissionPolicy = serde_json::from_str(&json).unwrap();
        assert_eq!(policy.version().unwrap(), PolicyVersion::V3);
        assert!(!policy.counts_delegated());
        assert_eq!(serde_json::to_string(&policy).unwrap(), json);
    }
    let empty: AdmissionPolicy = serde_json::from_str(&format!(
        "{{{BASE},\"policy_version\":3,\"critical_decision_kinds\":[]}}"
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_string(&empty).unwrap(),
        format!("{{{BASE},\"policy_version\":3}}")
    );
    for kinds in [
        vec![DecisionKind::RunDecide, DecisionKind::ReviewDecide],
        vec![DecisionKind::ReviewDecide, DecisionKind::ReviewDecide],
    ] {
        let built = AdmissionPolicy {
            critical_decision_kinds: kinds,
            ..empty.clone()
        };
        assert!(
            built
                .version()
                .unwrap_err()
                .to_string()
                .contains("critical_decision_kinds")
        );
    }
}

/// R-2: with the switch off, direct/delegated submissions and every decision form match v2.
#[test]
fn switched_off_v3_matches_v2_admission_and_checks() {
    let fixture = Fixture::full();
    let cases = [
        vec![],
        vec![bound(b"own", "sam", Assurance::Passkey)],
        vec![bound(b"other", "rae", Assurance::Idp)],
        vec![bound(b"session", "sam", Assurance::Session)],
        vec![Decision {
            submission: None,
            ..bound(b"unbound", "rae", Assurance::Passkey)
        }],
        vec![fixture.decision.clone()],
        vec![
            bound(b"one", "sam", Assurance::Passkey),
            bound(b"two", "rae", Assurance::Idp),
        ],
    ];
    for submitter in [direct(), Submitter::new(human("sam"), Some(via())).unwrap()] {
        for decisions in &cases {
            for min_approvals in [0, 1, 2] {
                for forbid_self in [false, true] {
                    for allow_delegator in [false, true] {
                        let v2 = AdmissionPolicy {
                            policy_version: Some(2),
                            min_approvals,
                            approver_may_not_be_submitter: forbid_self,
                            delegator_may_approve: allow_delegator,
                            ..AdmissionPolicy::default()
                        };
                        let v3 = AdmissionPolicy {
                            policy_version: Some(3),
                            ..v2.clone()
                        };
                        let input = AdmissionInput {
                            submitter: &submitter,
                            ..fixture.input(decisions)
                        };
                        assert_eq!(
                            evaluate_traced_with(&v3, &input, &fixture.evidence),
                            evaluate_traced(&v2, &input),
                            "{v2:?}, {submitter:?}, {decisions:?}"
                        );
                    }
                }
            }
        }
    }
}

/// R-3, R-4: complete independent evidence gets only the final, unbuilt root refusal.
#[test]
fn complete_evidence_still_counts_no_delegated_approval() {
    let fixture = Fixture::full();
    assert!(fixture.policy.counts_delegated());
    fixture.check("chain", "root-check-not-built");
}

/// R-3: policy, record presence, binding, authoring and self-made checks fail separately.
#[test]
fn delegated_decisions_require_binding_and_a_different_authoring_attempt() {
    changed("policy", "delegated-decisions-not-counted", |f| {
        f.policy.count_delegated_decisions = false
    });
    changed("inputs", "no-delegated-record", |f| {
        f.evidence.decisions.clear()
    });
    for submission in [None, Some(Hash::of(b"another-registration"))] {
        changed("act", "not-bound-to-registration", |f| {
            f.decision.submission = submission
        });
    }
    changed("authoring-attempt", "direct-submission", |f| {
        f.submitter = direct()
    });
    changed("not-self-made", "authoring-attempt", |f| {
        let exec = &mut f.decision.delegation.as_mut().unwrap().execution;
        exec.run = via().execution.run;
        exec.attempt = via().execution.attempt;
    });
    changed("not-self-made", "submission-delegation", |f| {
        f.decision.delegation.as_mut().unwrap().delegation = via().delegation;
    });
}

/// R-3: the chain record must be present, match via and have depth one.
#[test]
fn chain_record_failures_are_reported_before_the_root_check() {
    changed("chain", "no-chain-record", |f| f.own().chain = None);
    changed("chain", "chain-digest-mismatch", |f| {
        f.own().chain.as_mut().unwrap().digest = Hash::of(b"other-chain").to_hex();
    });
    changed("chain", "chain-depth", |f| {
        f.own().chain.as_mut().unwrap().depth = 2
    });
}

/// R-3: a matching human grant requires its own recorded passkey act.
#[test]
fn grant_and_human_act_failures_are_reported() {
    changed("human-root", "no-grant", |f| f.own().grant = None);
    changed("human-root", "grant-mismatch", |f| {
        f.own().grant.as_mut().unwrap().id = "other".into()
    });
    changed("human-root", "principal-not-human", |f| {
        f.decision.reviewer = Principal::new(PrincipalKind::Runner, "rae");
    });
    changed("human-root", "grant-subject-mismatch", |f| {
        f.own().grant.as_mut().unwrap().sub = "other".into()
    });
    for act in [Assurance::Idp, Assurance::Session] {
        changed("human-root", "grant-act-not-passkey", |f| {
            f.own().grant.as_mut().unwrap().act = Some(act)
        });
    }
    changed("human-root", "grant-act-absent", |f| {
        f.own().grant.as_mut().unwrap().act = None
    });
}

/// R-3: time must be known and no later than expiry; any recorded revocation bars it.
#[test]
fn expiry_is_inclusive_and_revocation_counts() {
    changed("unexpired-unrevoked", "decision-time-unknown", |f| {
        f.own().at = None
    });
    changed("unexpired-unrevoked", "expired", |f| {
        f.own().at = Some(Hlc::new(201, 0))
    });
    changed("chain", "root-check-not-built", |f| {
        f.own().at = Some(Hlc::new(200, 9))
    });
    changed("unexpired-unrevoked", "revoked", |f| f.own().revoked = true);
}

/// R-4: independence starts with the candidate and the signed authoring attempt's identity.
#[test]
fn authoring_evidence_must_be_present_bound_and_signed() {
    changed("evidence", "no-candidate", |f| f.evidence.tree = None);
    changed("evidence", "no-authoring-record", |f| {
        f.evidence.authoring = None
    });
    changed("evidence", "authoring-record-mismatch", |f| {
        f.authoring().session.attempt = "other".into()
    });
    changed("evidence", "authoring-record-unsigned", |f| {
        f.authoring().signer = RecordSigner::Unqualified("unsigned".into());
    });
    changed("evidence", "authoring-session-unrecorded", |f| {
        f.authoring().session.session = None
    });
}

/// R-4: acceptance must accept this exact tree and establish a different recorded session.
#[test]
fn acceptance_must_be_bound_and_independent() {
    changed("evidence", "no-acceptance", |f| {
        f.evidence.acceptance = None
    });
    changed("evidence", "not-accepted", |f| {
        f.acceptance().word = "rejected".into()
    });
    changed("evidence", "acceptance-tree-mismatch", |f| {
        f.acceptance().tree.as_mut().unwrap().format = "sha1".into();
    });
    changed("evidence", "evidence-session-unrecorded", |f| {
        f.acceptance().origin.session.session = None
    });
    changed("evidence", "same-session", |f| {
        f.acceptance().origin.session.session = Some("authoring-session".into());
    });
}

/// R-4: host records need that host's key; only hostless cell records qualify by issuer.
#[test]
fn acceptance_signatures_must_qualify_for_the_record_producer() {
    for signer in [
        RecordSigner::Host("other-host".into()),
        RecordSigner::Unqualified("unsigned".into()),
        RecordSigner::Issuer,
    ] {
        changed("evidence", "evidence-unsigned", |f| {
            f.acceptance().origin.signer = signer
        });
    }
    changed("chain", "root-check-not-built", |f| {
        cell(&mut f.acceptance().origin)
    });
    changed("evidence", "evidence-unsigned", |f| {
        cell(&mut f.acceptance().origin);
        f.acceptance().origin.cell = false;
    });
}

/// R-4: bound in-force findings bar even beside no-findings; only live bound verdicts count.
#[test]
fn judges_must_supply_no_findings_without_any_findings() {
    changed("evidence", "judge-findings", |f| {
        f.evidence.judges[0].verdict = JudgeVerdict::Findings
    });
    changed("evidence", "judge-findings", |f| {
        let mut findings = f.evidence.judges[0].clone();
        findings.verdict = JudgeVerdict::Findings;
        f.evidence.judges.push(findings);
    });
    changed("evidence", "no-judge", |f| f.evidence.judges.clear());
    changed("evidence", "no-judge", |f| {
        f.evidence.judges[0].verdict = JudgeVerdict::NoVerdict
    });
    changed("evidence", "no-judge", |f| {
        f.evidence.judges[0].acceptance = Hash::of(b"other-acceptance")
    });
    changed("evidence", "no-judge", |f| {
        f.evidence.judges[0].in_force = false
    });
    for (verdict, in_force, bound) in [
        (JudgeVerdict::NoVerdict, true, true),
        (JudgeVerdict::Findings, false, true),
        (JudgeVerdict::Findings, true, false),
    ] {
        changed("chain", "root-check-not-built", |f| {
            let mut ignored = f.evidence.judges[0].clone();
            ignored.verdict = verdict;
            ignored.in_force = in_force;
            if !bound {
                ignored.acceptance = Hash::of(b"other-acceptance");
            }
            f.evidence.judges.push(ignored);
        });
    }
}

/// R-4: every counting judge must bind the tree and have independent signed provenance.
#[test]
fn each_counting_judge_must_qualify() {
    for extra_valid_judge in [false, true] {
        let check = |reason, mutation: fn(&mut JudgeRecord)| {
            changed("evidence", reason, |f| {
                if extra_valid_judge {
                    f.evidence.judges.push(f.evidence.judges[0].clone());
                }
                mutation(&mut f.evidence.judges[0]);
            });
        };
        check("judge-tree-mismatch", |j| {
            j.tree.as_mut().unwrap().oid = Hash::of(b"other-tree").to_hex()
        });
        check("same-session", |j| {
            j.origin.session.session = Some("authoring-session".into())
        });
        check("evidence-unsigned", |j| {
            j.origin.signer = RecordSigner::Unqualified("unsigned".into())
        });
        check("evidence-session-unrecorded", |j| {
            j.origin.session.session = None
        });
    }
}

/// R-4: only the named critical kind needs judges from another host or the cell.
#[test]
fn critical_kinds_restrict_judge_hosts_but_not_acceptance_hosts() {
    for (kind, other) in [
        (DecisionKind::ReviewDecide, DecisionKind::RunDecide),
        (DecisionKind::RunDecide, DecisionKind::ReviewDecide),
    ] {
        for critical in [vec![], vec![other], vec![kind]] {
            let mut fixture = Fixture::full();
            fixture.own().kind = kind;
            fixture.policy.critical_decision_kinds = critical.clone();
            let judge = &mut fixture.evidence.judges[0].origin;
            judge.session.host = Some("authoring-host".into());
            judge.signer = RecordSigner::Host("authoring-host".into());
            if critical.contains(&kind) {
                fixture.check("evidence", "judge-from-authoring-host");
            } else {
                fixture.check("chain", "root-check-not-built");
            }
            cell(&mut fixture.evidence.judges[0].origin);
            fixture.check("chain", "root-check-not-built");

            let mut fixture = Fixture::full();
            fixture.own().kind = kind;
            fixture.policy.critical_decision_kinds = critical;
            let acceptance = &mut fixture.acceptance().origin;
            acceptance.session.host = Some("authoring-host".into());
            acceptance.signer = RecordSigner::Host("authoring-host".into());
            fixture.check("chain", "root-check-not-built");
        }
    }
}

/// R-3: a delegated change request does not change admission, even with complete evidence.
#[test]
fn delegated_change_requests_do_not_change_admission() {
    let mut fixture = Fixture::full();
    fixture.decision.approves = false;
    // The submitter's request must not introduce an approver-is-submitter refusal.
    fixture.decision.reviewer = human("sam");
    fixture.own().grant.as_mut().unwrap().sub = "sam".into();
    for minimum in [0, 1, 2] {
        for forbid_self in [false, true] {
            fixture.policy.min_approvals = minimum;
            fixture.policy.approver_may_not_be_submitter = forbid_self;
            for existing in [vec![], vec![bound(b"approval", "rae", Assurance::Passkey)]] {
                let before = evaluate_traced_with(
                    &fixture.policy,
                    &fixture.input(&existing),
                    &fixture.evidence,
                );
                let mut with_request = existing;
                with_request.push(fixture.decision.clone());
                assert_eq!(
                    evaluate_traced_with(
                        &fixture.policy,
                        &fixture.input(&with_request),
                        &fixture.evidence
                    ),
                    before
                );
            }
        }
    }
}
