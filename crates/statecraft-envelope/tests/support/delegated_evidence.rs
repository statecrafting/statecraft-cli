//! What the reader supplies for a delegated decision (spec 170 sections 3.3 to
//! 3.6, spec 184 section 3): each case starts from a bundle whose decision
//! meets every condition up to the evidence of independence, and changes one
//! thing: a record of the decision, or the host's records of the run (spec 216).

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};
use statecraft_envelope::admission::policy_eval_claim;
use statecraft_envelope::attestation::{
    APPROVAL, ARTIFACT, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::{
    AdmissionCheck, DELEGATION_VERIFIED, HUMAN_ACT, policy_digest, verify,
};
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::dimensions::{Admission, DecisionKind};
use statecraft_envelope::entry::Entry;
use statecraft_envelope::fact::{EraseReason, FactEnvelope, Tombstone, TombstoneScope};
use statecraft_envelope::hash::{Hash, sha256_hex};
use statecraft_envelope::host::{
    HostAuthorization, HostDomain, HostEnrolment, HostPayload, HostSignatureLine, RootSetV3,
};
use statecraft_envelope::issuer::VerifiedRootSet;
use statecraft_envelope::value::Value;
use statecraft_envelope::via::{Submitter, Via, with_registration_via};

use super::delegated_bundle::{
    PLATFORM, Platform, Repo, at, granted_by, issuer, owner, revoked, root_set, signer, via,
};
use super::host_keys::{CELL, artifact, map, passkey_members, raw};
use super::policy_v3;

const DELEGATE: &str = "bot-1";
const TREE: &str = "7ee07ee07ee07ee07ee07ee07ee07ee07ee07ee0";
/// The host that ran the authoring attempt, and another that is enrolled too.
const AUTHOR: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const OTHER: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";

/// One line of a run's record, and the host whose key signs it.
#[derive(Clone)]
struct Line {
    subject: &'static str,
    second: u32,
    detail: Json,
    signed: Option<&'static str>,
}

impl Line {
    fn new(subject: &'static str, second: u32, detail: Json) -> Line {
        Line {
            subject,
            second,
            detail,
            signed: Some(AUTHOR),
        }
    }

    fn payload(&self) -> Json {
        json!({
            "kind": "evidence", "run_id": "run-7", "attempt": 1,
            "subject": self.subject, "detail": self.detail,
        })
    }

    fn bytes(&self) -> Vec<u8> {
        let at = format!("2026-09-21T14:13:{}Z", self.second);
        json!({"id": "x", "timestamp": at, "payload": self.payload()})
            .to_string()
            .into_bytes()
    }
}

/// The records of a run that was accepted and judged in another session.
fn judged_run() -> Vec<Line> {
    let acceptance = accepted(1, 21, TREE);
    let named = sha256_hex(&serde_json::to_vec(&acceptance.payload()).unwrap());
    vec![
        Line::new(
            "attempt-session",
            20,
            json!({"adapter": "a", "model": "m", "session": "writer"}),
        ),
        acceptance,
        verdict(22, "no-findings", "judge", &named),
    ]
}

fn accepted(id: u32, second: u32, tree: &str) -> Line {
    let detail = json!({
        "id": format!("acceptance-{id:06}"), "word": "accepted",
        "candidate": "c0ffee", "tree": tree,
    });
    Line::new("acceptance", second, detail)
}

fn verdict(second: u32, word: &str, session: &str, acceptance: &str) -> Line {
    let detail = json!({
        "verdict": word, "candidate": "c0ffee", "acceptance": acceptance,
        "reviewJudge": {"adapter": "a", "model": "m", "session": session},
    });
    Line::new("review-verdict", second, detail)
}

/// The owner's root set, which also enrols both hosts' keys.
fn pinned() -> VerifiedRootSet {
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
        host_enrolments: vec![enrolled(AUTHOR), enrolled(OTHER)],
        host_revocations: vec![],
        commit_key_enrolments: None,
        commit_key_revocations: None,
    }
    .verify()
    .unwrap()
}

