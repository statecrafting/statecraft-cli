//! The host signing key's pure half (spec 127, amending specs 005 and 035).
//!
//! A host signs the exact line bytes of each run-record record, and the exact
//! bytes of a segment manifest, under two host domains. The signature is a
//! line of its own beside the chain, never a member of the bytes it signs. A
//! cell trusts the key only after an owner root enrols it for one host id in
//! a pinned root set of schema version 3.
//!
//! Everything here is a pure function of its arguments, as the rest of the
//! crate is: no file, clock, entropy or network. Custody of the seed, the
//! signature file and the verbs are spec 127's other parts, in the crates
//! that may touch a disk.
//!
//! The pieces, in the order the spec states them:
//!
//! - the two host signing domains and the signature line with its strict
//!   parser (sections 3.3 and 3.4);
//! - the host enrolment and host revocation payloads an owner root signs,
//!   and their detached signature (section 3.5);
//! - [`RootSetV3`]: version 2 with exactly two added members (section 3.5);
//! - [`verify_host_signature`], which answers `signature` and `issuerTrust`
//!   by the table of section 3.6.

use std::collections::BTreeMap;

use crate::Error;
use crate::cbor;
use crate::dimensions::{IssuerTrust, Signature as SignatureStatus};
use crate::hash::{Hash, KeyId};
use crate::hlc::Hlc;
use crate::issuer::{
    Detached, JsonMap, OwnerRootPublic, RecordKind, RootSetV2, VerifiedRootSet, check_hlc,
    check_public_key, decode_canonical, exact_keys, invalid, jint, jobj, jstr, lower_hex,
    strict_hash, strict_hlc, strict_json, strict_public_key, strict_signature, text, to_line,
};
use crate::sign::{
    DOMAIN_HOST_ENROLMENT, DOMAIN_HOST_REVOCATION, DOMAIN_HOST_RUN_RECORD,
    DOMAIN_HOST_RUN_RECORD_SEGMENT, PublicKey, SignDomain, Signature, Signer,
};
use crate::value::{PORTABLE_MAX, Value};

/// The only scope a host enrolment has (spec 127 section 3.5).
pub const SCOPE_HOST: &str = "host";
/// The signature line's schema.
pub const HOST_SIGNATURE_SCHEMA_VERSION: i64 = 1;
/// The root set's wire schema once it can enrol a host.
pub const ROOT_SET_SCHEMA_VERSION_3: i64 = 3;
/// The foreign artifact a signature line travels as (section 3.4 rule 4).
pub const HOST_SIGNATURE_EVIDENCE_TYPE: &str = "statecraft-cli/host-signature";

const RECORD_HASH_PREFIX: &str = "sha256:";

// ---------------------------------------------------------------------------
// The host id
// ---------------------------------------------------------------------------

/// A host id: a UUID in its canonical text form, 36 characters, lowercase
/// hexadecimal in groups of 8, 4, 4, 4 and 12 joined by hyphens. Any other
/// spelling is refused, so one host has one spelling in every payload and
/// signature line (spec 127 section 5, 2026-12-10).
pub fn strict_host_id(s: &str) -> Result<(), Error> {
    let ok = s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => matches!(c, b'0'..=b'9' | b'a'..=b'f'),
        });
    if ok {
        Ok(())
    } else {
        Err(invalid("host_id is not a lowercase hyphenated UUID"))
    }
}

// ---------------------------------------------------------------------------
// The signing domains
// ---------------------------------------------------------------------------

/// The two domains a host key signs under, and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostDomain {
    /// One record's line bytes, without the terminating newline.
    RunRecord,
    /// A segment manifest's exact bytes.
    RunRecordSegment,
}

impl HostDomain {
    /// The fixed signing domain.
    pub fn domain(self) -> SignDomain {
        match self {
            HostDomain::RunRecord => DOMAIN_HOST_RUN_RECORD,
            HostDomain::RunRecordSegment => DOMAIN_HOST_RUN_RECORD_SEGMENT,
        }
    }

