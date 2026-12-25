//! Step 3 of platform draft 009 section 3.10 for a `passkey` record: the
//! WebAuthn assertion over the act's challenge, under the credential key the
//! record carries (statecraft-cli spec 121 section 3.6 rule 4).
//!
//! The steps run in the order platform draft 009 section 3.5 lists, and the
//! first that fails names the refusal, by the platform's words:
//!
//! 1. `client-data-mismatch`: `clientDataJSON` is JSON whose `type` is
//!    `webauthn.get`, whose `challenge` is the act's challenge in unpadded
//!    base64url, whose `origin` is the act's `cell` exactly, and whose
//!    `crossOrigin` is absent or `false`. Other members are ignored.
//! 2. `rp-mismatch`: the authenticator data is at least 37 bytes and opens
//!    with SHA-256 of the relying-party id, the `cell` origin's host.
//! 3. `user-not-verified`: the flags carry user presence and user
//!    verification.
//! 4. `credential-unknown` when there is no credential or its id is not the
//!    assertion's; `algorithm-unsupported` for a COSE key outside the four
//!    admitted algorithms or whose key type does not match; `signature-invalid`
//!    for bytes that are not a COSE map, or a signature that does not verify
//!    over `authenticatorData || SHA-256(clientDataJSON)`.
//! 5. `counter-regressed`: a non-zero counter at or below the stored one. A
//!    counter of zero, which synced passkeys report, is never compared, and
//!    with no stored counter there is nothing to compare.
//!
//! The challenge is BLAKE3 of the envelope preimage of the act bytes under
//! the domain `statecraft.human-act`. The signatures are ring's:
//! `ECDSA_P256_SHA256_ASN1`, `ED25519`, `RSA_PSS_2048_8192_SHA256` and
//! `RSA_PKCS1_2048_8192_SHA256`. Pure: no file, clock, entropy or network.

use sha2::{Digest, Sha256};

use crate::hash::Hash;
use crate::sign::{SignDomain, preimage};

/// The domain an act's challenge is taken under.
pub const HUMAN_ACT_DOMAIN: SignDomain = SignDomain("statecraft.human-act");

/// The challenge a passkey signs for `act_bytes`.
pub fn challenge(act_bytes: &[u8]) -> [u8; 32] {
    Hash::of(&preimage(HUMAN_ACT_DOMAIN, act_bytes)).0
}

/// The relying-party id of a `cell` origin: its host, without scheme or
/// port, and an IPv6 literal without its brackets.
pub fn rp_id(cell: &str) -> &str {
    let rest = cell.split_once("://").map_or(cell, |(_, r)| r);
    if let Some(v6) = rest.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    rest.split(':').next().unwrap_or(rest)
}

/// Why an assertion does not verify: the first failing step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertionRefusal {
    /// Step 1.
    ClientDataMismatch,
    /// Step 2.
    RpMismatch,
    /// Step 3.
    UserNotVerified,
    /// Step 4: no credential, or another credential's id.
    CredentialUnknown,
    /// Step 4: an algorithm or key type outside the four admitted.
    AlgorithmUnsupported,
    /// Step 4: not a COSE map, or the signature does not verify.
    SignatureInvalid,
    /// Step 5.
    CounterRegressed,
}

impl AssertionRefusal {
    /// The platform's word.
    pub fn word(self) -> &'static str {
        match self {
            AssertionRefusal::ClientDataMismatch => "client-data-mismatch",
            AssertionRefusal::RpMismatch => "rp-mismatch",
            AssertionRefusal::UserNotVerified => "user-not-verified",
            AssertionRefusal::CredentialUnknown => "credential-unknown",
            AssertionRefusal::AlgorithmUnsupported => "algorithm-unsupported",
            AssertionRefusal::SignatureInvalid => "signature-invalid",
            AssertionRefusal::CounterRegressed => "counter-regressed",
        }
    }
}

/// A WebAuthn assertion, each member as the browser returned it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    /// The credential id.
    pub credential_id: Vec<u8>,
    /// The authenticator data.
    pub authenticator_data: Vec<u8>,
    /// `clientDataJSON`, byte for byte.
    pub client_data_json: Vec<u8>,
    /// The signature.
    pub signature: Vec<u8>,
}

/// The credential the record names: its id and its COSE public key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    /// The credential id.
    pub id: Vec<u8>,
    /// The COSE_Key, as registered.
    pub cose_key: Vec<u8>,
}

