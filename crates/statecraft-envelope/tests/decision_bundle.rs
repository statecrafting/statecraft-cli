//! Spec 038 section 3.6: the offline decision-bundle reader, against bundles
//! assembled here from this crate's own constructors and a pinned V2 root
//! set. Every seed is a conspicuously public, test-only value.

use std::collections::BTreeMap;

use statecraft_envelope::admission::{
    AdmissionInput, Prescreen, PrescreenVerdict, ai_prescreen_claim, evaluate, policy_eval_claim,
};
use statecraft_envelope::attestation::{
    ARTIFACT, Attestation, AttestationId, PredicateType, Principal, PrincipalKind,
    UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    AI_PRESCREEN, APPROVAL, AdmissionCheck, CHANGE_REQUEST, DELEGATION_VERIFIED, DecisionBundle,
    EVIDENCE_VERDICT, HUMAN_ACT, NamedPrescreen, POLICY_CHANGED, POLICY_EVAL, Superseded,
    admission_inputs, policy_digest, verify,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::{Admission, AdmissionPolicy, RefusalCode};
use statecraft_envelope::entry::{Entry, EntryHash, UnsignedEntry};
use statecraft_envelope::fact::{EraseReason, FactEnvelope, Tombstone, TombstoneScope};
use statecraft_envelope::hash::{Cid, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2, VerifiedRootSet,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::Submitter;

#[path = "support/delegated_bundle.rs"]
mod delegated_bundle;
#[path = "support/delegated_evidence.rs"]
mod delegated_evidence;
#[path = "support/delegated_setup.rs"]
mod delegated_setup;
#[path = "support/erased.rs"]
mod erased;
#[path = "support/host_keys.rs"]
mod host_keys;

fn signer(label: &str) -> Signer {
    Signer::from_seed(blake3::hash(label.as_bytes()).as_bytes())
}

const T0: u64 = 1_790_000_000_000;
const SCOPE: &str = "platform";

fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

/// A pinned set enrolling `issuer` in `scope`, authorized by `owner`.
fn root_set(owner: &Signer, issuer: &Signer, scope: &str) -> RootSetV2 {
    let fact = identity_created_fact(&issuer.public(), at(0));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: scope.into(),
        not_before: Some(at(0)),
        not_after: None,
    });
    let signature = owner.sign(payload.kind().domain(), &payload.canonical_bytes());
    RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner.public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner.public().id(),
            payload,
            signature,
        }],
        rotations: vec![],
        revocations: vec![],
    }
}

fn pinned(owner: &Signer, issuer: &Signer, scope: &str) -> VerifiedRootSet {
    root_set(owner, issuer, scope).verify().unwrap()
}

/// A scope written by the platform issuer: the bundle and its parts.
struct Scope {
    issuer: Signer,
    entries: Vec<Entry>,
    objects: BTreeMap<String, Vec<u8>>,
    tombstones: Vec<Vec<u8>>,
    revision: Hash,
    attestations: Vec<Hash>,
}

impl Scope {
    fn new(issuer: Signer) -> Scope {
        let mut body = BTreeMap::new();
        body.insert("repository".into(), Value::text("11".repeat(32)));
        body.insert("commit".into(), Value::text("c0ffee"));
        body.insert("tree".into(), Value::Null);
        body.insert("base".into(), Value::Null);
        body.insert("registeredBy".into(), Value::text("sam"));
        let fact = FactEnvelope::new("revision.registered", 1, body);
        let revision = Hash::of(&fact.canonical_bytes());
        let mut s = Scope {
            issuer,
            entries: Vec::new(),
            objects: BTreeMap::new(),
            tombstones: Vec::new(),
            revision,
            attestations: Vec::new(),
        };
        s.append(&fact);
        s
    }

    fn put(&mut self, cid: Cid, bytes: Vec<u8>) {
        self.objects.insert(cid.to_string_key(), bytes);
    }

    fn append(&mut self, fact: &FactEnvelope) {
        let bytes = fact.canonical_bytes();
        self.put(fact.cid(), bytes);
        // The first entry's parent lies outside the slice: a fixed stand-in.
        let parent = match self.entries.last() {
            Some(e) => e.hash(),
            None => EntryHash(Hash::of(b"outside the slice")),
        };
        let n = self.entries.len() as u64;
        let entry = UnsignedEntry::new(
            vec![parent],
            self.issuer.public().id(),
            at(10 + n),
            fact.cid(),
            BTreeMap::new(),
        )
        .unwrap()
        .sign(&self.issuer)
        .unwrap();
        self.entries.push(entry);
    }

    /// Issue an attestation about the revision and record it in the scope.
    fn attest(&mut self, predicate: &str, claim: Value) -> Hash {
        self.attest_about(self.revision, predicate, claim)
    }

    /// Issue an attestation about `subject` and record it in the scope.
    fn attest_about(&mut self, subject: Hash, predicate: &str, claim: Value) -> Hash {
        self.attest_by(None, subject, predicate, claim)
    }

    /// The same, the attestation signed by `signer` when one is given and its
    /// entry by the scope's issuer.
    fn attest_by(
        &mut self,
        signer: Option<&Signer>,
        subject: Hash,
        predicate: &str,
        claim: Value,
    ) -> Hash {
        self.attest_with(signer, subject, predicate, claim, BTreeMap::new())
    }

    /// The same, with `extra` in the attestation's signed map.
    fn attest_with(
        &mut self,
        signer: Option<&Signer>,
        subject: Hash,
        predicate: &str,
        claim: Value,
        extra: BTreeMap<String, Value>,
    ) -> Hash {
        let claim_bytes = encode(&claim);
        let claim_cid = cid_of(&claim);
        self.put(claim_cid, claim_bytes);
        let n = self.entries.len() as u64;
        let a: Attestation = UnsignedAttestation {
            subject,
            predicate: PredicateType::new(predicate).unwrap(),
            issuer: Principal::new(PrincipalKind::Service, "platform"),
            claim: claim_cid,
            at: at(10 + n),
            extra,
        }
        .issue(signer.unwrap_or(&self.issuer))
        .unwrap();
        self.put(a.object_cid(), a.canonical_bytes());
        let mut body = BTreeMap::new();
        body.insert("attestation".into(), Value::Link(a.object_cid()));
        body.insert("subject".into(), Value::Bytes(subject.0.to_vec()));
        body.insert("predicate".into(), Value::text(predicate));
        body.insert(
            "issuer".into(),
            Principal::new(PrincipalKind::Service, "platform").to_value(),
        );
        self.append(&FactEnvelope::new("attestation.issued", 1, body));
        self.attestations.push(a.id().0);
        a.id().0
    }

    fn bundle(
        &self,
        root_set: Hash,
        admission: Option<Hash>,
        decisions: Vec<Hash>,
    ) -> DecisionBundle {
        DecisionBundle {
            revision: self.revision,
            entries: self.entries.iter().map(Entry::canonical_bytes).collect(),
            objects: self.objects.clone(),
            tombstones: self.tombstones.clone(),
            root_set,
            admission,
            decisions,
            delegations: None,
            policies: BTreeMap::new(),
            artifacts: None,
            host_keys: None,
        }
    }
}

fn verdict_claim() -> Value {
    statecraft_envelope::verdict::verify_artifact(
        &statecraft_envelope::reference::Reference::over_file_bytes("receipt", "1", b"bytes"),
        Some(b"bytes"),
        None,
        &statecraft_envelope::roots::RootSet::empty(),
    )
    .to_claim()
}

fn approval_claim(revision: &Hash, reviewer: &str) -> Value {
    Value::map()
        .with(
            "reviewer",
            Principal::new(PrincipalKind::Human, reviewer).to_value(),
        )
        .unwrap()
        .with("revision", Value::text(revision.to_hex()))
        .unwrap()
        .with("basis", Value::Array(vec![]))
        .unwrap()
        .with("issuedBy", Value::text("platform"))
        .unwrap()
}

/// A complete scope: a verdict, an approval by `rae`, and the admission the
/// platform recorded under `policy`.
fn decided(policy: &AdmissionPolicy) -> (Scope, VerifiedRootSet, Hash, Hash) {
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let set = pinned(&owner, &issuer, SCOPE);
    let mut s = Scope::new(issuer);
    let verdict = s.attest(EVIDENCE_VERDICT, verdict_claim());
    let revision = s.revision;
    let approval = s.attest(APPROVAL, approval_claim(&revision, "rae"));
    let admission = statecraft_envelope::admission::evaluate(
        policy,
        &statecraft_envelope::admission::AdmissionInput {
            erased_evidence: &[],
            verdicts: &[(
                AttestationId(verdict),
                serde_json::from_value(verdict_claim().to_json()).unwrap(),
            )],
            decisions: &[statecraft_envelope::admission::Decision::new(
                AttestationId(approval),
                true,
                Principal::new(PrincipalKind::Human, "rae"),
            )],
            submitter: &statecraft_envelope::via::Submitter::new(
                Principal::new(PrincipalKind::Human, "sam"),
                None,
            )
            .unwrap(),
            registration: statecraft_envelope::hash::Hash::of(b"registration"),
            prescreen: statecraft_envelope::admission::Prescreen::Missing,
        },
    );
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(
            policy_digest(policy),
            &[AttestationId(verdict), AttestationId(approval)],
            &admission,
            None,
        ),
    );
    (s, set, approval, eval)
}

#[test]
fn a_faithful_bundle_verifies_and_its_admission_is_reproduced() {
    let policy = AdmissionPolicy::permissive();
    let (s, set, approval, eval) = decided(&policy);
    let b = s.bundle(set.digest, Some(eval), vec![approval]);
    // Through the JSON the cell sends, with its extra word.
    let mut json = serde_json::json!({
        "revision": b.revision, "entries": b.entries, "objects": b.objects,
        "tombstones": b.tombstones, "root_set": b.root_set, "admission": b.admission,
        "decisions": b.decisions, "admissionWord": "recorded",
    });
    let parsed = DecisionBundle::parse(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(parsed, b);
    let v = verify(&parsed, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    assert!(v.root_set_matches());
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "admit".into()
        }
    );
    assert_eq!(v.decisions.len(), 1);
    assert_eq!(v.decisions[0].reviewer.id, "rae");
    assert!(v.passes());
    json["root_set"] = serde_json::json!("not hex");
    assert!(DecisionBundle::parse(&serde_json::to_vec(&json).unwrap()).is_err());
}

