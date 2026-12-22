//! Spec 150 sections 3.1 and 3.2: the `host.request` domain and the signed
//! bytes of a request.
//!
//! Every seed here is a conspicuously public, deterministic test-only value
//! derived from an ASCII label that says so. None is, or may become, a real
//! host key.

use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use statecraft_envelope::cbor;
use statecraft_envelope::host::{
    HostDomain, HostRequest, HostSignatureLine, REPLAY_SKEW_MAX_MS, REPLAY_WINDOW_MAX_MS,
    REQUEST_NONCE_BYTES, verify_host_request,
};
use statecraft_envelope::sign::{
    DOMAIN_ATTESTATION, DOMAIN_COMMIT_KEY_ENROLMENT, DOMAIN_COMMIT_KEY_REVOCATION, DOMAIN_ENTRY,
    DOMAIN_HOST_ENROLMENT, DOMAIN_HOST_REQUEST, DOMAIN_HOST_REVOCATION, DOMAIN_HOST_RUN_RECORD,
    DOMAIN_HOST_RUN_RECORD_SEGMENT, DOMAIN_ISSUER_ENROLMENT, DOMAIN_ISSUER_REVOCATION,
    DOMAIN_ISSUER_ROTATION, SignDomain, Signature, Signer,
};
use statecraft_envelope::value::Value;

const HOST_LABEL: &str = "statecraft TEST-ONLY host key seed: public, never production";
const OTHER_LABEL: &str = "statecraft TEST-ONLY second host key seed: public, never production";
const HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const RECORD_HASH: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

/// 2026-12-16T05:00:00Z in milliseconds.
const T0: u64 = 1_797_397_200_000;
const NONCE: [u8; REQUEST_NONCE_BYTES] = [0x5a; REQUEST_NONCE_BYTES];

const BODY: &[u8] = br#"{"claimed":{"account":"test-only","model":"m-1","provider":"claude-code"},"revision":"r-1"}"#;

/// Every domain other than `host.request`.
const OTHERS: [SignDomain; 11] = [
    DOMAIN_ENTRY,
    DOMAIN_ATTESTATION,
    DOMAIN_ISSUER_ENROLMENT,
    DOMAIN_ISSUER_ROTATION,
    DOMAIN_ISSUER_REVOCATION,
    DOMAIN_HOST_RUN_RECORD,
    DOMAIN_HOST_RUN_RECORD_SEGMENT,
    DOMAIN_HOST_ENROLMENT,
    DOMAIN_HOST_REVOCATION,
    DOMAIN_COMMIT_KEY_ENROLMENT,
    DOMAIN_COMMIT_KEY_REVOCATION,
];

fn signer(label: &str) -> Signer {
    Signer::from_seed(blake3::hash(label.as_bytes()).as_bytes())
}

fn request(host: &Signer, body: &[u8]) -> HostRequest {
    HostRequest::new(
        "POST",
        "/v1/revisions",
        body,
        HOST_ID,
        &host.public(),
        T0,
        NONCE,
        Some([0x11; 32]),
    )
    .unwrap()
}

#[test]
fn the_domain_is_host_request() {
    assert_eq!(DOMAIN_HOST_REQUEST.0, "host.request");
    for d in OTHERS {
        assert_ne!(d, DOMAIN_HOST_REQUEST);
    }
}

#[test]
fn a_request_signature_verifies_under_host_request_and_under_no_other_domain() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    let bytes = r.canonical_bytes();
    let sig = r.sign(&host).unwrap();
    assert!(
        host.public()
            .verify_strict(DOMAIN_HOST_REQUEST, &bytes, &sig)
            .is_ok()
    );
    assert_eq!(
        verify_host_request(&host.public(), &bytes, &sig).unwrap(),
        r
    );
    for d in OTHERS {
        assert!(
            host.public().verify_strict(d, &bytes, &sig).is_err(),
            "a host.request signature verified under {}",
            d.0
        );
    }
}

#[test]
fn a_signature_under_any_other_domain_fails_under_host_request() {
    let host = signer(HOST_LABEL);
    let bytes = request(&host, BODY).canonical_bytes();
    for d in OTHERS {
        let sig = host.sign(d, &bytes);
        assert!(
            verify_host_request(&host.public(), &bytes, &sig).is_err(),
            "a signature under {} verified as host.request",
            d.0
        );
    }
    // A run-record signature, made as spec 127 makes it, over the same bytes.
    let line = HostSignatureLine::sign(
        &host,
        HostDomain::RunRecord,
        HOST_ID,
        &bytes,
        Some(RECORD_HASH),
    )
    .unwrap();
    assert!(
        host.public()
            .verify_strict(DOMAIN_HOST_REQUEST, &bytes, &line.signature)
            .is_err()
    );
    // And `host.request` is not a signature line's domain.
    assert!(HostDomain::parse("host.request").is_err());
}