    /// The wire word, which is the domain string.
    pub fn word(self) -> &'static str {
        self.domain().0
    }

    /// From the wire word; nothing else is accepted.
    pub fn parse(s: &str) -> Result<Self, Error> {
        Ok(match s {
            "host.run-record" => HostDomain::RunRecord,
            "host.run-record-segment" => HostDomain::RunRecordSegment,
            _ => return Err(invalid("domain is not a host signing domain")),
        })
    }
}

// ---------------------------------------------------------------------------
// The signature line
// ---------------------------------------------------------------------------

/// One line of a chain's signature file (spec 127 section 3.4): exactly the
/// members `domain`, `host_id`, `key_id`, `payload_digest`, `public_key`,
/// `record_hash` (under `host.run-record` only), `schema_version` and
/// `signature`, in that order, with no insignificant whitespace.
///
/// `key_id` is not stored: it is derived from `public_key` when the line is
/// written and checked against it when the line is read. `host_id`,
/// `payload_digest` and `record_hash` are selectors and grant no authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSignatureLine {
    /// Which of the two domains the signature is under.
    pub domain: HostDomain,
    /// The host id the producer claims; checked at enrolment.
    pub host_id: String,
    /// SHA-256 over the signed bytes.
    pub payload_digest: [u8; 32],
    /// The signing key.
    pub public_key: PublicKey,
    /// The record's attest-ledger `record_hash`, under `host.run-record` only.
    pub record_hash: Option<String>,
    /// The signature over the family preimage of the signed bytes.
    pub signature: Signature,
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).into()
}

fn strict_record_hash(s: &str) -> Result<(), Error> {
    let hex = s
        .strip_prefix(RECORD_HASH_PREFIX)
        .ok_or_else(|| invalid("record_hash is not a sha256 record hash"))?;
    lower_hex(hex, 32, "record_hash").map(|_| ())
}

impl HostSignatureLine {
    /// Sign `bytes` under `domain`. For a record, `bytes` is the in-memory
    /// line exactly as it is written to the chain, without its newline, and
    /// `record_hash` is that record's hash; a segment carries none.
    pub fn sign(
        signer: &Signer,
        domain: HostDomain,
        host_id: &str,
        bytes: &[u8],
        record_hash: Option<&str>,
    ) -> Result<Self, Error> {
        let line = HostSignatureLine {
            domain,
            host_id: host_id.to_string(),
            payload_digest: sha256(bytes),
            public_key: signer.public(),
            record_hash: record_hash.map(str::to_string),
            signature: signer.sign(domain.domain(), bytes),
        };
        line.validate()?;
        Ok(line)
    }

    fn validate(&self) -> Result<(), Error> {
        strict_host_id(&self.host_id)?;
        check_public_key(&self.public_key)?;
        match (self.domain, &self.record_hash) {
            (HostDomain::RunRecord, Some(h)) => strict_record_hash(h),
            (HostDomain::RunRecord, None) => Err(invalid(
                "signature line under host.run-record has no record_hash",
            )),
            (HostDomain::RunRecordSegment, Some(_)) => Err(invalid(
                "signature line under host.run-record-segment carries record_hash",
            )),
            (HostDomain::RunRecordSegment, None) => Ok(()),
        }
    }

    /// The signing key's id: BLAKE3-256 of the 32 public-key bytes.
    pub fn key_id(&self) -> KeyId {
        self.public_key.id()
    }

    /// The line's exact bytes, without the newline. These are the bytes a
    /// submission digests (`file-bytes-sha256`).
    ///
    /// Every member is a fixed word, lowercase hexadecimal, a UUID or an
    /// integer, all checked, so no value needs a JSON escape and the bytes
    /// are written directly in ascending key order.
    pub fn line_bytes(&self) -> Vec<u8> {
        let mut s = String::with_capacity(512);
        s.push_str(&format!(
            "{{\"domain\":\"{}\",\"host_id\":\"{}\",\"key_id\":\"{}\",\"payload_digest\":\"{}\",\"public_key\":\"{}\",",
            self.domain.word(),
            self.host_id,
            self.key_id().0.to_hex(),
            hex::encode(self.payload_digest),
            hex::encode(self.public_key.0),
        ));
        if let Some(h) = &self.record_hash {
            s.push_str(&format!("\"record_hash\":\"{h}\","));
        }
        s.push_str(&format!(
            "\"schema_version\":{HOST_SIGNATURE_SCHEMA_VERSION},\"signature\":\"{}\"}}",
            hex::encode(self.signature.0),
        ));
        s.into_bytes()
    }