#[test]
fn a_bundle_under_another_root_set_is_a_finding_naming_both() {
    let policy = AdmissionPolicy::permissive();
    let (s, set, approval, eval) = decided(&policy);
    let other = Hash::of(b"the cell's own root set");
    let v = verify(
        &s.bundle(other, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(!v.root_set_matches());
    assert_eq!((v.pinned_root_set, v.bundle_root_set), (set.digest, other));
    assert!(!v.passes());
}

#[test]
fn a_tampered_entry_object_or_signature_is_the_first_divergence() {
    let policy = AdmissionPolicy::permissive();
    let (s, set, approval, eval) = decided(&policy);
    let good = s.bundle(set.digest, Some(eval), vec![approval]);

    // The last entry: only its signature can catch it.
    let mut b = good.clone();
    let last = b.entries.len() - 1;
    let n = b.entries[last].len();
    b.entries[last][n - 1] ^= 1;
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(
        v.divergence
            .as_deref()
            .unwrap()
            .starts_with(&format!("entry {last}")),
        "{v:?}"
    );
    assert!(!v.passes());

    // An object whose bytes no longer hash to its identifier.
    let mut b = good.clone();
    let key = b.objects.keys().next().unwrap().clone();
    b.objects.get_mut(&key).unwrap().push(0);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("do not hash"));

    // A dropped entry breaks the parent link of the next.
    let mut b = good.clone();
    b.entries.remove(1);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("parent"));

    // Another revision id.
    let mut b = good.clone();
    b.revision = Hash::of(b"another revision");
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("revision"));

    // A key the pinned set does not know, and one enrolled for another scope.
    let stranger = signer("statecraft TEST-ONLY stranger: public, never production");
    let unpinned = pinned(&stranger, &stranger, SCOPE);
    let v = verify(&good, &unpinned, SCOPE, Some(&policy));
    assert!(
        v.divergence
            .unwrap()
            .contains("unknown to the pinned root set")
    );
    let v = verify(&good, &set, "repository", Some(&policy));
    assert!(v.divergence.unwrap().contains("scope-mismatch"));
}

#[test]
fn a_tombstoned_object_is_told_apart_from_a_missing_one() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, _) = decided(&policy);
    // Erase the approval's claim and record the tombstone.
    let att_key = s
        .objects
        .keys()
        .find(|k| Attestation::decode(&s.objects[*k]).is_ok_and(|a| a.id().0 == approval));
    let a = Attestation::decode(&s.objects[att_key.unwrap()]).unwrap();
    let claim = a.body.claim;
    s.objects.remove(&claim.to_string_key());
    let missing = s.bundle(set.digest, None, vec![approval]);
    let v = verify(&missing, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("no tombstone covers it"));
    let tombstone = Tombstone {
        target: claim,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    // Carried but recorded by no entry: not trusted.
    s.tombstones.push(tombstone.canonical_bytes());
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(v.divergence.unwrap().contains("not recorded by any entry"));
    s.append(&tombstone);
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(v.divergence.unwrap().contains("tombstoned"));
    assert_eq!(v.tombstoned, vec![claim.to_string_key()]);
}

#[test]
fn none_is_not_success_and_an_unreproducible_admission_says_why() {
    let policy = AdmissionPolicy::permissive();
    let (s, set, approval, eval) = decided(&policy);
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(v.admission, AdmissionCheck::None);
    assert!(!v.passes());
    // No pinned policy: verified, not reproduced.
    let b = s.bundle(set.digest, Some(eval), vec![approval]);
    let v = verify(&b, &set, SCOPE, None);
    assert!(matches!(v.admission, AdmissionCheck::NotReproduced(ref w) if w.contains("no pinned")));
    assert!(!v.passes());
    // Another pinned policy: the digests differ, and both are named.
    let v = verify(&b, &set, SCOPE, Some(&AdmissionPolicy::strict()));
    assert!(
        matches!(v.admission, AdmissionCheck::NotReproduced(ref w) if w.contains("not the pinned"))
    );
}

#[test]
fn a_refused_admission_is_reproduced_as_a_refusal_and_does_not_pass() {
    let policy = AdmissionPolicy::strict();
    let (s, set, approval, eval) = decided(&policy);
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "refuse".into()
        }
    );
    assert!(!v.passes());
}

#[test]
fn an_admission_the_pinned_policy_contradicts_diverges() {
    let policy = AdmissionPolicy::strict();
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let set = pinned(&owner, &issuer, SCOPE);
    let mut s = Scope::new(issuer);
    let verdict = s.attest(EVIDENCE_VERDICT, verdict_claim());
    // The cell claims an admit that the strict policy refuses.
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(
            policy_digest(&policy),
            &[AttestationId(verdict)],
            &Admission::Admit,
            None,
        ),
    );
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Diverged {
            recorded: "admit".into(),
            reproduced: "refuse".into()
        }
    );
    assert!(!v.passes());
}

#[test]
fn an_attestation_about_another_revision_is_not_this_revisions_decision() {
    let policy = AdmissionPolicy::permissive();
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let set = pinned(&owner, &issuer, SCOPE);
    let mut s = Scope::new(issuer);
    let real = s.revision;
    // Issued, validly signed, about another revision.
    s.revision = Hash::of(b"another revision");
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(policy_digest(&policy), &[], &Admission::Admit, None),
    );
    let approval = s.attest(APPROVAL, approval_claim(&real, "rae"));
    s.revision = real;
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(
        v.divergence.as_deref(),
        Some("the admission is about another revision")
    );
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(v.divergence.unwrap().contains("about another revision"));
}

#[test]
fn an_erased_revision_registration_is_a_divergence() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, _, _) = decided(&policy);
    let first = Entry::decode(&s.entries[0].canonical_bytes())
        .unwrap()
        .body
        .payload;
    s.objects.remove(&first.to_string_key());
    let tombstone = Tombstone {
        target: first,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    s.tombstones.push(tombstone.canonical_bytes());
    s.append(&tombstone);
    let v = verify(
        &s.bundle(set.digest, None, vec![]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(
        v.divergence
            .unwrap()
            .contains("revision id cannot be checked")
    );
}

#[test]
fn a_decision_named_twice_is_a_divergence() {
    let policy = AdmissionPolicy::permissive();
    let (s, set, approval, eval) = decided(&policy);
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval, approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(v.divergence.unwrap().contains("named twice"));
}

fn prescreen_claim(verdict: PrescreenVerdict, findings: u64) -> Value {
    ai_prescreen_claim(
        "claude-test-model",
        "sha256:p",
        "sha256:g",
        verdict,
        findings,
    )
}

/// Spec 054 sections 3.3 and 3.4 in a bundle: the pre-screen is read from
/// its structured claim, listed beside the decisions with its state, and
/// under a default policy the admission is reproduced exactly as without it.
/// Under the opt-in, a recorded refusal on `findings` reproduces, and an
/// admission the cell recorded on a `findings` pre-screen diverges.
#[test]
fn a_prescreen_is_carried_beside_the_decisions_and_counted_as_none() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    let prescreen = s.attest(AI_PRESCREEN, prescreen_claim(PrescreenVerdict::Findings, 2));
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(v.decisions.len(), 1, "the pre-screen is not a decision");
    assert_eq!(
        v.prescreen,
        Some(NamedPrescreen {
            id: prescreen,
            state: "findings".into(),
            model: Some("claude-test-model".into()),
            findings: Some(2),
        })
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "admit".into()
        },
        "a default policy ignores the pre-screen"
    );
    assert!(v.passes());

    // The cell recorded an admit under the opting policy despite findings:
    // the pinned evaluation refuses, so the bundle diverges and does not pass.
    let opting = AdmissionPolicy {
        refuse_on_prescreen_findings: true,
        ..AdmissionPolicy::permissive()
    };
    let wrong = s.attest(
        POLICY_EVAL,
        policy_eval_claim(policy_digest(&opting), &[], &Admission::Admit, None),
    );
    let v = verify(
        &s.bundle(set.digest, Some(wrong), vec![approval]),
        &set,
        SCOPE,
        Some(&opting),
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Diverged {
            recorded: "admit".into(),
            reproduced: "refuse".into()
        }
    );
    assert!(!v.passes());
    // The refusal the cell should have recorded reproduces.
    let refusal = Admission::refuse(vec![
        statecraft_envelope::dimensions::RefusalCode::PrescreenRefused {
            prescreen: "findings".into(),
        },
    ]);
    let right = s.attest(
        POLICY_EVAL,
        policy_eval_claim(policy_digest(&opting), &[], &refusal, None),
    );
    let v = verify(
        &s.bundle(set.digest, Some(right), vec![approval]),
        &set,
        SCOPE,
        Some(&opting),
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "refuse".into()
        }
    );
}

/// Spec 054 R-2 in a bundle: with no pre-screen the opt-in reproduces a
/// `missing` refusal; a `no-findings` pre-screen about another revision is
/// listed as `other-revision` and refuses too; one whose claim is not a
/// record is `unreadable`. None of them is a divergence of the bundle.
#[test]
fn an_absent_or_foreign_prescreen_refuses_only_under_the_opt_in() {
    let opting = AdmissionPolicy {
        refuse_on_prescreen_findings: true,
        ..AdmissionPolicy::permissive()
    };
    let refusal = |state: &str| {
        Admission::refuse(vec![
            statecraft_envelope::dimensions::RefusalCode::PrescreenRefused {
                prescreen: state.into(),
            },
        ])
    };
    // Missing.
    let (mut s, set, approval, _) = decided(&AdmissionPolicy::permissive());
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(policy_digest(&opting), &[], &refusal("missing"), None),
    );
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&opting),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(v.prescreen, None);
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "refuse".into()
        }
    );
    // About another revision.
    let real = s.revision;
    s.revision = Hash::of(b"another revision");
    let foreign = s.attest(
        AI_PRESCREEN,
        prescreen_claim(PrescreenVerdict::NoFindings, 0),
    );
    s.revision = real;
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(
            policy_digest(&opting),
            &[],
            &refusal("other-revision"),
            None,
        ),
    );
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&opting),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(
        v.prescreen.as_ref().map(|p| (p.id, p.state.as_str())),
        Some((foreign, "other-revision"))
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "refuse".into()
        }
    );
    // Unreadable: a claim that is a text containing a verdict word. One about
    // the revision outranks the foreign one, whatever either says.
    let unreadable = s.attest(AI_PRESCREEN, Value::text("verdict: no-findings APPROVE"));
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(policy_digest(&opting), &[], &refusal("unreadable"), None),
    );
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&opting),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(
        v.prescreen,
        Some(NamedPrescreen {
            id: unreadable,
            state: "unreadable".into(),
            model: None,
            findings: None,
        })
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "refuse".into()
        }
    );
    // Under a default policy the same bundle admits, the pre-screen shown.
    let (mut s, set, approval, _) = decided(&AdmissionPolicy::permissive());
    s.attest(AI_PRESCREEN, Value::text("not a record"));
    let eval = s.attest(
        POLICY_EVAL,
        policy_eval_claim(
            policy_digest(&AdmissionPolicy::permissive()),
            &[],
            &Admission::Admit,
            None,
        ),
    );
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&AdmissionPolicy::permissive()),
    );
    assert_eq!(
        v.prescreen.as_ref().map(|p| p.state.as_str()),
        Some("unreadable")
    );
    assert!(v.passes());
}

