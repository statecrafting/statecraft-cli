//! Spec 153's fixtures: a decision bundle whose records carry `via`, with the
//! `delegation.*` facts of the `platform` scope and their run of entries, all
//! signed under a test issuer a pinned V2 root set enrols. The envelope suite
//! (`decision_bundle.rs`) reads them through the reader, and the CLI suite
//! (`hosted.rs`) through `hosted decision`. Every seed is a conspicuously
//! public, test-only value.

#![allow(dead_code)]

use std::collections::BTreeMap;

use statecraft_envelope::attestation::{
    ARTIFACT, Attestation, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{DecisionBundle, DelegationFacts, HUMAN_ACT};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::delegation::{DELEGATION_GRANTED, DELEGATION_REVOKED};
use statecraft_envelope::entry::{Entry, EntryHash, UnsignedEntry};
use statecraft_envelope::fact::FactEnvelope;
use statecraft_envelope::hash::{Cid, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Claimed, Execution, Via, with_artifact_via, with_registration_via};

/// The scope the test issuer is enrolled in, and the one the delegation facts
/// live in.
pub const PLATFORM: &str = "platform";
/// The host a delegated registration names.
pub const HOST: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const T0: u64 = 1_790_000_000_000;

pub fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

pub fn signer(label: &str) -> Signer {
    Signer::from_seed(&Hash::of(label.as_bytes()).0)
}

pub fn owner() -> Signer {
    signer("statecraft TEST-ONLY spec 153 owner root: public, never production")
}

pub fn issuer() -> Signer {
    signer("statecraft TEST-ONLY spec 153 platform issuer: public, never production")
}

/// A V2 root set enrolling `issuer` in the `platform` scope, authorized by
/// `owner`.
pub fn root_set(owner: &Signer, issuer: &Signer) -> RootSetV2 {
    let fact = identity_created_fact(&issuer.public(), at(0));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: PLATFORM.into(),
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

/// A delegation id as the platform writes one: the grant act's id in hex.
pub fn delegation(label: &str) -> String {
    Hash::of(format!("TEST-ONLY delegation.grant act {label}").as_bytes()).to_hex()
}

/// The `via` of a submission made under `delegation`.
pub fn via(delegation: &str, branch: Option<&str>) -> Via {
    Via {
        delegation: delegation.into(),
        chain: Hash::of(b"TEST-ONLY presented chain").to_hex(),
        execution: Execution {
            repository: "acme/widgets".into(),
            spec: "042-widgets".into(),
            run: "run-7".into(),
            attempt: "1".into(),
            branch_prefix: "agent/042/r1".into(),
            host: HOST.into(),
            host_key: Hash::of(b"TEST-ONLY host key").to_hex(),
        },
        branch: branch.map(str::to_string),
        claimed: Claimed {
            provider: "openai".into(),
            account: "acct-2".into(),
            model: Some("gpt-test".into()),
        },
    }
}

/// A `delegation.granted` fact for `id`, granted by `sub`.
pub fn granted(id: &str, sub: &str) -> FactEnvelope {
    granted_by(id, sub, &Hash::of(b"TEST-ONLY grant attestation"))
}

/// The same, its `actRef` naming `attestation` beside the act `id` is.
pub fn granted_by(id: &str, sub: &str, attestation: &Hash) -> FactEnvelope {
    let act_ref = Value::map()
        .with("act", Value::text(id))
        .unwrap()
        .with("attestation", Value::text(attestation.to_hex()))
        .unwrap();
    let reach = Value::map()
        .with("repository", Value::text("acme/widgets"))
        .unwrap()
        .with("specs", Value::Array(vec![Value::text("042-widgets")]))
        .unwrap();
    let mut body = BTreeMap::new();
    body.insert("id".into(), Value::text(id));
    body.insert("tenantId".into(), Value::text("tenant-1"));
    body.insert("sub".into(), Value::text(sub));
    body.insert("role".into(), Value::text("submitter"));
    body.insert("repositories".into(), Value::Array(vec![reach]));
    body.insert(
        "operations".into(),
        Value::Array(vec![
            Value::text("evidence.submit"),
            Value::text("repository.revision.register"),
        ]),
    );
    body.insert("notAfter".into(), Value::Int((T0 + 86_400_000) as i64));
    body.insert("actRef".into(), act_ref);
    FactEnvelope::new(DELEGATION_GRANTED, 1, body)
}

/// A `delegation.revoked` fact for `id`.
pub fn revoked(id: &str, by: &str, reason: &str) -> FactEnvelope {
    let mut body = BTreeMap::new();
    body.insert("id".into(), Value::text(id));
    body.insert(
        "by".into(),
        Principal::new(PrincipalKind::Human, by).to_value(),
    );
    body.insert("reason".into(), Value::text(reason));
    FactEnvelope::new(DELEGATION_REVOKED, 1, body)
}

/// A `statecraft/artifact/v1` claim submitted by `actor`, with `via` when given.
pub fn artifact_claim(actor: &Principal, via: Option<&Via>) -> Value {
    let claim = Value::map()
        .with("reference", Value::text("receipt"))
        .unwrap()
        .with("submitted_by", actor.to_value())
        .unwrap()
        .with("producer", Value::text("statecraft-cli"))
        .unwrap()
        .with("producer_claims", Value::map())
        .unwrap();
    match via {
        Some(v) => with_artifact_via(claim, v).unwrap(),
        None => claim,
    }
}

pub fn sign_entry(issuer: &Signer, parents: Vec<EntryHash>, hlc: Hlc, payload: Cid) -> Entry {
    UnsignedEntry::new(parents, issuer.public().id(), hlc, payload, BTreeMap::new())
        .unwrap()
        .sign(issuer)
        .unwrap()
}

/// A repository scope written by the platform issuer, from its revision's
/// `revision.registered` fact.
pub struct Repo {
    pub issuer: Signer,
    pub entries: Vec<Entry>,
    pub objects: BTreeMap<String, Vec<u8>>,
    pub revision: Hash,
}

impl Repo {
    /// Registered by `by`, under `via` when given.
    pub fn new(issuer: Signer, by: &str, via: Option<&Via>) -> Repo {
        Repo::registered(issuer, by, via, None)
    }

    /// The same, its fact naming `kind` as `registeredByKind` when given.
    pub fn registered(issuer: Signer, by: &str, via: Option<&Via>, kind: Option<Value>) -> Repo {
        let mut body = BTreeMap::new();
        body.insert("repository".into(), Value::text("11".repeat(32)));
        body.insert("commit".into(), Value::text("c0ffee"));
        body.insert("tree".into(), Value::Null);
        body.insert("base".into(), Value::Null);
        body.insert("registeredBy".into(), Value::text(by));
        if let Some(kind) = kind {
            body.insert("registeredByKind".into(), kind);
        }
        let mut fact = FactEnvelope::new("revision.registered", 1, body);
        if let Some(v) = via {
            fact = with_registration_via(fact, v).unwrap();
        }
        let mut r = Repo {
            issuer,
            entries: Vec::new(),
            objects: BTreeMap::new(),
            revision: Hash::of(&fact.canonical_bytes()),
        };
        r.append(&fact);
        r
    }

    pub fn put(&mut self, cid: Cid, bytes: Vec<u8>) {
        self.objects.insert(cid.to_string_key(), bytes);
    }

    pub fn append(&mut self, fact: &FactEnvelope) {
        self.put(fact.cid(), fact.canonical_bytes());
        // The first entry's parent lies outside the slice: a fixed stand-in.
        let parent = match self.entries.last() {
            Some(e) => e.hash(),
            None => EntryHash(Hash::of(b"outside the slice")),
        };
        let n = self.entries.len() as u64;
        let entry = sign_entry(&self.issuer, vec![parent], at(10 + n), fact.cid());
        self.entries.push(entry);
    }

    /// Issue an attestation about the revision and record it in the scope.
    pub fn attest(&mut self, predicate: &str, claim: Value) -> Hash {
        self.attest_about(self.revision, predicate, claim)
    }

    /// Issue an attestation about `subject` and record it in the scope.
    pub fn attest_about(&mut self, subject: Hash, predicate: &str, claim: Value) -> Hash {
        let claim_cid = cid_of(&claim);
        self.put(claim_cid, encode(&claim));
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
        a.id().0
    }

    /// An approval claim by `reviewer`, without a human act.
    pub fn approval_claim(&self, reviewer: &str) -> Value {
        self.approval_claim_of(&Principal::new(PrincipalKind::Human, reviewer))
    }

    /// The same by a reviewer of any kind.
    pub fn approval_claim_of(&self, reviewer: &Principal) -> Value {
        Value::map()
            .with("reviewer", reviewer.to_value())
            .unwrap()
            .with("revision", Value::text(self.revision.to_hex()))
            .unwrap()
            .with("basis", Value::Array(vec![]))
            .unwrap()
            .with("issuedBy", Value::text("platform"))
            .unwrap()
    }

    /// A passkey `review.decide` approval by `reviewer` bound to this
    /// registration, recorded as its `statecraft/human-act/v1` attestation,
    /// and the approval claim naming it, as the platform writes them.
    pub fn passkey_approval(&mut self, reviewer: &str) -> Value {
        let subject = Value::map()
            .with("repository", Value::text("11".repeat(32)))
            .unwrap()
            .with("revision", Value::text(self.revision.to_hex()))
            .unwrap()
            .with("basis", Value::Array(vec![]))
            .unwrap()
            .with("submission", Value::text(self.revision.to_hex()))
            .unwrap();
        let act = Value::map()
            .with("v", Value::Int(1))
            .unwrap()
            .with("kind", Value::text("review.decide"))
            .unwrap()
            .with(
                "actor",
                Value::map().with("sub", Value::text(reviewer)).unwrap(),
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
        self.put(raw, act_bytes);
        let record = Value::map()
            .with("act", Value::Link(raw))
            .unwrap()
            .with("assurance", Value::text("passkey"))
            .unwrap();
        let attestation = self.attest_about(act_id, HUMAN_ACT, record);
        let named = Value::map()
            .with("act", Value::text(act_id.to_hex()))
            .unwrap()
            .with("attestation", Value::text(attestation.to_hex()))
            .unwrap();
        self.approval_claim(reviewer)
            .with("extra", Value::map().with("act", named).unwrap())
            .unwrap()
    }

    /// Evidence submitted by `actor`, under `via` when given.
    pub fn evidence(&mut self, actor: &Principal, via: Option<&Via>) -> Hash {
        self.attest(ARTIFACT, artifact_claim(actor, via))
    }

    pub fn bundle(
        &self,
        root_set: Hash,
        admission: Option<Hash>,
        decisions: Vec<Hash>,
        delegations: Option<DelegationFacts>,
    ) -> DecisionBundle {
        DecisionBundle {
            revision: self.revision,
            entries: self.entries.iter().map(Entry::canonical_bytes).collect(),
            objects: self.objects.clone(),
            tombstones: vec![],
            root_set,
            admission,
            decisions,
            delegations,
            policies: BTreeMap::new(),
            artifacts: None,
            host_keys: None,
        }
    }
}

/// The `platform` scope as the platform issuer writes it: its first entry
/// commits to the issuer's identity, and each later one to a fact.
pub struct Platform {
    pub issuer: Signer,
    pub entries: Vec<Entry>,
    pub facts: BTreeMap<String, Vec<u8>>,
    acts: BTreeMap<String, Vec<u8>>,
}

impl Platform {
    pub fn new(issuer: Signer) -> Platform {
        let identity = identity_created_fact(&issuer.public(), at(0));
        let first = sign_entry(&issuer, vec![], at(1), identity.cid());
        Platform {
            issuer,
            entries: vec![first],
            facts: BTreeMap::new(),
            acts: BTreeMap::new(),
        }
    }

    /// Append `fact`, and carry its bytes when `carry`.
    pub fn append(&mut self, fact: &FactEnvelope, carry: bool) {
        let parent = self.entries.last().unwrap().hash();
        let n = self.entries.len() as u64;
        let entry = sign_entry(&self.issuer, vec![parent], at(1 + n), fact.cid());
        self.entries.push(entry);
        if carry {
            self.facts
                .insert(fact.cid().to_string_key(), fact.canonical_bytes());
        }
    }

    /// Append `fact` at `ms`, which is after the last entry.
    pub fn append_at(&mut self, fact: &FactEnvelope, ms: u64) {
        let parent = self.entries.last().unwrap().hash();
        let entry = sign_entry(&self.issuer, vec![parent], at(ms), fact.cid());
        self.entries.push(entry);
    }

    pub fn delegations(&self) -> DelegationFacts {
        DelegationFacts {
            entries: self.entries.iter().map(Entry::canonical_bytes).collect(),
            facts: self.facts.clone(),
            acts: (!self.acts.is_empty()).then(|| self.acts.clone()),
        }
    }

    /// Carry an object of a grant's own act.
    pub fn carry_act(&mut self, cid: Cid, bytes: Vec<u8>) {
        self.acts.insert(cid.to_string_key(), bytes);
    }

    /// `sub`'s passkey act granting a delegation to `delegate`, its
    /// attestation and the two facts it writes, all carried. The answer is the
    /// delegation's id, which is the act's.
    pub fn grant(&mut self, sub: &str, delegate: &str) -> String {
        let named = |k: &str, v: &str| Value::map().with(k, Value::text(v)).unwrap();
        let act = named("kind", "delegation.grant")
            .with("actor", named("sub", sub))
            .unwrap()
            .with(
                "subject",
                Value::map()
                    .with("delegate", named("sub", delegate))
                    .unwrap(),
            )
            .unwrap();
        let act = encode(&act);
        let raw = Cid {
            codec: statecraft_envelope::hash::Codec::Raw,
            hash: Hash::of(&act),
        };
        let claim = Value::map()
            .with("act", Value::Link(raw))
            .unwrap()
            .with("assurance", Value::text("passkey"))
            .unwrap();
        let a = UnsignedAttestation {
            subject: raw.hash,
            predicate: PredicateType::new(HUMAN_ACT).unwrap(),
            issuer: Principal::new(PrincipalKind::Service, "platform"),
            claim: cid_of(&claim),
            at: at(1),
            extra: BTreeMap::new(),
        }
        .issue(&self.issuer)
        .unwrap();
        let mut body = BTreeMap::new();
        body.insert("attestation".into(), Value::Link(a.object_cid()));
        let issued = FactEnvelope::new("attestation.issued", 1, body);
        for (cid, bytes) in [
            (raw, act),
            (cid_of(&claim), encode(&claim)),
            (a.object_cid(), a.canonical_bytes()),
            (issued.cid(), issued.canonical_bytes()),
        ] {
            self.acts.insert(cid.to_string_key(), bytes);
        }
        self.append(&issued, false);
        let id = raw.hash.to_hex();
        self.append(&granted_by(&id, sub, &a.id().0), true);
        id
    }
}

/// The bundle as the cell sends it, with its extra word.
pub fn to_json(b: &DecisionBundle) -> serde_json::Value {
    let mut j = serde_json::json!({
        "revision": b.revision, "entries": b.entries, "objects": b.objects,
        "tombstones": b.tombstones, "root_set": b.root_set, "admission": b.admission,
        "decisions": b.decisions,
        "admissionWord": if b.admission.is_some() { "recorded" } else { "none" },
    });
    if let Some(d) = &b.delegations {
        j["delegations"] = serde_json::json!({"entries": d.entries, "facts": d.facts});
    }
    j
}

/// The whole delegated fixture: `sam` registers and submits evidence via
/// one delegation, which `sam` granted and then revoked, and nothing is
/// decided. The platform scope also holds a fact the bundle does not carry.
pub struct Delegated {
    pub set: RootSetV2,
    pub repo: Repo,
    pub platform: Platform,
    pub via: Via,
    pub evidence: Hash,
}

impl Delegated {
    pub fn new() -> Delegated {
        let issuer = issuer();
        let set = root_set(&owner(), &issuer);
        let id = delegation("one");
        let via = via(&id, None);
        let mut repo = Repo::new(
            self::issuer(),
            "sam",
            Some(&self::via(&id, Some("agent/042/r1/x"))),
        );
        let evidence = repo.evidence(&Principal::new(PrincipalKind::Human, "sam"), Some(&via));
        let mut platform = Platform::new(issuer);
        // Another tenant's grant: in the run, its bytes never carried.
        platform.append(&granted(&delegation("unrelated"), "kim"), false);
        platform.append(&granted(&id, "sam"), true);
        platform.append(&revoked(&id, "sam", "the laptop was lost"), true);
        Delegated {
            set,
            repo,
            platform,
            via,
            evidence,
        }
    }

    pub fn bundle(&self) -> DecisionBundle {
        let digest = self.set.verify().unwrap().digest;
        self.repo
            .bundle(digest, None, vec![], Some(self.platform.delegations()))
    }
}