    /// The bytes appended to the signature file: the line and one LF.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.line_bytes();
        out.push(b'\n');
        out
    }

    /// Parse one line, given without its newline, strictly. Duplicate or
    /// unknown members, a member missing for its domain, `record_hash` under
    /// `host.run-record-segment`, members out of order, insignificant
    /// whitespace, non-canonical hex, a `key_id` not derived from
    /// `public_key` and any other `schema_version` are all refused.
    pub fn parse(line: &[u8]) -> Result<Self, Error> {
        let what = "signature line";
        let v = strict_json(line, what)?;
        let m = jobj(
            &v,
            &[
                "domain",
                "host_id",
                "key_id",
                "payload_digest",
                "public_key",
                "schema_version",
                "signature",
            ],
            &["record_hash"],
            what,
        )?;
        if jint(m, "schema_version", what)? != HOST_SIGNATURE_SCHEMA_VERSION {
            return Err(invalid("signature line schema_version is not 1"));
        }
        let public_key = strict_public_key(jstr(m, "public_key", what)?)?;
        let key_id = strict_hash(jstr(m, "key_id", what)?, "signature line key_id")?;
        if key_id != public_key.id().0 {
            return Err(invalid(
                "signature line key_id is not derived from its public_key",
            ));
        }
        let mut payload_digest = [0u8; 32];
        payload_digest.copy_from_slice(&lower_hex(
            jstr(m, "payload_digest", what)?,
            32,
            "signature line payload_digest",
        )?);
        let parsed = HostSignatureLine {
            domain: HostDomain::parse(jstr(m, "domain", what)?)?,
            host_id: jstr(m, "host_id", what)?.to_string(),
            payload_digest,
            public_key,
            record_hash: match m.get("record_hash") {
                Some(_) => Some(jstr(m, "record_hash", what)?.to_string()),
                None => None,
            },
            signature: strict_signature(jstr(m, "signature", what)?)?,
        };
        parsed.validate()?;
        // One spelling only: member order, the absence of whitespace and the
        // integer's form are all decided by writing the line again.
        if parsed.line_bytes() != line {
            return Err(invalid("signature line is not in its canonical form"));
        }
        Ok(parsed)
    }
}

// ---------------------------------------------------------------------------
// Enrolment and revocation payloads
// ---------------------------------------------------------------------------

/// The two kinds an owner root authorizes about a host key. The kind alone
/// fixes the domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostRecordKind {
    /// A host key enrolment.
    Enrolment,
    /// A host key revocation.
    Revocation,
}

impl HostRecordKind {
    /// The fixed signing domain.
    pub fn domain(self) -> SignDomain {
        match self {
            HostRecordKind::Enrolment => DOMAIN_HOST_ENROLMENT,
            HostRecordKind::Revocation => DOMAIN_HOST_REVOCATION,
        }
    }

    /// The wire word.
    pub fn word(self) -> &'static str {
        match self {
            HostRecordKind::Enrolment => "host-enrolment",
            HostRecordKind::Revocation => "host-revocation",
        }
    }

    /// From the wire word; nothing else is accepted.
    pub fn parse(s: &str) -> Result<Self, Error> {
        Ok(match s {
            "host-enrolment" => HostRecordKind::Enrolment,
            "host-revocation" => HostRecordKind::Revocation,
            _ => return Err(invalid("kind is not host-enrolment or host-revocation")),
        })
    }
}

impl RecordKind for HostRecordKind {
    fn domain(self) -> SignDomain {
        HostRecordKind::domain(self)
    }
    fn word(self) -> &'static str {
        HostRecordKind::word(self)
    }
    fn from_word(s: &str) -> Result<Self, Error> {
        HostRecordKind::parse(s)
    }
}

/// The detached signature over one of the two host kinds: the record of
/// spec 035 section 3.3, with a host kind's word and domain.
pub type HostDetachedSignature = Detached<HostRecordKind>;