/// The admitted algorithms, by COSE identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alg {
    /// ES256 (-7): ECDSA over P-256 with SHA-256.
    Es256,
    /// EdDSA (-8): Ed25519.
    EdDsa,
    /// PS256 (-37): RSASSA-PSS with SHA-256.
    Ps256,
    /// RS256 (-257): RSASSA-PKCS1-v1_5 with SHA-256.
    Rs256,
}

const FLAG_UP: u8 = 0x01;
const FLAG_UV: u8 = 0x04;

/// Verify `assertion` over `challenge` for `cell`, under `credential`, with
/// `last_counter` the credential's stored counter if any. Answers the
/// authenticator's counter.
pub fn verify(
    challenge: &[u8; 32],
    cell: &str,
    assertion: &Assertion,
    credential: Option<&Credential>,
    last_counter: Option<u32>,
) -> Result<u32, AssertionRefusal> {
    if !client_data_matches(challenge, cell, &assertion.client_data_json) {
        return Err(AssertionRefusal::ClientDataMismatch);
    }
    let ad = &assertion.authenticator_data;
    if ad.len() < 37 || ad[..32] != Sha256::digest(rp_id(cell).as_bytes())[..] {
        return Err(AssertionRefusal::RpMismatch);
    }
    if ad[32] & FLAG_UP == 0 || ad[32] & FLAG_UV == 0 {
        return Err(AssertionRefusal::UserNotVerified);
    }
    let credential = credential
        .filter(|c| c.id == assertion.credential_id)
        .ok_or(AssertionRefusal::CredentialUnknown)?;
    let key = CoseKey::parse(&credential.cose_key)?;
    let mut signed = ad.clone();
    signed.extend_from_slice(&Sha256::digest(&assertion.client_data_json));
    key.verify(&signed, &assertion.signature)?;
    let counter = u32::from_be_bytes([ad[33], ad[34], ad[35], ad[36]]);
    if counter != 0 && last_counter.is_some_and(|last| counter <= last) {
        return Err(AssertionRefusal::CounterRegressed);
    }
    Ok(counter)
}

fn client_data_matches(challenge: &[u8; 32], cell: &str, json: &[u8]) -> bool {
    let Ok(serde_json::Value::Object(v)) = serde_json::from_slice::<serde_json::Value>(json) else {
        return false;
    };
    let text = |k: &str| v.get(k).and_then(serde_json::Value::as_str);
    text("type") == Some("webauthn.get")
        && text("challenge") == Some(b64url(challenge).as_str())
        && text("origin") == Some(cell)
        && matches!(
            v.get("crossOrigin"),
            None | Some(serde_json::Value::Bool(false))
        )
}

/// Unpadded base64url.
fn b64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut n = 0u32;
        for (i, b) in chunk.iter().enumerate() {
            n |= u32::from(*b) << (16 - 8 * i);
        }
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 0x3f) as usize]));
        }
    }
    out
}

/// The bytes of an unpadded base64url text, or `None` for a character outside
/// the alphabet, a length no bytes encode to, or stray trailing bits.
pub fn from_b64url(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0u32, 0u32);
    for b in text.bytes() {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        held = (held << 6) | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    (b64url(&out) == text).then_some(out)
}

/// A COSE public key, as far as verification needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoseKey {
    /// The algorithm it was registered under.
    pub alg: Alg,
    material: Material,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Material {
    /// `0x04 || x || y`.
    P256(Vec<u8>),
    Ed25519(Vec<u8>),
    Rsa {
        n: Vec<u8>,
        e: Vec<u8>,
    },
}

impl CoseKey {
    /// Read a COSE_Key. Bytes that are not a definite-length map of integer
    /// keys to integers, byte strings or text, each head in its shortest
    /// form, with no repeated key and no trailing byte, are
    /// `signature-invalid`. An algorithm outside the four, a key type or
    /// curve that does not match it, or a P-256 or Ed25519 coordinate that is
    /// not 32 bytes is `algorithm-unsupported`. An RSA key's size and
    /// exponent are judged by the signature check.
    pub fn parse(bytes: &[u8]) -> Result<CoseKey, AssertionRefusal> {
        let map = int_map(bytes).ok_or(AssertionRefusal::SignatureInvalid)?;
        let get = |k: i64| map.iter().find(|(key, _)| *key == k).map(|(_, v)| v);
        let int = |k: i64| match get(k) {
            Some(Item::Int(v)) => Some(*v),
            _ => None,
        };
        let bytes_at = |k: i64| match get(k) {
            Some(Item::Bytes(v)) => Some(v.clone()),
            _ => None,
        };
        let unsupported = AssertionRefusal::AlgorithmUnsupported;
        let alg = match int(3) {
            Some(-7) => Alg::Es256,
            Some(-8) => Alg::EdDsa,
            Some(-37) => Alg::Ps256,
            Some(-257) => Alg::Rs256,
            _ => return Err(unsupported),
        };
        let material = match alg {
            Alg::Es256 => match (int(1), int(-1), bytes_at(-2), bytes_at(-3)) {
                (Some(2), Some(1), Some(x), Some(y)) if x.len() == 32 && y.len() == 32 => {
                    let mut point = Vec::with_capacity(65);
                    point.push(0x04);
                    point.extend_from_slice(&x);
                    point.extend_from_slice(&y);
                    Material::P256(point)
                }
                _ => return Err(unsupported),
            },
            Alg::EdDsa => match (int(1), int(-1), bytes_at(-2)) {
                (Some(1), Some(6), Some(x)) if x.len() == 32 => Material::Ed25519(x),
                _ => return Err(unsupported),
            },
            Alg::Ps256 | Alg::Rs256 => match (int(1), bytes_at(-1), bytes_at(-2)) {
                (Some(3), Some(n), Some(e)) => Material::Rsa { n, e },
                _ => return Err(unsupported),
            },
        };
        Ok(CoseKey { alg, material })
    }

