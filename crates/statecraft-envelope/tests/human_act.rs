//! Statecraft-cli spec 121 section 3.6 rule 4: the host's check of a relayed
//! act's issuer-signed human-act record, by platform draft 009 section 3.10
//! steps 1, 2 and 4, against records assembled here from this crate's own
//! constructors and a pinned V2 root set. Every seed is a conspicuously
//! public, test-only value.

use std::collections::BTreeMap;

use statecraft_envelope::admission::Assurance;
use statecraft_envelope::attestation::{
    Attestation, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::HUMAN_ACT;
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::entry::{EntryHash, UnsignedEntry};
use statecraft_envelope::fact::FactEnvelope;
use statecraft_envelope::hash::{Cid, Codec, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::human_act::{Act, Record, Refusal, check};
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2, VerifiedRootSet,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_envelope::value::Value;

const T0: u64 = 1_790_000_000_000;
const CELL: &str = "https://cell.example";

fn signer(label: &str) -> Signer {
    Signer::from_seed(blake3::hash(label.as_bytes()).as_bytes())
}

fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

/// A pinned set enrolling `issuer` in the platform scope, authorized by
/// `owner`.
fn pinned(owner: &Signer, issuer: &Signer) -> VerifiedRootSet {
    let fact = identity_created_fact(&issuer.public(), at(0));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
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

/// The act bytes of a `kind` act deciding `decision`, issued at `T0 + 100`.
fn act_bytes(kind: &str, decision: Value) -> Vec<u8> {
    let subject = Value::map()
        .with("repository", Value::text("11".repeat(32)))
        .unwrap()
        .with("halt_head", Value::text("none"))
        .unwrap();
    let act = Value::map()
        .with("v", Value::int(1).unwrap())
        .unwrap()
        .with("kind", Value::text(kind))
        .unwrap()
        .with("cell", Value::text(CELL))
        .unwrap()
        .with("tenant", Value::text("t-1"))
        .unwrap()
        .with(
            "actor",
            Value::map()
                .with("sub", Value::text("s-1"))
                .unwrap()
                .with("principal", Value::text("p-1"))
                .unwrap()
                .with("operator", Value::text("rae@example.test"))
                .unwrap(),
        )
        .unwrap()
        .with("subject", subject)
        .unwrap()
        .with("decision", decision)
        .unwrap()
        .with("note", Value::text("too far"))
        .unwrap()
        .with("issued_at", Value::int((T0 + 100) as i64).unwrap())
        .unwrap()
        .with("not_after", Value::int((T0 + 120_100) as i64).unwrap())
        .unwrap();
    encode(&act)
}

fn halt() -> Value {
    Value::map()
        .with("value", Value::text("halt"))
        .unwrap()
        .with("scope", Value::text("dispatch"))
        .unwrap()
}

/// The record `issuer` writes for `act_id` with `assurance`, verified at
/// `T0 + verified`.
fn record(issuer: &Signer, act_id: Hash, assurance: &str, verified: u64) -> Record {
    record_with(issuer, act_id, assurance, T0 + verified, Vec::new())
}

/// The record `issuer` writes for `act_id` with `assurance`, verified at
/// `verified_at`, its claim also carrying `members`.
fn record_with(
    issuer: &Signer,
    act_id: Hash,
    assurance: &str,
    verified_at: u64,
    members: Vec<(&str, Value)>,
) -> Record {
    let mut objects = BTreeMap::new();
    let mut claim = Value::map()
        .with(
            "act",
            Value::Link(Cid {
                codec: Codec::Raw,
                hash: act_id,
            }),
        )
        .unwrap()
        .with("assurance", Value::text(assurance))
        .unwrap()
        .with("verified_at", Value::int(verified_at as i64).unwrap())
        .unwrap();
    for (k, v) in members {
        claim = claim.with(k, v).unwrap();
    }
    objects.insert(cid_of(&claim).to_string_key(), encode(&claim));
    let a: Attestation = UnsignedAttestation {
        subject: act_id,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(200),
        extra: BTreeMap::new(),
    }
    .issue(issuer)
    .unwrap();
    objects.insert(a.object_cid().to_string_key(), a.canonical_bytes());
    let mut body = BTreeMap::new();
    body.insert("attestation".into(), Value::Link(a.object_cid()));
    body.insert("subject".into(), Value::Bytes(act_id.0.to_vec()));
    body.insert("predicate".into(), Value::text(HUMAN_ACT));
    let fact = FactEnvelope::new("attestation.issued", 1, body);
    objects.insert(fact.cid().to_string_key(), fact.canonical_bytes());
    let entry = UnsignedEntry::new(
        vec![EntryHash(Hash::of(b"outside the slice"))],
        issuer.public().id(),
        at(201),
        fact.cid(),
        BTreeMap::new(),
    )
    .unwrap()
    .sign(issuer)
    .unwrap();
    Record {
        attestation: a.id().0,
        entry: entry.canonical_bytes(),
        objects,
    }
}

struct Case {
    set: VerifiedRootSet,
    issuer: Signer,
    act: Act,
}

fn case(kind: &str, decision: Value) -> Case {
    let issuer = signer("issuer");
    let set = pinned(&signer("owner"), &issuer);
    let act = Act::parse(&act_bytes(kind, decision)).unwrap();
    Case { set, issuer, act }
}

fn invalid(r: Result<statecraft_envelope::human_act::Checked, Refusal>) -> String {
    match r {
        Err(Refusal::Invalid(why)) => why,
        other => panic!("expected an invalid record, got {other:?}"),
    }
}

#[test]
fn an_act_reads_its_members_and_its_id_is_the_hash_of_its_bytes() {
    let bytes = act_bytes("repository.halt", halt());
    let act = Act::parse(&bytes).unwrap();
    assert_eq!(act.id, Hash::of(&bytes));
    assert_eq!(act.kind, "repository.halt");
    assert_eq!(act.cell, CELL);
    assert_eq!(act.operator, "rae@example.test");
    assert_eq!(act.decision_word(), Some("halt"));
    assert_eq!(act.decision_scope(), Some("dispatch"));
    assert_eq!(act.subject_text("halt_head"), Some("none"));
    assert_eq!(act.note.as_deref(), Some("too far"));
    assert_eq!(act.issued_at, T0 + 100);
}

#[test]
fn act_bytes_that_are_not_canonical_or_not_version_1_are_refused() {
    let mut bytes = act_bytes("review.hold", Value::text("hold"));
    bytes.push(0);
    assert!(Act::parse(&bytes).is_err());
    let v2 = encode(&Value::map().with("v", Value::int(2).unwrap()).unwrap());
    assert!(Act::parse(&v2).unwrap_err().contains("v is not 1"));
}

#[test]
fn a_session_record_for_a_withdrawing_act_checks() {
    let c = case("repository.halt", halt());
    let r = record(&c.issuer, c.act.id, "session", 150);
    let checked = check(&c.act, &r, &c.set).unwrap();
    assert_eq!(checked.assurance, Assurance::Session);
    assert_eq!(checked.verified_at, T0 + 150);
}

#[test]
fn an_idp_record_checks_and_its_assurance_is_reported() {
    let c = case("run.decide", Value::text("land"));
    let r = record(&c.issuer, c.act.id, "idp", 150);
    let checked = check(&c.act, &r, &c.set).unwrap();
    assert_eq!(checked.assurance, Assurance::Idp);
    assert_eq!(checked.credential, None);
}

#[test]
fn verified_at_is_judged_against_the_acts_window_never_a_clock() {
    let c = case("run.decide", Value::text("land"));
    // At either edge of the window: checked, whenever it is delivered.
    for verified in [100, 120_100] {
        let r = record(&c.issuer, c.act.id, "idp", verified);
        assert!(check(&c.act, &r, &c.set).is_ok(), "{verified}");
    }
    for verified in [99, 120_101] {
        let r = record(&c.issuer, c.act.id, "idp", verified);
        assert!(invalid(check(&c.act, &r, &c.set)).contains("outside"));
    }
}

/// The platform's pinned passkey vector (tests/passkey.rs): its act, and
/// the members of its case `name` as a `passkey` claim carries them.
fn passkey_case(name: &str) -> (Act, Vec<(&'static str, Value)>) {
    let v: serde_json::Value =
        serde_json::from_slice(include_bytes!("vectors/passkey-assertion-v1.json")).unwrap();
    let hex_at = |v: &serde_json::Value, k: &str| hex::decode(v[k].as_str().unwrap()).unwrap();
    let act = Act::parse(&hex_at(&v["act"], "act_bytes")).unwrap();
    let c = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap();
    let assertion = Value::map()
        .with("credential_id", Value::Bytes(hex_at(c, "credential_id")))
        .unwrap()
        .with(
            "authenticator_data",
            Value::Bytes(hex_at(c, "authenticator_data")),
        )
        .unwrap()
        .with(
            "client_data_json",
            Value::Bytes(hex_at(c, "client_data_json_hex")),
        )
        .unwrap()
        .with("signature", Value::Bytes(hex_at(c, "signature")))
        .unwrap();
    let credential = Value::map()
        .with("id", Value::Bytes(hex_at(c, "registered_credential_id")))
        .unwrap()
        .with("cose_key", Value::Bytes(hex_at(c, "cose_public")))
        .unwrap()
        .with("alg", Value::int(c["alg"].as_i64().unwrap()).unwrap())
        .unwrap()
        .with("source", Value::text("rauthy"))
        .unwrap()
        .with("read_at", Value::int(act.issued_at as i64).unwrap())
        .unwrap();
    (
        act,
        vec![("assertion", assertion), ("credential", credential)],
    )
}

#[test]
fn a_passkey_record_verifies_its_assertion_under_the_key_it_carries() {
    let issuer = signer("issuer");
    let set = pinned(&signer("owner"), &issuer);
    for name in ["es256-ok", "eddsa-ok", "rs256-ok", "ps256-ok"] {
        let (act, members) = passkey_case(name);
        let r = record_with(
            &issuer,
            act.id,
            "passkey",
            act.issued_at + 50,
            members.clone(),
        );
        let checked = check(&act, &r, &set).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(checked.assurance, Assurance::Passkey);
        // The credential whose assertion verified, for the ratification
        // record of spec 130 section 3.3.
        let carried = members.iter().find(|(k, _)| *k == "credential").unwrap();
        let Some(Value::Bytes(id)) = carried.1.as_map().unwrap().get("id") else {
            panic!("{name}: no credential id");
        };
        assert_eq!(checked.credential.as_ref(), Some(id), "{name}");
    }
}

#[test]
fn a_passkey_record_whose_assertion_fails_is_invalid_and_names_its_step() {
    let issuer = signer("issuer");
    let set = pinned(&signer("owner"), &issuer);
    for (name, word) in [
        ("client-data-wrong-origin", "client-data-mismatch"),
        ("rp-mismatch", "rp-mismatch"),
        ("user-not-verified-up-only", "user-not-verified"),
        ("credential-unknown-other-id", "credential-unknown"),
        ("algorithm-unsupported-es384", "algorithm-unsupported"),
        ("signature-invalid-flipped-byte", "signature-invalid"),
        ("cose-duplicate-key", "signature-invalid"),
    ] {
        let (act, members) = passkey_case(name);
        let r = record_with(&issuer, act.id, "passkey", act.issued_at + 50, members);
        let refused = check(&act, &r, &set).expect_err(name);
        assert_eq!(refused.step().map(|r| r.word()), Some(word), "{name}");
        assert_eq!(refused.word(), "signature-invalid", "{name}");
    }
    // A passkey claim without its assertion is not a record that verifies.
    let c = case("call.allow", Value::text("allow-once"));
    let bare = record(&c.issuer, c.act.id, "passkey", 150);
    assert!(invalid(check(&c.act, &bare, &c.set)).contains("passkey members"));
    // Step 4 still holds after a good assertion.
    let (act, members) = passkey_case("es256-ok");
    let late = record_with(&issuer, act.id, "passkey", act.not_after + 1, members);
    assert!(invalid(check(&act, &late, &set)).contains("outside"));
}

#[test]
fn a_record_signed_by_a_key_the_pinned_set_does_not_hold_is_invalid() {
    let c = case("run.decide", Value::text("land"));
    let r = record(&signer("someone else"), c.act.id, "idp", 150);
    assert!(invalid(check(&c.act, &r, &c.set)).contains("unknown"));
}

#[test]
fn a_record_about_another_act_is_invalid() {
    let c = case("run.decide", Value::text("land"));
    let other = Act::parse(&act_bytes("review.hold", Value::text("hold"))).unwrap();
    let r = record(&c.issuer, other.id, "idp", 150);
    assert!(invalid(check(&c.act, &r, &c.set)).contains("another act"));
}

#[test]
fn a_tampered_entry_attestation_or_object_is_invalid() {
    let c = case("run.decide", Value::text("land"));
    let good = record(&c.issuer, c.act.id, "idp", 150);

    let mut entry = good.clone();
    let last = entry.entry.len() - 1;
    entry.entry[last] ^= 1;
    assert!(matches!(
        check(&c.act, &entry, &c.set),
        Err(Refusal::Invalid(_))
    ));

    let mut named = good.clone();
    named.attestation = Hash::of(b"another attestation");
    assert!(invalid(check(&c.act, &named, &c.set)).contains("another attestation"));

    let mut object = good.clone();
    let key = object.objects.keys().next().unwrap().clone();
    object.objects.get_mut(&key).unwrap().push(0);
    assert!(invalid(check(&c.act, &object, &c.set)).contains("does not hash"));

    let mut missing = good;
    let claim_key = missing
        .objects
        .iter()
        .find(|(_, v)| {
            statecraft_envelope::cbor::decode(v)
                .ok()
                .and_then(|v| v.as_map().map(|m| m.contains_key("verified_at")))
                .unwrap_or(false)
        })
        .map(|(k, _)| k.clone())
        .unwrap();
    missing.objects.remove(&claim_key);
    assert!(invalid(check(&c.act, &missing, &c.set)).contains("no claim"));
}

/// The platform's pinned vector of a `run.decide` act, copied byte for byte
/// from statecrafting/statecraft `main` at
/// `3c5c3630c4ebce8a174846697485b66bfc606c47`,
/// `crates/statecraft-trust/tests/vectors/run-decide-v1.json`: its act
/// decodes, and its id and challenge are the ones it states.
#[test]
fn the_shared_run_decide_vector_is_the_platforms_and_its_act_reads() {
    use sha2::{Digest, Sha256};
    const VECTOR: &[u8] = include_bytes!("vectors/run-decide-v1.json");
    const VECTOR_SHA256: &str = "2b0db28f3ef4c0b7d2543d2e030ee0ae900b239ea74e0d5b90aeef318c29a60a";
    assert_eq!(hex::encode(Sha256::digest(VECTOR)), VECTOR_SHA256);
    let v: serde_json::Value = serde_json::from_slice(VECTOR).unwrap();
    let stated = |key: &str| v["act"][key].as_str().unwrap();
    let bytes = hex::decode(stated("act_bytes")).unwrap();
    let act = Act::parse(&bytes).unwrap();
    assert_eq!(act.decision_word(), Some("land"));
    assert_eq!(Hash::of(&bytes).to_hex(), stated("act_id"));
    let challenge = statecraft_envelope::passkey::challenge(&bytes);
    assert_eq!(hex::encode(challenge), stated("challenge"));
}
