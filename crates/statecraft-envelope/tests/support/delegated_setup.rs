//! A bundle with one delegated decision (specs 170, 184, 216 and 219), made
//! from this crate's own constructors. The envelope's own tests read it too,
//! for what an admission is once such a decision counts. Every seed is a
//! conspicuously public, test-only value.

#![allow(dead_code)]

use std::collections::BTreeMap;

use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use statecraft_envelope::admission::policy_eval_claim;
use statecraft_envelope::attestation::{
    APPROVAL, ARTIFACT, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    DELEGATION_VERIFIED, DecisionBundle, HOST_KEY_ENROLLED, HOST_KEY_REVOKED, HUMAN_ACT,
    HostKeyFacts, policy_digest,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::{Admission, AdmissionPolicy, DecisionKind, RefusalCode};
use statecraft_envelope::entry::Entry;
use statecraft_envelope::fact::{EraseReason, FactEnvelope, Tombstone, TombstoneScope};
use statecraft_envelope::hash::{Cid, Codec, Hash, sha256_hex};
use statecraft_envelope::host::{
    HostAuthorization, HostDomain, HostEnrolment, HostPayload, HostSignatureLine, RootSetV3,
};
use statecraft_envelope::issuer::VerifiedRootSet;
use statecraft_envelope::passkey;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Submitter, Via, with_registration_via};

use super::delegated_bundle::{
    HOST, Platform, Repo, at, granted_by, issuer, owner, revoked, root_set, signer, via,
};

pub const CELL: &str = "https://cell.example.test";
pub fn map(members: Vec<(&str, Value)>) -> Value {
    members
        .into_iter()
        .fold(Value::map(), |m, (k, v)| m.with(k, v).unwrap())
}

pub fn raw(bytes: &[u8]) -> Cid {
    Cid {
        codec: Codec::Raw,
        hash: Hash::of(bytes),
    }
}

fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bits: Vec<u8> = bytes
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1))
        .collect();
    bits.chunks(6)
        .map(|c| (0..6).fold(0, |n, i| n << 1 | c.get(i).copied().unwrap_or(0)))
        .map(|n| char::from(A[usize::from(n)]))
        .collect()
}

/// A passkey's assertion over `act`, and the credential it verifies under.
pub fn passkey_members(act: &[u8]) -> Vec<(&'static str, Value)> {
    let key = Ed25519KeyPair::from_seed_unchecked(&Hash::of(b"TEST-ONLY passkey").0).unwrap();
    let mut cose = vec![0xa4, 0x01, 0x01, 0x03, 0x27, 0x20, 0x06, 0x21, 0x58, 0x20];
    cose.extend_from_slice(key.public_key().as_ref());
    let client = json!({
        "type": "webauthn.get", "origin": CELL, "challenge": b64url(&passkey::challenge(act)),
    })
    .to_string()
    .into_bytes();
    let mut data = Sha256::digest(passkey::rp_id(CELL)).to_vec();
    data.extend_from_slice(&[0x05, 0, 0, 0, 0]);
    let mut signed = data.clone();
    signed.extend_from_slice(&Sha256::digest(&client));
    let id = Value::Bytes(b"credential".to_vec());
    vec![
        (
            "assertion",
            map(vec![
                ("credential_id", id.clone()),
                ("authenticator_data", Value::Bytes(data)),
                ("client_data_json", Value::Bytes(client)),
                (
                    "signature",
                    Value::Bytes(key.sign(&signed).as_ref().to_vec()),
                ),
            ]),
        ),
        (
            "credential",
            map(vec![("id", id), ("cose_key", Value::Bytes(cose))]),
        ),
    ]
}

/// The claim of an artifact whose kept bytes are `bytes`.
pub fn artifact(evidence: &str, bytes: &[u8]) -> Value {
    let reference = map(vec![
        ("evidence_type", Value::text(evidence)),
        ("construction", Value::text("file-bytes-sha256")),
        ("digest", Value::text(hex::encode(Sha256::digest(bytes)))),
        ("bytes", Value::Int(bytes.len() as i64)),
        (
            "native",
            map(vec![("cid", Value::text(raw(bytes).to_string_key()))]),
        ),
    ]);
    map(vec![
        ("reference", reference),
        ("submitted_by", Value::text("sam")),
        ("producer", Value::text("statecraft-cli")),
        ("producer_claims", Value::map()),
    ])
}