    /// Verify `signature` over `message` under this key.
    pub fn verify(&self, message: &[u8], signature: &[u8]) -> Result<(), AssertionRefusal> {
        use ring::signature as sig;
        let checked =
            match (&self.material, self.alg) {
                (Material::P256(point), Alg::Es256) => {
                    sig::UnparsedPublicKey::new(&sig::ECDSA_P256_SHA256_ASN1, point)
                        .verify(message, signature)
                }
                (Material::Ed25519(key), Alg::EdDsa) => {
                    sig::UnparsedPublicKey::new(&sig::ED25519, key).verify(message, signature)
                }
                (Material::Rsa { n, e }, Alg::Ps256) => sig::RsaPublicKeyComponents { n, e }
                    .verify(&sig::RSA_PSS_2048_8192_SHA256, message, signature),
                (Material::Rsa { n, e }, Alg::Rs256) => sig::RsaPublicKeyComponents { n, e }
                    .verify(&sig::RSA_PKCS1_2048_8192_SHA256, message, signature),
                _ => return Err(AssertionRefusal::AlgorithmUnsupported),
            };
        checked.map_err(|_| AssertionRefusal::SignatureInvalid)
    }
}

/// One value of a COSE map.
enum Item {
    Int(i64),
    Bytes(Vec<u8>),
    Text,
}

/// A definite-length CBOR map of integer keys, or `None`.
fn int_map(bytes: &[u8]) -> Option<Vec<(i64, Item)>> {
    let mut r = Cursor { bytes, at: 0 };
    let (major, len) = r.head()?;
    if major != 5 {
        return None;
    }
    let mut out: Vec<(i64, Item)> = Vec::new();
    for _ in 0..len {
        let key = r.int()?;
        let item = match r.head()? {
            (0, n) => Item::Int(i64::try_from(n).ok()?),
            (1, n) => Item::Int(-1 - i64::try_from(n).ok()?),
            (2, n) => Item::Bytes(r.take(n)?.to_vec()),
            (3, n) => {
                r.take(n)?;
                Item::Text
            }
            _ => return None,
        };
        if out.iter().any(|(k, _)| *k == key) {
            return None;
        }
        out.push((key, item));
    }
    (r.at == bytes.len()).then_some(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take(&mut self, n: u64) -> Option<&[u8]> {
        let end = self.at.checked_add(usize::try_from(n).ok()?)?;
        let s = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(s)
    }

    fn int(&mut self) -> Option<i64> {
        match self.head()? {
            (0, n) => i64::try_from(n).ok(),
            (1, n) => Some(-1 - i64::try_from(n).ok()?),
            _ => None,
        }
    }

    /// One head in its shortest encoding; an indefinite length or a
    /// reserved additional-information value is refused.
    fn head(&mut self) -> Option<(u8, u64)> {
        let first = *self.take(1)?.first()?;
        let (major, info) = (first >> 5, first & 0x1f);
        let wide = |c: &mut Self, n: u64| -> Option<u64> {
            Some(
                c.take(n)?
                    .iter()
                    .fold(0u64, |acc, b| (acc << 8) | u64::from(*b)),
            )
        };
        let (value, least) = match info {
            0..=23 => (u64::from(info), 0),
            24 => (wide(self, 1)?, 24),
            25 => (wide(self, 2)?, 0x100),
            26 => (wide(self, 4)?, 0x1_0000),
            27 => (wide(self, 8)?, 0x1_0000_0000),
            _ => return None,
        };
        (value >= least).then_some((major, value))
    }
}