/// The host enrolment an owner root signs: the canonical map
/// `{host_id, public_key, scope: "host", not_before, not_after?}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEnrolment {
    /// The host the key is enrolled for.
    pub host_id: String,
    /// The key enrolled.
    pub public_key: PublicKey,
    /// Inclusive start, and the time the owner's authorization is judged at.
    pub not_before: Hlc,
    /// Inclusive end.
    pub not_after: Option<Hlc>,
}

impl HostEnrolment {
    /// The canonical value.
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert("host_id".into(), Value::text(&self.host_id));
        m.insert(
            "public_key".into(),
            Value::text(hex::encode(self.public_key.0)),
        );
        m.insert("scope".into(), Value::text(SCOPE_HOST));
        m.insert("not_before".into(), self.not_before.to_value());
        if let Some(na) = self.not_after {
            m.insert("not_after".into(), na.to_value());
        }
        Value::Map(m)
    }

    /// The exact bytes the owner signs.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        cbor::encode(&self.to_value())
    }

    /// From the value form, strictly.
    pub fn from_value(v: &Value) -> Result<Self, Error> {
        let what = "host enrolment";
        let m = v
            .as_map()
            .ok_or_else(|| invalid("host enrolment is not a map"))?;
        exact_keys(
            m,
            &["host_id", "public_key", "scope", "not_before"],
            &["not_after"],
            what,
        )?;
        if text(m, "scope", what)? != SCOPE_HOST {
            return Err(invalid("host enrolment scope is not host"));
        }
        let e = HostEnrolment {
            host_id: text(m, "host_id", what)?.to_string(),
            public_key: strict_public_key(text(m, "public_key", what)?)?,
            not_before: strict_hlc(&m["not_before"], "host enrolment.not_before")?,
            not_after: m
                .get("not_after")
                .map(|v| strict_hlc(v, "host enrolment.not_after"))
                .transpose()?,
        };
        e.validate()?;
        Ok(e)
    }

    /// Decode the exact canonical bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        Self::from_value(&decode_canonical(bytes, "host enrolment")?)
    }

    /// The host id, key and window rules.
    pub fn validate(&self) -> Result<(), Error> {
        strict_host_id(&self.host_id)?;
        check_public_key(&self.public_key)?;
        check_hlc(self.not_before, "not_before")?;
        if let Some(na) = self.not_after {
            check_hlc(na, "not_after")?;
            if self.not_before > na {
                return Err(invalid("host enrolment window is inverted"));
            }
        }
        Ok(())
    }
}

/// The host revocation an owner root signs: the canonical map
/// `{host_id, key, since, reason}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRevocation {
    /// The host the key was enrolled for.
    pub host_id: String,
    /// The revoked key id.
    pub key: KeyId,
    /// The start of the compromise window, inclusive.
    pub since: Hlc,
    /// Why; nonempty.
    pub reason: String,
}

impl HostRevocation {
    /// The canonical value.
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert("host_id".into(), Value::text(&self.host_id));
        m.insert("key".into(), Value::text(self.key.0.to_hex()));
        m.insert("since".into(), self.since.to_value());
        m.insert("reason".into(), Value::text(&self.reason));
        Value::Map(m)
    }

    /// The exact bytes the owner signs.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        cbor::encode(&self.to_value())
    }

    /// From the value form, strictly.
    pub fn from_value(v: &Value) -> Result<Self, Error> {
        let what = "host revocation";
        let m = v
            .as_map()
            .ok_or_else(|| invalid("host revocation is not a map"))?;
        exact_keys(m, &["host_id", "key", "since", "reason"], &[], what)?;
        let r = HostRevocation {
            host_id: text(m, "host_id", what)?.to_string(),
            key: KeyId(strict_hash(text(m, "key", what)?, "host revocation.key")?),
            since: strict_hlc(&m["since"], "host revocation.since")?,
            reason: text(m, "reason", what)?.to_string(),
        };
        r.validate()?;
        Ok(r)
    }

    /// Decode the exact canonical bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        Self::from_value(&decode_canonical(bytes, "host revocation")?)
    }

    /// The host id, time and reason rules.
    pub fn validate(&self) -> Result<(), Error> {
        strict_host_id(&self.host_id)?;
        check_hlc(self.since, "since")?;
        if self.reason.is_empty() {
            return Err(invalid("host revocation reason is empty"));
        }
        Ok(())
    }
}

