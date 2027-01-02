//! Spec 170, R-1 through R-4: policy compatibility and delegated evidence.
//! Spec 179, R-1, R-2 and I-1: the chain's root against the owner key set. A
//! root that is a member reaches the hold on the platform's record of the
//! root, never admission. Spec 184, R-1 and R-4 to R-7: the record names the
//! delegate and the grant's own act its grantor. Each refusal starts from
//! [`Fixture::full`], which fails nothing but that hold.

use statecraft_envelope::admission::{
    AcceptanceRecord, AdmissionInput, Assurance, Author, CandidateTree, ChainRecord, ChainRoot,
    Decision, DelegatedCount, DelegatedDecision, DelegatedEvidence, GrantAct, GrantRecord,
    JudgeRecord, JudgeVerdict, OwnerKeySet, Prescreen, RecordOrigin, RecordSession, RecordSigner,
    Uncounted, assess, check_chain_root, evaluate_traced, evaluate_traced_with, evaluate_with,
};
use statecraft_envelope::attestation::{AttestationId, Principal, PrincipalKind};
use statecraft_envelope::bundle::policy_digest;
use statecraft_envelope::cbor::encode;
use statecraft_envelope::dimensions::{
    Admission, AdmissionPolicy, DecisionKind, PolicyVersion, RefusalCode,
};
use statecraft_envelope::hash::Hash;
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::passkey::Credential;
use statecraft_envelope::sign::Signer;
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

/// An attempt that wrote the content, whose every name starts with `who`.
fn author(who: &str) -> Author {
    let [host, run, attempt, session] =
        ["host", "run", "attempt", "session"].map(|part| format!("{who}-{part}"));
    Author {
        sessions: vec![origin(&host, &run, &attempt, &session)],
        host: Some(host),
        run,
        attempt,
    }
}

fn cell(origin: &mut RecordOrigin) {
    origin.session.host = None;
    origin.cell = true;
    origin.signer = RecordSigner::Issuer;
}

/// A P-256 COSE_Key (ES256) whose coordinates are filler: nothing here
/// verifies a signature, so no private key exists for it.
fn passkey(label: u8) -> Credential {
    let mut cose_key = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20];
    cose_key.extend([label; 32]);
    cose_key.extend([0x22, 0x58, 0x20]);
    cose_key.extend([label ^ 0xff; 32]);
    Credential {
        id: vec![label; 16],
        cose_key,
    }
}

