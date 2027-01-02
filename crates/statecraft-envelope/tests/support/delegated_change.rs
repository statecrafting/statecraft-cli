//! A whole `statecraft/delegated-act/v1` bundle for an act on a change, made
//! with throwaway keys from this crate's own constructors (spec 218 section
//! 3.5). Its evidence items carry the attestation and the claim of a cited
//! record, which the platform's shared vector does not have yet.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};
use statecraft_envelope::admission::CandidateTree;
use statecraft_envelope::attestation::{
    ARTIFACT, PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::authority_chain::CHAIN_FORM;
use statecraft_envelope::bundle::HUMAN_ACT;
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::cell_act::{Pinned, Pins};
use statecraft_envelope::delegated_act::{
    DELEGATE_ACT_DOMAIN, DELEGATED_ACT_FORM, DelegatedAct, Judged,
};
use statecraft_envelope::hash::{Hash, sha256_hex};
use statecraft_envelope::passkey::Credential;
use statecraft_envelope::policy_link::{Link, Standing, disclosure};
use statecraft_envelope::value::Value;

use super::delegated_bundle::{at, issuer, sign_entry, signer};
use super::delegated_setup::{
    CELL, Line, TENANT, TREE, fact, host_line, hosts, judged_run, map, passkey_members, raw,
};

const DELEGATE: &str = "bot-1";
const OWNER: &str = "owner-1";
/// A host the root set does not enrol.
const STRANGER: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d30";

/// A record of the bundle, and whether the act cites it.
#[derive(Clone)]
pub struct Shown {
    pub line: Line,
    pub cited: bool,
}

/// What a bundle is made of.
#[derive(Clone)]
pub struct Change {
    pub kind: &'static str,
    pub records: Vec<Shown>,
    /// The limits the policy sets on the kind, of `cap`, `distinct`, `critical`.
    pub limits: Vec<&'static str>,
    /// The tree in front of the gate.
    pub tree: Option<CandidateTree>,
    /// A run the cell's entry names as the author.
    pub entry_names: Option<&'static str>,
}

pub fn sha1(oid: &str) -> Option<CandidateTree> {
    Some(CandidateTree {
        format: "sha1".into(),
        oid: oid.into(),
    })
}

/// The author's two records and one judge in another session, all from the
/// author's host: what is admitted where no limit is set.
pub fn judged() -> Change {
    let shown = |line: Line| Shown {
        cited: line.subject != "attempt-session",
        line,
    };
    Change {
        kind: "review.exception",
        records: judged_run().into_iter().map(shown).collect(),
        limits: vec![],
        tree: sha1(TREE),
        entry_names: None,
    }
}

fn bytes_of(v: &Value, k: &str) -> Vec<u8> {
    let Some(Value::Bytes(b)) = v.as_map().and_then(|m| m.get(k)) else {
        unreachable!()
    };
    b.clone()
}

fn assertion(act: &[u8]) -> Json {
    let members = passkey_members(act);
    let part = |k: &str| json!(hex::encode(bytes_of(&members[0].1, k)));
    json!({
        "credential_id": part("credential_id"),
        "authenticator_data": part("authenticator_data"),
        "client_data_json": part("client_data_json"),
        "signature": part("signature"),
    })
}

/// An act's bytes: `kind` by `sub`, issued at `ms`.
fn act(kind: &str, sub: &str, ms: u64, decision: &str, more: Vec<(&str, Value)>) -> Vec<u8> {
    let mut members = vec![
        ("v", Value::Int(1)),
        ("kind", Value::text(kind)),
        ("cell", Value::text(CELL)),
        ("tenant", Value::text(TENANT)),
        (
            "actor",
            map(vec![
                ("sub", Value::text(sub)),
                ("operator", Value::text(sub)),
            ]),
        ),
        ("decision", Value::text(decision)),
        ("issued_at", Value::Int(at(ms).physical as i64)),
        ("not_after", Value::Int(at(ms + 120_000).physical as i64)),
    ];
    members.extend(more);
    encode(&map(members))
}

fn repository() -> String {
    "1".repeat(64)
}

/// The item of a record: one that is cited also carries its attestation and
/// claim. And the id it is cited by.
pub fn item(line: &Line, cited: bool) -> (Json, String) {
    let bytes = line.bytes();
    let signed = host_line(line.signed.unwrap_or(STRANGER), &bytes);
    let claim = line.claim();
    let a = UnsignedAttestation {
        subject: Hash::of(b"a revision"),
        predicate: PredicateType::new(ARTIFACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(1),
        extra: BTreeMap::new(),
    }
    .issue(&issuer())
    .unwrap();
    let mut item = json!({"record": hex::encode(&bytes), "host": hex::encode(signed)});
    if cited {
        item["attestation"] = json!(hex::encode(a.canonical_bytes()));
        item["claim"] = json!(hex::encode(encode(&claim)));
    }
    (item, a.id().0.to_hex())
}

/// The bundle, and what the gate pins. `cites` is what the act cites; `None` is
/// each record marked so.
pub fn made(c: &Change, cites: Option<Vec<String>>) -> (Json, Pins) {
    let hex = |b: &[u8]| json!(hex::encode(b));
    let grant = act(
        "delegation.grant",
        OWNER,
        100,
        "grant",
        vec![(
            "subject",
            map(vec![
                (
                    "delegate",
                    map(vec![
                        ("sub", Value::text(DELEGATE)),
                        ("key", Value::text(hex::encode(signer(DELEGATE).public().0))),
                    ]),
                ),
                ("notAfter", Value::Int(at(86_400_000).physical as i64)),
                ("operations", Value::Array(vec![Value::text(c.kind)])),
                (
                    "repositories",
                    Value::Array(vec![map(vec![
                        ("repository", Value::text(repository())),
                        ("specs", Value::text("any")),
                    ])]),
                ),
            ]),
        )],
    );
    let delegation = Hash::of(&grant).to_hex();

    let mut mode = vec![
        ("delegate", Value::text(DELEGATE)),
        ("delegation", Value::text(&delegation)),
    ];
    for limit in &c.limits {
        let set = match *limit {
            "cap" => Value::Int(3),
            _ => Value::Bool(true),
        };
        mode.push((*limit, set));
    }
    let link = encode(&map(vec![
        ("version", Value::Int(1)),
        ("tenant", Value::text(TENANT)),
        ("modes", map(vec![(c.kind, map(mode))])),
        ("previous", Value::Null),
    ]));
    let read = Link::decode(&link).unwrap();
    let given_up = disclosure(&Standing::default(), &read).unwrap();
    let policy = Value::text(read.digest.to_hex());
    let set = act(
        "policy.set",
        OWNER,
        200,
        "set",
        vec![
            (
                "subject",
                map(vec![
                    ("tenant", Value::text(TENANT)),
                    ("policy", policy.clone()),
                    ("previous", Value::Null),
                ]),
            ),
            ("disclosure", Value::text(Hash::of(&given_up).to_hex())),
        ],
    );

    let mut evidence = Vec::new();
    let mut named = Vec::new();
    for shown in &c.records {
        let (item, id) = item(&shown.line, shown.cited);
        evidence.push(item);
        if shown.cited {
            named.push(id);
        }
    }
    let mut cites = cites.unwrap_or(named);
    cites.sort();
    let mut more = vec![
        (
            "role",
            map(vec![
                ("id", Value::text(&delegation)),
                ("over", Value::text("delegation")),
                ("role", Value::text("delegate")),
                ("chain", Value::text("c".repeat(64))),
            ]),
        ),
        ("policy", map(vec![("tenant", policy)])),
        (
            "subject",
            map(vec![
                ("repository", Value::text(repository())),
                ("spec", Value::text("001-example")),
            ]),
        ),
    ];
    if !cites.is_empty() {
        let cites = cites.iter().map(Value::text).collect();
        more.push(("cites", Value::Array(cites)));
    }
    let decided = act(c.kind, DELEGATE, 90_000, "approved", more);
    let signature = signer(DELEGATE).sign(DELEGATE_ACT_DOMAIN, &decided);
    let mut claim = vec![
        ("act", Value::Link(raw(&decided))),
        ("assurance", Value::text("delegate")),
        (
            "delegate",
            map(vec![
                ("sub", Value::text(DELEGATE)),
                ("key", Value::text(hex::encode(signer(DELEGATE).public().0))),
                ("delegation", Value::text(&delegation)),
                ("signature", Value::Bytes(signature.0.to_vec())),
            ]),
        ),
        ("verified_at", Value::Int(at(90_001).physical as i64)),
    ];
    if let Some(run) = c.entry_names {
        claim.push(("author", map(vec![("run", Value::text(run))])));
    }
    let claim = map(claim);
    let a = UnsignedAttestation {
        subject: raw(&decided).hash,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(90_002),
        extra: BTreeMap::new(),
    }
    .issue(&issuer())
    .unwrap();
    let issued = fact(
        "attestation.issued",
        vec![("attestation", Value::Link(a.object_cid()))],
    );
    let entry = sign_entry(&issuer(), vec![], at(90_003), issued.cid());
    let checkpoint = sign_entry(&issuer(), vec![], at(95_000), raw(b"a checkpoint"));

    let root_set = hosts(true).to_bytes();
    let bundle = json!({
        "format": DELEGATED_ACT_FORM,
        "record": {
            "entry": hex(&entry.canonical_bytes()),
            "fact": hex(&issued.canonical_bytes()),
            "attestation": hex(&a.canonical_bytes()),
            "claim": hex(&encode(&claim)),
            "act": hex(&decided),
        },
        "chain": {
            "format": CHAIN_FORM,
            "tenant": TENANT,
            "links": [{"link": hex(&link), "act": hex(&set), "assertion": assertion(&set)}],
        },
        "grant": {"act": hex(&grant), "assertion": assertion(&grant)},
        "revocations": [],
        "checkpoint": {"entry": hex(&checkpoint.canonical_bytes())},
        "evidence": evidence,
        "rootSet": hex(&root_set),
    });
    let credential = &passkey_members(&grant)[1].1;
    let pins = Pins {
        cell: CELL.into(),
        repository: repository(),
        verifier: "0.5.0".into(),
        credentials: vec![Pinned {
            owner: OWNER.into(),
            credential: Credential {
                id: bytes_of(credential, "id"),
                cose_key: bytes_of(credential, "cose_key"),
            },
        }],
        root_set: Some(sha256_hex(&root_set)),
        delegated: true,
    };
    (bundle, pins)
}

pub fn read(
    bundle: &Json,
    pins: &Pins,
    tree: Option<&CandidateTree>,
) -> Result<Judged, &'static str> {
    DelegatedAct::read(&serde_json::to_vec(bundle).unwrap(), pins).map(|b| b.judge(pins, tree))
}

/// What the gate would answer.
pub fn answer(c: &Change) -> Judged {
    let (bundle, pins) = made(c, None);
    read(&bundle, &pins, c.tree.as_ref()).expect("the bundle is one record")
}
