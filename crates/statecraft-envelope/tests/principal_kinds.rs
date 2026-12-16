//! Spec 151 R-1: the principal kinds. `runner` joins, every wire word
//! decodes, and `agent` is historical: read and verified as before, never
//! minted by a signing or encoding path of this crate.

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
    Signer::from_seed(&[7u8; 32])
}

fn unsigned(issuer: Principal, extra: BTreeMap<String, Value>) -> UnsignedAttestation {
    UnsignedAttestation {
        subject: Hash::of(b"revision"),
        predicate: PredicateType::new(APPROVAL).unwrap(),
        issuer,
        claim: cid_of(&Value::map()),
        at: Hlc::new(3, 0),
        extra,
    }
}

fn historical(e: Error) {
    match e {
        Error::Validation(m) => assert!(
            m.contains("historical kind \"agent\""),
            "the error names the historical kind: {m}"
        ),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn every_kind_decodes_from_its_wire_word_and_encodes_back() {
    for (word, kind) in [
        ("human", PrincipalKind::Human),
        ("agent", PrincipalKind::Agent),
        ("service", PrincipalKind::Service),
        ("org", PrincipalKind::Org),
        ("runner", PrincipalKind::Runner),
    ] {
        let v = Value::map()
            .with("kind", Value::text(word))
            .unwrap()
            .with("id", Value::text("p"))
            .unwrap();
        let p = Principal::from_value(&v).unwrap();
        assert_eq!(p.kind, kind);
        assert_eq!(kind.as_str(), word);
        assert_eq!(p.to_value(), v);
    }
}

#[test]
fn an_unknown_kind_is_still_refused() {
    let v = Value::map()
        .with("kind", Value::text("robot"))
        .unwrap()
        .with("id", Value::text("p"))
        .unwrap();
    assert!(Principal::from_value(&v).is_err());
}

#[test]
fn a_runner_issues_an_attestation() {
    let s = signer();
    let a = unsigned(Principal::new(PrincipalKind::Runner, "ci"), BTreeMap::new())
        .issue(&s)
        .unwrap();
    let back = Attestation::decode(&a.canonical_bytes()).unwrap();
    assert_eq!(back.body.issuer.kind, PrincipalKind::Runner);
    back.verify_signature(&s.public()).unwrap();
}

#[test]
fn an_agent_issuer_is_never_minted() {
    let e = unsigned(Principal::new(PrincipalKind::Agent, "bot"), BTreeMap::new())
        .issue(&signer())
        .unwrap_err();
    historical(e);
}

#[test]
fn an_agent_principal_in_extra_is_never_minted() {
    let mut extra = BTreeMap::new();
    extra.insert(
        "onBehalf".into(),
        Value::Array(vec![Principal::new(PrincipalKind::Agent, "bot").to_value()]),
    );
    let e = unsigned(Principal::new(PrincipalKind::Service, "issuer"), extra)
        .issue(&signer())
        .unwrap_err();
    historical(e);
}

#[test]
fn an_entry_naming_an_agent_is_never_signed() {
    let s = signer();
    let mut extra = BTreeMap::new();
    extra.insert(
        "author".into(),
        Principal::new(PrincipalKind::Agent, "bot").to_value(),
    );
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
    historical(e);
}

#[test]
fn an_agent_submitter_is_never_minted() {
    historical(Submitter::new(Principal::new(PrincipalKind::Agent, "bot"), None).unwrap_err());
    assert!(Submitter::new(Principal::new(PrincipalKind::Runner, "ci"), None).is_ok());
    // A decoded submitter cannot carry one either, so none is written back.
    let decoded = Value::map()
        .with(
            "principal",
            Principal::new(PrincipalKind::Agent, "bot").to_value(),
        )
        .unwrap();
    historical(Submitter::from_value(&decoded).unwrap_err());
}

#[test]
fn the_scan_finds_an_agent_principal_at_any_depth_and_only_that_shape() {
    let nested = Value::map()
        .with(
            "a",
            Value::Array(vec![
                Value::map()
                    .with("b", Principal::new(PrincipalKind::Agent, "bot").to_value())
                    .unwrap(),
            ]),
        )
        .unwrap();
    historical(refuse_historical_principal(&nested).unwrap_err());
    // An identity fact body says `kind: "agent"` among other members; it is
    // not a principal, so the scan leaves it alone.
    let identity = Value::map()
        .with("kind", Value::text("agent"))
        .unwrap()
        .with("display", Value::text("x"))
        .unwrap()
        .with("id", Value::text("i"))
        .unwrap();
    refuse_historical_principal(&identity).unwrap();
}

/// A record that already names an agent decodes, digests and verifies as
/// before: the refusal is on minting, never on reading.
#[test]
fn a_record_already_naming_an_agent_reads_and_verifies() {
    let s = signer();
    let mut a = unsigned(
        Principal::new(PrincipalKind::Human, "dana"),
        BTreeMap::new(),
    )
    .issue(&s)
    .unwrap();
    // The bytes an earlier writer produced: the same construction, an agent issuer.
    a.body.issuer = Principal::new(PrincipalKind::Agent, "bot");
    a.sig = s.sign(DOMAIN_ATTESTATION, &a.unsigned_bytes());
    let bytes = a.canonical_bytes();
    let back = Attestation::decode(&bytes).unwrap();
    assert_eq!(back.body.issuer.kind, PrincipalKind::Agent);
    assert_eq!(back.id(), a.id());
    back.verify_signature(&s.public()).unwrap();
}
