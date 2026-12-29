//! Statecraft-cli spec 172 section 3.6 for a `spec.ratify`, against the
//! platform's vector, copied byte for byte from statecrafting/statecraft at
//! 2e280e55ef81db70456461c7c8556d9d7f4635ce,
//! `crates/statecraft-trust/tests/vectors/delegated-act-v1.json` (test keys
//! only). The vector exercises no evidence reader, and this crate has none.

use serde_json::{Map, Value as Json, json};
use statecraft_envelope::cell_act::{Pinned, Pins};
use statecraft_envelope::delegated_act::{
    Answer, DelegatedAct, Judged, MALFORMED, ROOT_SET_NOT_PINNED,
};
use statecraft_envelope::hash::sha256_hex;
use statecraft_envelope::passkey::Credential;

const VECTOR: &str = include_str!("vectors/delegated-act-v1.json");
const VECTOR_SHA256: &str = "54fc3a1548d07e03fc3519ee84d4a8ff2a78165a00ef5b5211b98726268e02d1";

fn vector() -> Json {
    assert_eq!(sha256_hex(VECTOR.as_bytes()), VECTOR_SHA256);
    serde_json::from_str(VECTOR).unwrap()
}

fn unhex(v: &Json) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

fn pins(v: &Json) -> Pins {
    let text = |v: &Json| v.as_str().unwrap().to_string();
    Pins {
        cell: text(&v["owners"]["cell"]),
        repository: text(&v["repository"]),
        verifier: "0.5.0".into(),
        credentials: v["owners"]["owners"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| Pinned {
                owner: text(&o["sub"]),
                credential: Credential {
                    id: unhex(&o["credential_id"]),
                    cose_key: unhex(&o["cose_public"]),
                },
            })
            .collect(),
        root_set: Some(text(&v["root_set"]["sha256"])),
        delegated: true,
    }
}

/// RFC 7396.
fn merge(target: &mut Json, patch: &Json) {
    let Some(patch) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let target = target.as_object_mut().unwrap();
    for (k, v) in patch {
        if v.is_null() {
            target.remove(k);
        } else {
            merge(target.entry(k.clone()).or_insert(Json::Null), v);
        }
    }
}

fn read(bundle: &Json, pins: &Pins) -> Result<Judged, &'static str> {
    DelegatedAct::read(&serde_json::to_vec(bundle).unwrap(), pins).map(|b| b.judge(pins))
}

/// The vector's `parts`, from our answers.
fn parts(j: &Judged) -> Json {
    let word = |a: Answer| json!(a.err().unwrap_or("passes"));
    json!({
        "chain": word(j.chain),
        "policy": j.policy.map(word),
        "mode": j.mode.map(word),
        "grant_assertion": word(j.grant_assertion),
        "grant_delegate": word(j.grant_delegate),
        "grant_scope": word(j.grant_scope),
        "grant_expiry": word(j.grant_expiry),
        "revocations": word(j.revocations),
        "signature": word(j.signature),
        "freshness": word(j.freshness),
        "issuer": word(j.issuer),
    })
}

#[test]
fn every_case_is_refused_as_the_platform_says() {
    let v = vector();
    let pins = pins(&v);
    let mut seen = (0, 0);
    let mut differ = Map::new();
    for c in v["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut bundle = v["whole"].clone();
        merge(&mut bundle, &c["patch"]);
        let (word, got) = match read(&bundle, &pins) {
            Ok(j) => {
                seen.0 += 1;
                // No record is asked of a ratification.
                assert_eq!((j.evidence, j.binding), (Ok(()), Ok(())), "{name}");
                (j.refusal(), parts(&j))
            }
            Err(word) => {
                seen.1 += 1;
                (Some(word), Json::Null)
            }
        };
        let refused = c["refused"].as_array().unwrap();
        if got != c["parts"] || !refused.contains(&json!(word)) {
            differ.insert(
                name.into(),
                json!({"word": word, "got": got, "case": c["parts"]}),
            );
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
    assert_eq!(seen, (22, 16));
}

/// The root set is pinned by the SHA-256 of its bytes, and by nothing else.
#[test]
fn a_root_set_is_read_only_when_its_bytes_are_the_pinned_ones() {
    let v = vector();
    let whole = &v["whole"];
    assert!(read(whole, &pins(&v)).is_ok());
    let other = v["root_set"]["blake3"].as_str().unwrap().to_string();
    for root_set in [None, Some(other)] {
        let pins = Pins {
            root_set,
            ..pins(&v)
        };
        assert_eq!(read(whole, &pins), Err(ROOT_SET_NOT_PINNED));
    }
    // Pinned or not, bytes that are no version 3 set admit nothing.
    let mut bundle = whole.clone();
    bundle["rootSet"] = json!(hex::encode(b"{}"));
    let pins = Pins {
        root_set: Some(sha256_hex(b"{}")),
        ..pins(&v)
    };
    assert_eq!(read(&bundle, &pins), Err(MALFORMED));
}

/// A chain in another form, or with a member it does not have, is no part of the
/// bundle; and a member named twice is refused.
#[test]
fn the_form_is_held_inside_the_chain_and_against_a_repeated_member() {
    let v = vector();
    let pins = pins(&v);
    for patch in [
        json!({"chain": {"format": "statecraft/authority-chain/v2"}}),
        json!({"chain": {"note": "x"}}),
        json!({"grant": {"assertion": null}}),
        json!({"rootSet": null}),
    ] {
        let mut bundle = v["whole"].clone();
        merge(&mut bundle, &patch);
        assert_eq!(read(&bundle, &pins), Err(MALFORMED), "{patch}");
    }
    let text = serde_json::to_string(&v["whole"]).unwrap();
    let twice = text.replacen('{', "{\"revocations\":[],", 1);
    assert_eq!(
        DelegatedAct::read(twice.as_bytes(), &pins).err(),
        Some(MALFORMED)
    );
}

/// An act for another repository or cell than the pinned one is not for this
/// gate, whatever else passes.
#[test]
fn an_act_is_of_the_pinned_cell_and_repository() {
    let v = vector();
    let elsewhere = [
        Pins {
            repository: "2".repeat(64),
            ..pins(&v)
        },
        Pins {
            cell: "https://other.statecraft.test".into(),
            ..pins(&v)
        },
    ];
    for pins in elsewhere {
        let judged = read(&v["whole"], &pins).unwrap();
        assert_eq!(judged.binding, Err("act-not-binding"));
    }
}