fn owner_keys() -> OwnerKeySet {
    OwnerKeySet::new([passkey(1).cose_key, passkey(2).cose_key])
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
            reviewer: Principal::new(PrincipalKind::Runner, "review-bot"),
            ..bound(b"delegated-decision", "", Assurance::Session)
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
            acceptance: Some(acceptance.digest),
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
                root: ChainRoot::Passkey(passkey(1)),
            }),
            grant: Some(GrantRecord {
                id: review_via.delegation,
                sub: "rae".into(),
                not_after: 200,
                act: Some(GrantAct {
                    actor: human("rae"),
                    assurance: Assurance::Passkey,
                    delegate: Some("review-bot".into()),
                    delegate_key: Some(Hash::of(b"delegate-key").to_hex()),
                }),
            }),
            revoked: false,
        };
        let evidence = DelegatedEvidence {
            tree,
            names_base: true,
            authors: vec![author("authoring")],
            acceptance: Some(acceptance),
            judges: vec![judge],
            decisions: [(decision.id, own)].into(),
            owner_keys: Some(owner_keys()),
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
            erased_evidence: &[],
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

    fn act(&mut self) -> &mut GrantAct {
        self.own().grant.as_mut().unwrap().act.as_mut().unwrap()
    }

    fn root(&mut self, root: ChainRoot) {
        self.own().chain.as_mut().unwrap().root = root;
    }

    fn acceptance(&mut self) -> &mut AcceptanceRecord {
        self.evidence.acceptance.as_mut().unwrap()
    }

    fn authoring(&mut self) -> &mut RecordOrigin {
        &mut self.evidence.authors[0].sessions[0]
    }

    fn check(&self, condition: &'static str, reason: &'static str) {
        let input = self.input(std::slice::from_ref(&self.decision));
        assert_eq!(
            assess(&self.policy, &input, &self.evidence, &self.decision),
            DelegatedCount {
                counted: false,
                failed: Some(Uncounted { condition, reason }),
                shared_host: false,
                unseen: None,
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
                            erased_evidence: &[],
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

/// R-3, R-4: complete independent evidence and an owner's root get only the final hold (spec
/// 179 section 3.2: the platform's record of the root is not on its main branch).
#[test]
fn complete_evidence_still_counts_no_delegated_approval() {
    let fixture = Fixture::full();
    assert!(fixture.policy.counts_delegated());
    fixture.check("chain", "root-record-not-pinned");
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
    // A historical kind, or a person: the record does not name a delegate.
    for kind in [
        PrincipalKind::Human,
        PrincipalKind::Agent,
        PrincipalKind::Org,
    ] {
        changed("human-root", "principal-not-a-delegate", |f| {
            f.decision.reviewer.kind = kind
        });
    }
    changed("chain", "root-record-not-pinned", |f| {
        f.decision.reviewer.kind = PrincipalKind::Service
    });
    for kind in [
        PrincipalKind::Agent,
        PrincipalKind::Service,
        PrincipalKind::Org,
        PrincipalKind::Runner,
    ] {
        changed("human-root", "grantor-not-human", |f| {
            f.act().actor.kind = kind
        });
    }
    changed("human-root", "grant-subject-mismatch", |f| {
        f.own().grant.as_mut().unwrap().sub = "other".into()
    });
    for act in [Assurance::Idp, Assurance::Session] {
        changed("human-root", "grant-act-not-passkey", |f| {
            f.act().assurance = act
        });
    }
    changed("human-root", "grant-act-absent", |f| {
        f.own().grant.as_mut().unwrap().act = None
    });
}

/// Spec 184 R-7: the grant's own act names the delegate that decided.
#[test]
fn the_grant_must_name_the_delegate() {
    for named in [None, Some(""), Some("other-bot"), Some("Review-bot")] {
        changed("human-root", "grant-names-another-delegate", |f| {
            f.act().delegate = named.map(str::to_string)
        });
    }
}

/// Spec 184 R-4: a registration without a base names no authoring attempt; a person's own
/// decision on it counts as before.
#[test]
fn a_registration_without_a_base_names_no_authoring_attempt() {
    changed("authoring-attempt", "base-not-named", |f| {
        f.evidence.names_base = false
    });
    let mut fixture = Fixture::full();
    fixture.evidence.names_base = false;
    let own = [bound(b"own", "lee", Assurance::Passkey)];
    assert_eq!(
        evaluate_with(&fixture.policy, &fixture.input(&own), &fixture.evidence),
        Admission::Admit
    );
}

/// Spec 184 R-5: the key that decided is not the registering host's. The grant carries the
/// key and the registration its id, so equal text is not what is compared.
#[test]
fn the_deciding_key_is_not_the_registering_host_key() {
    let public = Signer::from_seed(&[9; 32]).public();
    let key = hex(&public.0);
    let id = public.id().0.to_hex();
    assert_ne!(key, id);
    let case = |reason: &'static str, key: Option<&str>, host_key: &str| {
        let mut own = via();
        own.execution.host_key = host_key.into();
        let change = |f: &mut Fixture| {
            f.act().delegate_key = key.map(str::to_string);
            f.submitter = Submitter::new(human("sam"), Some(own)).unwrap();
        };
        let condition = if reason == "root-record-not-pinned" {
            "chain"
        } else {
            "not-self-made"
        };
        changed(condition, reason, change);
    };
    case("registering-host-key", Some(&key), &id);
    // The same text on both sides is a key and the id of another key.
    case("root-record-not-pinned", Some(&key), &key);
    for (key, host_key) in [
        (None, id.as_str()),
        (Some(""), &id),
        (Some(&*key.to_uppercase()), &id),
        (Some(&key[..63]), &id),
        (Some(&key), ""),
        (Some(&key), &id.to_uppercase()),
        (Some(&key), &id[..63]),
    ] {
        case("deciding-or-host-key-unread", key, host_key);
    }
}

/// Spec 184 R-6: identifiers are compared without the kinds either record gives.
#[test]
fn the_delegate_did_not_register_the_revision() {
    for kind in [PrincipalKind::Human, PrincipalKind::Runner] {
        for (registrant, reason) in [
            ("review-bot", "delegate-registered-revision"),
            ("", "registrant-or-delegate-unread"),
        ] {
            changed("not-self-made", reason, |f| {
                let by = Principal::new(kind, registrant);
                f.submitter = Submitter::new(by, Some(via())).unwrap();
            });
        }
    }
    changed("not-self-made", "registrant-or-delegate-unread", |f| {
        f.decision.reviewer.id.clear()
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
    changed("chain", "root-record-not-pinned", |f| {
        f.own().at = Some(Hlc::new(200, 9))
    });
    changed("unexpired-unrevoked", "revoked", |f| f.own().revoked = true);
}

/// R-4: independence starts with the candidate and the signed authoring attempt's identity.
#[test]
fn authoring_evidence_must_be_present_bound_and_signed() {
    changed("evidence", "no-candidate", |f| f.evidence.tree = None);
    changed("evidence", "authoring-session-unrecorded", |f| {
        f.evidence.authors.clear()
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

/// Spec 219 section 3.1: each condition on the author is asked for every one.
#[test]
fn every_author_is_compared() {
    type Change = fn(&mut Fixture);
    let with = |condition, reason, change: Change| {
        changed(condition, reason, |f| {
            f.evidence.authors.push(author("other"));
            change(f);
        });
    };
    with("chain", "root-record-not-pinned", |_| {});
    with("evidence", "authoring-session-unrecorded", |f| {
        f.evidence.authors[1].sessions.clear()
    });
    with("evidence", "authoring-record-unsigned", |f| {
        f.evidence.authors[1].sessions[0].signer = RecordSigner::Unqualified("unsigned".into())
    });
    with("evidence", "authoring-session-unrecorded", |f| {
        drop(f.evidence.authors.remove(0))
    });
    with("evidence", "same-session", |f| {
        f.evidence.judges[0].origin.session.session = Some("other-session".into())
    });
    // A second record of one attempt names a session of its own.
    with("evidence", "same-session", |f| {
        let mut again = f.evidence.authors[1].sessions[0].clone();
        again.session.session = Some("judge-session".into());
        f.evidence.authors[1].sessions.push(again);
    });
    with("evidence", "judge-from-authoring-host", |f| {
        f.policy.critical_decision_kinds = vec![DecisionKind::ReviewDecide];
        f.evidence.judges[0].origin = origin("other-host", "judge-run", "a1", "judge-session");
    });
    with("not-self-made", "authoring-attempt", |f| {
        let deciding = &f.decision.delegation.as_ref().unwrap().execution;
        f.evidence.authors[1].run = deciding.run.clone();
        f.evidence.authors[1].attempt = deciding.attempt.clone();
    });
}

/// R-4: acceptance must accept this exact tree. Spec 216 section 3.1: none is
/// asked for its session, and one it names is compared with nothing.
#[test]
fn acceptance_must_be_bound_and_names_no_session() {
    changed("evidence", "no-acceptance", |f| {
        f.evidence.acceptance = None
    });
    changed("evidence", "not-accepted", |f| {
        f.acceptance().word = "rejected".into()
    });
    changed("evidence", "acceptance-tree-mismatch", |f| {
        f.acceptance().tree.as_mut().unwrap().format = "sha1".into();
    });
    for session in [None, Some("authoring-session".to_string())] {
        changed("chain", "root-record-not-pinned", |f| {
            f.acceptance().origin.session.session = session
        });
    }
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
    changed("chain", "root-record-not-pinned", |f| {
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
        f.evidence.judges[0].acceptance = Some(Hash::of(b"other-acceptance"))
    });
    changed("evidence", "no-judge", |f| {
        f.evidence.judges[0].in_force = false
    });
    // Spec 219 section 3.2: findings about the tree bar whatever acceptance
    // they name, signed or not.
    for acceptance in [None, Some(Hash::of(b"other-acceptance"))] {
        changed("evidence", "judge-findings", |f| {
            let mut findings = f.evidence.judges[0].clone();
            findings.verdict = JudgeVerdict::Findings;
            findings.in_force = false;
            findings.acceptance = acceptance;
            findings.origin.signer = RecordSigner::Unqualified("unsigned".into());
            f.evidence.judges.push(findings);
        });
    }
    for (verdict, another_tree) in [
        (JudgeVerdict::NoVerdict, false),
        (JudgeVerdict::Findings, true),
    ] {
        changed("chain", "root-record-not-pinned", |f| {
            let mut ignored = f.evidence.judges[0].clone();
            ignored.verdict = verdict;
            if another_tree {
                ignored.tree.as_mut().unwrap().oid = Hash::of(b"other-tree").to_hex();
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
                fixture.check("chain", "root-record-not-pinned");
            }
            cell(&mut fixture.evidence.judges[0].origin);
            fixture.check("chain", "root-record-not-pinned");

            let mut fixture = Fixture::full();
            fixture.own().kind = kind;
            fixture.policy.critical_decision_kinds = critical;
            let acceptance = &mut fixture.acceptance().origin;
            acceptance.session.host = Some("authoring-host".into());
            acceptance.signer = RecordSigner::Host("authoring-host".into());
            fixture.check("chain", "root-record-not-pinned");
        }
    }
}

/// R-3: a delegated change request does not change admission, even with complete evidence.
#[test]
fn delegated_change_requests_do_not_change_admission() {
    let mut fixture = Fixture::full();
    fixture.decision.approves = false;
    // The submitter's request must not introduce an approver-is-submitter refusal.
    fixture.own().grant.as_mut().unwrap().sub = "sam".into();
    fixture.act().actor = human("sam");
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

/// Spec 179 R-1, R-2: the root is a passkey credential whose key the owner key set pins.
#[test]
fn chain_root_is_a_member_of_the_owner_key_set() {
    let keys = owner_keys();
    for label in [1, 2] {
        let root = ChainRoot::Passkey(passkey(label));
        assert_eq!(check_chain_root(Some(&keys), &root), Ok(()));
    }
    // The set pins keys: a member's credential id under another key roots nothing.
    let borrowed = ChainRoot::Passkey(Credential {
        id: passkey(1).id,
        ..passkey(3)
    });
    assert_eq!(
        check_chain_root(Some(&keys), &borrowed),
        Err("root-not-owner-key")
    );
}

/// Spec 179 R-2: no set, an empty set, no member and an unreadable root each count as none.
#[test]
fn chain_root_refusals_are_the_chains() {
    changed("chain", "no-owner-key-set", |f| {
        f.evidence.owner_keys = None
    });
    changed("chain", "owner-key-set-empty", |f| {
        f.evidence.owner_keys = Some(OwnerKeySet::default())
    });
    changed("chain", "root-not-owner-key", |f| {
        f.root(ChainRoot::Passkey(passkey(3)))
    });
    changed("chain", "root-unread", |f| f.root(ChainRoot::Unread));
}

/// Spec 179 R-1, I-1: an owner root of the offline set, an issuer, a host and a
/// commit-signing key are never a root, even when the owner key set names their bytes.
#[test]
fn chain_root_is_never_a_key_of_another_role() {
    // One Ed25519 key per role. The check takes no offline root set, so a key's
    // standing there cannot reach it.
    for seed in 1..=4 {
        let public = Signer::from_seed(&[seed; 32]).public();
        changed("chain", "root-not-passkey", |f| {
            f.root(ChainRoot::Other(public.id()))
        });
        changed("chain", "root-not-passkey", |f| {
            f.evidence.owner_keys = Some(OwnerKeySet::new([public.0.to_vec()]));
            f.root(ChainRoot::Other(public.id()));
        });
    }
}

/// Spec 179 section 3.3: every other condition still reports its own failure
/// before the root's, so an unread root hides none of them.
#[test]
fn chain_root_is_checked_after_every_unchanged_condition() {
    let unrooted = |condition, reason, change: fn(&mut Fixture)| {
        changed(condition, reason, |f| {
            f.evidence.owner_keys = None;
            f.root(ChainRoot::Unread);
            change(f);
        });
    };
    unrooted("act", "not-bound-to-registration", |f| {
        f.decision.submission = None
    });
    unrooted("authoring-attempt", "direct-submission", |f| {
        f.submitter = direct()
    });
    unrooted("not-self-made", "submission-delegation", |f| {
        f.decision.delegation.as_mut().unwrap().delegation = via().delegation;
    });
    unrooted("chain", "chain-depth", |f| {
        f.own().chain.as_mut().unwrap().depth = 2
    });
    unrooted("human-root", "grant-act-not-passkey", |f| {
        f.act().assurance = Assurance::Idp
    });
    unrooted("unexpired-unrevoked", "revoked", |f| f.own().revoked = true);
    unrooted("evidence", "no-judge", |f| f.evidence.judges.clear());
}