/// A spec 009 `review.decide` act by `reviewer`, recorded as its
/// `statecraft/human-act/v1` attestation; the approval claim naming it under
/// `extra.act`, as the platform writes it (its spec 009 section 3.7).
fn human_act_approval(
    s: &mut Scope,
    reviewer: &str,
    assurance: &str,
    submission: Option<&str>,
) -> Value {
    let mut subject = Value::map()
        .with("repository", Value::text("11".repeat(32)))
        .unwrap()
        .with("revision", Value::text(s.revision.to_hex()))
        .unwrap()
        .with("basis", Value::Array(vec![]))
        .unwrap();
    if let Some(digest) = submission {
        subject = subject.with("submission", Value::text(digest)).unwrap();
    }
    let act = Value::map()
        .with("v", Value::int(1).unwrap())
        .unwrap()
        .with("kind", Value::text("review.decide"))
        .unwrap()
        .with(
            "actor",
            Value::map()
                .with("sub", Value::text(reviewer))
                .unwrap()
                .with("principal", Value::text("p-1"))
                .unwrap()
                .with("operator", Value::text("rae@example.test"))
                .unwrap(),
        )
        .unwrap()
        .with("subject", subject)
        .unwrap()
        .with("decision", Value::text("approve"))
        .unwrap();
    let act_bytes = encode(&act);
    let act_id = Hash::of(&act_bytes);
    let raw = Cid {
        codec: statecraft_envelope::hash::Codec::Raw,
        hash: act_id,
    };
    s.put(raw, act_bytes);
    let record = Value::map()
        .with("act", Value::Link(raw))
        .unwrap()
        .with("assurance", Value::text(assurance))
        .unwrap()
        .with("verified_at", Value::int(1).unwrap())
        .unwrap();
    let attestation = s.attest_about(act_id, HUMAN_ACT, record);
    let named = Value::map()
        .with("act", Value::text(act_id.to_hex()))
        .unwrap()
        .with("attestation", Value::text(attestation.to_hex()))
        .unwrap();
    let revision = s.revision;
    approval_claim(&revision, reviewer)
        .with("extra", Value::map().with("act", named).unwrap())
        .unwrap()
}

/// Spec 161 section 6 item 4: the reader fills each decision's assurance and
/// submission from the human act its claim names, and a version 2 policy
/// counts only a strong act bound to this registration. The reproduced
/// admission is the evaluator's on those inputs.
#[test]
fn a_decisions_human_act_is_read_and_counted_only_under_its_binding() {
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let set = pinned(&owner, &issuer, SCOPE);
    let v2 = AdmissionPolicy {
        policy_version: Some(2),
        min_approvals: 1,
        ..AdmissionPolicy::default()
    };
    let other = "22".repeat(32);
    for (assurance, bind, counts) in [
        ("passkey", Some(true), true),
        ("idp", Some(true), true),
        ("session", Some(true), false),
        ("passkey", None, false),
        ("passkey", Some(false), false),
    ] {
        let mut s = Scope::new(signer(
            "statecraft TEST-ONLY bundle platform issuer: public, never production",
        ));
        let own = s.revision.to_hex();
        let submission = bind.map(|b| if b { own.clone() } else { other.clone() });
        let claim = human_act_approval(&mut s, "rae", assurance, submission.as_deref());
        let approval = s.attest(APPROVAL, claim);
        let probe = s.bundle(set.digest, None, vec![approval]);
        let inputs = admission_inputs(&probe).unwrap();
        let named = &inputs.decisions[0];
        assert_eq!(named.assurance.map(|a| a.as_str()), Some(assurance));
        assert_eq!(
            named.submission.map(|h| h.to_hex()),
            submission.clone(),
            "{assurance} {bind:?}"
        );
        assert_eq!(named.delegation, None);
        assert_eq!(inputs.via, None);
        let decided = named.decision();
        assert_eq!(decided.counts_under_v2(s.revision), counts);
        let submitter = Submitter::new(Principal::new(PrincipalKind::Human, "sam"), None).unwrap();
        let admission = evaluate(
            &v2,
            &AdmissionInput {
                erased_evidence: &[],
                verdicts: &[],
                decisions: &[decided],
                submitter: &submitter,
                registration: s.revision,
                prescreen: Prescreen::Missing,
            },
        );
        assert_eq!(admission.is_admit(), counts, "{assurance} {bind:?}");
        let eval = s.attest(
            POLICY_EVAL,
            policy_eval_claim(policy_digest(&v2), &[], &admission, None),
        );
        let b = s.bundle(set.digest, Some(eval), vec![approval]);
        let v = verify(&b, &set, SCOPE, Some(&v2));
        assert_eq!(v.divergence, None);
        let word = if counts { "admit" } else { "refuse" };
        assert_eq!(
            v.admission,
            AdmissionCheck::Reproduced {
                decision: word.into()
            }
        );
        // The same records under version 1 count the approval as before.
        let v1 = AdmissionPolicy {
            policy_version: None,
            ..v2.clone()
        };
        let mut v1_scope = s;
        let eval = v1_scope.attest(
            POLICY_EVAL,
            policy_eval_claim(policy_digest(&v1), &[], &Admission::Admit, None),
        );
        let b = v1_scope.bundle(set.digest, Some(eval), vec![approval]);
        assert_eq!(
            verify(&b, &set, SCOPE, Some(&v1)).admission,
            AdmissionCheck::Reproduced {
                decision: "admit".into()
            }
        );
    }
}

/// A decision whose named act does not resolve as its own `review.decide`
/// act has no recorded assurance: never a divergence, and under version 2
/// never a counted decision.
#[test]
fn an_act_that_is_not_the_decisions_own_is_no_act() {
    let mut s = Scope::new(signer(
        "statecraft TEST-ONLY bundle platform issuer: public, never production",
    ));
    let own = s.revision.to_hex();
    // Signed by another reviewer than the approval names.
    let mut claim = human_act_approval(&mut s, "lee", "passkey", Some(&own));
    let Value::Map(m) = &mut claim else {
        unreachable!()
    };
    m.insert(
        "reviewer".into(),
        Principal::new(PrincipalKind::Human, "rae").to_value(),
    );
    let approval = s.attest(APPROVAL, claim);
    // A dangling reference.
    let revision = s.revision;
    let dangling = approval_claim(&revision, "kim")
        .with(
            "extra",
            Value::map()
                .with(
                    "act",
                    Value::map()
                        .with("act", Value::text("33".repeat(32)))
                        .unwrap()
                        .with("attestation", Value::text("44".repeat(32)))
                        .unwrap(),
                )
                .unwrap(),
        )
        .unwrap();
    let second = s.attest(APPROVAL, dangling);
    let inputs = admission_inputs(&s.bundle(Hash::of(b"r"), None, vec![approval, second])).unwrap();
    for d in &inputs.decisions {
        assert_eq!((d.assurance, d.submission), (None, None));
    }
}

// ---------------------------------------------------------------------------
// Spec 153: the reader takes `via` as the fact
// ---------------------------------------------------------------------------

use delegated_bundle::{Delegated, PLATFORM, Platform, Repo};
use statecraft_envelope::fact::FactVerdict;
use statecraft_envelope::issuer::RootSetV2 as SetV2;

fn first_divergence(b: &DecisionBundle, set: &SetV2) -> String {
    let pinned = set.verify().unwrap();
    verify(b, &pinned, PLATFORM, None)
        .divergence
        .unwrap_or_else(|| panic!("expected a divergence for {b:?}"))
}

/// R-1, R-4, R-5 and V-1: the registration's and the evidence's `via` are
/// read as recorded, with the claimed members kept apart, and the bundle's
/// referenced `delegation.revoked` fact is reported beside each.
#[test]
fn via_a_delegated_bundle_verifies_and_reports_each_entry_and_its_revocation() {
    let d = Delegated::new();
    let bundle = d.bundle();
    let json = serde_json::to_vec(&delegated_bundle::to_json(&bundle)).unwrap();
    let parsed = DecisionBundle::parse(&json).unwrap();
    assert_eq!(parsed, bundle);
    let pinned = d.set.verify().unwrap();
    let v = verify(&parsed, &pinned, PLATFORM, None);
    assert_eq!(v.divergence, None, "{v:?}");
    assert_eq!(v.delegated.len(), 2);
    let (reg, ev) = (&v.delegated[0], &v.delegated[1]);
    assert_eq!(reg.entry, "entry 0 (revision.registered)");
    assert!(
        ev.entry.ends_with(&format!(
            "attestation {} (statecraft/artifact/v1)",
            d.evidence.to_hex()
        )),
        "{}",
        ev.entry
    );
    for e in [reg, ev] {
        assert_eq!(e.actor, Principal::new(PrincipalKind::Human, "sam"));
        assert_eq!(e.via.delegation, d.via.delegation);
        assert_eq!(e.via.chain, d.via.chain);
        assert_eq!(e.via.execution, d.via.execution);
        assert_eq!(e.via.claimed, d.via.claimed);
        let revoked = e.revoked.as_ref().expect("the revocation is reported");
        assert_eq!(revoked.by, Principal::new(PrincipalKind::Human, "sam"));
        assert_eq!(revoked.reason, "the laptop was lost");
    }
    // The registration's claimed branch is its own.
    assert_eq!(reg.via.branch.as_deref(), Some("agent/042/r1/x"));
    assert_eq!(ev.via.branch, None);
    // No admission was recorded: `none`, which is not a pass.
    assert_eq!(v.admission, AdmissionCheck::None);
    assert!(!v.passes());
}

