//! Spec 038 section 3.6: the offline decision-bundle reader, against bundles
//! assembled here from this crate's own constructors and a pinned V2 root
//! set. Every seed is a conspicuously public, test-only value.

use std::collections::BTreeMap;

use statecraft_envelope::admission::{
    AdmissionInput, Prescreen, PrescreenVerdict, ai_prescreen_claim, evaluate, policy_eval_claim,
};
use statecraft_envelope::attestation::{
    Attestation, AttestationId, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    AI_PRESCREEN, APPROVAL, AdmissionCheck, DecisionBundle, EVIDENCE_VERDICT, HUMAN_ACT,
    NamedPrescreen, POLICY_EVAL, admission_inputs, policy_digest, verify,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::{Admission, AdmissionPolicy};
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

fn signer(label: &str) -> Signer {
    Signer::from_seed(blake3::hash(label.as_bytes()).as_bytes())
}

const T0: u64 = 1_790_000_000_000;
const SCOPE: &str = "platform";

fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

/// A pinned set enrolling `issuer` in `scope`, authorized by `owner`.
fn pinned(owner: &Signer, issuer: &Signer, scope: &str) -> VerifiedRootSet {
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
    .verify()
    .unwrap()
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
            extra: BTreeMap::new(),
        }
        .issue(&self.issuer)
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
        &s.bundle(set.digest, None, vec![]),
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