/// A decoded payload of either host kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostPayload {
    /// An enrolment.
    Enrolment(HostEnrolment),
    /// A revocation.
    Revocation(HostRevocation),
}

impl HostPayload {
    /// Decode exact canonical bytes as the given kind; the kind is never read
    /// from the bytes.
    pub fn decode(kind: HostRecordKind, bytes: &[u8]) -> Result<Self, Error> {
        Ok(match kind {
            HostRecordKind::Enrolment => HostPayload::Enrolment(HostEnrolment::decode(bytes)?),
            HostRecordKind::Revocation => HostPayload::Revocation(HostRevocation::decode(bytes)?),
        })
    }

    /// From the value form (the root set's JSON payload, converted).
    pub fn from_value(kind: HostRecordKind, v: &Value) -> Result<Self, Error> {
        Ok(match kind {
            HostRecordKind::Enrolment => HostPayload::Enrolment(HostEnrolment::from_value(v)?),
            HostRecordKind::Revocation => HostPayload::Revocation(HostRevocation::from_value(v)?),
        })
    }

    /// Its kind.
    pub fn kind(&self) -> HostRecordKind {
        match self {
            HostPayload::Enrolment(_) => HostRecordKind::Enrolment,
            HostPayload::Revocation(_) => HostRecordKind::Revocation,
        }
    }

    /// Its canonical value.
    pub fn to_value(&self) -> Value {
        match self {
            HostPayload::Enrolment(e) => e.to_value(),
            HostPayload::Revocation(r) => r.to_value(),
        }
    }

    /// Its canonical bytes.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        cbor::encode(&self.to_value())
    }

    /// The host the payload names.
    pub fn host_id(&self) -> &str {
        match self {
            HostPayload::Enrolment(e) => &e.host_id,
            HostPayload::Revocation(r) => &r.host_id,
        }
    }

    /// The key the payload is about: the enrolled key or the revoked key.
    pub fn subject_key(&self) -> KeyId {
        match self {
            HostPayload::Enrolment(e) => e.public_key.id(),
            HostPayload::Revocation(r) => r.key,
        }
    }

    /// When the owner's authorization is judged: an enrolment's `not_before`
    /// or a revocation's `since`.
    pub fn authorization_time(&self) -> Hlc {
        match self {
            HostPayload::Enrolment(e) => e.not_before,
            HostPayload::Revocation(r) => r.since,
        }
    }

    /// The decoded public fields, for inspection and reports.
    pub fn to_json(&self) -> serde_json::Value {
        self.to_value().to_json()
    }
}

/// The detached check `issuer-verify` performs on a host kind without a
/// history: strict decoding of the payload and the owner's signature under
/// the kind's fixed domain. A host has no identity fact, so none is bound.
pub fn verify_host_detached(
    root: &OwnerRootPublic,
    kind: HostRecordKind,
    payload: &[u8],
    signature: &HostDetachedSignature,
) -> Result<HostPayload, Error> {
    let decoded = HostPayload::decode(kind, payload)?;
    signature.verify(&root.public_key, kind, payload)?;
    Ok(decoded)
}

// ---------------------------------------------------------------------------
// Root set version 3
// ---------------------------------------------------------------------------

/// One detached root authorization of a host kind stored in the set:
/// `{root_key_id, payload, signature}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAuthorization {
    /// The authorizing root.
    pub root_key_id: KeyId,
    /// The decoded payload.
    pub payload: HostPayload,
    /// The root's signature over the payload's canonical bytes.
    pub signature: Signature,
}