/// R-1: an altered `via` is an altered signed record.
#[test]
fn via_altered_fails_the_entry_signature() {
    let d = Delegated::new();
    let mut b = d.bundle();
    let mut entry = statecraft_envelope::entry::Entry::decode(&b.entries[0]).unwrap();
    let key = entry.body.payload.to_string_key();
    let mut fact = FactEnvelope::decode(&b.objects[&key]).unwrap();
    let Some(Value::Map(via)) = fact.body.get_mut("via") else {
        panic!("the registration carries via")
    };
    via.insert(
        "claimed".into(),
        Value::map()
            .with("provider", Value::text("anthropic"))
            .unwrap()
            .with("account", Value::text("acct-9"))
            .unwrap(),
    );
    b.objects
        .insert(fact.cid().to_string_key(), fact.canonical_bytes());
    entry.body.payload = fact.cid();
    b.entries[0] = entry.canonical_bytes();
    b.revision = Hash::of(&fact.canonical_bytes());
    let why = first_divergence(&b, &d.set);
    assert_eq!(why, "entry 0: the signature does not recompute");
}

/// R-2: `via` where a human acts, and under an actor who is not human, is a
/// divergence naming the entry.
#[test]
fn via_on_a_decision_or_under_a_non_human_actor_diverges() {
    let set = delegated_bundle::root_set(&delegated_bundle::owner(), &delegated_bundle::issuer());
    let digest = set.verify().unwrap().digest;
    let via = delegated_bundle::via(&delegated_bundle::delegation("one"), None);
    let fresh = || Repo::new(delegated_bundle::issuer(), "sam", None);

    for predicate in [APPROVAL, CHANGE_REQUEST] {
        let mut r = fresh();
        let claim = r.approval_claim("rae").with("via", via.to_value()).unwrap();
        let decision = r.attest(predicate, claim);
        let why = first_divergence(&r.bundle(digest, None, vec![decision], None), &set);
        assert!(
            why.contains(&decision.to_hex()) && why.ends_with("carries via; a decision never does"),
            "{predicate}: {why}"
        );
    }

    // A human-act record, and an approval no decision names: one about this
    // revision is a decision left out (spec 198), and one about another is held
    // to the same rule.
    let mut r = fresh();
    let act = Value::map()
        .with("assurance", Value::text("passkey"))
        .unwrap()
        .with("via", via.to_value())
        .unwrap();
    let id = r.attest(HUMAN_ACT, act);
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(
        why.contains(&id.to_hex()) && why.ends_with("a human act never does"),
        "{why}"
    );
    let mut r = fresh();
    let claim = r.approval_claim("rae").with("via", via.to_value()).unwrap();
    r.attest(APPROVAL, claim.clone());
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(
        why.ends_with("that the bundle's decisions do not name"),
        "{why}"
    );
    let mut r = fresh();
    let id = r.attest_about(Hash::of(b"another revision"), APPROVAL, claim);
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(
        why.contains(&id.to_hex()) && why.ends_with("a decision never does"),
        "{why}"
    );

    // Evidence under a service, and an admission's submitter that is a runner.
    let mut r = fresh();
    let id = r.evidence(&Principal::new(PrincipalKind::Service, "ci"), Some(&via));
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(
        why.contains(&id.to_hex()) && why.contains("under an actor of kind service"),
        "{why}"
    );
    let mut r = fresh();
    let runner = Submitter::new(
        Principal::new(PrincipalKind::Runner, "ci"),
        Some(via.clone()),
    )
    .unwrap();
    let id = r.attest(
        POLICY_EVAL,
        policy_eval_claim(Hash::of(b"p"), &[], &Admission::Admit, Some(&runner)),
    );
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(
        why.contains(&id.to_hex()) && why.contains("under an actor of kind runner"),
        "{why}"
    );

    // The same records without via read as before.
    let mut r = fresh();
    let approval = r.approval_claim("rae");
    let decision = r.attest(APPROVAL, approval);
    r.evidence(&Principal::new(PrincipalKind::Service, "ci"), None);
    let pinned = set.verify().unwrap();
    let v = verify(
        &r.bundle(digest, None, vec![decision], None),
        &pinned,
        PLATFORM,
        None,
    );
    assert_eq!(v.divergence, None);
    assert!(v.delegated.is_empty());
}

/// R-5: the delegation facts verify under the pinned set, the grant of every
/// named delegation is carried, and nothing else of the `platform` scope is.
#[test]
fn via_delegation_facts_verify_and_only_referenced_ones_are_carried() {
    let d = Delegated::new();
    let id = d.via.delegation.clone();
    let good = d.bundle();
    let facts = good.delegations.clone().unwrap();

    // No delegation facts at all, and only the revocation.
    let mut b = good.clone();
    b.delegations = None;
    let why = first_divergence(&b, &d.set);
    assert!(
        why.starts_with("entry 0 (revision.registered)")
            && why.ends_with(&format!(
                "names delegation {id}, and the bundle carries no delegation.granted fact for it"
            )),
        "{why}"
    );
    let mut b = good.clone();
    let grant = delegated_bundle::granted(&id, "sam").cid().to_string_key();
    b.delegations.as_mut().unwrap().facts.remove(&grant);
    assert!(first_divergence(&b, &d.set).contains("no delegation.granted fact"));

    // An altered fact: under its own identifier, then re-keyed.
    let mut b = good.clone();
    b.delegations
        .as_mut()
        .unwrap()
        .facts
        .get_mut(&grant)
        .unwrap()
        .push(0);
    let why = first_divergence(&b, &d.set);
    assert!(why.contains(&grant) && why.contains("do not hash"), "{why}");
    let mut b = good.clone();
    let forged = delegated_bundle::granted(&id, "kim");
    let df = b.delegations.as_mut().unwrap();
    df.facts.remove(&grant);
    df.facts
        .insert(forged.cid().to_string_key(), forged.canonical_bytes());
    assert!(first_divergence(&b, &d.set).contains("is not recorded by any entry"));

    // An altered proof: an entry of the run whose signature fails, and a run
    // that does not begin at the enrolled identity.
    let mut b = good.clone();
    let last = facts.entries.len() - 1;
    let df = b.delegations.as_mut().unwrap();
    let n = df.entries[last].len();
    df.entries[last][n - 1] ^= 1;
    assert!(first_divergence(&b, &d.set).starts_with(&format!("platform entry {last}")));
    let mut b = good.clone();
    b.delegations.as_mut().unwrap().entries.remove(0);
    assert!(first_divergence(&b, &d.set).starts_with("platform entry 0"));
    let mut b = good.clone();
    let stranger =
        delegated_bundle::signer("statecraft TEST-ONLY stranger: public, never production");
    let mut other = Platform::new(stranger);
    other.append(&delegated_bundle::granted(&id, "sam"), true);
    b.delegations = Some(other.delegations());
    assert!(first_divergence(&b, &d.set).contains("unknown to the pinned root set"));

    // A fact no via names, and a platform fact of another kind.
    let mut b = good.clone();
    let unrelated = delegated_bundle::granted(&delegated_bundle::delegation("unrelated"), "kim");
    b.delegations
        .as_mut()
        .unwrap()
        .facts
        .insert(unrelated.cid().to_string_key(), unrelated.canonical_bytes());
    let why = first_divergence(&b, &d.set);
    assert!(why.contains("which no via in the bundle names"), "{why}");
    let mut platform = Platform::new(delegated_bundle::issuer());
    platform.append(&delegated_bundle::granted(&id, "sam"), true);
    let mut body = BTreeMap::new();
    body.insert("sub".into(), Value::text("kim"));
    platform.append(&FactEnvelope::new("principal.created", 1, body), true);
    let mut b = good.clone();
    b.delegations = Some(platform.delegations());
    let why = first_divergence(&b, &d.set);
    assert!(
        why.contains(
            "is a principal.created fact; a bundle carries no platform fact but a delegation's"
        ),
        "{why}"
    );

    // Both kinds are registered: read whole, unknown members kept.
    let registry = statecraft_envelope::fact::FactRegistry::first_slice();
    let mut grant_fact = delegated_bundle::granted(&id, "sam");
    grant_fact.body.insert("generation".into(), Value::Int(4));
    assert_eq!(registry.check(&grant_fact), FactVerdict::Valid);
    let revocation = delegated_bundle::revoked(&id, "sam", "lost");
    assert_eq!(registry.check(&revocation), FactVerdict::Valid);
    for member in ["id", "repositories", "actRef"] {
        let mut broken = delegated_bundle::granted(&id, "sam");
        broken.body.remove(member);
        assert!(
            matches!(registry.check(&broken), FactVerdict::Invalid(_)),
            "{member}"
        );
    }

    // Without a revocation the grant alone verifies and nothing is reported.
    let mut platform = Platform::new(delegated_bundle::issuer());
    platform.append(&delegated_bundle::granted(&id, "sam"), true);
    let mut b = good.clone();
    b.delegations = Some(platform.delegations());
    let v = verify(&b, &d.set.verify().unwrap(), PLATFORM, None);
    assert_eq!(v.divergence, None);
    assert!(v.delegated.iter().all(|e| e.revoked.is_none()));
}

