//! Spec 154 sections 3.1 to 3.3 against the platform's vector, copied byte for
//! byte from statecrafting/statecraft at
//! 2a9c9373d93dec415026a72365c2f2fb52603865,
//! `crates/statecraft-trust/tests/vectors/execution-block-v1.json` (test keys
//! only). The cell is scripted: it answers what the vector says it answers.

mod support;

use serde_json::{Value, json};
use statecraft_hosted::credential::Credential;
use statecraft_hosted::executions::{self as blocks, Attempt, HUB_REQUIRED, Mint, NoChain};
use statecraft_hosted::http::Http;
use statecraft_hosted::{Origin, hub, sha256_hex};
use std::cell::Cell as Counter;
use support::cell::{Answer, Cell, json as answer};

const VECTOR: &str = include_str!("vectors/execution-block-v1.json");
const VECTOR_SHA256: &str = "39580cde91ba2ed0c6ad7b5c4519bb2123ea92cc3e27dba09ac446116f25e232";

fn vector() -> Value {
    serde_json::from_str(VECTOR).unwrap()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_string()
}

fn attempt(body: &Value) -> Attempt {
    Attempt {
        delegation: text(&body["delegation"]),
        repository: text(&body["repository"]),
        run: text(&body["run"]),
        attempt: body["attempt"].as_u64().unwrap() as u32,
    }
}