impl HostAuthorization {
    fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert(
            "root_key_id".into(),
            Value::text(self.root_key_id.0.to_hex()),
        );
        m.insert("payload".into(), self.payload.to_value());
        m.insert(
            "signature".into(),
            Value::text(hex::encode(self.signature.0)),
        );
        Value::Map(m)
    }

    fn from_json(v: &serde_json::Value, kind: HostRecordKind) -> Result<Self, Error> {
        let what = "host authorization";
        let m = jobj(v, &["root_key_id", "payload", "signature"], &[], what)?;
        Ok(HostAuthorization {
            root_key_id: KeyId(strict_hash(jstr(m, "root_key_id", what)?, "root_key_id")?),
            payload: HostPayload::from_value(kind, &Value::from_json(&m["payload"])?)?,
            signature: strict_signature(jstr(m, "signature", what)?)?,
        })
    }

    /// As a detached signature record over the canonical payload.
    pub fn detached(&self) -> HostDetachedSignature {
        Detached {
            kind: self.payload.kind(),
            root_key_id: self.root_key_id,
            payload_digest: Hash::of(&self.payload.canonical_bytes()),
            signature: self.signature,
        }
    }
}

/// Root set version 3: version 2 (spec 035 section 3.4) with exactly two
/// added members, `host_enrolments` and `host_revocations`. Every version 2
/// rule holds for the part it shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootSetV3 {
    /// The members shared with version 2.
    pub base: RootSetV2,
    /// Host enrolment authorizations.
    pub host_enrolments: Vec<HostAuthorization>,
    /// Host revocation authorizations.
    pub host_revocations: Vec<HostAuthorization>,
}

impl RootSetV3 {
    /// Parse strictly, as version 2 is parsed, with `schema_version` 3.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let v = strict_json(bytes, "root set")?;
        Self::from_json(&v)
    }

    pub(crate) fn from_json(v: &serde_json::Value) -> Result<Self, Error> {
        let m: &JsonMap = jobj(
            v,
            &[
                "schema_version",
                "root_set_version",
                "origin",
                "owner_roots",
                "enrolments",
                "rotations",
                "revocations",
                "host_enrolments",
                "host_revocations",
            ],
            &[],
            "root set",
        )?;
        if jint(m, "schema_version", "root set")? != ROOT_SET_SCHEMA_VERSION_3 {
            return Err(invalid("root set schema_version is not 3"));
        }
        let auths = |k: &str, kind: HostRecordKind| -> Result<Vec<HostAuthorization>, Error> {
            m[k].as_array()
                .ok_or_else(|| invalid(format!("root set {k} is not an array")))?
                .iter()
                .map(|a| HostAuthorization::from_json(a, kind))
                .collect()
        };
        Ok(RootSetV3 {
            base: RootSetV2::read_members(m)?,
            host_enrolments: auths("host_enrolments", HostRecordKind::Enrolment)?,
            host_revocations: auths("host_revocations", HostRecordKind::Revocation)?,
        })
    }

    /// The canonical value of the complete object.
    pub fn to_value(&self) -> Value {
        let mut m = match self.base.to_value() {
            Value::Map(m) => m,
            _ => BTreeMap::new(),
        };
        m.insert(
            "schema_version".into(),
            Value::Int(ROOT_SET_SCHEMA_VERSION_3),
        );
        for (k, list) in [
            ("host_enrolments", &self.host_enrolments),
            ("host_revocations", &self.host_revocations),
        ] {
            m.insert(
                k.into(),
                Value::Array(list.iter().map(HostAuthorization::to_value).collect()),
            );
        }
        Value::Map(m)
    }

    /// The JSON rendering, written with one trailing newline.
    pub fn to_bytes(&self) -> Vec<u8> {
        to_line(&self.to_value().to_json())
    }

    /// BLAKE3 of the canonical portable-value encoding of the complete
    /// object, host members included: the digest an operator pins.
    pub fn digest(&self) -> Hash {
        Hash::of(&cbor::encode(&self.to_value()))
    }

    /// Verify the complete configuration: everything version 2 verifies,
    /// then every host authorization's root, time and cryptography, and the
    /// host rules of section 3.5. Any defect refuses the whole set.
    pub fn verify(&self) -> Result<VerifiedRootSet, Error> {
        let mut v = self.base.verify()?;
        v.digest = self.digest();
        for a in &self.host_enrolments {
            let HostPayload::Enrolment(e) = &a.payload else {
                return Err(invalid("host_enrolments holds a payload of another kind"));
            };
            v.authorize_host(a)?;
            v.host_enrolment_step(e)?;
            v.hosts.insert(
                e.public_key.id(),
                HostKey {
                    enrolment: e.clone(),
                    revoked: None,
                },
            );
        }
        for a in &self.host_revocations {
            let HostPayload::Revocation(r) = &a.payload else {
                return Err(invalid("host_revocations holds a payload of another kind"));
            };
            v.authorize_host(a)?;
            v.host_revocation_step(r)?;
            if let Some(k) = v.hosts.get_mut(&r.key) {
                k.revoked = Some(r.since);
            }
        }
        Ok(v)
    }
}