#[test]
fn the_signed_bytes_are_the_canonical_map_of_exactly_the_decided_members() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    let Value::Map(m) = cbor::decode(&r.canonical_bytes()).unwrap() else {
        panic!("not a map");
    };
    let keys: Vec<&str> = m.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "body_sha256",
            "chain_digest",
            "host_id",
            "key_id",
            "method",
            "nonce",
            "path",
            "signed_at",
        ]
    );
    assert_eq!(m["signed_at"], Value::Int(T0 as i64));
    assert_eq!(m["nonce"], Value::Bytes(NONCE.to_vec()));
    assert_eq!(m["key_id"], Value::Bytes(host.public().id().0.0.to_vec()));
    use sha2::Digest;
    assert_eq!(
        m["body_sha256"],
        Value::Bytes(sha2::Sha256::digest(BODY).to_vec())
    );
    assert_eq!(HostRequest::decode(&r.canonical_bytes()).unwrap(), r);

    // Without a delegation, no chain digest is carried.
    let bare = HostRequest::new(
        "GET",
        "/v1/hub",
        b"",
        HOST_ID,
        &host.public(),
        T0,
        NONCE,
        None,
    )
    .unwrap();
    let Value::Map(m) = cbor::decode(&bare.canonical_bytes()).unwrap() else {
        panic!("not a map");
    };
    assert!(!m.contains_key("chain_digest"));
    assert_eq!(HostRequest::decode(&bare.canonical_bytes()).unwrap(), bare);
}

#[test]
fn changing_the_instant_or_the_nonce_fails_verification() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    let sig = r.sign(&host).unwrap();
    let mut later = r.clone();
    later.signed_at += 1;
    assert!(verify_host_request(&host.public(), &later.canonical_bytes(), &sig).is_err());
    let mut other = r.clone();
    other.nonce[0] ^= 1;
    assert!(verify_host_request(&host.public(), &other.canonical_bytes(), &sig).is_err());
    let mut unchained = r.clone();
    unchained.chain_digest = None;
    assert!(verify_host_request(&host.public(), &unchained.canonical_bytes(), &sig).is_err());
}

#[test]
fn the_claimed_member_is_covered_through_the_body_digest() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    let sig = r.sign(&host).unwrap();
    assert!(r.binds("POST", "/v1/revisions", BODY));

    let changed: &[u8] = br#"{"claimed":{"account":"test-only","model":"m-2","provider":"claude-code"},"revision":"r-1"}"#;
    assert!(!r.binds("POST", "/v1/revisions", changed));
    // The request over the changed body is different bytes, which the
    // signature over the original does not cover.
    let swapped = request(&host, changed);
    assert_ne!(swapped.body_sha256, r.body_sha256);
    assert!(verify_host_request(&host.public(), &swapped.canonical_bytes(), &sig).is_err());
    assert!(!r.binds("PUT", "/v1/revisions", BODY));
    assert!(!r.binds("POST", "/v1/evidence", BODY));
}

#[test]
fn only_the_named_host_key_signs_and_verifies() {
    let host = signer(HOST_LABEL);
    let other = signer(OTHER_LABEL);
    let r = request(&host, BODY);
    assert!(r.sign(&other).is_err());
    let sig = r.sign(&host).unwrap();
    assert!(verify_host_request(&other.public(), &r.canonical_bytes(), &sig).is_err());
}

#[test]
fn decoding_is_strict() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    let Value::Map(m) = cbor::decode(&r.canonical_bytes()).unwrap() else {
        panic!("not a map");
    };
    let with = |k: &str, v: Option<Value>| {
        let mut m = m.clone();
        match v {
            Some(v) => m.insert(k.into(), v),
            None => m.remove(k),
        };
        cbor::encode(&Value::Map(m))
    };
    assert!(HostRequest::decode(&with("extra", Some(Value::Int(1)))).is_err());
    assert!(HostRequest::decode(&with("nonce", None)).is_err());
    assert!(HostRequest::decode(&with("signed_at", None)).is_err());
    assert!(HostRequest::decode(&with("nonce", Some(Value::Bytes(vec![1; 8])))).is_err());
    assert!(HostRequest::decode(&with("method", Some(Value::text("post")))).is_err());
    assert!(HostRequest::decode(&with("path", Some(Value::text("v1/x")))).is_err());
    assert!(HostRequest::decode(&with("host_id", Some(Value::text("HOST")))).is_err());
    assert!(HostRequest::decode(&with("signed_at", Some(Value::Int(-1)))).is_err());
    let mut trailing = r.canonical_bytes();
    trailing.push(0);
    assert!(HostRequest::decode(&trailing).is_err());
}