fn asked(v: &Value) -> Mint {
    let body: Value = serde_json::from_str(v["mint"]["body"].as_str().unwrap()).unwrap();
    Mint {
        of: attempt(&body),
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

/// A cell that gives the same answer to everything.
fn says(status: u16, body: &str) -> Cell {
    let body = body.to_string();
    Cell::start(Box::new(move |_, _, _| Answer {
        status,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.clone().into_bytes(),
    }))
}

fn origin(cell: &Cell) -> Origin {
    Origin::parse(&cell.origin).unwrap()
}

fn refused(got: Result<String, NoChain>) -> (&'static str, Option<u16>) {
    match got {
        Err(NoChain::Refused(r)) => (r.word, r.status),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_vector_is_the_platforms_byte_for_byte() {
    assert_eq!(sha256_hex(VECTOR.as_bytes()), VECTOR_SHA256);
}

#[test]
fn a_mint_and_a_renewal_send_the_vectors_bytes_and_read_its_chain() {
    let v = vector();
    for name in ["mint", "renewal", "renewal_new_key"] {
        let call = &v[name];
        let cell = says(
            call["status"].as_u64().unwrap() as u16,
            call["response"].as_str().unwrap(),
        );
        let sign = |method: &str, path: &str, body: &[u8]| {
            assert_eq!((method, path), ("POST", call["path"].as_str().unwrap()));
            assert_eq!(body, call["body"].as_str().unwrap().as_bytes());
            Ok(text(&call["header"]))
        };
        let http = Http::new();
        let got = if name == "mint" {
            blocks::mint(&http, &origin(&cell), None, &sign, &asked(&v))
        } else {
            blocks::renew(&http, &origin(&cell), &sign, &asked(&v).of)
        };
        let chain = got.unwrap();
        let said: Value = serde_json::from_str(call["response"].as_str().unwrap()).unwrap();
        assert_eq!(chain, said["chain"], "{name}");
        let parts = [&v["root"]["segments"], &call["block"]["segments"]].map(text);
        assert_eq!(chain, parts.join("."), "{name}");

        let sent = cell.requests();
        assert_eq!(sent.len(), 1, "{name}");
        assert_eq!(sent[0].path, call["path"], "{name}");
        assert_eq!(sent[0].body, call["body"].as_str().unwrap().as_bytes());
        let header = |h: &str| sent[0].header(h);
        assert_eq!(header("statecraft-host-request"), call["header"].as_str());
        assert_eq!(header("statecraft-delegation-chain"), None);
        assert_eq!(header("authorization"), None);
    }
}

#[test]
fn the_persons_bearer_goes_with_a_mint_only_when_given() {
    let v = vector();
    let cell = says(201, v["mint"]["response"].as_str().unwrap());
    let bearer: Credential = serde_json::from_value(json!({
        "origin": cell.origin, "accessToken": "secret-value",
        "expiresIn": 3600, "issuedAt": 1, "scope": hub::HOST_SCOPE,
    }))
    .unwrap();
    let sign = |_: &str, _: &str, _: &[u8]| Ok("signed".to_string());
    let at = origin(&cell);
    blocks::mint(&Http::new(), &at, Some(&bearer), &sign, &asked(&v)).unwrap();
    let sent = cell.requests();
    assert_eq!(sent[0].header("authorization"), Some("Bearer secret-value"));
}

/// Each refusal of the vector gives the word it carries.
#[test]
fn every_refusal_of_the_vector_gives_its_word() {
    let v = vector();
    let cases = v["refused"].as_array().unwrap();
    assert_eq!(cases.len(), 16);
    let sign = |_: &str, _: &str, _: &[u8]| Ok("signed".to_string());
    for c in cases {
        let status = c["status"].as_u64().unwrap() as u16;
        let cell = says(status, c["response"].as_str().unwrap());
        let got = blocks::mint(&Http::new(), &origin(&cell), None, &sign, &asked(&v));
        let (word, under) = refused(got);
        assert_eq!((json!(word), under), (c["word"].clone(), Some(status)));
        assert_eq!(cell.requests().len(), 1, "a refusal is not sent again");
    }
}

/// Section 3.3: what is no listed word is `hub-required` with its status, and
/// the word decides whatever the status of the refusal.
#[test]
fn an_answer_without_a_listed_word_is_hub_required_and_is_never_quoted() {
    let v = vector();
    let sign = |_: &str, _: &str, _: &[u8]| Ok("signed".to_string());
    for (status, body, word) in [
        (
            404,
            json!({"error": "delegation-revoked"}),
            "delegation-revoked",
        ),
        (
            403,
            json!({"error": "delegation-revoked"}),
            "delegation-revoked",
        ),
        (
            409,
            json!({"error": "delegation-lease-held"}),
            "delegation-lease-held",
        ),
        (429, json!({"error": "rate-limited"}), "rate-limited"),
        (
            503,
            json!({"error": "host-request-replay-capacity"}),
            HUB_REQUIRED,
        ),
        (
            503,
            json!({"error": "delegation-revoked"}),
            "delegation-revoked",
        ),
        (503, json!({"error": "rate-limited"}), "rate-limited"),
        (503, json!({}), HUB_REQUIRED),
        (500, json!({}), HUB_REQUIRED),
        (500, json!({"error": "delegation-revoked"}), HUB_REQUIRED),
        (418, json!({"error": "a secret of the cell"}), HUB_REQUIRED),
        (200, json!({"chain": 7}), HUB_REQUIRED),
        (302, json!({"chain": "x"}), HUB_REQUIRED),
    ] {
        let cell = Cell::start(Box::new(move |_, _, _| answer(status, body.clone())));
        let got = blocks::renew(&Http::new(), &origin(&cell), &sign, &asked(&v).of);
        let Err(NoChain::Refused(refusal)) = got else {
            panic!("{status}: {got:?}");
        };
        assert_eq!((refusal.word, refusal.status), (word, Some(status)));
        assert!(!refusal.to_string().contains("secret"), "{refusal}");

        // A mint reads the same word, except under `503`, where every answer
        // is `hub-required`.
        let got = blocks::mint(&Http::new(), &origin(&cell), None, &sign, &asked(&v));
        let word = if status == 503 { HUB_REQUIRED } else { word };
        assert_eq!(refused(got), (word, Some(status)));
    }
}

/// Section 3.1, "A lost answer": once more, with equal members and a new
/// signature. A renewal is the caller's to repeat.
#[test]
fn a_lost_mint_is_repeated_once_and_a_lost_renewal_is_not() {
    let v = vector();
    // A port nothing listens on any more.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = format!("http://127.0.0.1:{}", free.local_addr().unwrap().port());
    drop(free);
    let gone = Origin::parse(&gone).unwrap();
    let signed = Counter::new(0);
    let sign = |_: &str, _: &str, body: &[u8]| {
        signed.set(signed.get() + 1);
        assert!(!body.is_empty());
        Ok(format!("signature-{}", signed.get()))
    };
    let got = blocks::mint(&Http::new(), &gone, None, &sign, &asked(&v));
    assert_eq!(refused(got), (HUB_REQUIRED, None));
    assert_eq!(signed.get(), 2);
    let got = blocks::renew(&Http::new(), &gone, &sign, &asked(&v).of);
    assert_eq!(refused(got), (HUB_REQUIRED, None));
    assert_eq!(signed.get(), 3);
}

#[test]
fn a_host_that_cannot_sign_sends_nothing() {
    let v = vector();
    let cell = says(201, v["mint"]["response"].as_str().unwrap());
    let sign = |_: &str, _: &str, _: &[u8]| Err("host-key-unusable: x".to_string());
    let got = blocks::mint(&Http::new(), &origin(&cell), None, &sign, &asked(&v));
    assert_eq!(got, Err(NoChain::Unsigned("host-key-unusable: x".into())));
    assert!(cell.requests().is_empty());
}

#[test]
fn the_chains_header_line_is_measured_whole() {
    let v = vector();
    let max = v["in"]["chain_line_max"].as_u64().unwrap() as usize;
    assert_eq!(max, blocks::CHAIN_LINE_MAX);
    let room = max - "Statecraft-Delegation-Chain: \r\n".len();
    assert!(blocks::chain_line_fits(&"a".repeat(room)));
    assert!(!blocks::chain_line_fits(&"a".repeat(room + 1)));
}
