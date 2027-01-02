//! Spec 204: host keys a tenant owner enrolled by an act. The platform's
//! vectors, and what they leave out, against bundles assembled here. Every seed
//! is a conspicuously public, test-only value.

use std::collections::BTreeMap;

use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::json;
use sha2::{Digest, Sha256};
use statecraft_envelope::admission::Assurance;
use statecraft_envelope::attestation::{
    ARTIFACT, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    AdmissionCheck, DecisionBundle, HOST_KEY_ENROLLED, HOST_KEY_REVOKED, HUMAN_ACT, HostAnchor,
    HostKeyFacts, HostReading, HostRecord, Verification, admission_inputs, verify, verify_with,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::{IssuerTrust, Signature};
use statecraft_envelope::entry::UnsignedEntry;
use statecraft_envelope::fact::{EraseReason, FactEnvelope, Tombstone, TombstoneScope};
use statecraft_envelope::hash::{Cid, Codec, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    HostAuthorization, HostDomain, HostEnrolment, HostPayload, HostSignatureLine, RootSetV3,
};
use statecraft_envelope::issuer::VerifiedRootSet;
use statecraft_envelope::passkey;
use statecraft_envelope::value::Value;

use super::delegated_bundle::{PLATFORM, Platform, Repo, at, issuer, owner, root_set, signer};
use super::{merge, policy_v3, vector_roots};

const VECTOR: &str = include_str!("../vectors/host-keys-bundles-v1.json");
const DIGEST: &str = "8cb604feb24129ba4459c9c3e7688e02aafab3d5bb621af230bddc6c34a65eb2";

const TENANT: &str = "acme";
const HOST: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const OTHER_HOST: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";
pub(super) const CELL: &str = "https://cell.example.test";
const HASH: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

pub(super) fn map(members: Vec<(&str, Value)>) -> Value {
    members
        .into_iter()
        .fold(Value::map(), |m, (k, v)| m.with(k, v).unwrap())
}

pub(super) fn raw(bytes: &[u8]) -> Cid {
    Cid {
        codec: Codec::Raw,
        hash: Hash::of(bytes),
    }
}

// ---------------------------------------------------------------- the vector

fn vector() -> serde_json::Value {
    assert_eq!(hex::encode(Sha256::digest(VECTOR)), DIGEST);
    let mut v: serde_json::Value = serde_json::from_str(VECTOR).unwrap();
    // What `vector_roots` enrols: the issuer whose identity opens the run.
    v["issuer_public_key"] = v["root_set"]["roots"][0]["public_key"].clone();
    v["valid"]["delegations"] = json!({"entries": v["valid"]["host_keys"]["entries"]});
    v
}

fn answer(r: &HostRecord) -> serde_json::Value {
    let anchor = r.anchor.as_ref().map(|a| match a {
        HostAnchor::RootSet(d) => json!({"root_set": d.to_hex()}),
        HostAnchor::TenantAct { fact, assurance } => {
            json!({"fact": fact.to_hex(), "assurance": assurance.as_str()})
        }
    });
    json!({
        "signature": r.signature, "issuer_trust": r.issuer_trust, "reason": r.reason,
        "anchor": anchor, "for_delegate": r.for_delegate,
    })
}

/// V-1: each whole case gives the reading it names, with section 3.1's one
/// difference of a reason, and each other case fails the bundle whole.
#[test]
fn the_platforms_cases_read_as_they_say() {
    let mut v = vector();
    let roots = vector_roots(&v);
    v["valid"].as_object_mut().unwrap().remove("delegations");
    let kept: BTreeMap<String, Vec<u8>> = v["kept"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, b)| (k.clone(), hex::decode(b.as_str().unwrap()).unwrap()))
        .collect();
    let reading = HostReading {
        tenant: v["tenant"].as_str(),
        kept: Some(&kept),
    };
    // One case has a delegated decision, which only this policy reads.
    let policy = policy_v3(true);
    let mut seen = (0, 0);
    for c in v["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut bundle = v["valid"].clone();
        merge(&mut bundle, &c["patch"]);
        let bundle = DecisionBundle::parse(&serde_json::to_vec(&bundle).unwrap()).unwrap();
        let read = verify_with(&bundle, &roots, PLATFORM, Some(&policy), reading);
        if c["expect"] == "agrees" {
            seen.0 += 1;
            assert_eq!(read.divergence, None, "{name}");
            let [r] = read.host_records.as_slice() else {
                panic!("{name}: {:?}", read.host_records);
            };
            let mut expected = c["reading"].clone();
            if expected["reason"] == "no-root-set" {
                expected["reason"] = json!("self-anchored");
            }
            assert_eq!(answer(r), expected, "{name}");
        } else {
            seen.1 += 1;
            let why = read.divergence.expect(name);
            assert!(why.contains("host_keys"), "{name}: {why}");
            assert!(read.host_records.is_empty(), "{name}");
        }
    }
    assert_eq!(seen, (10, 10));
}