#[test]
fn the_window_is_capped_at_the_platforms_maximum() {
    let host = signer(HOST_LABEL);
    let r = request(&host, BODY);
    assert!(r.within_window(T0, REPLAY_WINDOW_MAX_MS, REPLAY_SKEW_MAX_MS));
    assert!(r.within_window(T0 + REPLAY_WINDOW_MAX_MS, 300_000, 0));
    assert!(!r.within_window(T0 + REPLAY_WINDOW_MAX_MS + 1, 300_000, 0));
    // A host cannot widen the window by asking for more.
    assert!(!r.within_window(T0 + REPLAY_WINDOW_MAX_MS + 1, u64::MAX, 0));
    // Skew: a request signed ahead of the cell's clock.
    assert!(r.within_window(T0 - REPLAY_SKEW_MAX_MS, 300_000, 60_000));
    assert!(!r.within_window(T0 - REPLAY_SKEW_MAX_MS - 1, 300_000, u64::MAX));
}

/// The platform's vector for the `Statecraft-Host-Request` header (its spec
/// 017 B-2), copied byte for byte from statecrafting/statecraft main at
/// 0ecb48598964557e767c81aa7e61aab6e31d8a6d,
/// `crates/statecraft-trust/tests/vectors/host-request-header-v1.json` (a
/// test-only seed).
const HEADER_VECTOR: &[u8] = include_bytes!("vectors/host-request-header-v1.json");
const HEADER_VECTOR_SHA256: &str =
    "882e22850794cb8adf3af56358fa8f4115aca80ff3532c28d8c9bd28a0f95ebe";

fn header_vector() -> Json {
    assert_eq!(
        hex::encode(Sha256::digest(HEADER_VECTOR)),
        HEADER_VECTOR_SHA256
    );
    serde_json::from_slice(HEADER_VECTOR).unwrap()
}

/// Unpadded base64url, strictly: no padding, no other character and no
/// leftover bit set.
fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (bits < 6 && acc == 0).then_some(out)
}

/// The header's two parts, or `None` for a value out of shape.
fn header_parts(value: &str, vector_in: &Json) -> Option<(Vec<u8>, Signature)> {
    let limit = |k: &str| vector_in[k].as_u64().unwrap() as usize;
    if value.len() > limit("value_max") {
        return None;
    }
    let (request, signature) = value.split_once('.')?;
    if signature.len() != limit("signature_part_len") {
        return None;
    }
    let signature = b64url_decode(signature)?.try_into().ok()?;
    Some((b64url_decode(request)?, Signature(signature)))
}

/// The platform's checks in its order, up to the nonce cache, which is the
/// cell's: this crate's `verify_host_request`, `binds` and `within_window`
/// give each case the vector's word.
#[test]
fn every_case_of_the_platforms_header_vector_gives_its_word() {
    let v = header_vector();
    let host = Signer::from_seed(
        &hex::decode(v["in"]["host_seed"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap(),
    );
    assert_eq!(
        hex::encode(host.public().0),
        v["in"]["host_public_key"].as_str().unwrap()
    );
    let at = |k: &str| v["in"][k].as_u64().unwrap();
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 17);
    for c in cases {
        let t = |k: &str| c[k].as_str().unwrap();
        let body = hex::decode(t("body")).unwrap();
        let chain = *blake3::hash(t("chain").as_bytes()).as_bytes();
        let word = match header_parts(t("header"), &v["in"]) {
            None => "host-request-malformed",
            Some((bytes, signature)) => {
                match verify_host_request(&host.public(), &bytes, &signature) {
                    Ok(r)
                        if r.chain_digest == Some(chain)
                            && r.binds(t("method"), t("target"), &body)
                            && r.within_window(at("now_ms"), at("window_ms"), at("skew_ms")) =>
                    {
                        "ok"
                    }
                    _ => "host-request-invalid",
                }
            }
        };
        assert_eq!(word, t("expect"), "{}", t("name"));
    }
}

/// What this crate signs is what the platform's valid headers carry: the
/// same request built and signed here gives the same bytes and signature.
#[test]
fn this_crate_signs_the_vectors_valid_headers() {
    let v = header_vector();
    let host = Signer::from_seed(&[0x17; 32]);
    let mut valid = 0;
    for c in v["cases"].as_array().unwrap() {
        let t = |k: &str| c[k].as_str().unwrap();
        if t("expect") != "ok" {
            continue;
        }
        valid += 1;
        let (bytes, signature) = header_parts(t("header"), &v["in"]).unwrap();
        let carried = HostRequest::decode(&bytes).unwrap();
        let built = HostRequest::new(
            t("method"),
            t("target"),
            &hex::decode(t("body")).unwrap(),
            v["in"]["host_id"].as_str().unwrap(),
            &host.public(),
            carried.signed_at,
            carried.nonce,
            Some(*blake3::hash(t("chain").as_bytes()).as_bytes()),
        )
        .unwrap();
        assert_eq!(built.canonical_bytes(), bytes, "{}", t("name"));
        assert_eq!(built.sign(&host).unwrap().0, signature.0, "{}", t("name"));
    }
    assert_eq!(valid, 3);
}
