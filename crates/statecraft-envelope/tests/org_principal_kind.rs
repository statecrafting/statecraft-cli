//! Spec 152 R-1: `org` is historical, like `agent`: the wire word decodes,
//! encodes back to the same bytes and verifies as before, and no signing or
//! encoding path of this crate mints a principal of that kind. The other
//! kinds stay as spec 151 leaves them.

use std::collections::BTreeMap;

use statecraft_envelope::Error;
use statecraft_envelope::attestation::{
    APPROVAL, Attestation, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
    refuse_historical_principal,
};
use statecraft_envelope::cbor::cid_of;
use statecraft_envelope::entry::UnsignedEntry;
use statecraft_envelope::hash::Hash;
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::sign::{DOMAIN_ATTESTATION, Signer};
use statecraft_envelope::value::Value;
use statecraft_envelope::via::Submitter;

fn signer() -> Signer {
    Signer::from_seed(&[11u8; 32])
}

fn org() -> Principal {
    Principal::new(PrincipalKind::Org, "acme")
}

fn unsigned(issuer: Principal, extra: BTreeMap<String, Value>) -> UnsignedAttestation {
    UnsignedAttestation {
        subject: Hash::of(b"revision"),
        predicate: PredicateType::new(APPROVAL).unwrap(),
        issuer,
        claim: cid_of(&Value::map()),
        at: Hlc::new(5, 0),
        extra,
    }
}

fn historical_org(e: Error) {
    match e {
        Error::Validation(m) => assert!(
            m.contains("historical kind \"org\""),
            "the error names the historical kind: {m}"
        ),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn the_org_wire_word_decodes_and_encodes_back() {
    let v = Value::map()
        .with("kind", Value::text("org"))
        .unwrap()
        .with("id", Value::text("acme"))
        .unwrap();
    let p = Principal::from_value(&v).unwrap();
    assert_eq!(p.kind, PrincipalKind::Org);
    assert_eq!(PrincipalKind::Org.as_str(), "org");
    assert_eq!(p.to_value(), v);
}

#[test]
fn org_and_agent_are_historical_and_the_record_kinds_are_not() {
    assert!(PrincipalKind::Org.is_historical());
    assert!(PrincipalKind::Agent.is_historical());
    for kind in [
        PrincipalKind::Human,
        PrincipalKind::Service,
        PrincipalKind::Runner,
    ] {
        assert!(!kind.is_historical(), "{kind:?} is live");
        Principal::new(kind, "p").refuse_historical().unwrap();
    }
}

#[test]
fn an_org_issuer_is_never_minted() {
    historical_org(
        unsigned(org(), BTreeMap::new())
            .issue(&signer())
            .unwrap_err(),
    );
}

#[test]
fn an_org_principal_in_extra_is_never_minted() {
    let mut extra = BTreeMap::new();
    extra.insert("onBehalf".into(), Value::Array(vec![org().to_value()]));
    let e = unsigned(Principal::new(PrincipalKind::Service, "issuer"), extra)
        .issue(&signer())
        .unwrap_err();
    historical_org(e);
}

#[test]
fn an_entry_naming_an_org_is_never_signed() {
    let s = signer();
    let mut extra = BTreeMap::new();
    extra.insert("author".into(), org().to_value());
    let e = UnsignedEntry::new(
        vec![],
        s.public().id(),
        Hlc::new(1, 0),
        cid_of(&Value::map()),
        extra,
    )
    .unwrap()
    .sign(&s)
    .unwrap_err();
    historical_org(e);
}

#[test]
fn an_org_submitter_is_never_minted() {
    historical_org(Submitter::new(org(), None).unwrap_err());
    let decoded = Value::map().with("principal", org().to_value()).unwrap();
    historical_org(Submitter::from_value(&decoded).unwrap_err());
}

#[test]
fn the_scan_finds_an_org_principal_at_any_depth_and_only_that_shape() {
    let nested = Value::map()
        .with(
            "a",
            Value::Array(vec![Value::map().with("b", org().to_value()).unwrap()]),
        )
        .unwrap();
    historical_org(refuse_historical_principal(&nested).unwrap_err());
    // A body that says `kind: "org"` among other members is not a principal.
    let other = Value::map()
        .with("kind", Value::text("org"))
        .unwrap()
        .with("display", Value::text("Acme"))
        .unwrap()
        .with("id", Value::text("o"))
        .unwrap();
    refuse_historical_principal(&other).unwrap();
}

/// A record that already names an org decodes, digests and verifies as
/// before, byte for byte: the refusal is on minting, never on reading.
#[test]
fn a_record_already_naming_an_org_reads_and_verifies() {
    let s = signer();
    let mut a = unsigned(
        Principal::new(PrincipalKind::Human, "dana"),
        BTreeMap::new(),
    )
    .issue(&s)
    .unwrap();
    // The bytes an earlier writer produced: the same construction, an org issuer.
    a.body.issuer = org();
    a.sig = s.sign(DOMAIN_ATTESTATION, &a.unsigned_bytes());
    let bytes = a.canonical_bytes();
    let back = Attestation::decode(&bytes).unwrap();
    assert_eq!(back.body.issuer.kind, PrincipalKind::Org);
    assert_eq!(back.id(), a.id());
    assert_eq!(back.canonical_bytes(), bytes);
    back.verify_signature(&s.public()).unwrap();
}