// ------------------------------------------------------- bundles made here

/// One enrolment by act and the record its key signed.
#[derive(Clone)]
struct Setup {
    /// What the act states; the fact states the defaults.
    kind: &'static str,
    act_tenant: &'static str,
    act_host: &'static str,
    act_key: &'static str,
    act_end: i64,
    assurance: &'static str,
    /// The record's evidence type and own time.
    evidence: &'static str,
    timestamp: &'static str,
    /// The host each signature line names, and the key that signs it.
    lines: Vec<(&'static str, &'static str)>,
    /// `since` of a revocation, and the time of its entry.
    revoked: Option<(i64, i64)>,
}

const KEY: &str = "statecraft TEST-ONLY spec 204 host: public, never production";
const OTHER_KEY: &str = "statecraft TEST-ONLY spec 204 other host: public, never production";
const START: i64 = 5_000;
const END: i64 = 9_000;
/// A record's time inside the window.
const INSIDE: &str = "2026-09-21T14:13:27Z";

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            kind: "host.key-enrol",
            act_tenant: TENANT,
            act_host: HOST,
            act_key: KEY,
            act_end: END,
            assurance: "passkey",
            evidence: "statecraft-cli/run-record",
            timestamp: INSIDE,
            lines: vec![(HOST, KEY)],
            revoked: None,
        }
    }
}

struct Made {
    bundle: DecisionBundle,
    kept: BTreeMap<String, Vec<u8>>,
    /// The record's bytes.
    record: Cid,
    /// The act's parts, in the order object, claim, attestation, fact.
    parts: Vec<Cid>,
    enrolled: Cid,
}