/// The act by which a tenant's owner enrols a host key, and its record.
pub struct Enrolling {
    pub kind: &'static str,
    pub tenant: &'static str,
    pub host: &'static str,
    /// The label of the host's key.
    pub key: &'static str,
    pub start: u64,
    pub end: u64,
    pub assurance: &'static str,
}

/// That record, whole: its attestation, the fact that issued it, and its parts
/// in the order object, claim, attestation, fact.
pub struct Enrolment {
    pub attestation: Hash,
    pub issued: FactEnvelope,
    pub parts: Vec<(Cid, Vec<u8>)>,
}

impl Enrolling {
    pub fn record(&self) -> Enrolment {
        let act = encode(&map(vec![
            ("v", Value::Int(1)),
            ("kind", Value::text(self.kind)),
            ("cell", Value::text(CELL)),
            ("tenant", Value::text(self.tenant)),
            (
                "actor",
                map(vec![
                    ("sub", Value::text("s-1")),
                    ("operator", Value::text("rae@example.test")),
                ]),
            ),
            (
                "subject",
                map(vec![
                    ("tenant", Value::text(self.tenant)),
                    ("host", Value::text(self.host)),
                    ("public_key", public(self.key)),
                    ("not_before", at(self.start).to_value()),
                    ("not_after", at(self.end).to_value()),
                ]),
            ),
            ("decision", Value::text("enrol")),
            ("issued_at", Value::Int(at(0).physical as i64)),
            ("not_after", Value::Int(at(100).physical as i64)),
        ]));
        let mut claim = vec![
            ("act", Value::Link(raw(&act))),
            ("assurance", Value::text(self.assurance)),
            ("verified_at", Value::Int(at(1).physical as i64)),
        ];
        if self.assurance == "passkey" {
            claim.extend(passkey_members(&act));
        }
        let claim = map(claim);
        let a = UnsignedAttestation {
            subject: raw(&act).hash,
            predicate: PredicateType::new(HUMAN_ACT).unwrap(),
            issuer: Principal::new(PrincipalKind::Service, "platform"),
            claim: cid_of(&claim),
            at: at(2),
            extra: BTreeMap::new(),
        }
        .issue(&issuer())
        .unwrap();
        let issued = fact(
            "attestation.issued",
            vec![
                ("attestation", Value::Link(a.object_cid())),
                ("subject", Value::Bytes(raw(&act).hash.0.to_vec())),
                ("predicate", Value::text(HUMAN_ACT)),
            ],
        );
        Enrolment {
            attestation: a.id().0,
            parts: vec![
                (raw(&act), act),
                (cid_of(&claim), encode(&claim)),
                (a.object_cid(), a.canonical_bytes()),
                (issued.cid(), issued.canonical_bytes()),
            ],
            issued,
        }
    }
}

pub fn public(label: &str) -> Value {
    Value::text(hex::encode(signer(label).public().0))
}

pub fn fact(kind: &str, members: Vec<(&str, Value)>) -> FactEnvelope {
    let body = members.into_iter().map(|(k, v)| (k.into(), v)).collect();
    FactEnvelope::new(kind, 1, body)
}

/// The fact that `key` of `host` is enrolled from `start` to `end`.
pub fn enrolled(e: &Enrolling, act: &Hash) -> FactEnvelope {
    fact(
        HOST_KEY_ENROLLED,
        vec![
            ("tenantId", Value::text(e.tenant)),
            ("hostId", Value::text(e.host)),
            ("publicKey", public(e.key)),
            ("keyId", key_id(e.key)),
            ("notBefore", at(e.start).to_value()),
            ("notAfter", at(e.end).to_value()),
            ("act", Value::text(act.to_hex())),
        ],
    )
}