/// R-3: the delegation stays in the submitting party. Under version 2 the
/// submitter's own approval counts for a delegated submission and not for a
/// direct one, and the reader reproduces only the delegated reading; under
/// version 1, which judges no delegation, it reproduces neither.
#[test]
fn via_a_delegated_submission_is_never_reevaluated_as_direct() {
    let set = delegated_bundle::root_set(&delegated_bundle::owner(), &delegated_bundle::issuer());
    let pinned = set.verify().unwrap();
    let id = delegated_bundle::delegation("one");
    let via = delegated_bundle::via(&id, Some("agent/042/r1/x"));
    let mut platform = Platform::new(delegated_bundle::issuer());
    platform.append(&delegated_bundle::granted(&id, "sam"), true);
    let two = delegated_bundle::delegation("two");
    let mut both = Platform::new(delegated_bundle::issuer());
    both.append(&delegated_bundle::granted(&id, "sam"), true);
    both.append(&delegated_bundle::granted(&two, "sam"), true);
    let v2 = AdmissionPolicy {
        policy_version: Some(2),
        min_approvals: 1,
        approver_may_not_be_submitter: true,
        delegator_may_approve: true,
        ..AdmissionPolicy::default()
    };
    let sam = Principal::new(PrincipalKind::Human, "sam");
    let delegated = Submitter::new(sam.clone(), Some(via.clone())).unwrap();
    let direct = Submitter::new(sam.clone(), None).unwrap();

    let scope = || {
        let mut r = Repo::new(delegated_bundle::issuer(), "sam", Some(&via));
        let claim = r.passkey_approval("sam");
        let approval = r.attest(APPROVAL, claim);
        (r, approval)
    };
    let (probe, approval) = scope();
    let inputs =
        admission_inputs(&probe.bundle(pinned.digest, None, vec![approval], None)).unwrap();
    let decisions: Vec<_> = inputs.decisions.iter().map(|d| d.decision()).collect();
    let judge = |policy: &AdmissionPolicy, submitter: &Submitter| {
        evaluate(
            policy,
            &AdmissionInput {
                erased_evidence: &[],
                verdicts: &[],
                decisions: &decisions,
                submitter,
                registration: probe.revision,
                prescreen: Prescreen::Missing,
            },
        )
    };
    let as_delegated = judge(&v2, &delegated);
    let as_direct = judge(&v2, &direct);
    assert!(as_delegated.is_admit());
    assert!(!as_direct.is_admit(), "the direct reading differs");

    let in_run =
        |policy: &AdmissionPolicy, admission: &Admission, s: Option<&Submitter>, run: &Platform| {
            let (mut r, approval) = scope();
            let eval = r.attest(
                POLICY_EVAL,
                policy_eval_claim(policy_digest(policy), &[], admission, s),
            );
            r.bundle(
                pinned.digest,
                Some(eval),
                vec![approval],
                Some(run.delegations()),
            )
        };
    let recorded = |policy: &AdmissionPolicy, admission: &Admission, s: Option<&Submitter>| {
        in_run(policy, admission, s, &platform)
    };
    // The cell's delegated evaluation is reproduced.
    let v = verify(
        &recorded(&v2, &as_delegated, Some(&delegated)),
        &pinned,
        PLATFORM,
        Some(&v2),
    );
    assert_eq!(v.divergence, None, "{v:?}");
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "admit".into()
        }
    );
    // The direct reading's result, recorded for this party, is not.
    let v = verify(
        &recorded(&v2, &as_direct, Some(&delegated)),
        &pinned,
        PLATFORM,
        Some(&v2),
    );
    assert_eq!(
        v.admission,
        AdmissionCheck::Diverged {
            recorded: "refuse".into(),
            reproduced: "admit".into()
        }
    );
    // An evaluation for another delegation, or for none, is not this party.
    let other = Submitter::new(sam.clone(), Some(delegated_bundle::via(&two, None))).unwrap();
    // A recorded direct evaluation, with or without a submitter, is not
    // this party either.
    for (s, run) in [
        (Some(&other), &both),
        (Some(&direct), &platform),
        (None, &platform),
    ] {
        let v = verify(
            &in_run(&v2, &as_delegated, s, run),
            &pinned,
            PLATFORM,
            Some(&v2),
        );
        let AdmissionCheck::NotReproduced(why) = &v.admission else {
            panic!("{v:?}")
        };
        assert!(
            why.contains("the admission was evaluated for delegation"),
            "{why}"
        );
        assert!(!v.passes());
    }
    // Version 1 judges no delegation: not reproduced, never read as direct.
    let v1 = AdmissionPolicy {
        policy_version: None,
        delegator_may_approve: false,
        ..v2.clone()
    };
    let v = verify(
        &recorded(&v1, &judge(&v1, &delegated), Some(&delegated)),
        &pinned,
        PLATFORM,
        Some(&v1),
    );
    let AdmissionCheck::NotReproduced(why) = &v.admission else {
        panic!("{v:?}")
    };
    assert!(why.contains("version 1"), "{why}");
    assert!(!v.passes());
}

// Platform spec 017 section 3.4, its spec 005 B-4: the bundle's `policies`
// and the supersession they derive.

fn v2(policy: &AdmissionPolicy) -> AdmissionPolicy {
    AdmissionPolicy {
        policy_version: Some(2),
        ..policy.clone()
    }
}

/// A policy's stored canonical bytes, the encoding its digest is over.
fn policy_bytes(policy: &AdmissionPolicy) -> Vec<u8> {
    encode(&Value::from_json(&serde_json::to_value(policy).unwrap()).unwrap())
}

/// Append a `repository.policy-changed` fact as the platform writes it.
fn change_policy(s: &mut Scope, from: &str, to: &AdmissionPolicy) -> usize {
    let mut body = BTreeMap::new();
    body.insert("repository".into(), Value::text("11".repeat(32)));
    body.insert("from".into(), Value::text(from));
    body.insert("to".into(), Value::text(policy_digest(to).to_hex()));
    body.insert("by".into(), Value::text("ada"));
    s.append(&FactEnvelope::new(POLICY_CHANGED, 1, body));
    s.entries.len() - 1
}

fn carry(b: &mut DecisionBundle, policies: &[&AdmissionPolicy]) {
    for p in policies {
        b.policies
            .insert(policy_digest(p).to_hex(), policy_bytes(p));
    }
}

#[test]
fn policies_a_revision_open_at_the_move_to_version_2_is_superseded() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    let entry = change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &v2(&policy)]);
    // Through the cell's JSON, the member as B-4 names it.
    let json = serde_json::json!({
        "revision": b.revision, "entries": b.entries, "objects": b.objects,
        "tombstones": b.tombstones, "root_set": b.root_set, "admission": b.admission,
        "decisions": b.decisions, "policies": b.policies, "admissionWord": "recorded",
    });
    let parsed = DecisionBundle::parse(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(parsed, b);
    let v = verify(&parsed, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    // The version 1 record still reproduces; the answer is the supersession.
    assert_eq!(
        v.admission,
        AdmissionCheck::Reproduced {
            decision: "admit".into()
        }
    );
    assert_eq!(
        v.superseded,
        Some(Superseded {
            registered: policy_digest(&policy),
            current: policy_digest(&v2(&policy)),
            entry,
        })
    );
    assert!(!v.passes());
}

#[test]
fn policies_no_change_or_a_change_within_one_version_supersedes_nothing() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!((v.superseded.clone(), v.passes()), (None, true));

    // Version 1 to version 1, then version 1 to version 1 again.
    let other = AdmissionPolicy {
        min_approvals: 1,
        ..policy.clone()
    };
    change_policy(&mut s, &policy_digest(&policy).to_hex(), &other);
    change_policy(&mut s, &policy_digest(&other).to_hex(), &policy);
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &other]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    assert_eq!(v.superseded, None);
    assert!(v.passes());

    // A chain through version 2 that ends at version 1 is not possible on the
    // cell (forward-only), and the rule reads only its ends.
    let (mut s, set, approval, eval) = decided(&policy);
    change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    change_policy(&mut s, &policy_digest(&v2(&policy)).to_hex(), &v2(&other));
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &v2(&policy), &v2(&other)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    assert_eq!(
        v.superseded.map(|x| x.current),
        Some(policy_digest(&v2(&other)))
    );
}

#[test]
fn policies_missing_or_mismatched_bytes_fail_verification_whole() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    let entry = change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    let good = {
        let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
        carry(&mut b, &[&policy, &v2(&policy)]);
        b
    };

    // The version 2 policy's bytes are not carried: never "not superseded".
    let mut b = good.clone();
    b.policies.remove(&policy_digest(&v2(&policy)).to_hex());
    let v = verify(&b, &set, SCOPE, Some(&policy));
    let why = v.divergence.clone().unwrap();
    assert!(
        why.starts_with(&format!("entry {entry}: {POLICY_CHANGED}"))
            && why.contains("carries no bytes"),
        "{why}"
    );
    assert_eq!(v.superseded, None);
    assert!(!v.passes());

    // Bytes that do not hash to the digest that names them.
    let mut b = good.clone();
    b.policies
        .get_mut(&policy_digest(&policy).to_hex())
        .unwrap()
        .push(0);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("do not hash"));

    // Another policy's bytes under the digest: they hash to their own.
    let mut b = good.clone();
    b.policies.insert(
        policy_digest(&v2(&policy)).to_hex(),
        policy_bytes(&AdmissionPolicy::strict()),
    );
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(!v.passes());
    assert!(v.divergence.unwrap().contains("do not hash"));
}

#[test]
fn policies_a_chain_that_does_not_connect_fails_verification_whole() {
    let policy = AdmissionPolicy::permissive();
    let stranger = AdmissionPolicy::strict();

    // The first change is not from the policy the admission was taken under.
    let (mut s, set, approval, eval) = decided(&policy);
    let entry = change_policy(&mut s, &policy_digest(&stranger).to_hex(), &v2(&policy));
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&stranger, &v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    let why = v.divergence.clone().unwrap();
    assert!(
        why.starts_with(&format!("entry {entry}:")) && why.contains("do not chain"),
        "{why}"
    );
    assert!(!v.passes());

    // A later change is not from the previous one's `to`.
    let (mut s, set, approval, eval) = decided(&policy);
    change_policy(&mut s, &policy_digest(&policy).to_hex(), &stranger);
    change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &stranger, &v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("do not chain"));

    // A first pin from no policy cannot be the revision's registered one.
    let (mut s, set, approval, eval) = decided(&policy);
    change_policy(&mut s, "none", &v2(&policy));
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("do not chain"));
}