fn time(ms: i64) -> Value {
    at(ms as u64).to_value()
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
pub(super) fn passkey_members(act: &[u8]) -> Vec<(&'static str, Value)> {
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

/// Append `fact` to the run at `ms`.
pub(super) fn append(p: &mut Platform, fact: &FactEnvelope, ms: i64) {
    let entry = UnsignedEntry::new(
        vec![p.entries.last().unwrap().hash()],
        p.issuer.public().id(),
        at(ms as u64),
        fact.cid(),
        BTreeMap::new(),
    )
    .unwrap()
    .sign(&p.issuer)
    .unwrap();
    p.entries.push(entry);
}

fn fact(kind: &str, members: Vec<(&str, Value)>) -> FactEnvelope {
    let body = members.into_iter().map(|(k, v)| (k.into(), v)).collect();
    FactEnvelope::new(kind, 1, body)
}

fn revocation(key: &str, tenant: &str, since: i64) -> FactEnvelope {
    fact(
        HOST_KEY_REVOKED,
        vec![
            ("tenantId", Value::text(tenant)),
            ("hostId", Value::text(HOST)),
            ("keyId", Value::text(signer(key).public().id().0.to_hex())),
            ("since", time(since)),
            ("act", Value::text(Hash::of(b"revoking act").to_hex())),
        ],
    )
}

/// The claim of an artifact whose kept bytes are `bytes`.
pub(super) fn artifact(evidence: &str, bytes: &[u8]) -> Value {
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

fn make(s: &Setup) -> Made {
    let public = |label: &str| Value::text(hex::encode(signer(label).public().0));
    let act = encode(&map(vec![
        ("v", Value::Int(1)),
        ("kind", Value::text(s.kind)),
        ("cell", Value::text(CELL)),
        ("tenant", Value::text(s.act_tenant)),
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
                ("tenant", Value::text(s.act_tenant)),
                ("host", Value::text(s.act_host)),
                ("public_key", public(s.act_key)),
                ("not_before", time(START)),
                ("not_after", time(s.act_end)),
            ]),
        ),
        ("decision", Value::text("enrol")),
        ("issued_at", Value::Int(at(0).physical as i64)),
        ("not_after", Value::Int(at(100).physical as i64)),
    ]));
    let mut claim = vec![
        ("act", Value::Link(raw(&act))),
        ("assurance", Value::text(s.assurance)),
        ("verified_at", Value::Int(at(1).physical as i64)),
    ];
    if s.assurance == "passkey" {
        claim.extend(passkey_members(&act));
    }
    let claim = map(claim);
    let mut platform = Platform::new(issuer());
    let a = UnsignedAttestation {
        subject: raw(&act).hash,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(2),
        extra: BTreeMap::new(),
    }
    .issue(&platform.issuer)
    .unwrap();
    let issued = fact(
        "attestation.issued",
        vec![
            ("attestation", Value::Link(a.object_cid())),
            ("subject", Value::Bytes(raw(&act).hash.0.to_vec())),
            ("predicate", Value::text(HUMAN_ACT)),
        ],
    );
    append(&mut platform, &issued, 3);
    let enrolled = fact(
        HOST_KEY_ENROLLED,
        vec![
            ("tenantId", Value::text(TENANT)),
            ("hostId", Value::text(HOST)),
            ("publicKey", public(KEY)),
            ("keyId", Value::text(signer(KEY).public().id().0.to_hex())),
            ("notBefore", time(START)),
            ("notAfter", time(END)),
            ("act", Value::text(a.id().0.to_hex())),
        ],
    );
    append(&mut platform, &enrolled, 4);
    let mut facts = vec![enrolled.clone()];
    if let Some((since, entry)) = s.revoked {
        let f = revocation(KEY, TENANT, since);
        append(&mut platform, &f, entry);
        facts.push(f);
    }
    let parts = vec![raw(&act), cid_of(&claim), a.object_cid(), issued.cid()];
    let bytes = [
        act,
        encode(&claim),
        a.canonical_bytes(),
        issued.canonical_bytes(),
    ];

    // The record and its lines, received from at(11) on.
    let record = json!({"id": "r-1", "timestamp": s.timestamp, "payload": {}})
        .to_string()
        .into_bytes();
    let mut kept = BTreeMap::new();
    let mut repo = Repo::new(issuer(), "sam", None);
    let mut keep = |evidence: &str, bytes: Vec<u8>| {
        repo.attest(ARTIFACT, artifact(evidence, &bytes));
        kept.insert(raw(&bytes).to_string_key(), bytes);
    };
    keep(s.evidence, record.clone());
    for (host, key) in &s.lines {
        let line = HostSignatureLine::sign(
            &signer(key),
            HostDomain::RunRecord,
            host,
            &record,
            Some(HASH),
        );
        keep("statecraft-cli/host-signature", line.unwrap().to_bytes());
    }
    let set = root_set(&owner(), &issuer()).verify().unwrap();
    let mut bundle = repo.bundle(set.digest, None, vec![], None);
    bundle.host_keys = Some(HostKeyFacts {
        entries: platform
            .entries
            .iter()
            .map(|e| e.canonical_bytes())
            .collect(),
        facts: facts
            .iter()
            .map(|f| (f.cid().to_string_key(), f.canonical_bytes()))
            .collect(),
        acts: parts.iter().map(Cid::to_string_key).zip(bytes).collect(),
    });
    Made {
        bundle,
        kept,
        record: raw(&record),
        parts,
        enrolled: enrolled.cid(),
    }
}

impl Made {
    fn read(&self, tenant: Option<&str>, pinned: &VerifiedRootSet) -> Verification {
        let reading = HostReading {
            tenant,
            kept: Some(&self.kept),
        };
        verify_with(&self.bundle, pinned, PLATFORM, None, reading)
    }

    /// Append `fact` to the member's run.
    fn record_fact(&mut self, fact: &FactEnvelope) {
        let member = self.bundle.host_keys.as_mut().unwrap();
        let mut p = Platform::new(issuer());
        p.entries = member
            .entries
            .iter()
            .map(|b| statecraft_envelope::entry::Entry::decode(b).unwrap())
            .collect();
        let ms = 20_000 + p.entries.len() as i64;
        append(&mut p, fact, ms);
        member.entries = p.entries.iter().map(|e| e.canonical_bytes()).collect();
    }