pub fn host_key_revoked(key: &str, host: &str, tenant: &str, since: u64) -> FactEnvelope {
    fact(
        HOST_KEY_REVOKED,
        vec![
            ("tenantId", Value::text(tenant)),
            ("hostId", Value::text(host)),
            ("keyId", key_id(key)),
            ("since", at(since).to_value()),
            ("act", Value::text(Hash::of(b"revoking act").to_hex())),
        ],
    )
}

fn key_id(label: &str) -> Value {
    Value::text(signer(label).public().id().0.to_hex())
}

/// The member that proves the host keys of the run `p`.
pub fn host_keys(p: &Platform, facts: &[FactEnvelope], act: Enrolment) -> HostKeyFacts {
    HostKeyFacts {
        entries: p.entries.iter().map(Entry::canonical_bytes).collect(),
        facts: facts
            .iter()
            .map(|f| (f.cid().to_string_key(), f.canonical_bytes()))
            .collect(),
        acts: act
            .parts
            .into_iter()
            .map(|(cid, bytes)| (cid.to_string_key(), bytes))
            .collect(),
    }
}

/// The authoring host's key, enrolled by an act for the tenant of the bundle.
/// The entry that records it stands at `at_ms`, and that of its revocation at
/// `revoked`.
fn by_act(at_ms: u64, revoked: Option<u64>) -> HostKeyFacts {
    let e = Enrolling {
        kind: "host.key-enrol",
        tenant: TENANT,
        host: AUTHOR,
        key: AUTHOR,
        start: 0,
        end: 60_000,
        assurance: "passkey",
    };
    let act = e.record();
    let mut p = Platform::new(issuer());
    p.append_at(&act.issued, 3);
    let mut facts = vec![enrolled(&e, &act.attestation)];
    p.append_at(&facts[0], at_ms);
    if let Some(ms) = revoked {
        facts.push(host_key_revoked(AUTHOR, AUTHOR, TENANT, 50_000));
        p.append_at(&facts[1], ms);
    }
    host_keys(&p, &facts, act)
}

/// A version 3 policy that counts delegated decisions and asks for one
/// approval.
fn policy() -> AdmissionPolicy {
    serde_json::from_value(json!({
        "policy_version": 3,
        "require_integrity": true,
        "require_signature": false,
        "require_issuer_trust": false,
        "require_claim": false,
        "min_approvals": 1,
        "approver_may_not_be_submitter": true,
        "count_delegated_decisions": true,
    }))
    .unwrap()
}

const DELEGATE: &str = "bot-1";
/// The tenant that owns the repository.
pub const TENANT: &str = "tenant-1";
pub const TREE: &str = "7ee07ee07ee07ee07ee07ee07ee07ee07ee07ee0";
/// The host that ran the authoring attempt, and two others that are enrolled too.
pub const AUTHOR: &str = HOST;
pub const OTHER: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";
pub const THIRD: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d31";

/// One line of a run's record, and the host whose key signs it.
#[derive(Clone)]
pub struct Line {
    pub attempt: u32,
    pub subject: &'static str,
    pub second: u32,
    pub detail: Json,
    pub signed: Option<&'static str>,
    /// Another host that signed it, by a line after the first.
    pub also: Option<&'static str>,
    /// The tree of the revision it was submitted for.
    pub submitted: String,
    /// What the cell's claim of it holds of its payload.
    pub claimed: Option<Json>,
}

impl Line {
    pub fn new(subject: &'static str, second: u32, detail: Json) -> Line {
        Line {
            attempt: 1,
            subject,
            second,
            detail,
            signed: Some(AUTHOR),
            also: None,
            submitted: TREE.into(),
            claimed: None,
        }
    }

    /// The same record, of the run's second attempt.
    pub fn second(mut self) -> Line {
        self.attempt = 2;
        self
    }

    /// The same record by another host.
    pub fn by(mut self, host: Option<&'static str>) -> Line {
        self.signed = host;
        self
    }

    /// The same record, signed by two hosts, in this order.
    pub fn by_both(mut self, first: &'static str, then: &'static str) -> Line {
        (self.signed, self.also) = (Some(first), Some(then));
        self
    }

