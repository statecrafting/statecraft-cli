//! Spec 151 R-2 to R-4 and I-1: the typed `via` member on a
//! `revision.registered` body and a `statecraft/artifact/v1` claim, the
//! optional `submitter` of a `statecraft/policy-eval/v1` claim, `via` never in
//! `extra`, and admission blind to what is only claimed.

use std::collections::BTreeMap;

use statecraft_envelope::Error;
use statecraft_envelope::admission::{AdmissionInput, Prescreen, evaluate, policy_eval_claim};
use statecraft_envelope::attestation::{
    ARTIFACT, Attestation, AttestationId, ClaimVerdict, POLICY_EVAL, PredicateRegistry,
    PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::cbor::{cid_of, decode, encode};
use statecraft_envelope::dimensions::{Admission, AdmissionPolicy};
use statecraft_envelope::fact::{FactEnvelope, FactRegistry, FactVerdict};
use statecraft_envelope::hash::Hash;
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::sign::{DOMAIN_ATTESTATION, Signer};
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{
    Claimed, Execution, Submitter, Via, artifact_via, policy_eval_submitter, registration_via,
    with_artifact_via, with_registration_via,
};

fn via(branch: Option<&str>) -> Via {
    Via {
        delegation: "dlg-1".into(),
        chain: "b3:chain".into(),
        execution: Execution {
            repository: "acme/widgets".into(),
            spec: "151".into(),
            run: "run-7".into(),
            attempt: "a1".into(),
            branch_prefix: "agent/151/".into(),
            host: "0f8fad5b-d9cb-469f-a165-70867728950e".into(),
            host_key: "b3:hostkey".into(),
        },
        branch: branch.map(str::to_string),
        claimed: Claimed {
            provider: "anthropic".into(),
            account: "work".into(),
            model: Some("claude".into()),
        },
    }
}

fn registration() -> FactEnvelope {
    let mut body = BTreeMap::new();
    body.insert("repository".into(), Value::text("acme/widgets"));
    body.insert("commit".into(), Value::text("c0ffee"));
    body.insert("registeredBy".into(), Value::text("dana"));
    FactEnvelope::new("revision.registered", 1, body)
}

fn artifact_claim() -> Value {
    Value::map()
        .with("reference", Value::text("ref"))
        .unwrap()
        .with(
            "submitted_by",
            Principal::new(PrincipalKind::Human, "dana").to_value(),
        )
        .unwrap()
        .with("producer", Value::text("statecraft-cli"))
        .unwrap()
        .with("producer_claims", Value::map())
        .unwrap()
}

fn invalid(v: FactVerdict) -> String {
    match v {
        FactVerdict::Invalid(m) => m,
        other => panic!("expected invalid, got {other:?}"),
    }
}

/// Each way a `via` can be malformed: a missing member, a wrong type, an
/// empty text, an unknown member, at each level.
fn malformed() -> Vec<(&'static str, Value)> {
    let good = via(Some("agent/151/x")).to_value();
    let edit = |f: &dyn Fn(&mut BTreeMap<String, Value>)| {
        let mut m = good.as_map().unwrap().clone();
        f(&mut m);
        Value::Map(m)
    };
    let nested = |key: &'static str, f: &'static dyn Fn(&mut BTreeMap<String, Value>)| {
        edit(&move |m| {
            let Some(Value::Map(inner)) = m.get_mut(key) else {
                unreachable!()
            };
            f(inner);
        })
    };
    vec![
        ("not a map", Value::text("via")),
        ("missing chain", edit(&|m| drop(m.remove("chain")))),
        ("missing claimed", edit(&|m| drop(m.remove("claimed")))),
        (
            "delegation not text",
            edit(&|m| drop(m.insert("delegation".into(), Value::Int(1)))),
        ),
        (
            "empty delegation",
            edit(&|m| drop(m.insert("delegation".into(), Value::text("")))),
        ),
        (
            "unknown member",
            edit(&|m| drop(m.insert("extra".into(), Value::Null))),
        ),
        (
            "branch not text",
            edit(&|m| drop(m.insert("branch".into(), Value::Bool(true)))),
        ),
        (
            "execution missing hostKey",
            nested("execution", &|m| drop(m.remove("hostKey"))),
        ),
        (
            "execution in snake case",
            nested("execution", &|m| {
                let v = m.remove("branchPrefix").unwrap();
                m.insert("branch_prefix".into(), v);
            }),
        ),
        (
            "claimed model not text",
            nested("claimed", &|m| {
                drop(m.insert("model".into(), Value::Int(4)))
            }),
        ),
        (
            "claimed missing account",
            nested("claimed", &|m| drop(m.remove("account"))),
        ),
    ]
}

#[test]
fn via_is_spelled_in_camel_case_and_round_trips_whole() {
    let v = via(Some("agent/151/x"));
    let value = v.to_value();
    let m = value.as_map().unwrap();
    assert_eq!(
        m.keys().collect::<Vec<_>>(),
        ["branch", "chain", "claimed", "delegation", "execution"]
    );
    assert_eq!(
        m["execution"].as_map().unwrap().keys().collect::<Vec<_>>(),
        [
            "attempt",
            "branchPrefix",
            "host",
            "hostKey",
            "repository",
            "run",
            "spec"
        ]
    );
    assert_eq!(Via::from_value(&value).unwrap(), v);
    // `model` may be absent, and `branch` with it.
    let mut bare = via(None);
    bare.claimed.model = None;
    let bv = bare.to_value();
    assert!(!bv.as_map().unwrap().contains_key("branch"));
    assert!(
        !bv.as_map().unwrap()["claimed"]
            .as_map()
            .unwrap()
            .contains_key("model")
    );
    assert_eq!(Via::from_value(&bv).unwrap(), bare);
}

#[test]
fn a_registration_without_via_reads_encodes_and_hashes_as_today() {
    let f = registration();
    let mut plain = BTreeMap::new();
    plain.insert("body".to_string(), Value::Map(f.body.clone()));
    plain.insert("kind".to_string(), Value::text("revision.registered"));
    plain.insert("v".to_string(), Value::Int(1));
    assert_eq!(f.canonical_bytes(), encode(&Value::Map(plain)));
    let back = FactEnvelope::decode(&f.canonical_bytes()).unwrap();
    assert_eq!(back, f);
    assert_eq!(registration_via(&back).unwrap(), None);
    assert_eq!(FactRegistry::first_slice().check(&back), FactVerdict::Valid);
}

#[test]
fn a_registration_requires_registered_by_in_camel_case() {
    let mut f = registration();
    let who = f.body.remove("registeredBy").unwrap();
    f.body.insert("registered_by".into(), who);
    let m = invalid(FactRegistry::first_slice().check(&f));
    assert!(m.contains("registeredBy"), "{m}");
}

#[test]
fn a_registration_round_trips_with_via_with_and_without_branch() {
    for branch in [Some("agent/151/x"), None] {
        let v = via(branch);
        let f = with_registration_via(registration(), &v).unwrap();
        let bytes = f.canonical_bytes();
        let back = FactEnvelope::decode(&bytes).unwrap();
        assert_eq!(back.canonical_bytes(), bytes);
        assert!(back.extra.is_empty(), "via is a body member, never extra");
        assert_eq!(registration_via(&back).unwrap(), Some(v));
        assert_eq!(FactRegistry::first_slice().check(&back), FactVerdict::Valid);
        // Without its via the body is the direct registration's, byte for byte.
        let mut direct = back.clone();
        direct.body.remove("via");
        assert_eq!(direct.canonical_bytes(), registration().canonical_bytes());
    }
}

#[test]
fn a_malformed_registration_via_is_refused_never_dropped() {
    for (what, bad) in malformed() {
        let mut f = registration();
        f.body.insert("via".into(), bad);
        let back = FactEnvelope::decode(&f.canonical_bytes()).unwrap();
        assert!(registration_via(&back).is_err(), "{what}");
        invalid(FactRegistry::first_slice().check(&back));
    }
}

#[test]
fn via_is_read_only_from_a_registration_fact() {
    let f = FactEnvelope::new("repository.registered", 1, BTreeMap::new());
    assert!(registration_via(&f).is_err());
    assert!(with_registration_via(f, &via(None)).is_err());
    let twice = with_registration_via(registration(), &via(None)).unwrap();
    assert!(with_registration_via(twice, &via(None)).is_err());
}

#[test]
fn an_artifact_claim_round_trips_with_and_without_via() {
    let registry = PredicateRegistry::first_slice();
    let p = PredicateType::new(ARTIFACT).unwrap();
    let plain = artifact_claim();
    assert_eq!(artifact_via(&plain).unwrap(), None);
    assert_eq!(registry.verify_claim(&p, &plain), ClaimVerdict::Valid);

    let v = via(None);
    let with = with_artifact_via(plain.clone(), &v).unwrap();
    let back = decode(&encode(&with)).unwrap();
    assert_eq!(back, with);
    assert_eq!(artifact_via(&back).unwrap(), Some(v));
    assert_eq!(registry.verify_claim(&p, &back), ClaimVerdict::Valid);
    let Value::Map(mut stripped) = back else {
        unreachable!()
    };
    stripped.remove("via");
    assert_eq!(encode(&Value::Map(stripped)), encode(&plain));
}

#[test]
fn an_artifact_claim_carries_no_branch() {
    let v = via(Some("agent/151/x"));
    assert!(with_artifact_via(artifact_claim(), &v).is_err());
    let smuggled = artifact_claim().with("via", v.to_value()).unwrap();
    assert!(artifact_via(&smuggled).is_err());
    let registry = PredicateRegistry::first_slice();
    assert!(matches!(
        registry.verify_claim(&PredicateType::new(ARTIFACT).unwrap(), &smuggled),
        ClaimVerdict::Invalid(_)
    ));
}

#[test]
fn a_malformed_artifact_via_is_refused() {
    let registry = PredicateRegistry::first_slice();
    let p = PredicateType::new(ARTIFACT).unwrap();
    for (what, bad) in malformed() {
        let claim = artifact_claim().with("via", bad).unwrap();
        assert!(artifact_via(&claim).is_err(), "{what}");
        assert!(
            matches!(registry.verify_claim(&p, &claim), ClaimVerdict::Invalid(_)),
            "{what}"
        );
    }
}

#[test]
fn via_in_a_facts_extra_is_refused() {
    let mut f = registration();
    f.extra.insert("via".into(), via(None).to_value());
    let m = invalid(FactRegistry::first_slice().check(&f));
    assert!(m.contains("never carried in extra"), "{m}");
    let e = FactEnvelope::decode(&f.canonical_bytes()).unwrap_err();
    assert!(matches!(e, Error::Validation(_)), "{e:?}");
    // On an unregistered kind too: extra is no place for it anywhere.
    let mut other = FactEnvelope::new("example.unknown", 1, BTreeMap::new());
    other.extra.insert("via".into(), Value::text("x"));
    invalid(FactRegistry::first_slice().check(&other));
}

#[test]
fn via_in_an_attestations_extra_is_refused() {
    let s = Signer::from_seed(&[3u8; 32]);
    let unsigned = |extra| UnsignedAttestation {
        subject: Hash::of(b"revision"),
        predicate: PredicateType::new(ARTIFACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "issuer"),
        claim: cid_of(&artifact_claim()),
        at: Hlc::new(2, 0),
        extra,
    };
    let mut extra = BTreeMap::new();
    extra.insert("via".into(), via(None).to_value());
    let e = unsigned(extra.clone()).issue(&s).unwrap_err();
    assert!(matches!(e, Error::Validation(_)), "{e:?}");
    // Bytes another writer signed with via in extra do not decode either.
    let mut a: Attestation = unsigned(BTreeMap::new()).issue(&s).unwrap();
    a.body.extra = extra;
    a.sig = s.sign(DOMAIN_ATTESTATION, &a.unsigned_bytes());
    let e = Attestation::decode(&a.canonical_bytes()).unwrap_err();
    assert!(matches!(e, Error::Validation(_)), "{e:?}");
}

/// `policy_eval_claim` without a submitter, pinned to the bytes it wrote
/// before spec 151: the same four members, in the same order, to the hash.
#[test]
fn a_policy_eval_claim_without_submitter_is_byte_for_byte_as_today() {
    let digest = Hash::of(b"policy");
    let input = AttestationId(Hash::of(b"verdict"));
    let claim = policy_eval_claim(digest, &[input], &Admission::Admit, None);
    let expected = Value::map()
        .with("policy", Value::text(digest.to_hex()))
        .unwrap()
        .with("inputs", Value::Array(vec![Value::text(input.0.to_hex())]))
        .unwrap()
        .with("decision", Value::text("admit"))
        .unwrap()
        .with("reasons", Value::Array(vec![]))
        .unwrap();
    assert_eq!(encode(&claim), encode(&expected));
    assert_eq!(
        cid_of(&claim).hash.to_hex(),
        GOLDEN_POLICY_EVAL,
        "the claim's digest moved"
    );
    assert_eq!(policy_eval_submitter(&claim).unwrap(), None);
}

const GOLDEN_POLICY_EVAL: &str = "ce9ddf7c3187a45ab8dce4361b12197c1d324eec794254c9f0983120b0f82aa4";

#[test]
fn a_policy_eval_claim_round_trips_with_a_submitter_with_and_without_via() {
    let registry = PredicateRegistry::first_slice();
    let p = PredicateType::new(POLICY_EVAL).unwrap();
    let dana = Principal::new(PrincipalKind::Human, "dana");
    for v in [None, Some(via(None)), Some(via(Some("agent/151/x")))] {
        let submitter = Submitter::new(dana.clone(), v.clone()).unwrap();
        let claim = policy_eval_claim(Hash::of(b"p"), &[], &Admission::Admit, Some(&submitter));
        let back = decode(&encode(&claim)).unwrap();
        let read = policy_eval_submitter(&back).unwrap().unwrap();
        assert_eq!(read, submitter);
        assert_eq!(read.principal(), &dana);
        assert_eq!(read.via(), v.as_ref());
        assert_eq!(registry.verify_claim(&p, &back), ClaimVerdict::Valid);
        let plain = policy_eval_claim(Hash::of(b"p"), &[], &Admission::Admit, None);
        let Value::Map(mut stripped) = back else {
            unreachable!()
        };
        stripped.remove("submitter");
        assert_eq!(encode(&Value::Map(stripped)), encode(&plain));
    }
}

#[test]
fn a_malformed_submitter_is_refused() {
    let registry = PredicateRegistry::first_slice();
    let p = PredicateType::new(POLICY_EVAL).unwrap();
    let base = policy_eval_claim(Hash::of(b"p"), &[], &Admission::Admit, None);
    let dana = Principal::new(PrincipalKind::Human, "dana").to_value();
    let mut bad = vec![
        ("not a map", Value::text("dana")),
        ("no principal", Value::map()),
        (
            "bare sub",
            Value::map().with("principal", Value::text("dana")).unwrap(),
        ),
        (
            "unknown member",
            Value::map()
                .with("principal", dana.clone())
                .unwrap()
                .with("sub", Value::text("dana"))
                .unwrap(),
        ),
    ];
    for (what, v) in malformed() {
        bad.push((
            what,
            Value::map()
                .with("principal", dana.clone())
                .unwrap()
                .with("via", v)
                .unwrap(),
        ));
    }
    for (what, s) in bad {
        let claim = base.clone().with("submitter", s).unwrap();
        assert!(policy_eval_submitter(&claim).is_err(), "{what}");
        assert!(
            matches!(registry.verify_claim(&p, &claim), ClaimVerdict::Invalid(_)),
            "{what}"
        );
    }
}

/// Spec 151 R-3: nothing that decides admission reads what is only claimed.
/// Two submissions differing only in `claimed` and `branch` are admitted or
/// refused alike, and their claims differ only inside `submitter.via`.
#[test]
fn admission_is_unchanged_when_only_claimed_or_branch_differs() {
    let dana = Principal::new(PrincipalKind::Human, "dana");
    let a = via(Some("agent/151/x"));
    let mut b = via(Some("elsewhere/y"));
    b.claimed = Claimed {
        provider: "other".into(),
        account: "personal".into(),
        model: None,
    };
    for policy in [AdmissionPolicy::permissive(), AdmissionPolicy::strict()] {
        let input = AdmissionInput {
            erased_evidence: &[],
            verdicts: &[],
            decisions: &[],
            submitter: &statecraft_envelope::via::Submitter::new(dana.clone(), None).unwrap(),
            registration: statecraft_envelope::hash::Hash::of(b"registration"),
            prescreen: Prescreen::Missing,
        };
        let admission = evaluate(&policy, &input);
        let claim_of = |v: &Via| {
            let s = Submitter::new(dana.clone(), Some(v.clone())).unwrap();
            policy_eval_claim(Hash::of(b"p"), &[], &admission, Some(&s))
        };
        let (ca, cb) = (claim_of(&a), claim_of(&b));
        let (ma, mb) = (ca.as_map().unwrap(), cb.as_map().unwrap());
        for key in ["policy", "inputs", "decision", "reasons"] {
            assert_eq!(ma[key], mb[key], "{key}");
        }
        // The fact registry and the predicate registry accept both alike.
        let fa = with_registration_via(registration(), &a).unwrap();
        let fb = with_registration_via(registration(), &b).unwrap();
        let registry = FactRegistry::first_slice();
        assert_eq!(registry.check(&fa), registry.check(&fb));
    }
}

/// Spec 151 I-1: the envelope verifies no chain, so it depends on no
/// delegation-token library.
#[test]
fn the_crate_depends_on_no_delegation_token_library() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("the crate manifest");
    let deps: Vec<&str> = manifest
        .split("\n[")
        .filter(|s| s.contains("dependencies]"))
        .flat_map(|s| s.lines().skip(1))
        .filter_map(|l| l.split('=').next())
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.starts_with('#'))
        .collect();
    assert!(deps.contains(&"serde"), "the manifest was read: {deps:?}");
    for name in &deps {
        for token in [
            "biscuit",
            "macaroon",
            "jwt",
            "jsonwebtoken",
            "paseto",
            "ucan",
        ] {
            assert!(
                !name.to_ascii_lowercase().contains(token),
                "{name} is a delegation-token library"
            );
        }
    }
}