    fn why(&self) -> String {
        let read = self.read(Some(TENANT), &roots());
        assert!(read.host_records.is_empty());
        let why = read.divergence.expect("a divergence");
        // The admission dry-run refuses the same bundle, with nothing pinned.
        assert_eq!(admission_inputs(&self.bundle).unwrap_err(), why);
        why
    }
}

fn roots() -> VerifiedRootSet {
    root_set(&owner(), &issuer()).verify().unwrap()
}

type Answer = (IssuerTrust, Option<&'static str>, Option<&'static str>);

fn one(v: &Verification) -> &HostRecord {
    assert_eq!(v.divergence, None);
    let [r] = v.host_records.as_slice() else {
        panic!("{:?}", v.host_records);
    };
    r
}

/// The record's answer for the act's tenant, its signature passing.
fn judged(s: Setup) -> Answer {
    let v = make(&s).read(Some(TENANT), &roots());
    let r = one(&v);
    assert_eq!(r.signature, Signature::Pass);
    assert_eq!(r.anchor.is_some(), r.for_delegate.is_some());
    (r.issuer_trust, r.reason, r.for_delegate)
}

use IssuerTrust::{Fail, Pass, Unknown};
const NO_ACT: Answer = (Unknown, Some("self-anchored"), None);

#[test]
fn an_enrolment_counts_for_its_own_tenant_alone() {
    let m = make(&Setup::default());
    let v = m.read(Some(TENANT), &roots());
    let r = one(&v);
    assert_eq!((r.issuer_trust, r.reason), (Pass, None));
    assert_eq!(r.for_delegate, Some("counts"));
    assert_eq!(
        r.anchor,
        Some(HostAnchor::TenantAct {
            fact: m.enrolled.hash,
            assurance: Assurance::Passkey
        })
    );
    for tenant in [None, Some("other")] {
        let v = m.read(tenant, &roots());
        let r = one(&v);
        assert_eq!((r.issuer_trust, r.reason, r.for_delegate), NO_ACT);
        assert_eq!((r.signature, &r.anchor), (Signature::Pass, &None));
    }
}

#[test]
fn an_act_that_is_not_the_facts_enrols_nothing() {
    let d = Setup::default;
    for (what, s) in [
        (
            "host",
            Setup {
                act_host: OTHER_HOST,
                ..d()
            },
        ),
        (
            "key",
            Setup {
                act_key: OTHER_KEY,
                ..d()
            },
        ),
        (
            "window",
            Setup {
                act_end: END + 1,
                ..d()
            },
        ),
        (
            "tenant",
            Setup {
                act_tenant: "other",
                ..d()
            },
        ),
        (
            "kind",
            Setup {
                kind: "host.key-revoke",
                ..d()
            },
        ),
        (
            "assurance",
            Setup {
                assurance: "session",
                ..d()
            },
        ),
    ] {
        assert_eq!(judged(s), NO_ACT, "{what}");
    }
}

#[test]
fn a_record_is_judged_by_its_line_its_times_and_the_window() {
    let d = Setup::default;
    let timed = |timestamp| Setup { timestamp, ..d() };
    let both = |t, why| (t, Some(why), Some(why));
    for (what, s, expected) in [
        (
            "another host",
            Setup {
                lines: vec![(OTHER_HOST, KEY)],
                ..d()
            },
            both(Fail, "host-id-mismatch"),
        ),
        (
            "idp",
            Setup {
                assurance: "idp",
                ..d()
            },
            (Pass, None, Some("enrolment-not-by-passkey")),
        ),
        (
            "the first instant",
            timed("2026-09-21T14:13:25Z"),
            (Pass, None, Some("counts")),
        ),
        (
            "the last instant",
            timed("2026-09-21T14:13:29Z"),
            (Pass, None, Some("counts")),
        ),
        (
            "before",
            timed("2026-09-21T14:13:24.999Z"),
            both(Fail, "key-not-yet-effective"),
        ),
        (
            "after",
            timed("2026-09-21T14:13:29.001Z"),
            both(Fail, "key-expired"),
        ),
        (
            "no time",
            timed("yesterday"),
            both(Unknown, "evidence-time-unknown"),
        ),
        (
            "a receipt",
            Setup {
                evidence: "statecraft-cli/receipt",
                ..d()
            },
            both(Unknown, "evidence-time-unknown"),
        ),
        (
            "revoked later",
            Setup {
                revoked: Some((7_001, 8_000)),
                ..d()
            },
            (Pass, None, Some("key-revoked")),
        ),
        (
            "revoked from its time",
            Setup {
                revoked: Some((7_000, 8_000)),
                ..d()
            },
            (Fail, Some("key-revoked"), Some("key-revoked")),
        ),
        (
            "received at the revocation",
            Setup {
                revoked: Some((7_001, 11)),
                ..d()
            },
            (Fail, Some("received-after-revocation"), Some("key-revoked")),
        ),
        (
            "the best of three lines",
            Setup {
                lines: vec![(HOST, OTHER_KEY), (OTHER_HOST, KEY), (HOST, KEY)],
                ..d()
            },
            (Pass, None, Some("counts")),
        ),
        (
            "a refusal before an unknown key",
            Setup {
                lines: vec![(HOST, OTHER_KEY), (OTHER_HOST, KEY)],
                ..d()
            },
            both(Fail, "host-id-mismatch"),
        ),
    ] {
        assert_eq!(judged(s), expected, "{what}");
    }
}