    /// The same record, whose claim holds these members of its payload.
    pub fn claiming(mut self, members: &[&str]) -> Line {
        let all = self.payload();
        let held = members.iter().map(|m| (m.to_string(), all[*m].clone()));
        self.claimed = Some(Json::Object(held.collect()));
        self
    }

    pub fn digest(&self) -> String {
        sha256_hex(&serde_json::to_vec(&self.payload()).unwrap())
    }

    /// What the cell recorded of it: the record and the revision it is for.
    pub fn claim(&self) -> Value {
        let mut claim = artifact("statecraft-cli/run-record", &self.bytes());
        let Value::Map(m) = &mut claim else {
            unreachable!()
        };
        let Some(Value::Map(reference)) = m.get_mut("reference") else {
            unreachable!()
        };
        let tree = map(vec![
            ("format", Value::text("sha1")),
            ("oid", Value::text(&self.submitted)),
        ]);
        reference.insert("subject".into(), map(vec![("tree", tree)]));
        if let Some(payload) = &self.claimed {
            let document = json!({"payload": payload});
            let claims = map(vec![
                ("format", Value::text("json")),
                ("document", Value::from_json(&document).unwrap()),
            ]);
            m.insert("producer_claims".into(), claims);
        }
        claim
    }

    fn payload(&self) -> Json {
        json!({
            "kind": "evidence", "run_id": "run-7", "attempt": self.attempt,
            "subject": self.subject, "detail": self.detail,
        })
    }

    pub fn bytes(&self) -> Vec<u8> {
        let at = format!("2026-09-21T14:13:{}Z", self.second);
        json!({"id": "x", "timestamp": at, "payload": self.payload()})
            .to_string()
            .into_bytes()
    }
}

/// The records of a run that was accepted and judged in another session.
pub fn judged_run() -> Vec<Line> {
    let acceptance = accepted(1, 21, TREE);
    let named = acceptance.digest();
    vec![
        session(20, "writer"),
        acceptance,
        verdict(22, "no-findings", "judge", &named),
    ]
}

pub fn session(second: u32, name: &str) -> Line {
    let detail = json!({"adapter": "a", "model": "m", "session": name});
    Line::new("attempt-session", second, detail)
}

pub fn accepted(id: u32, second: u32, tree: &str) -> Line {
    let detail = json!({
        "id": format!("acceptance-{id:06}"), "word": "accepted",
        "candidate": "c0ffee", "tree": tree,
    });
    Line::new("acceptance", second, detail)
}

pub fn verdict(second: u32, word: &str, session: &str, acceptance: &str) -> Line {
    let detail = json!({
        "verdict": word, "candidate": "c0ffee", "acceptance": acceptance,
        "reviewJudge": {"adapter": "a", "model": "m", "session": session},
    });
    Line::new("review-verdict", second, detail)
}

/// The owner's root set, which also enrols the hosts' keys.
/// Every host enrolled by the root set, but for the authoring one where an act
/// enrols its key.
fn pinned(author: bool) -> VerifiedRootSet {
    hosts(author).verify().unwrap()
}

pub fn hosts(author: bool) -> RootSetV3 {
    let owner = owner();
    let enrolled = |host: &str| {
        let payload = HostPayload::Enrolment(HostEnrolment {
            host_id: host.into(),
            public_key: signer(host).public(),
            not_before: at(0),
            not_after: Some(at(60_000)),
        });
        HostAuthorization {
            root_key_id: owner.public().id(),
            signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
            payload,
        }
    };
    RootSetV3 {
        base: root_set(&owner, &issuer()),
        host_enrolments: if author {
            vec![enrolled(AUTHOR), enrolled(OTHER), enrolled(THIRD)]
        } else {
            vec![enrolled(OTHER), enrolled(THIRD)]
        },
        host_revocations: vec![],
        commit_key_enrolments: None,
        commit_key_revocations: None,
    }
}

/// What is erased of the bundle's artifacts.
#[derive(Clone, Copy, PartialEq)]
pub enum Erased {
    Nothing,
    /// A record's bytes.
    Record,
    /// The claim that said of an artifact what it was.
    Kind,
}

