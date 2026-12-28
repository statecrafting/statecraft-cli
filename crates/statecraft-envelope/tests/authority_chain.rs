//! Statecraft-cli spec 172 section 3.6 items 1 and 2: the chain of policy
//! links against the platform's vector, copied byte for byte from
//! statecrafting/statecraft at ee085904f4a1b14cc76d6aa62429bff30db345d5,
//! `crates/statecraft-trust/tests/vectors/authority-chain-v1.json` (test keys
//! only).

use std::collections::BTreeSet;

use serde_json::{Value as Json, json};
use statecraft_envelope::authority_chain::{Chain, ChainLink, Confirmed};
use statecraft_envelope::cell_act::{Pinned, Pins};
use statecraft_envelope::hash::sha256_hex;
use statecraft_envelope::passkey::Credential;

const VECTOR: &str = include_str!("vectors/authority-chain-v1.json");
const VECTOR_SHA256: &str = "d339fa99a7a758812d4c8ba95f96ff1ad1c3d397e6d15b5bace225a38d82e394";

fn vector() -> Json {
    serde_json::from_str(VECTOR).unwrap()
}

fn unhex(v: &Json) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

fn pins(v: &Json) -> Pins {
    Pins {
        cell: v["owners"]["cell"].as_str().unwrap().into(),
        repository: v["repository"].as_str().unwrap().into(),
        verifier: "0.5.0".into(),
        credentials: v["owners"]["owners"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| Pinned {
                owner: o["sub"].as_str().unwrap().into(),
                credential: Credential {
                    id: unhex(&o["credential_id"]),
                    cose_key: unhex(&o["cose_public"]),
                },
            })
            .collect(),
        root_set: None,
        delegated: false,
    }
}

/// A case's bundle with each link's name replaced by the link.
fn bundle(v: &Json, case: &Json) -> Json {
    let mut b = case["bundle"].clone();
    for l in b["links"].as_array_mut().unwrap() {
        *l = v["links"][l.as_str().unwrap()].clone();
    }
    b
}

fn case<'v>(v: &'v Json, name: &str) -> &'v Json {
    let cases = v["cases"].as_array().unwrap();
    cases.iter().find(|c| c["name"] == name).unwrap()
}

fn read(b: &Json, pins: &Pins) -> Result<Chain, &'static str> {
    Chain::read(&serde_json::to_vec(b).unwrap(), pins).map_err(|r| r.word())
}

fn entry(l: &ChainLink) -> Json {
    json!({
        "act": l.act.to_hex(),
        "at": l.at,
        "link": l.link.digest.to_hex(),
        "confirmed_by": match &l.confirmed {
            Confirmed::Reset => json!("reset"),
            Confirmed::Owner { owner, credential } => {
                json!({"sub": owner, "credential_id": hex::encode(credential)})
            }
        },
    })
}

#[test]
fn the_vector_is_the_platforms_byte_for_byte() {
    assert_eq!(sha256_hex(VECTOR.as_bytes()), VECTOR_SHA256);
}

#[test]
fn every_case_gives_the_vectors_reading_or_its_word() {
    let v = vector();
    let pins = pins(&v);
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 37);
    let (mut read_whole, mut words) = (0, BTreeSet::new());
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let got = read(&bundle(&v, c), &pins);
        if c["expect"] != "verifies" {
            let word = got.expect_err(name);
            assert_eq!(word, c["code"], "{name}");
            words.insert(word);
            continue;
        }
        read_whole += 1;
        let chain = got.unwrap_or_else(|w| panic!("{name}: {w}"));
        let want = &c["reading"];
        assert_eq!(chain.tenant, c["bundle"]["tenant"], "{name}");
        let links: Vec<Json> = chain.links.iter().map(entry).collect();
        assert_eq!(json!(links), want["links"], "{name}");
        let overrides: serde_json::Map<String, Json> = chain
            .overrides
            .iter()
            .map(|(r, c)| (r.clone(), c.iter().map(entry).collect()))
            .collect();
        assert_eq!(Json::Object(overrides), want["overrides"], "{name}");
        // The vector's readings are for an act on this repository.
        for at in want["in_force"].as_array().unwrap() {
            let got = chain.in_force_at(at["at"].as_u64().unwrap(), Some(&pins.repository));
            let digest = |l: &ChainLink| l.link.digest.to_hex();
            assert_eq!(json!(got.map(|f| digest(f.tenant))), at["tenant"], "{name}");
            let over = got.and_then(|f| f.over).map(digest);
            assert_eq!(json!(over), at["override"], "{name}");
        }
    }
    assert_eq!(read_whole, 10);
    assert!(words.len() > 10, "{words:?}");
}

#[test]
fn the_order_of_the_links_does_not_matter() {
    let v = vector();
    let pins = pins(&v);
    let whole = bundle(&v, case(&v, "override-left-behind"));
    let mut turned = whole.clone();
    turned["links"].as_array_mut().unwrap().reverse();
    assert_eq!(read(&turned, &pins).unwrap(), read(&whole, &pins).unwrap());
}

#[test]
fn an_override_is_in_force_only_for_its_own_repository() {
    let v = vector();
    let whole = bundle(&v, case(&v, "override-left-behind"));
    let chain = read(&whole, &pins(&v)).unwrap();
    let at = 1_800_000_001_000;
    assert!(
        chain
            .in_force_at(at, Some(&"11".repeat(32)))
            .unwrap()
            .over
            .is_some()
    );
    assert!(
        chain
            .in_force_at(at, Some(&"22".repeat(32)))
            .unwrap()
            .over
            .is_none()
    );
    assert!(chain.in_force_at(at, None).unwrap().over.is_none());
}

type Change<'a> = &'a dyn Fn(&mut Json);

#[test]
fn a_bundle_outside_the_form_is_refused() {
    let v = vector();
    let pins = pins(&v);
    let whole = bundle(&v, case(&v, "override-left-behind"));
    let with = |change: Change<'_>| {
        let mut b = whole.clone();
        change(&mut b);
        read(&b, &pins)
    };
    let upper = whole["links"][0]["link"].as_str().unwrap().to_uppercase();
    let changes: [(&str, Change<'_>); 7] = [
        ("another form", &|b| {
            b["format"] = json!("statecraft/authority-chain/v2")
        }),
        ("an unknown member", &|b| b["note"] = json!(1)),
        ("an unknown link member", &|b| {
            b["links"][0]["note"] = json!(1)
        }),
        ("an unknown assertion member", &|b| {
            b["links"][0]["assertion"]["counter"] = json!(1);
        }),
        ("upper-case hex", &|b| b["links"][0]["link"] = json!(upper)),
        ("half a byte", &|b| b["links"][0]["act"] = json!("a")),
        ("no links member", &|b| {
            b.as_object_mut().unwrap().remove("links");
        }),
    ];
    for (what, change) in changes {
        assert_eq!(with(change), Err("bundle-malformed"), "{what}");
    }
    assert_eq!(
        Chain::read(b"", &pins).map_err(|r| r.word()),
        Err("bundle-malformed")
    );
}

#[test]
fn no_pinned_credential_reads_no_owners_link() {
    let v = vector();
    let whole = bundle(&v, case(&v, "override-left-behind"));
    let mut none = pins(&v);
    none.credentials.clear();
    assert_eq!(read(&whole, &none), Err("credential-not-pinned"));
}