#[test]
fn a_key_the_pinned_root_set_names_is_judged_by_it_alone() {
    let m = make(&Setup::default());
    let host = |label: &str, not_after| {
        let owner = owner();
        let payload = HostPayload::Enrolment(HostEnrolment {
            host_id: HOST.into(),
            public_key: signer(label).public(),
            not_before: at(0),
            not_after,
        });
        RootSetV3 {
            base: root_set(&owner, &issuer()),
            host_enrolments: vec![HostAuthorization {
                root_key_id: owner.public().id(),
                signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
                payload,
            }],
            host_revocations: vec![],
            commit_key_enrolments: None,
            commit_key_revocations: None,
        }
        .verify()
        .unwrap()
    };
    let judge = |set: &VerifiedRootSet| {
        let mut bundle = m.bundle.clone();
        bundle.root_set = set.digest;
        let reading = HostReading {
            tenant: Some(TENANT),
            kept: Some(&m.kept),
        };
        let v = verify_with(&bundle, set, PLATFORM, None, reading);
        one(&v).clone()
    };
    for (not_after, trust, reason) in [
        (None, Pass, None),
        // The act's window would let it pass.
        (Some(at(6_000)), Fail, Some("key-expired")),
    ] {
        let set = host(KEY, not_after);
        let r = judge(&set);
        assert_eq!((r.issuer_trust, r.reason), (trust, reason));
        assert_eq!(r.anchor, Some(HostAnchor::RootSet(set.digest)));
        assert_eq!(r.for_delegate, None);
    }
    // Another host's enrolment leaves the act's as it was.
    assert_eq!(judge(&host(OTHER_KEY, None)).for_delegate, Some("counts"));
    // Named as an owner root, it is no host's key and no act makes it one.
    let mut set = root_set(&owner(), &issuer());
    set.owner_roots
        .push(statecraft_envelope::issuer::OwnerRoot {
            public_key: signer(KEY).public(),
            ..set.owner_roots[0].clone()
        });
    let r = judge(&set.verify().unwrap());
    assert_eq!((r.issuer_trust, r.reason, r.for_delegate), NO_ACT);
}

#[test]
fn bytes_that_are_not_there_read_unknown() {
    let mut m = make(&Setup::default());
    let absent = |v: &Verification, reason| {
        let r = one(v);
        assert_eq!((r.signature, r.issuer_trust), (Signature::Unknown, Unknown));
        assert_eq!(
            (r.reason, &r.anchor, r.for_delegate),
            (Some(reason), &None, None)
        );
    };
    absent(
        &verify(&m.bundle, &roots(), PLATFORM, None),
        "bytes-not-carried",
    );
    // Bytes that are not the reference's are no bytes of the record.
    let right = m.kept.insert(m.record.to_string_key(), b"other".to_vec());
    absent(&m.read(Some(TENANT), &roots()), "bytes-not-carried");
    m.kept.insert(m.record.to_string_key(), right.unwrap());

    // Its line is not there, so whether it is signed is not known.
    let mut unsigned = make(&Setup::default());
    let record = unsigned.record.to_string_key();
    unsigned.kept.retain(|k, _| *k == record);
    absent(
        &unsigned.read(Some(TENANT), &roots()),
        "signature-not-carried",
    );

    // No line signs it.
    let s = make(&Setup {
        lines: vec![],
        ..Setup::default()
    });
    let v = s.read(Some(TENANT), &roots());
    assert_eq!(
        (one(&v).signature, one(&v).reason),
        (Signature::Unsigned, Some("unsigned"))
    );

    // Erased, whatever the caller kept.
    let t = Tombstone {
        target: m.record,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Object,
    }
    .to_fact();
    let last = statecraft_envelope::entry::Entry::decode(m.bundle.entries.last().unwrap()).unwrap();
    let entry = UnsignedEntry::new(
        vec![last.hash()],
        issuer().public().id(),
        Hlc::new(last.body.hlc.physical + 1, 0),
        t.cid(),
        BTreeMap::new(),
    )
    .unwrap()
    .sign(&issuer())
    .unwrap();
    m.bundle.entries.push(entry.canonical_bytes());
    m.bundle
        .objects
        .insert(t.cid().to_string_key(), t.canonical_bytes());
    m.bundle.tombstones.push(t.canonical_bytes());
    let v = m.read(Some(TENANT), &roots());
    absent(&v, "bytes-erased");
    assert!(v.tombstoned.is_empty(), "{:?}", v.tombstoned);
}