/// One bundle with one delegated approval.
#[derive(Clone)]
pub struct Setup {
    /// Whether the registration names a `base`, and a `tree`.
    pub base: bool,
    pub tree: bool,
    /// The tenant and the delegate the grant's act names.
    pub tenant: &'static str,
    pub grants: &'static str,
    /// One byte of the grant act's assertion is changed.
    pub forged: bool,
    /// When the grant ends, after the fixture's start.
    pub ends: u64,
    pub revoked: bool,
    /// What confirmed the decision's act, and the chain the act names.
    pub confirmed: &'static str,
    pub chain: Option<&'static str>,
    /// Whether the cell recorded that it verified the chain.
    pub recorded: bool,
    /// The host's records of the authoring run.
    pub records: Vec<Line>,
    pub erased: Erased,
    pub critical: bool,
    /// The run and attempt that decides, where it is not one of its own.
    pub decides: Option<(&'static str, &'static str)>,
    /// The records that came in after the admission.
    pub later: Vec<Line>,
    /// The places in `records` whose bytes were erased before the next record
    /// came in, and after the admission.
    pub gone: Vec<usize>,
    pub gone_later: Vec<usize>,
    /// The grant was revoked after the admission.
    pub revoked_later: bool,
    /// The times of the entries that enrol the authoring host's key by an act
    /// and revoke it, where the root set does not enrol it.
    pub by_act: Option<(u64, Option<u64>)>,
    /// The cell recorded that it refused for want of an approval.
    pub refused: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            base: true,
            tree: true,
            tenant: TENANT,
            grants: DELEGATE,
            forged: false,
            ends: 86_400_000,
            revoked: false,
            confirmed: "delegate",
            chain: None,
            recorded: true,
            records: Vec::new(),
            erased: Erased::Nothing,
            critical: false,
            decides: None,
            later: Vec::new(),
            gone: Vec::new(),
            gone_later: Vec::new(),
            revoked_later: false,
            by_act: None,
            refused: false,
        }
    }
}

/// The act by which `who` grants a delegation, its record and its fact.
fn grant(p: &mut Platform, who: &str, s: &Setup) -> String {
    let act = encode(&map(vec![
        ("v", Value::Int(1)),
        ("kind", Value::text("delegation.grant")),
        ("cell", Value::text(CELL)),
        ("tenant", Value::text(s.tenant)),
        (
            "actor",
            map(vec![
                ("sub", Value::text(who)),
                ("operator", Value::text("sam@example.test")),
            ]),
        ),
        (
            "subject",
            map(vec![(
                "delegate",
                map(vec![
                    ("sub", Value::text(s.grants)),
                    (
                        "key",
                        Value::text(hex::encode(signer("bot key").public().0)),
                    ),
                ]),
            )]),
        ),
        ("decision", Value::text("grant")),
        ("issued_at", Value::Int(at(0).physical as i64)),
        ("not_after", Value::Int(at(100).physical as i64)),
    ]));
    let mut members = vec![
        ("act", Value::Link(raw(&act))),
        ("assurance", Value::text("passkey")),
        ("verified_at", Value::Int(at(1).physical as i64)),
    ];
    // An assertion over other bytes confirms nothing.
    members.extend(passkey_members(if s.forged {
        b"another act"
    } else {
        &act
    }));
    let claim = map(members);
    let a = UnsignedAttestation {
        subject: raw(&act).hash,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(1),
        extra: BTreeMap::new(),
    }
    .issue(&p.issuer)
    .unwrap();
    let issued = FactEnvelope::new(
        "attestation.issued",
        1,
        BTreeMap::from([("attestation".into(), Value::Link(a.object_cid()))]),
    );
    let id = raw(&act).hash.to_hex();
    for (cid, bytes) in [
        (raw(&act), act),
        (cid_of(&claim), encode(&claim)),
        (a.object_cid(), a.canonical_bytes()),
        (issued.cid(), issued.canonical_bytes()),
    ] {
        p.carry_act(cid, bytes);
    }
    p.append(&issued, false);
    let mut fact = granted_by(&id, who, &a.id().0);
    fact.body
        .insert("notAfter".into(), Value::Int(at(s.ends).physical as i64));
    p.append(&fact, true);
    if s.revoked {
        p.append(&revoked(&id, who, "the key was lost"), true);
    }
    id
}

