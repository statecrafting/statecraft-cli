//! A relayed `spec.ratify` act and its issuer-signed human-act record, for
//! spec 130 section 3.4's suite. Acts and records are assembled from the
//! envelope crate's own constructors, as spec 121's relay suite assembles
//! them; every seed is a conspicuously public, test-only value. The act
//! file is the form `statecraft_host::relay::act_file_bytes` writes.

#![allow(dead_code)]

#[path = "../../../statecraft-host/tests/support/passkey.rs"]
pub mod passkey;

use base64::Engine;
use serde_json::{Value as Json, json};
use statecraft_envelope::attestation::{
    PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::HUMAN_ACT;
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::entry::{EntryHash, UnsignedEntry};
use statecraft_envelope::fact::FactEnvelope;
use statecraft_envelope::hash::{Cid, Codec, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_envelope::value::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// The issuer's time: 2026-09, long before any run of this suite, so an
/// act's window has always passed by the time of the append.
pub const T0: u64 = 1_790_000_000_000;
/// The cell.
pub const CELL: &str = "https://cell.example";

/// The cell `RepositoryId` the fixture's hosted declaration names.
pub fn repo() -> String {
    "11".repeat(32)
}

fn owner() -> Signer {
    Signer::from_seed(&[7; 32])
}

/// The platform issuer the pin enrols.
pub fn issuer() -> Signer {
    Signer::from_seed(&[9; 32])
}

/// An issuer the pin does not enrol.
pub fn stranger() -> Signer {
    Signer::from_seed(&[11; 32])
}

fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

/// The public pin file enrolling [`issuer`] in the platform scope.
pub fn pin_bytes() -> Vec<u8> {
    let issuer = issuer();
    let fact = identity_created_fact(&issuer.public(), at(0));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(at(0)),
        not_after: None,
    });
    let signature = owner().sign(payload.kind().domain(), &payload.canonical_bytes());
    RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner().public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner().public().id(),
            payload,
            signature,
        }],
        rotations: vec![],
        revocations: vec![],
    }
    .to_bytes()
}

/// Pin [`pin_bytes`] in the host directory under `home`, as `host login
/// --issuer-root` keeps it.
pub fn pin(home: &Path) {
    let dir = statecraft_host::dir::HostDir::new(home.join(".statecraft-host"));
    dir.ensure().unwrap();
    let pin = statecraft_host::pin::Pin::parse(&pin_bytes()).unwrap();
    statecraft_host::pin::store(&dir, &pin).unwrap();
}

/// The hosted declaration naming [`CELL`] and [`repo`].
pub fn declaration() -> String {
    json!({
        "schemaVersion": 1,
        "cell": CELL,
        "repository": repo(),
        "clientId": "native-client",
        "scopes": ["openid"],
    })
    .to_string()
}

/// A `spec.ratify` act, its members changeable before it is encoded.
#[derive(Clone)]
pub struct RatifyAct {
    pub kind: &'static str,
    pub repository: String,
    pub spec: String,
    pub head: String,
    pub construction: &'static str,
    pub digest: String,
    pub decision: &'static str,
}

impl RatifyAct {
    /// The act a phone confirms for `spec` at `head` over `digest`.
    pub fn new(spec: &str, head: &str, digest: &str) -> RatifyAct {
        RatifyAct {
            kind: "spec.ratify",
            repository: repo(),
            spec: spec.into(),
            head: head.into(),
            construction: "file-bytes-sha256",
            digest: digest.into(),
            decision: "approved",
        }
    }

    /// The canonical act bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let digest = Value::map()
            .with("construction", Value::text(self.construction))
            .unwrap()
            .with("value", Value::text(self.digest.clone()))
            .unwrap();
        let subject = Value::map()
            .with("repository", Value::text(self.repository.clone()))
            .unwrap()
            .with("spec", Value::text(self.spec.clone()))
            .unwrap()
            .with("head", Value::text(self.head.clone()))
            .unwrap()
            .with("digest", digest)
            .unwrap();
        encode(
            &Value::map()
                .with("v", Value::int(1).unwrap())
                .unwrap()
                .with("kind", Value::text(self.kind))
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
                .with("decision", Value::text(self.decision))
                .unwrap()
                .with("issued_at", Value::int((T0 + 100) as i64).unwrap())
                .unwrap()
                .with("not_after", Value::int((T0 + 120_100) as i64).unwrap())
                .unwrap(),
        )
    }
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// The act file for `bytes`, its record signed by `signer` at `assurance`:
/// `{ act, actId, record }`.
pub fn act_file(bytes: &[u8], signer: &Signer, assurance: &str) -> Json {
    let members = if assurance == "passkey" {
        passkey::members(bytes, CELL).to_vec()
    } else {
        Vec::new()
    };
    act_file_with(bytes, signer, assurance, members)
}

/// [`act_file`], its claim carrying `members`.
pub fn act_file_with(
    bytes: &[u8],
    signer: &Signer,
    assurance: &str,
    members: Vec<(&'static str, Value)>,
) -> Json {
    let act_id = Hash::of(bytes);
    let mut objects = BTreeMap::new();
    let claim = Value::map()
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
        .with("verified_at", Value::int((T0 + 110) as i64).unwrap())
        .unwrap();
    let claim = members
        .into_iter()
        .fold(claim, |c, (k, v)| c.with(k, v).unwrap());
    objects.insert(cid_of(&claim).to_string_key(), encode(&claim));
    let a = UnsignedAttestation {
        subject: act_id,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(200),
        extra: BTreeMap::new(),
    }
    .issue(signer)
    .unwrap();
    objects.insert(a.object_cid().to_string_key(), a.canonical_bytes());
    let mut fb = BTreeMap::new();
    fb.insert("attestation".into(), Value::Link(a.object_cid()));
    fb.insert("subject".into(), Value::Bytes(act_id.0.to_vec()));
    fb.insert("predicate".into(), Value::text(HUMAN_ACT));
    let fact = FactEnvelope::new("attestation.issued", 1, fb);
    objects.insert(fact.cid().to_string_key(), fact.canonical_bytes());
    let entry = UnsignedEntry::new(
        vec![EntryHash(Hash::of(b"outside the slice"))],
        signer.public().id(),
        at(201),
        fact.cid(),
        BTreeMap::new(),
    )
    .unwrap()
    .sign(signer)
    .unwrap();
    let objects: BTreeMap<String, String> =
        objects.iter().map(|(k, v)| (k.clone(), b64(v))).collect();
    json!({
        "actId": act_id.to_hex(),
        "act": b64(bytes),
        "record": {
            "attestation": a.id().0.to_hex(),
            "entry": b64(&entry.canonical_bytes()),
            "objects": objects,
        },
    })
}