#[test]
fn policies_without_an_admission_the_chain_is_not_checked_but_the_bytes_are() {
    let policy = AdmissionPolicy::permissive();
    let stranger = AdmissionPolicy::strict();
    let (mut s, set, approval, _) = decided(&policy);
    change_policy(&mut s, &policy_digest(&stranger).to_hex(), &v2(&policy));
    let mut b = s.bundle(set.digest, None, vec![approval]);
    carry(&mut b, &[&stranger, &v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    assert_eq!(v.admission, AdmissionCheck::None);
    assert_eq!(v.superseded, None);

    b.policies.remove(&policy_digest(&stranger).to_hex());
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert!(v.divergence.unwrap().contains("carries no bytes"));
}

/// Erase entry `i`'s payload and record the tombstone in the scope.
fn erase_entry_payload(s: &mut Scope, i: usize) {
    let target = s.entries[i].body.payload;
    s.objects.remove(&target.to_string_key());
    let tombstone = Tombstone {
        target,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    s.tombstones.push(tombstone.canonical_bytes());
    s.append(&tombstone);
}

#[test]
fn policies_an_erased_entry_payload_fails_verification_whole_with_an_admission() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    // The erased fact was the move to version 2; the bundle cannot say so.
    let entry = change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    erase_entry_payload(&mut s, entry);
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    let why = v.divergence.clone().unwrap();
    assert!(
        why.starts_with(&format!("entry {entry}:")) && why.contains("cannot be derived"),
        "{why}"
    );
    assert_eq!(v.superseded, None);
    assert!(!v.passes());

    // So does any erased entry payload, whatever it was: the kind is gone.
    let (mut s, set, approval, eval) = decided(&policy);
    let mut body = BTreeMap::new();
    body.insert("note".into(), Value::text("an unregistered fact"));
    s.append(&FactEnvelope::new("x.note", 1, body));
    let entry = s.entries.len() - 1;
    erase_entry_payload(&mut s, entry);
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert!(
        v.divergence
            .unwrap()
            .starts_with(&format!("entry {entry}:"))
    );
}

#[test]
fn policies_an_erased_entry_payload_is_skipped_without_an_admission() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, _) = decided(&policy);
    let entry = change_policy(&mut s, &policy_digest(&policy).to_hex(), &v2(&policy));
    erase_entry_payload(&mut s, entry);
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(v.admission, AdmissionCheck::None);
    assert_eq!(v.superseded, None);
    assert_eq!(
        v.tombstoned,
        vec![s.entries[entry].body.payload.to_string_key()]
    );
}

#[test]
fn policies_a_tombstone_naming_a_claim_is_skipped_even_with_an_admission() {
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    // A pre-screen's claim, erased: not an entry's payload, and the
    // pre-screen is advisory, so the bundle still verifies and admits.
    let pre = s.attest(
        AI_PRESCREEN,
        prescreen_claim(PrescreenVerdict::NoFindings, 0),
    );
    let a = s
        .objects
        .values()
        .find_map(|b| Attestation::decode(b).ok().filter(|a| a.id().0 == pre))
        .unwrap();
    let claim = a.body.claim;
    s.objects.remove(&claim.to_string_key());
    let tombstone = Tombstone {
        target: claim,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    s.tombstones.push(tombstone.canonical_bytes());
    s.append(&tombstone);
    let v = verify(
        &s.bundle(set.digest, Some(eval), vec![approval]),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
    assert_eq!(v.tombstoned, vec![claim.to_string_key()]);
    assert_eq!(v.superseded, None);
    assert!(v.passes(), "{v:?}");
}

#[test]
fn policies_the_cells_own_member_names_are_read_and_registered() {
    // The fact exactly as the cell writes it (platform `policy_changed_fact`),
    // which the registry requires under the same member names.
    let policy = AdmissionPolicy::permissive();
    let (mut s, set, approval, eval) = decided(&policy);
    let mut body = BTreeMap::new();
    body.insert("repository".into(), Value::text("11".repeat(32)));
    body.insert("from".into(), Value::text(policy_digest(&policy).to_hex()));
    body.insert(
        "to".into(),
        Value::text(policy_digest(&v2(&policy)).to_hex()),
    );
    body.insert("by".into(), Value::text("ada"));
    let fact = FactEnvelope::new(POLICY_CHANGED, 1, body);
    assert_eq!(
        statecraft_envelope::fact::FactRegistry::first_slice().check(&fact),
        FactVerdict::Valid
    );
    s.append(&fact);
    let mut b = s.bundle(set.digest, Some(eval), vec![approval]);
    carry(&mut b, &[&policy, &v2(&policy)]);
    let v = verify(&b, &set, SCOPE, Some(&policy));
    assert_eq!(v.divergence, None);
    assert!(v.superseded.is_some());
    // The registration as the cell writes it, camelCase `registeredBy`.
    assert_eq!(v.decisions[0].reviewer.id, "rae");
}

// ------------------------------------------------------------- spec 190

/// The platform's vector files at the commit spec 199 section 3.9 pins, copied
/// unchanged.
const VECTORS: [(&str, &str); 4] = [
    (
        include_str!("vectors/delegated-bundle-v1.json"),
        "bc9f8a2b3b7a9bf2cbe642ffd06d42c9535c79082a74354aeabf407914a3a28a",
    ),
    (
        include_str!("vectors/delegated-bundle-v1-divergences-1.json"),
        "45bf4a92eeac00dbc18bb21ab052b95399c195e981ab70ae561049df0455f5bd",
    ),
    (
        include_str!("vectors/delegated-bundle-v1-divergences-2.json"),
        "822597c3e79436de904ed11dfd94007c26fe9bbaf6105ebd4dca34561b978f06",
    ),
    (
        include_str!("vectors/erased-evidence-bundles-v1.json"),
        "1098c6f5445d21cef1d81507ba106deb5dda15266ea1d0b389510bdd45f88b97",
    ),
];

fn vector(i: usize) -> serde_json::Value {
    use sha2::{Digest, Sha256};
    let (text, digest) = VECTORS[i];
    let got: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(got, digest);
    serde_json::from_str(text).unwrap()
}

/// The delegated bundle, and every case that diverges from it.
/// It shows the form only: its decision names a person as the reviewer, and a
/// cell's writer names the delegate (spec 184 section 3.3).
fn vectors() -> (serde_json::Value, serde_json::Value) {
    let (mut all, more) = (vector(1), vector(2));
    let cases = all["cases"].as_array_mut().unwrap();
    cases.extend(more["cases"].as_array().unwrap().iter().cloned());
    (vector(0), all)
}

/// RFC 7396.
fn merge(target: &mut serde_json::Value, patch: &serde_json::Value) {
    let Some(patch) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = serde_json::json!({});
    }
    let target = target.as_object_mut().unwrap();
    for (k, v) in patch {
        if v.is_null() {
            target.remove(k);
        } else {
            merge(
                target.entry(k.clone()).or_insert(serde_json::Value::Null),
                v,
            );
        }
    }
}

/// The pinned set the vectors verify under: this test's owner enrols their
/// issuer. The platform's generator opens the platform scope with a stand-in
/// `identity.created` fact that names no key, and the file carries only its
/// hash, so the enrolment takes that hash as the issuer's identity.
fn vector_roots(valid: &serde_json::Value) -> VerifiedRootSet {
    use statecraft_envelope::issuer::{Authorization, Enrolment, IssuerPayload};
    let key = statecraft_envelope::sign::PublicKey::from_hex(
        valid["issuer_public_key"].as_str().unwrap(),
    )
    .unwrap();
    let entry: Vec<u8> =
        serde_json::from_value(valid["valid"]["delegations"]["entries"][0].clone()).unwrap();
    let entry = statecraft_envelope::entry::Entry::decode(&entry).unwrap();
    let owner = delegated_bundle::owner();
    let mut set = delegated_bundle::root_set(&owner, &delegated_bundle::issuer());
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: entry.body.payload.hash,
        public_key: key,
        scope: PLATFORM.into(),
        not_before: Some(entry.body.hlc),
        not_after: None,
    });
    set.enrolments = vec![Authorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    }];
    set.verify().unwrap()
}

fn policy_v3(count_delegated_decisions: bool) -> AdmissionPolicy {
    serde_json::from_value(serde_json::json!({
        "policy_version": 3,
        "require_integrity": true,
        "require_signature": false,
        "require_issuer_trust": false,
        "require_claim": false,
        "min_approvals": 1,
        "approver_may_not_be_submitter": true,
        "count_delegated_decisions": count_delegated_decisions,
    }))
    .unwrap()
}

fn read_case(
    valid: &serde_json::Value,
    patch: &serde_json::Value,
    policy: Option<&AdmissionPolicy>,
) -> statecraft_envelope::bundle::Verification {
    let mut bundle = valid["valid"].clone();
    merge(&mut bundle, patch);
    let bundle = DecisionBundle::parse(&serde_json::to_vec(&bundle).unwrap()).unwrap();
    verify(&bundle, &vector_roots(valid), PLATFORM, policy)
}

fn case<'a>(file: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    let cases = file["cases"].as_array().unwrap();
    &cases.iter().find(|c| c["name"] == name).unwrap()["patch"]
}

/// Spec 190 V-1: every agreeing case of the platform's vectors is whole, and
/// the delegated decision is read as one; erased, it is no decision.
#[test]
fn the_platforms_delegated_bundles_that_agree_are_read_whole() {
    let (valid, _) = vectors();
    let policy = policy_v3(true);
    let cases = valid["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 6);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        assert_eq!(c["expect"], "agrees", "{name}");
        let v = read_case(&valid, &c["patch"], Some(&policy));
        assert_eq!(v.divergence, None, "{name}");
        if name == "decision-claim-tombstoned" {
            assert!(v.decisions.is_empty(), "{name}");
            assert_eq!(v.erased_decisions.len(), 1, "{name}");
        } else {
            let [d] = v.decisions.as_slice() else {
                panic!("{name}: {:?}", v.decisions);
            };
            assert!(d.delegation.is_some() && d.assurance.is_none(), "{name}");
            assert!(v.erased_decisions.is_empty(), "{name}");
            assert!(v.delegated.iter().any(|e| e.entry.contains(APPROVAL)));
        }
    }
}

/// Spec 190 section 3.2: "An artifact no claim names is checked against its
/// key and otherwise ignored."
#[test]
fn an_artifact_no_claim_names_is_checked_against_its_key_and_ignored() {
    use statecraft_envelope::hash::{Cid, Codec, Hash};
    let (valid, _) = vectors();
    let policy = policy_v3(true);
    let named = read_case(&valid, &serde_json::json!({}), Some(&policy));
    let extra = |bytes: &[u8]| {
        let key = Cid {
            codec: Codec::Raw,
            hash: Hash::of(b"named by no claim"),
        };
        let mut artifacts = serde_json::Map::new();
        artifacts.insert(key.to_string_key(), serde_json::json!(bytes));
        let patch = serde_json::json!({ "artifacts": artifacts });
        read_case(&valid, &patch, Some(&policy))
    };
    let v = extra(b"named by no claim");
    assert_eq!(v.divergence, None);
    assert_eq!(format!("{v:?}"), format!("{named:?}"));
    let v = extra(b"other bytes");
    let why = v.divergence.unwrap();
    assert!(why.ends_with("does not hash to its identifier"), "{why}");
    assert!(v.decisions.is_empty());
}