/// `kim` registers a revision under `delegation`, their own.
fn registered(s: &Setup, delegation: &str) -> Repo {
    let mut r = Repo::new(issuer(), "kim", None);
    let object = |oid: &str| {
        map(vec![
            ("format", Value::text("sha1")),
            ("oid", Value::text(oid)),
        ])
    };
    let or_null = |named: bool, oid: &str| if named { object(oid) } else { Value::Null };
    let body = BTreeMap::from([
        ("repository".into(), Value::text("11".repeat(32))),
        ("commit".into(), object("c0ffee")),
        ("tree".into(), or_null(s.tree, TREE)),
        ("base".into(), or_null(s.base, "ba5e")),
        ("registeredBy".into(), Value::text("kim")),
    ]);
    let fact = with_registration_via(
        FactEnvelope::new("revision.registered", 1, body),
        &via(delegation, None),
    )
    .unwrap();
    r.revision = Hash::of(&fact.canonical_bytes());
    r.entries = Vec::<Entry>::new();
    r.objects = BTreeMap::new();
    r.append(&fact);
    r
}

/// The delegate's `review.decide` act and its attestation.
fn act(r: &mut Repo, s: &Setup, means: &Via) -> Value {
    let act = encode(&map(vec![
        ("v", Value::Int(1)),
        ("kind", Value::text("review.decide")),
        ("actor", map(vec![("sub", Value::text(DELEGATE))])),
        (
            "role",
            map(vec![
                ("role", Value::text("delegate")),
                ("over", Value::text("delegation")),
                ("id", Value::text(&means.delegation)),
                ("chain", Value::text(s.chain.unwrap_or(&means.chain))),
            ]),
        ),
        (
            "subject",
            map(vec![("submission", Value::text(r.revision.to_hex()))]),
        ),
        ("decision", Value::text("approve")),
    ]));
    let cid = raw(&act);
    r.put(cid, act);
    let record = map(vec![
        ("act", Value::Link(cid)),
        ("assurance", Value::text(s.confirmed)),
    ]);
    let attestation = r.attest_about(cid.hash, HUMAN_ACT, record);
    map(vec![
        ("act", Value::text(cid.hash.to_hex())),
        ("attestation", Value::text(attestation.to_hex())),
    ])
}

/// A bundle, what it is read under, and its one decision.
pub struct Built {
    pub bundle: DecisionBundle,
    pub pinned: VerifiedRootSet,
    pub policy: AdmissionPolicy,
    pub decision: Hash,
}

/// The cell takes a record, its signature line first.
/// The line by which `host` signs a record's `bytes`.
pub fn host_line(host: &str, bytes: &[u8]) -> Vec<u8> {
    numbered_line(host, bytes, "0")
}

/// The same, with another hash of the record: another line of one host.
fn numbered_line(host: &str, bytes: &[u8], digit: &str) -> Vec<u8> {
    let hash = format!("sha256:{}", digit.repeat(64));
    HostSignatureLine::sign(
        &signer(host),
        HostDomain::RunRecord,
        host,
        bytes,
        Some(&hash),
    )
    .unwrap()
    .to_bytes()
}

fn put(r: &mut Repo, kept: &mut BTreeMap<String, Vec<u8>>, line: &Line) {
    let bytes = line.bytes();
    let hosts = [(line.signed, "0"), (line.also, "1")];
    for (host, digit) in hosts.into_iter().filter_map(|(h, d)| Some((h?, d))) {
        let signature = numbered_line(host, &bytes, digit);
        r.attest(
            ARTIFACT,
            artifact("statecraft-cli/host-signature", &signature),
        );
        kept.insert(raw(&signature).to_string_key(), signature);
    }
    r.attest(ARTIFACT, line.claim());
    kept.insert(raw(&bytes).to_string_key(), bytes);
}

/// The cell erases the bytes of a record it took.
fn erase(
    r: &mut Repo,
    kept: &mut BTreeMap<String, Vec<u8>>,
    tombstones: &mut Vec<Vec<u8>>,
    line: &Line,
) {
    let target = raw(&line.bytes());
    kept.remove(&target.to_string_key());
    let erasure = Tombstone {
        target,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    };
    tombstones.push(erasure.to_fact().canonical_bytes());
    r.append(&erasure.to_fact());
}