/// One enrolled host key in a verified set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKey {
    /// Its enrolment.
    pub enrolment: HostEnrolment,
    /// The start of its compromise window, when it is revoked.
    pub revoked: Option<Hlc>,
}

impl VerifiedRootSet {
    fn authorize_host(&self, a: &HostAuthorization) -> Result<(), Error> {
        let root = self.check_root(&a.root_key_id, a.payload.authorization_time())?;
        root.public_key.verify_strict(
            a.payload.kind().domain(),
            &a.payload.canonical_bytes(),
            &a.signature,
        )
    }

    /// Whether a host enrolment would extend the set: a pinned root that may
    /// authorize at `not_before`, a key not enrolled already, and a key that
    /// is neither an owner root nor an issuer key. A host id may hold several
    /// keys, with overlapping windows during rotation.
    pub fn check_host_enrolment(
        &self,
        root_key_id: &KeyId,
        e: &HostEnrolment,
    ) -> Result<(), Error> {
        self.check_root(root_key_id, e.not_before)?;
        self.host_enrolment_step(e)
    }

    fn host_enrolment_step(&self, e: &HostEnrolment) -> Result<(), Error> {
        let key = e.public_key.id();
        if self.hosts.contains_key(&key) {
            return Err(invalid("a host key is enrolled more than once"));
        }
        if self.roots.contains_key(&key) {
            return Err(invalid("a host key is an owner root"));
        }
        if self.all_keys().any(|(_, k)| k.key == e.public_key) {
            return Err(invalid("a host key is an issuer key"));
        }
        Ok(())
    }

    /// Whether a host revocation would extend the set: a pinned root that may
    /// authorize at `since`, a key enrolled for that host id, not already
    /// revoked.
    pub fn check_host_revocation(
        &self,
        root_key_id: &KeyId,
        r: &HostRevocation,
    ) -> Result<(), Error> {
        self.check_root(root_key_id, r.since)?;
        self.host_revocation_step(r)
    }

    fn host_revocation_step(&self, r: &HostRevocation) -> Result<(), Error> {
        let k = self
            .hosts
            .get(&r.key)
            .ok_or_else(|| invalid("host revocation names a key with no host enrolment"))?;
        if k.enrolment.host_id != r.host_id {
            return Err(invalid(
                "host revocation names a key enrolled for another host id",
            ));
        }
        if k.revoked.is_some() {
            return Err(invalid("conflicting revocations of one host key"));
        }
        Ok(())
    }

    /// What the set says about a host key that produced a passing signature
    /// naming `host_id`, at an explicit evidence time: `issuerTrust` and the
    /// reason, by the rows of section 3.6 that follow a passing signature.
    /// Only a host enrolment is consulted: an issuer key or an owner root is
    /// never trusted in scope `host`.
    pub fn host_trust(
        &self,
        key: &KeyId,
        host_id: &str,
        at: Option<Hlc>,
    ) -> (IssuerTrust, Option<&'static str>) {
        let Some(k) = self.hosts.get(key) else {
            return (IssuerTrust::Unknown, Some("self-anchored"));
        };
        if k.enrolment.host_id != host_id {
            return (IssuerTrust::Fail, Some("host-id-mismatch"));
        }
        let Some(at) = at else {
            return (IssuerTrust::Unknown, Some("evidence-time-unknown"));
        };
        if let Some(since) = k.revoked
            && at >= since
        {
            return (IssuerTrust::Fail, Some("key-revoked"));
        }
        if at < k.enrolment.not_before {
            return (IssuerTrust::Fail, Some("key-not-yet-effective"));
        }
        if let Some(na) = k.enrolment.not_after
            && at > na
        {
            return (IssuerTrust::Fail, Some("key-expired"));
        }
        (IssuerTrust::Pass, None)
    }
}