/// Spec 190 V-1: every diverging case fails whole for the reason it names, in
/// this reader's words where an older check of it answers first.
#[test]
fn the_platforms_delegated_bundles_that_diverge_fail_whole_for_their_reason() {
    let (valid, file) = vectors();
    let policy = policy_v3(true);
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 32);
    let mut other = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        assert_eq!(c["expect"], "diverges", "{name}");
        let why = match name {
            "grant-missing" => "carries no delegation.granted fact for it",
            "record-decision-unnamed" => "decision is not named by the bundle's decisions",
            "record-signer" => "the signing key is unknown to the pinned root set",
            "tombstone-unrecorded" => "is not recorded by any entry in the bundle",
            _ => c["why"].as_str().unwrap(),
        };
        let v = read_case(&valid, &c["patch"], Some(&policy));
        let got = v.divergence.unwrap_or_else(|| panic!("{name} agrees"));
        assert!(v.decisions.is_empty() && v.delegated.is_empty(), "{name}");
        if !got.contains(why) {
            other.push(format!("{name}: want {why:?}, got {got:?}"));
        }
    }
    assert!(other.is_empty(), "{}", other.join("\n"));
}

/// Spec 190 R-3 and I-1: outside version 3 with the switch on, a decision's
/// `via` and an erased decision claim each fail the bundle whole, as before;
/// and with it on, an erased claim no chain record is about does too.
#[test]
fn a_delegated_decision_is_read_only_under_a_policy_that_counts_one() {
    let (valid, _) = vectors();
    let erased = case(&valid, "decision-claim-tombstoned");
    let off = policy_v3(false);
    for policy in [None, Some(&off)] {
        let v = read_case(&valid, &serde_json::json!({}), policy);
        assert!(
            v.divergence
                .as_deref()
                .unwrap()
                .contains("a decision never does"),
            "{:?}",
            v.divergence
        );
        let v = read_case(&valid, erased, policy);
        assert!(
            v.divergence
                .as_deref()
                .unwrap()
                .ends_with("its claim is tombstoned"),
            "{:?}",
            v.divergence
        );
    }

    // A person's own approval, erased, with no chain record.
    let (mut s, set, approval, _) = decided(&AdmissionPolicy::permissive());
    erase_claim(&mut s, approval);
    let v = verify(
        &s.bundle(set.digest, None, vec![approval]),
        &set,
        SCOPE,
        Some(&policy_v3(true)),
    );
    assert!(
        v.divergence
            .as_deref()
            .unwrap()
            .ends_with("its claim is tombstoned"),
        "{:?}",
        v.divergence
    );
}

/// Erase `attestation`'s claim and record the tombstone in the scope.
fn erase_claim(s: &mut Scope, attestation: Hash) {
    let bytes = &s.objects[&format!("dag-cbor:{}", attestation.to_hex())];
    let target = Attestation::decode(bytes).unwrap().body.claim;
    erase(s, target);
}

/// Erase `target` and record the tombstone in the scope.
fn erase(s: &mut Scope, target: Cid) {
    s.objects.remove(&target.to_string_key());
    let tombstone = Tombstone {
        target,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    s.tombstones.push(tombstone.canonical_bytes());
    s.append(&tombstone);
}

/// A scope of `steps` by people, a name and `+` for an approval or `-` for a
/// change request, that ends in the cell's `admit` under one approval needed;
/// the decisions in scope order.
fn reviewed(steps: &[&str]) -> (Scope, VerifiedRootSet, Vec<Hash>, Hash, AdmissionPolicy) {
    let policy = AdmissionPolicy {
        min_approvals: 1,
        ..AdmissionPolicy::permissive()
    };
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let set = pinned(&owner, &issuer, SCOPE);
    let mut s = Scope::new(issuer);
    let decisions = steps
        .iter()
        .map(|step| {
            let (who, word) = step.split_at(step.len() - 1);
            let claim = approval_claim(&s.revision, who);
            s.attest(
                if word == "+" {
                    APPROVAL
                } else {
                    CHANGE_REQUEST
                },
                claim,
            )
        })
        .collect();
    let admit = policy_eval_claim(policy_digest(&policy), &[], &Admission::Admit, None);
    let eval = s.attest(POLICY_EVAL, admit);
    (s, set, decisions, eval, policy)
}

/// Spec 198 sections 3.1, 3.2 and 3.6: the order of the entries decides, and an
/// `admit` recorded over a cancelled approval diverges.
#[test]
fn latest_decision_is_the_last_one_the_scope_recorded() {
    for (steps, word) in [
        (&["rae+"][..], "admit"),
        (&["rae+", "rae-"], "refuse"),
        (&["rae-", "rae+"], "admit"),
        (&["rae+", "lee-"], "admit"),
        (&["rae+", "rae-", "rae+"], "admit"),
    ] {
        let (s, set, decisions, eval, policy) = reviewed(steps);
        let mut backwards = decisions.clone();
        backwards.reverse();
        for named in [decisions.clone(), backwards] {
            let b = s.bundle(set.digest, Some(eval), named);
            let v = verify(&b, &set, SCOPE, Some(&policy));
            assert_eq!(v.divergence, None, "{steps:?}");
            let read: Vec<Hash> = v.decisions.iter().map(|d| d.id).collect();
            assert_eq!(read, decisions, "{steps:?}");
            let expected = if word == "admit" {
                AdmissionCheck::Reproduced {
                    decision: word.into(),
                }
            } else {
                AdmissionCheck::Diverged {
                    recorded: "admit".into(),
                    reproduced: word.into(),
                }
            };
            assert_eq!(v.admission, expected, "{steps:?}");
        }
    }
}

/// Spec 198 section 3.3: an erased change request keeps its place, under every
/// policy, and is reported beside the decisions.
#[test]
fn latest_decision_erased_cancels_every_earlier_approval() {
    for (steps, erased, word) in [
        (&["rae+", "lee-"][..], 1, "refuse"),
        (&["lee-", "rae+"], 0, "admit"),
        (&["rae+", "lee-", "kim+"], 1, "admit"),
    ] {
        let (mut s, set, decisions, eval, policy) = reviewed(steps);
        erase_claim(&mut s, decisions[erased]);
        let b = s.bundle(set.digest, Some(eval), decisions.clone());
        let v = verify(&b, &set, SCOPE, Some(&policy));
        assert_eq!(v.divergence, None, "{steps:?}");
        assert_eq!(v.erased_decisions, [decisions[erased]], "{steps:?}");
        assert_eq!(v.decisions.len(), steps.len() - 1, "{steps:?}");
        assert_eq!(v.passes(), word == "admit", "{steps:?}");
        // The dry-run's reading holds it in its place too.
        let read = admission_inputs(&b).unwrap().evaluated;
        let ids: Vec<Hash> = read.iter().map(|d| d.id.0).collect();
        assert_eq!(ids, decisions, "{steps:?}");
        assert!(read[erased].erased && !read[erased].approves);
    }
}

/// Spec 198 section 3.4: a decision the scope issued about the revision and the
/// bundle does not name fails it whole, whatever of it is erased.
#[test]
fn latest_decision_left_out_fails_the_bundle_whole() {
    let (s, set, decisions, eval, policy) = reviewed(&["rae+", "rae-"]);
    let why = |s: &Scope, admission, named| {
        let b = s.bundle(set.digest, admission, named);
        let v = verify(&b, &set, SCOPE, Some(&policy));
        assert!(!v.passes());
        assert_eq!(admission_inputs(&b).err().is_some(), v.divergence.is_some());
        v.divergence.unwrap_or_default()
    };
    for (n, predicate) in [(0, APPROVAL), (1, CHANGE_REQUEST)] {
        let expected = format!(
            "entry {}: it issues a {predicate} about this revision that the bundle's decisions do not name",
            n + 1
        );
        for admission in [None, Some(eval)] {
            assert_eq!(why(&s, admission, vec![decisions[1 - n]]), expected);
        }
        let (mut erased, ..) = reviewed(&["rae+", "rae-"]);
        erase_claim(&mut erased, decisions[n]);
        assert_eq!(why(&erased, None, vec![decisions[1 - n]]), expected);
        // Its own bytes erased: the fact that issued it still says what it was.
        let (mut erased, ..) = reviewed(&["rae+", "rae-"]);
        erase_attestation(&mut erased, decisions[n]);
        assert_eq!(why(&erased, None, vec![decisions[1 - n]]), expected);
        assert_eq!(why(&erased, None, decisions.clone()), expected);
    }
    // One about another subject is not this revision's.
    let (mut s, set, decisions, _, policy) = reviewed(&["rae+"]);
    let other = Hash::of(b"another revision");
    s.attest_about(other, CHANGE_REQUEST, approval_claim(&other, "rae"));
    let v = verify(
        &s.bundle(set.digest, None, decisions),
        &set,
        SCOPE,
        Some(&policy),
    );
    assert_eq!(v.divergence, None);
}

/// Erase `attestation`'s own bytes and record the tombstone in the scope.
fn erase_attestation(s: &mut Scope, attestation: Hash) {
    let target = Attestation::decode(&s.objects[&format!("dag-cbor:{}", attestation.to_hex())])
        .unwrap()
        .object_cid();
    s.objects.remove(&target.to_string_key());
    let tombstone = Tombstone {
        target,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    s.tombstones.push(tombstone.canonical_bytes());
    s.append(&tombstone);
}

/// Spec 190 section 3.4: only a verified chain record makes an erased decision
/// count as none. One signed by a key the pinned root set enrols in another
/// scope, or does not know, fails the bundle whole, its own claim erased or not.
#[test]
fn a_chain_record_under_a_key_of_another_scope_never_explains_an_erased_decision() {
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let other = signer("statecraft TEST-ONLY another scope's issuer: public, never production");
    let issuer = decided(&AdmissionPolicy::permissive()).0.issuer;
    let mut set = delegated_bundle::root_set(&owner, &issuer);
    let fact = identity_created_fact(&other.public(), at(0));
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: IssuerIdentity::decode(&fact.canonical_bytes()).unwrap().id,
        public_key: other.public(),
        scope: "another".into(),
        not_before: Some(at(0)),
        not_after: None,
    });
    set.enrolments.push(Authorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    });
    let set = set.verify().unwrap();
    let stranger = signer("statecraft TEST-ONLY enrolled nowhere: public, never production");
    let policy = policy_v3(true);
    let read = |by: &Signer| {
        let (mut s, _, approval, _) = decided(&AdmissionPolicy::permissive());
        let claim = Value::map().with("erased", Value::text("below")).unwrap();
        let record = s.attest_by(Some(by), approval, DELEGATION_VERIFIED, claim);
        erase_claim(&mut s, record);
        erase_claim(&mut s, approval);
        let bundle = s.bundle(set.digest, None, vec![approval]);
        let v = verify(&bundle, &set, PLATFORM, Some(&policy));
        (v.divergence, v.erased_decisions == [approval])
    };
    assert_eq!(read(&issuer), (None, true));
    for (by, why) in [
        (&other, "refused by the pinned root set: scope-mismatch"),
        (&stranger, "unknown to the pinned root set"),
    ] {
        let (divergence, erased) = read(by);
        let got = divergence.unwrap();
        assert!(got.ends_with(why), "{got}");
        assert!(!erased);
    }
}

