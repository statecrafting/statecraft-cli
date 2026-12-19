//! Statecraft-cli spec 121 section 3.6 rule 4, step 3 of platform draft 009
//! section 3.10: the passkey assertion check against the platform's pinned
//! vector, copied byte for byte from statecrafting/statecraft main at
//! cab5b114a0b3fc36fe92b6ece2c1c71befb47d18,
//! `crates/statecraft-trust/tests/vectors/passkey-assertion-v1.json` (test
//! keys only), and the COSE reader against arbitrary bytes.

use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use statecraft_envelope::hash::Hash;
use statecraft_envelope::passkey::{
    Assertion, AssertionRefusal, CoseKey, Credential, challenge, rp_id, verify,
};

const VECTOR: &[u8] = include_bytes!("vectors/passkey-assertion-v1.json");
const VECTOR_SHA256: &str = "f80171f80b430dd233df6fef0799a5fa58f06c149cc91f8e5272e792decd24d1";

fn vector() -> Json {
    serde_json::from_slice(VECTOR).unwrap()
}

fn hex_at(v: &Json, k: &str) -> Vec<u8> {
    hex::decode(v[k].as_str().unwrap_or_else(|| panic!("{k} is not text"))).unwrap()
}

#[test]
fn the_vector_is_the_platforms_byte_for_byte() {
    assert_eq!(hex::encode(Sha256::digest(VECTOR)), VECTOR_SHA256);
}

#[test]
fn the_challenge_and_rp_id_are_the_vectors() {
    let v = vector();
    let act = hex_at(&v["act"], "act_bytes");
    assert_eq!(Hash::of(&act).0.to_vec(), hex_at(&v["act"], "act_id"));
    assert_eq!(challenge(&act).to_vec(), hex_at(&v["act"], "challenge"));
    let cell = v["cell"].as_str().unwrap();
    assert_eq!(rp_id(cell), v["rp_id"].as_str().unwrap());
    assert_eq!(
        Sha256::digest(rp_id(cell).as_bytes()).to_vec(),
        hex_at(&v, "rp_id_hash")
    );
    assert_eq!(rp_id("https://[::1]:8443"), "::1");
    assert_eq!(rp_id("https://cell.example:8443"), "cell.example");
}

#[test]
fn every_case_gives_its_expected_word() {
    let v = vector();
    let challenge = challenge(&hex_at(&v["act"], "act_bytes"));
    let cell = v["cell"].as_str().unwrap();
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 29);
    let mut words = std::collections::BTreeSet::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let assertion = Assertion {
            credential_id: hex_at(c, "credential_id"),
            authenticator_data: hex_at(c, "authenticator_data"),
            client_data_json: c["client_data_json"].as_str().unwrap().as_bytes().to_vec(),
            signature: hex_at(c, "signature"),
        };
        assert_eq!(
            assertion.client_data_json,
            hex_at(c, "client_data_json_hex")
        );
        let credential = c["registered_credential_id"].as_str().map(|id| Credential {
            id: hex::decode(id).unwrap(),
            cose_key: hex_at(c, "cose_public"),
        });
        let last = c["last_counter"]
            .as_u64()
            .map(|n| u32::try_from(n).unwrap());
        let got = verify(&challenge, cell, &assertion, credential.as_ref(), last);
        let word = match got {
            Ok(counter) => {
                assert_eq!(u64::from(counter), c["counter"].as_u64().unwrap(), "{name}");
                "ok"
            }
            Err(refusal) => refusal.word(),
        };
        assert_eq!(word, c["expect"].as_str().unwrap(), "{name}");
        words.insert(word);
    }
    // All four algorithms verify, and every step's word is reached.
    for name in ["es256-ok", "eddsa-ok", "rs256-ok", "ps256-ok"] {
        assert!(
            cases
                .iter()
                .any(|c| c["name"] == name && c["expect"] == "ok")
        );
    }
    assert_eq!(words.len(), 8, "{words:?}");
}

