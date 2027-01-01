//! Spec 154 section 3.1: the signed request and the block read from the
//! answer, against the platform's vector
//! (`statecraft-hosted/tests/vectors/execution-block-v1.json`, whose origin
//! and digest `statecraft-hosted/tests/execution_blocks.rs` states).

use serde_json::Value;
use statecraft_cli::execution_block::{self as block, Block};
use statecraft_cli::host_key::SignedRequest;
use statecraft_envelope::host::HostRequest;
use statecraft_envelope::sign::{PublicKey, Signer};
use statecraft_hosted::executions::{Attempt, Mint};

const VECTOR: &str = include_str!("../../statecraft-hosted/tests/vectors/execution-block-v1.json");
const CALLS: [(&str, &str); 3] = [
    ("mint", "host_seed"),
    ("renewal", "host_seed"),
    ("renewal_new_key", "new_host_seed"),
];

fn vector() -> Value {
    serde_json::from_str(VECTOR).unwrap()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_string()
}

fn bytes<const N: usize>(v: &Value) -> [u8; N] {
    hex::decode(v.as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap()
}

fn chain(call: &Value) -> String {
    let said: Value = serde_json::from_str(call["response"].as_str().unwrap()).unwrap();
    text(&said["chain"])
}

fn asked(v: &Value) -> Mint {
    let body: Value = serde_json::from_str(v["mint"]["body"].as_str().unwrap()).unwrap();
    Mint {
        of: Attempt {
            delegation: text(&body["delegation"]),
            repository: text(&body["repository"]),
            run: text(&body["run"]),
            attempt: body["attempt"].as_u64().unwrap() as u32,
        },
        spec: text(&body["spec"]),
        provider: text(&body["provider"]),
        provider_account: text(&body["providerAccount"]),
        operations: body["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(text)
            .collect(),
    }
}

fn key(v: &Value, seed: &str) -> PublicKey {
    Signer::from_seed(&bytes(&v["in"][seed])).public()
}

#[test]
fn a_request_signed_here_is_the_vectors_header() {
    let v = vector();
    for (name, seed) in CALLS {
        let call = &v[name];
        let signer = Signer::from_seed(&bytes(&v["in"][seed]));
        let request = HostRequest::new(
            call["method"].as_str().unwrap(),
            call["path"].as_str().unwrap(),
            call["body"].as_str().unwrap().as_bytes(),
            v["in"]["host_id"].as_str().unwrap(),
            &signer.public(),
            call["now_ms"].as_u64().unwrap(),
            bytes(&call["nonce"]),
            None,
        )
        .unwrap();
        let signed = SignedRequest {
            bytes: request.canonical_bytes(),
            signature: request.sign(&signer).unwrap(),
        };
        assert_eq!(hex::encode(&signed.bytes), call["request_bytes"], "{name}");
        assert_eq!(signed.header(), call["header"], "{name}");
    }
}

#[test]
fn the_block_of_each_answer_is_read_and_is_the_one_asked_for() {
    let v = vector();
    let host = text(&v["in"]["host_id"]);
    for (name, seed) in CALLS {
        let call = &v[name];
        let said = &call["block"]["members"];
        let got = block::read(&chain(call)).unwrap();
        assert_eq!(got.chain_digest, call["chain_digest"], "{name}");
        assert_eq!(got.branch_prefix, said["branchPrefix"], "{name}");
        assert_eq!(got.issued_at, said["issuedAt"], "{name}");
        assert_eq!(got.not_after, said["notAfter"], "{name}");
        let root = v["root"]["members"]["notAfter"].as_u64();
        assert_eq!(got.root_not_after, root, "{name}");
        assert_eq!(hex::encode(got.host_key), said["hostKey"]["hex"], "{name}");
        let current = key(&v, seed).id().0.0;
        assert_eq!(got.is_for(&asked(&v), &host, &current), Ok(()), "{name}");
    }
    // After a rotation the old block does not name the current key.
    let old = block::read(&chain(&v["mint"])).unwrap();
    let new = key(&v, "new_host_seed").id().0.0;
    let why = old.is_for(&asked(&v), &host, &new).unwrap_err();
    assert_eq!(why, "it differs in hostKey");
}

#[test]
fn a_block_for_anything_else_names_what_differs() {
    let v = vector();
    let host = text(&v["in"]["host_id"]);
    let current = key(&v, "host_seed").id().0.0;
    let got = block::read(&chain(&v["mint"])).unwrap();
    type Change = fn(&mut Block);
    let changes: [(&str, Change); 8] = [
        ("host", |b| b.host.push('0')),
        ("repository", |b| b.repository.push('0')),
        ("spec", |b| b.spec.push('0')),
        ("run", |b| b.run.push('0')),
        ("attempt", |b| b.attempt += 1),
        ("provider", |b| b.provider = "anthropic".into()),
        ("providerAccount", |b| b.provider_account = "default".into()),
        ("operations", |b| drop(b.operations.pop())),
    ];
    for (name, change) in changes {
        let mut other = got.clone();
        change(&mut other);
        let why = other.is_for(&asked(&v), &host, &current).unwrap_err();
        assert_eq!(why, format!("it differs in {name}"));
    }
}

#[test]
fn a_chain_that_is_no_block_is_refused_and_never_a_panic() {
    let v = vector();
    let good = chain(&v["mint"]);
    let root = text(&v["root"]["segments"]);
    for bad in [
        String::new(),
        root.clone(),
        format!("{good}.x"),
        // The Root where the block should be.
        format!("{root}.{root}"),
        format!("{root}.!.a.b"),
        format!("{root}.AAAA.a.b"),
        "a".repeat(8000),
    ] {
        assert!(block::read(&bad).is_err(), "{bad:.40}");
    }
}