/// Spec 190 R-1: the members no direct bundle has are refused under every
/// policy, an empty one included.
#[test]
fn members_without_a_delegated_decision_fail_whole_under_every_policy() {
    let (s, set, approval, _) = decided(&AdmissionPolicy::permissive());
    let on = policy_v3(true);
    for policy in [None, Some(&on)] {
        let mut bundle = s.bundle(set.digest, None, vec![approval]);
        assert_eq!(verify(&bundle, &set, PLATFORM, policy).divergence, None);
        bundle.artifacts = Some(BTreeMap::new());
        let v = verify(&bundle, &set, PLATFORM, policy);
        assert_eq!(
            v.divergence.as_deref(),
            Some("the bundle carries artifacts without a delegated decision")
        );
    }
}

fn missing() -> Admission {
    Admission::refuse(vec![RefusalCode::MissingRequiredArtifact {
        evidence_type: "receipt".into(),
    }])
}

fn numbered(n: i64) -> Value {
    Value::map().with("n", Value::int(n).unwrap()).unwrap()
}

/// A verdict judges an artifact attestation: it counts for the revision that
/// artifact is about, and for no other. A later approval changes nothing.
#[test]
fn a_verdict_counts_through_the_artifact_it_judges() {
    let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
    let policy = AdmissionPolicy {
        require_artifacts: vec!["receipt".into()],
        ..AdmissionPolicy::permissive()
    };
    // What the verdict judges, the recorded decision, whether it reproduces.
    for (case, recorded, reproduced) in [
        ("artifact", Admission::Admit, true),
        ("artifact", missing(), false),
        ("other-revision", missing(), true),
        ("other-revision", Admission::Admit, false),
        ("not-an-artifact", missing(), true),
        ("not-an-artifact", Admission::Admit, false),
        ("absent", missing(), true),
        ("absent", Admission::Admit, false),
    ] {
        let issuer =
            signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
        let set = pinned(&owner, &issuer, SCOPE);
        let mut s = Scope::new(issuer);
        let judged = match case {
            "artifact" => s.attest(ARTIFACT, numbered(1)),
            "other-revision" => s.attest_about(Hash::of(b"another"), ARTIFACT, numbered(1)),
            "not-an-artifact" => s.attest("statecraft/other/v1", numbered(1)),
            _ => Hash::of(b"nothing the bundle holds"),
        };
        let verdict = s.attest_about(judged, EVIDENCE_VERDICT, verdict_claim());
        let revision = s.revision;
        let approval = s.attest(APPROVAL, approval_claim(&revision, "rae"));
        let eval = s.attest(
            POLICY_EVAL,
            policy_eval_claim(
                policy_digest(&policy),
                &[AttestationId(verdict), AttestationId(approval)],
                &recorded,
                None,
            ),
        );
        let bundle = s.bundle(set.digest, Some(eval), vec![approval]);
        let v = verify(&bundle, &set, SCOPE, Some(&policy));
        assert_eq!(v.divergence, None, "{case}");
        let same = matches!(v.admission, AdmissionCheck::Reproduced { .. });
        assert_eq!(same, reproduced, "{case} {recorded:?}: {:?}", v.admission);
        // The dry-run reads the same verdicts.
        let read = admission_inputs(&bundle).unwrap().verdicts;
        let ids: Vec<Hash> = read.iter().map(|(id, _)| id.0).collect();
        let counted = if case == "artifact" {
            vec![verdict]
        } else {
            vec![]
        };
        assert_eq!(ids, counted, "{case}");
    }
}

/// An admission's reasons are an ordered list, and the order is the scope's:
/// the verdicts are read as they were recorded, not by their ids.
#[test]
fn verdicts_are_read_in_the_order_the_scope_recorded_them() {
    let issuer = signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
    let mut s = Scope::new(issuer);
    let mut recorded = Vec::new();
    for n in 0..8 {
        let artifact = s.attest(ARTIFACT, numbered(n));
        recorded.push(s.attest_about(artifact, EVIDENCE_VERDICT, verdict_claim()));
    }
    let mut by_id = recorded.clone();
    by_id.sort();
    assert_ne!(
        by_id, recorded,
        "the fixture must tell the two orders apart"
    );
    let read = admission_inputs(&s.bundle(Hash::of(b"r"), None, vec![])).unwrap();
    let ids: Vec<Hash> = read.verdicts.iter().map(|(id, _)| id.0).collect();
    assert_eq!(ids, recorded);
}

// ------------------------------------------------------------- spec 184

/// Spec 184 section 3.3: a decision under a delegation names the delegate, so
/// the bundle that carries one is whole whatever kind its reviewer is, and the
/// decision counts as none. Under any other policy `via` still fails it whole.
#[test]
fn a_decision_that_names_its_delegate_is_read_and_counts_as_none() {
    let set = delegated_bundle::root_set(&delegated_bundle::owner(), &delegated_bundle::issuer());
    let (pinned, digest) = (set.verify().unwrap(), set.verify().unwrap().digest);
    let (on, off) = (policy_v3(true), policy_v3(false));
    for kind in [
        PrincipalKind::Runner,
        PrincipalKind::Service,
        PrincipalKind::Agent,
        PrincipalKind::Human,
    ] {
        let mut platform = delegated_bundle::Platform::new(delegated_bundle::issuer());
        let id = platform.grant("sam", "bot-1");
        let via = delegated_bundle::via(&id, None);
        let delegate = Principal::new(kind, "bot-1");
        let mut r = Repo::new(delegated_bundle::issuer(), "kim", None);
        let claim = r
            .approval_claim_of(&delegate)
            .with("via", via.to_value())
            .unwrap();
        let decision = r.attest(APPROVAL, claim);
        // A cell that had counted it.
        let admission = r.attest(
            POLICY_EVAL,
            policy_eval_claim(policy_digest(&on), &[], &Admission::Admit, None),
        );
        let mut b = r.bundle(
            digest,
            Some(admission),
            vec![decision],
            Some(platform.delegations()),
        );
        b.artifacts = Some(BTreeMap::new());
        let v = verify(&b, &pinned, PLATFORM, Some(&on));
        assert_eq!(v.divergence, None, "{kind:?}");
        assert_eq!(v.decisions[0].reviewer, delegate);
        assert_eq!(v.decisions[0].delegation.as_ref(), Some(&via));
        assert!(
            matches!(&v.admission, AdmissionCheck::Diverged { recorded, reproduced }
                if recorded == "admit" && reproduced == "refuse"),
            "{kind:?}: {:?}",
            v.admission
        );
        for policy in [None, Some(&off)] {
            let why = verify(&b, &pinned, PLATFORM, policy).divergence.unwrap();
            assert!(why.ends_with("a decision never does"), "{kind:?}: {why}");
        }
    }
}

/// Spec 184 section 3.10 item 7: a registration names a machine registrant's
/// kind. Absent is a person; any other word, and the member beside `via`, fail
/// the bundle whole.
#[test]
fn a_registrants_kind_is_read_and_only_a_machines_is_named() {
    let set = delegated_bundle::root_set(&delegated_bundle::owner(), &delegated_bundle::issuer());
    let (pinned, digest) = (set.verify().unwrap(), set.verify().unwrap().digest);
    let policy = AdmissionPolicy {
        min_approvals: 1,
        approver_may_not_be_submitter: true,
        ..AdmissionPolicy::permissive()
    };
    for (word, kind) in [
        (None, PrincipalKind::Human),
        (Some("service"), PrincipalKind::Service),
        (Some("runner"), PrincipalKind::Runner),
    ] {
        let mut r = Repo::registered(
            delegated_bundle::issuer(),
            "ci-1",
            None,
            word.map(Value::text),
        );
        // The registrant approves its own revision: refused only where the
        // registration is read as the same principal.
        let claim = r.approval_claim_of(&Principal::new(kind, "ci-1"));
        let decision = r.attest(APPROVAL, claim);
        let admission = r.attest(
            POLICY_EVAL,
            policy_eval_claim(policy_digest(&policy), &[], &Admission::Admit, None),
        );
        let b = r.bundle(digest, Some(admission), vec![decision], None);
        assert_eq!(admission_inputs(&b).unwrap().submitter_kind, kind);
        let v = verify(&b, &pinned, PLATFORM, Some(&policy));
        assert_eq!(v.divergence, None, "{word:?}");
        assert!(
            matches!(&v.admission, AdmissionCheck::Diverged { recorded, reproduced }
                if recorded == "admit" && reproduced == "refuse"),
            "{word:?}: {:?}",
            v.admission
        );
    }
    for word in [
        Value::text("human"),
        Value::text("agent"),
        Value::text("Runner"),
        Value::Int(1),
        Value::Null,
    ] {
        let r = Repo::registered(delegated_bundle::issuer(), "ci-1", None, Some(word.clone()));
        let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
        assert!(
            why.ends_with("registeredByKind is neither service nor runner"),
            "{word:?}: {why}"
        );
    }
    let via = delegated_bundle::via(&delegated_bundle::delegation("one"), None);
    let r = Repo::registered(
        delegated_bundle::issuer(),
        "sam",
        Some(&via),
        Some(Value::text("runner")),
    );
    let why = first_divergence(&r.bundle(digest, None, vec![], None), &set);
    assert!(why.ends_with("registeredByKind stands beside via"), "{why}");
}