/// Section 3.2 where the platform's file has no case.
#[test]
fn a_member_that_is_not_whole_fails_the_bundle() {
    let with = |f: FactEnvelope, record: bool| {
        let mut m = make(&Setup::default());
        if record {
            m.record_fact(&f);
        }
        let facts = &mut m.bundle.host_keys.as_mut().unwrap().facts;
        facts.insert(f.cid().to_string_key(), f.canonical_bytes());
        m
    };
    for (m, says) in [
        (
            with(revocation(KEY, TENANT, 1), false),
            "is recorded by no entry of the run",
        ),
        (
            with(revocation(KEY, "other", 1), true),
            "names another tenant",
        ),
        (
            with(revocation(OTHER_KEY, TENANT, 1), true),
            "holds no enrolment of it",
        ),
        (
            with(fact("delegation.granted", vec![]), true),
            "not a host key's",
        ),
        (with(fact(HOST_KEY_REVOKED, vec![]), true), "is missing"),
    ] {
        let why = m.why();
        assert!(why.contains(says), "{why}");
    }
    let mut m = make(&Setup::default());
    m.bundle.host_keys.as_mut().unwrap().entries.clear();
    assert!(m.why().contains("is recorded by no entry of the run"));
}

/// An act's part is carried, or a carried tombstone of the run names it.
#[test]
fn an_erased_part_of_the_act_leaves_the_key_unknown() {
    let whole = make(&Setup::default());
    for (i, part) in whole.parts.iter().enumerate() {
        let t = Tombstone {
            target: *part,
            reason: EraseReason::Erasure,
            scope: TombstoneScope::Object,
        }
        .to_fact();
        let mut m = make(&Setup::default());
        m.record_fact(&t);
        let acts = |m: &mut Made| m.bundle.host_keys.as_mut().unwrap().acts.clone();
        let mut both = acts(&mut m);
        both.insert(t.cid().to_string_key(), t.canonical_bytes());
        m.bundle.host_keys.as_mut().unwrap().acts = both.clone();
        let why = m.why();
        assert!(
            why.contains("is carried and a tombstone names it"),
            "{i}: {why}"
        );

        both.remove(&part.to_string_key());
        m.bundle.host_keys.as_mut().unwrap().acts = both.clone();
        let v = m.read(Some(TENANT), &roots());
        let r = one(&v);
        assert_eq!((r.issuer_trust, r.reason, r.for_delegate), NO_ACT, "{i}");

        both.remove(&t.cid().to_string_key());
        m.bundle.host_keys.as_mut().unwrap().acts = both;
        let why = m.why();
        assert!(why.contains("is not carried"), "{i}: {why}");
    }
}

/// I-1: no judgement changes anything else the reader answers.
#[test]
fn a_judgement_changes_no_other_answer() {
    let m = make(&Setup {
        timestamp: "2026-09-21T14:13:59Z",
        ..Setup::default()
    });
    let read = m.read(Some(TENANT), &roots());
    assert_eq!(one(&read).issuer_trust, Fail);
    assert_eq!(read.admission, AdmissionCheck::None);
    let mut without = m.bundle.clone();
    without.host_keys = None;
    let mut plain = verify(&without, &roots(), PLATFORM, None);
    plain.host_records = read.host_records.clone();
    assert_eq!(plain, read);
}