#[test]
fn a_flipped_byte_anywhere_in_the_signed_message_is_refused() {
    let v = vector();
    let challenge = challenge(&hex_at(&v["act"], "act_bytes"));
    let cell = v["cell"].as_str().unwrap();
    for c in v["cases"].as_array().unwrap() {
        if c["expect"] != "ok" {
            continue;
        }
        let credential = Credential {
            id: hex_at(c, "registered_credential_id"),
            cose_key: hex_at(c, "cose_public"),
        };
        let good = Assertion {
            credential_id: hex_at(c, "credential_id"),
            authenticator_data: hex_at(c, "authenticator_data"),
            client_data_json: hex_at(c, "client_data_json_hex"),
            signature: hex_at(c, "signature"),
        };
        // The counter bytes: a changed counter is not what was signed.
        let mut a = good.clone();
        a.authenticator_data[36] ^= 1;
        assert_eq!(
            verify(&challenge, cell, &a, Some(&credential), None),
            Err(AssertionRefusal::SignatureInvalid),
            "{}",
            c["name"]
        );
        // Extra client data the check ignores is still signed over.
        let mut a = good.clone();
        a.client_data_json.pop();
        a.client_data_json.extend_from_slice(br#","other":"x"}"#);
        assert_eq!(
            verify(&challenge, cell, &a, Some(&credential), None),
            Err(AssertionRefusal::SignatureInvalid),
            "{}",
            c["name"]
        );
    }
}

/// xorshift64*: a fixed, reproducible stream, so a failure names its seed.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The reader answers every input, never panics: arbitrary bytes, and the
/// vector's own keys with bytes flipped, inserted, dropped and truncated.
#[test]
fn the_cose_reader_never_panics_on_arbitrary_bytes() {
    let v = vector();
    let keys: Vec<Vec<u8>> = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| hex_at(c, "cose_public"))
        .collect();
    let mut s = Stream(0x5eed_0121_0003_0001);
    for round in 0..200_000u32 {
        let bytes: Vec<u8> = if round % 2 == 0 {
            let len = s.below(96);
            (0..len).map(|_| s.next() as u8).collect()
        } else {
            let mut k = keys[s.below(keys.len())].clone();
            for _ in 0..=s.below(4) {
                match s.below(4) {
                    0 if !k.is_empty() => {
                        let i = s.below(k.len());
                        k[i] ^= 1 << s.below(8);
                    }
                    1 => {
                        let i = s.below(k.len() + 1);
                        k.insert(i, s.next() as u8);
                    }
                    2 if !k.is_empty() => {
                        let i = s.below(k.len());
                        k.remove(i);
                    }
                    _ => k.truncate(s.below(k.len() + 1)),
                }
            }
            k
        };
        match CoseKey::parse(&bytes) {
            Err(r) => assert!(
                matches!(
                    r,
                    AssertionRefusal::SignatureInvalid | AssertionRefusal::AlgorithmUnsupported
                ),
                "round {round}: {r:?}"
            ),
            // A key that reads verifies or refuses, and never panics either.
            Ok(key) => {
                let _ = key.verify(b"message", &bytes);
            }
        }
    }
}

#[test]
fn the_reader_refuses_the_platforms_malformed_set_with_its_word() {
    // es256-ok's key, reshaped by hand.
    let v = vector();
    let good = hex_at(&v["cases"][0], "cose_public");
    assert!(CoseKey::parse(&good).is_ok());
    let invalid = AssertionRefusal::SignatureInvalid;
    // Not a map, an empty input, a reserved head, a huge declared length.
    for bytes in [
        vec![],
        vec![0x80],
        vec![0xa1, 0x01, 0x1c],
        vec![0xbb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![
            0xa1, 0x01, 0x5b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        ],
        // A text key, a float value, a tag.
        vec![0xa1, 0x61, 0x61, 0x01],
        vec![0xa1, 0x01, 0xf9, 0x00, 0x00],
        vec![0xa1, 0x01, 0xc0, 0x01],
    ] {
        assert_eq!(CoseKey::parse(&bytes), Err(invalid), "{bytes:02x?}");
    }
    // A text value is admitted and ignored.
    let mut with_text = good.clone();
    with_text[0] += 1;
    with_text.extend_from_slice(&[0x20 | 9, 0x61, b'x']);
    assert_eq!(
        CoseKey::parse(&with_text).unwrap(),
        CoseKey::parse(&good).unwrap()
    );
}