// ---------------------------------------------------------------------------
// Verification
// ---------------------------------------------------------------------------

/// The answer of [`verify_host_signature`]: two dimensions and the one
/// reason of section 3.6's table, absent only when both pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostVerdict {
    /// `signature`.
    pub signature: SignatureStatus,
    /// `issuerTrust`.
    pub issuer_trust: IssuerTrust,
    /// Why, for every row but the last.
    pub reason: Option<&'static str>,
}

impl HostVerdict {
    fn of(
        signature: SignatureStatus,
        issuer_trust: IssuerTrust,
        reason: Option<&'static str>,
    ) -> Self {
        HostVerdict {
            signature,
            issuer_trust,
            reason,
        }
    }
}

/// Verify a host signature over `bytes` (spec 127 section 3.6).
///
/// `line` is the signature line without its newline, or `None` when the
/// bytes have none. `roots` is a root set already verified and pinned by the
/// caller, or `None`. `at` is the explicit evidence time; for a record that
/// is its own `timestamp`, read by [`evidence_time`]. No clock is read.
///
/// `issuerTrust` passes only after a passing signature against a key an
/// owner root enrolled for the line's host id and eligible at `at`; the
/// `public_key` the line carries never satisfies trust by itself.
pub fn verify_host_signature(
    bytes: &[u8],
    line: Option<&[u8]>,
    roots: Option<&VerifiedRootSet>,
    at: Option<Hlc>,
) -> HostVerdict {
    use IssuerTrust::Unknown;
    let Some(line) = line else {
        return HostVerdict::of(SignatureStatus::Unsigned, Unknown, Some("unsigned"));
    };
    let Ok(line) = HostSignatureLine::parse(line) else {
        return HostVerdict::of(SignatureStatus::Fail, Unknown, Some("malformed-signature"));
    };
    if line.payload_digest != sha256(bytes) {
        return HostVerdict::of(SignatureStatus::Fail, Unknown, Some("digest-mismatch"));
    }
    if line
        .public_key
        .verify_strict(line.domain.domain(), bytes, &line.signature)
        .is_err()
    {
        return HostVerdict::of(SignatureStatus::Fail, Unknown, Some("bad-signature"));
    }
    let Some(roots) = roots else {
        return HostVerdict::of(SignatureStatus::Pass, Unknown, Some("no-root-set"));
    };
    let (issuer_trust, reason) = roots.host_trust(&line.key_id(), &line.host_id, at);
    HostVerdict::of(SignatureStatus::Pass, issuer_trust, reason)
}

/// A record's evidence time: its RFC 3339 UTC `timestamp`, read as physical
/// milliseconds with logical 0. A fraction is truncated to milliseconds.
/// Anything that is not a UTC instant from 1970 on inside the portable range
/// answers `None`, which a verifier reports as `evidence-time-unknown`.
pub fn evidence_time(timestamp: &str) -> Option<Hlc> {
    let b = timestamp.as_bytes();
    if !timestamp.is_ascii() || b.len() < 20 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<u64> {
        let s = &timestamp[from..to];
        if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let mut rest = &timestamp[19..];
    let mut millis = 0u64;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let mut scale = 100;
        for c in fraction.bytes().take(digits.min(3)) {
            millis += u64::from(c - b'0') * scale;
            scale /= 10;
        }
        rest = &fraction[digits..];
    }
    if rest != "Z" && rest != "+00:00" {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if year < 1970 || day == 0 || day > days_in_month || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    // Days since 1970-01-01 in the proleptic Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y / 400;
    let year_of_era = y - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    let physical = ((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000) + millis;
    if physical > PORTABLE_MAX as u64 {
        return None;
    }
    Some(Hlc::new(physical, 0))
}