/// The bundle `s` describes, and a recorded admission at its end but for what
/// came later.
pub fn built(s: &Setup) -> Built {
    let pinned = pinned(s.by_act.is_none());
    let mut policy = policy();
    if s.critical {
        policy.critical_decision_kinds = vec![DecisionKind::ReviewDecide];
    }
    let mut p = Platform::new(issuer());
    let own = grant(&mut p, "kim", &Setup::default());
    let id = grant(&mut p, "sam", s);
    let mut r = registered(s, &own);
    let mut means = via(&id, None);
    let (run, attempt) = s.decides.unwrap_or(("run-9", "1"));
    means.execution.run = run.into();
    means.execution.attempt = attempt.into();
    let named = act(&mut r, s, &means);
    let claim = r
        .approval_claim_of(&Principal::new(PrincipalKind::Runner, DELEGATE))
        .with("extra", map(vec![("act", named)]))
        .unwrap()
        .with("via", means.to_value())
        .unwrap();
    let decision = r.attest(APPROVAL, claim);
    if s.recorded {
        let root = map(vec![
            ("act", Value::text(&id)),
            ("credential", Value::Bytes(b"credential".to_vec())),
        ]);
        let verified = map(vec![
            ("decision", Value::text(decision.to_hex())),
            ("chain", Value::text(&means.chain)),
            ("depth", Value::Int(1)),
            ("root", root),
        ]);
        r.attest_about(decision, DELEGATION_VERIFIED, verified);
    }
    let mut kept = BTreeMap::new();
    let mut tombstones = Vec::new();
    for (i, line) in s.records.iter().enumerate() {
        put(&mut r, &mut kept, line);
        if s.gone.contains(&i) {
            erase(&mut r, &mut kept, &mut tombstones, line);
        }
    }
    if s.erased != Erased::Nothing {
        // An artifact beside the run's own, of which something is erased.
        let bytes = b"once a record".to_vec();
        let claim = artifact("statecraft-cli/run-record", &bytes);
        r.attest(ARTIFACT, claim.clone());
        let target = match s.erased {
            Erased::Record => raw(&bytes),
            _ => cid_of(&claim),
        };
        if s.erased == Erased::Kind {
            r.objects.remove(&target.to_string_key());
            kept.insert(raw(&bytes).to_string_key(), bytes);
        }
        let erasure = Tombstone {
            target,
            reason: EraseReason::Erasure,
            scope: TombstoneScope::Object,
        };
        tombstones.push(erasure.to_fact().canonical_bytes());
        r.append(&erasure.to_fact());
    }
    let submitter = Submitter::new(
        Principal::new(PrincipalKind::Human, "kim"),
        Some(via(&own, None)),
    )
    .unwrap();
    let answer = if s.refused {
        Admission::refuse(vec![RefusalCode::ApprovalsInsufficient {
            have: 0,
            need: 1,
        }])
    } else {
        Admission::Admit
    };
    let admission = r.attest(
        "statecraft/policy-eval/v1",
        policy_eval_claim(policy_digest(&policy), &[], &answer, Some(&submitter)),
    );
    for line in &s.later {
        put(&mut r, &mut kept, line);
    }
    for i in &s.gone_later {
        erase(&mut r, &mut kept, &mut tombstones, &s.records[*i]);
    }
    if s.revoked_later {
        let fact = revoked(&id, "sam", "the key was lost");
        p.append_at(&fact, 5_000);
        p.facts
            .insert(fact.cid().to_string_key(), fact.canonical_bytes());
    }
    let mut b = r.bundle(
        pinned.digest,
        Some(admission),
        vec![decision],
        Some(p.delegations()),
    );
    b.artifacts = Some(kept);
    b.tombstones = tombstones;
    b.host_keys = s.by_act.map(|(at, revoked)| by_act(at, revoked));
    Built {
        bundle: b,
        pinned,
        policy,
        decision,
    }
}