/// What is erased of the bundle's artifacts.
#[derive(Clone, Copy, PartialEq)]
enum Erased {
    Nothing,
    /// A record's bytes.
    Record,
    /// The claim that said of an artifact what it was.
    Kind,
}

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
    /// The host's records of the authoring run.
    records: Vec<Line>,
    erased: Erased,
    critical: bool,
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
            records: Vec::new(),
            erased: Erased::Nothing,
            critical: false,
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

/// The condition the one decision fails, and the reason within it.
fn failed(s: &Setup) -> (&'static str, &'static str) {
    let pinned = pinned();
    let mut policy = policy_v3(true);
    if s.critical {
        policy.critical_decision_kinds = vec![DecisionKind::ReviewDecide];
    }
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
    let mut kept = BTreeMap::new();
    for line in &s.records {
        let bytes = line.bytes();
        if let Some(host) = line.signed {
            let hash = format!("sha256:{}", "0".repeat(64));
            let signature = HostSignatureLine::sign(
                &signer(host),
                HostDomain::RunRecord,
                host,
                &bytes,
                Some(&hash),
            )
            .unwrap()
            .to_bytes();
            r.attest(
                ARTIFACT,
                artifact("statecraft-cli/host-signature", &signature),
            );
            kept.insert(raw(&signature).to_string_key(), signature);
        }
        r.attest(ARTIFACT, artifact("statecraft-cli/run-record", &bytes));
        kept.insert(raw(&bytes).to_string_key(), bytes);
    }
    let mut tombstones = Vec::new();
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
    b.artifacts = Some(kept);
    b.tombstones = tombstones;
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
        ("evidence", "authoring-session-unrecorded")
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

/// Specs 170 section 3.4 and 216 section 3.5, from a whole bundle: with the
/// run's own records the evidence holds, and what is missing then is the owner
/// key set. Each row changes one of those records.
#[test]
fn the_runs_records_are_read_from_a_whole_bundle() {
    type Change = fn(&mut Setup);
    let cases: [(&str, Change, (&str, &str)); 13] = [
        ("whole", |_| {}, ("chain", "no-owner-key-set")),
        (
            "no session record",
            |s| drop(s.records.remove(0)),
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "a session record with no session",
            |s| s.records[0].detail["session"] = Json::Null,
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "an unsigned session record",
            |s| s.records[0].signed = None,
            ("evidence", "authoring-record-unsigned"),
        ),
        (
            "no acceptance",
            |s| drop(s.records.remove(1)),
            ("evidence", "no-acceptance"),
        ),
        (
            "an unsigned acceptance",
            |s| s.records[1].signed = None,
            ("evidence", "evidence-unsigned"),
        ),
        (
            "an acceptance of another tree",
            |s| s.records[1] = accepted(1, 21, &"ab".repeat(20)),
            ("evidence", "acceptance-tree-mismatch"),
        ),
        (
            "no judge",
            |s| drop(s.records.remove(2)),
            ("evidence", "no-judge"),
        ),
        (
            "a judge in the author's session",
            |s| s.records[2].detail["reviewJudge"]["session"] = json!("writer"),
            ("evidence", "same-session"),
        ),
        (
            "a judge with findings",
            |s| s.records[2].detail["verdict"] = json!("findings"),
            ("evidence", "judge-findings"),
        ),
        (
            "a critical kind judged on the author's host",
            |s| s.critical = true,
            ("evidence", "judge-from-authoring-host"),
        ),
        (
            "another record erased",
            |s| s.erased = Erased::Record,
            ("evidence", "authoring-session-unrecorded"),
        ),
        (
            "an artifact that no longer says what it was",
            |s| s.erased = Erased::Kind,
            ("evidence", "authoring-session-unrecorded"),
        ),
    ];
    for (name, change, expected) in cases {
        let mut s = Setup {
            records: judged_run(),
            ..Setup::default()
        };
        change(&mut s);
        assert_eq!(failed(&s), expected, "{name}");
    }
}

/// The judge's record signed by another enrolled host: for a critical kind too
/// the evidence holds.
#[test]
fn a_judge_on_another_host_serves_a_critical_kind() {
    let mut s = Setup {
        records: judged_run(),
        critical: true,
        ..Setup::default()
    };
    s.records[2].signed = Some(OTHER);
    assert_eq!(failed(&s), ("chain", "no-owner-key-set"));
}
