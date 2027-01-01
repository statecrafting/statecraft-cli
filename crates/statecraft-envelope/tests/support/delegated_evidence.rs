//! What the reader supplies for a delegated decision (spec 170 sections 3.3 to
//! 3.6, spec 184 section 3): each case starts from a bundle whose decision
//! meets every condition up to the evidence of independence, which the reader
//! does not supply yet, and changes one thing.

use std::collections::BTreeMap;

use statecraft_envelope::admission::policy_eval_claim;
use statecraft_envelope::attestation::{
    APPROVAL, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    AdmissionCheck, DELEGATION_VERIFIED, HUMAN_ACT, policy_digest, verify,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::Admission;
use statecraft_envelope::entry::Entry;
use statecraft_envelope::fact::FactEnvelope;
use statecraft_envelope::hash::Hash;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Submitter, Via, with_registration_via};

use super::delegated_bundle::{
    PLATFORM, Platform, Repo, at, granted_by, issuer, owner, revoked, root_set, signer, via,
};
use super::host_keys::{CELL, map, passkey_members, raw};
use super::policy_v3;

const DELEGATE: &str = "bot-1";

/// One bundle with one delegated approval.
#[derive(Clone)]
struct Setup {
    /// Whether the registration names a `base`, and a `tree`.
    base: bool,
    tree: bool,
    /// The tenant and the delegate the grant's act names.
    tenant: &'static str,
    grants: &'static str,
    /// One byte of the grant act's assertion is changed.
    forged: bool,
    /// When the grant ends, after the fixture's start.
    ends: u64,
    revoked: bool,
    /// What confirmed the decision's act, and the chain the act names.
    confirmed: &'static str,
    chain: Option<&'static str>,
    /// Whether the cell recorded that it verified the chain.
    recorded: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            base: true,
            tree: true,
            tenant: "tenant-1",
            grants: DELEGATE,
            forged: false,
            ends: 86_400_000,
            revoked: false,
            confirmed: "delegate",
            chain: None,
            recorded: true,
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
        ("tree".into(), or_null(s.tree, "7ee")),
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

/// The condition the one decision fails, and the reason within it.
fn failed(s: &Setup) -> (&'static str, &'static str) {
    let set = root_set(&owner(), &issuer());
    let pinned = set.verify().unwrap();
    let policy = policy_v3(true);
    let mut p = Platform::new(issuer());
    let own = grant(&mut p, "kim", &Setup::default());
    let id = grant(&mut p, "sam", s);
    let mut r = registered(s, &own);
    let mut means = via(&id, None);
    means.execution.run = "run-9".into();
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
    let submitter = Submitter::new(
        Principal::new(PrincipalKind::Human, "kim"),
        Some(via(&own, None)),
    )
    .unwrap();
    let admission = r.attest(
        "statecraft/policy-eval/v1",
        policy_eval_claim(
            policy_digest(&policy),
            &[],
            &Admission::Admit,
            Some(&submitter),
        ),
    );
    let mut b = r.bundle(
        pinned.digest,
        Some(admission),
        vec![decision],
        Some(p.delegations()),
    );
    b.artifacts = Some(BTreeMap::new());
    let v = verify(&b, &pinned, PLATFORM, Some(&policy));
    assert_eq!(v.divergence, None);
    // A cell that had counted it: the admission is not reproduced.
    assert!(
        matches!(&v.admission, AdmissionCheck::Diverged { recorded, reproduced }
            if recorded == "admit" && reproduced == "refuse"),
        "{:?}",
        v.admission
    );
    assert_eq!(v.delegated_counts.len(), 1);
    let count = v.delegated_counts[&decision];
    assert!(!count.counted);
    let why = count.failed.unwrap();
    (why.condition, why.reason)
}

/// With every record the reader reads today, what is missing is the evidence
/// of independence, and nothing before it: conditions 1 to 6 of spec 170
/// section 3.3 are met from the bundle's own records.
#[test]
fn a_whole_delegated_decision_lacks_only_the_evidence_of_independence() {
    assert_eq!(
        failed(&Setup::default()),
        ("evidence", "no-authoring-record")
    );
}

/// Each record is read and not assumed: without it, or with another in its
/// place, the decision fails that record's own condition.
#[test]
fn each_record_of_a_delegated_decision_is_read_from_the_bundle() {
    type Change = fn(&mut Setup);
    let cases: [(Change, (&str, &str)); 10] = [
        (|s| s.tree = false, ("evidence", "no-candidate")),
        (|s| s.base = false, ("authoring-attempt", "base-not-named")),
        // A person's assurance is no delegate's signature.
        (
            |s| s.confirmed = "passkey",
            ("act", "not-bound-to-registration"),
        ),
        // The act was taken under another chain than `via` names.
        (
            |s| s.chain = Some("00"),
            ("act", "not-bound-to-registration"),
        ),
        (|s| s.recorded = false, ("chain", "no-chain-record")),
        (|s| s.forged = true, ("human-root", "grant-act-absent")),
        (
            |s| s.tenant = "tenant-2",
            ("human-root", "grant-act-absent"),
        ),
        (
            |s| s.grants = "bot-2",
            ("human-root", "grant-names-another-delegate"),
        ),
        (|s| s.ends = 1, ("unexpired-unrevoked", "expired")),
        (|s| s.revoked = true, ("unexpired-unrevoked", "revoked")),
    ];
    for (i, (change, expected)) in cases.into_iter().enumerate() {
        let mut s = Setup::default();
        change(&mut s);
        assert_eq!(failed(&s), expected, "case {i}");
    }
}
