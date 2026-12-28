//! A relayed human act and the host's check of its record (statecraft-cli
//! spec 121 section 3.6 rule 4, by platform draft 009 section 3.10).
//!
//! Written from the platform's format description (its draft 009 sections
//! 3.1 and 3.7 and draft 010's relayed-act body), never from its code. An act
//! is the canonical DAG-CBOR map the cell built; its id is `Hash::of` its
//! bytes. Its record is the issuer-signed `statecraft/human-act/v1`
//! attestation about that id, carried as the scope entry whose
//! `attestation.issued` fact names it, and the objects the check reads.
//!
//! [`check`] performs section 3.10's steps 1 to 4: the entry and the
//! attestation each verify under an issuer key the pinned root set makes
//! eligible at their own times in the `platform` scope, the attestation is
//! about this act and its claim links these exact bytes, a `passkey`
//! record's WebAuthn assertion verifies under the credential key it carries
//! ([`crate::passkey`]), and the issuer's `verified_at` lies in
//! `[issued_at, not_after]`. It never reads a clock, so an act that arrives
//! late is judged by the issuer's time alone, and it holds no stored sign
//! counter, so step 5's counter comparison is the cell's.
//!
//! Pure, like the rest of this crate: no file, clock, entropy or network.

use std::collections::BTreeMap;

use crate::admission::Assurance;
use crate::attestation::Attestation;
use crate::bundle::{HUMAN_ACT, parse_object_key};
use crate::delegation::PLATFORM_SCOPE;
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Cid, Codec, Hash, KeyId};
use crate::hlc::Hlc;
use crate::issuer::{IssuerEligibility, VerifiedRootSet};
use crate::passkey::{self, AssertionRefusal};
use crate::sign::PublicKey;
use crate::value::Value;

/// A human act's description, read from its canonical bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    /// The bytes, exactly as carried.
    pub bytes: Vec<u8>,
    /// `Hash::of(bytes)`, the `ActId`.
    pub id: Hash,
    /// The act kind, for example `review.hold`.
    pub kind: String,
    /// The cell's origin.
    pub cell: String,
    /// The tenant.
    pub tenant: String,
    /// `actor.sub`.
    pub sub: String,
    /// `actor.operator`, verbatim.
    pub operator: String,
    /// The kind's subject map.
    pub subject: Value,
    /// The decision: a word, or a map with `value` and `scope`.
    pub decision: Value,
    /// The person's reason, when given.
    pub note: Option<String>,
    /// The `disclosure` member as carried: what a policy change gives up.
    pub disclosure: Option<Value>,
    /// When the cell issued the challenge, Unix milliseconds.
    pub issued_at: u64,
    /// `issued_at` plus the act's window, Unix milliseconds.
    pub not_after: u64,
}

fn millis(m: &BTreeMap<String, Value>, k: &str) -> Result<u64, String> {
    match m.get(k) {
        Some(Value::Int(n)) if *n >= 0 => Ok(*n as u64),
        _ => Err(format!("the act's {k} is not a non-negative integer")),
    }
}

fn text<'v>(m: &'v BTreeMap<String, Value>, k: &str, what: &str) -> Result<&'v str, String> {
    m.get(k)
        .and_then(Value::as_text)
        .ok_or_else(|| format!("the {what} has no text {k}"))
}

impl Act {
    /// Read act bytes. Refused unless they decode, re-encode to themselves
    /// (canonical), carry `v` 1 and the members platform draft 009 section
    /// 3.1 requires.
    pub fn parse(bytes: &[u8]) -> Result<Act, String> {
        let v = crate::cbor::decode(bytes).map_err(|e| format!("the act does not decode: {e}"))?;
        if crate::cbor::encode(&v) != bytes {
            return Err("the act bytes are not canonical".into());
        }
        let m = v.as_map().ok_or("the act is not a map")?;
        if m.get("v") != Some(&Value::Int(1)) {
            return Err("the act's v is not 1".into());
        }
        let actor = m
            .get("actor")
            .and_then(Value::as_map)
            .ok_or("the act has no actor")?;
        let note = match m.get("note") {
            None | Some(Value::Null) => None,
            Some(Value::Text(t)) => Some(t.clone()),
            Some(_) => return Err("the act's note is not text".into()),
        };
        Ok(Act {
            bytes: bytes.to_vec(),
            id: Hash::of(bytes),
            kind: text(m, "kind", "act")?.to_string(),
            cell: text(m, "cell", "act")?.to_string(),
            tenant: text(m, "tenant", "act")?.to_string(),
            sub: text(actor, "sub", "actor")?.to_string(),
            operator: text(actor, "operator", "actor")?.to_string(),
            subject: m.get("subject").cloned().ok_or("the act has no subject")?,
            decision: m
                .get("decision")
                .cloned()
                .ok_or("the act has no decision")?,
            note,
            disclosure: m.get("disclosure").cloned(),
            issued_at: millis(m, "issued_at")?,
            not_after: millis(m, "not_after")?,
        })
    }

    /// A text member of the subject.
    pub fn subject_text(&self, key: &str) -> Option<&str> {
        self.subject.as_map()?.get(key)?.as_text()
    }

    /// An integer member of the subject.
    pub fn subject_int(&self, key: &str) -> Option<i64> {
        match self.subject.as_map()?.get(key)? {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// The decision's word: the decision itself when it is text, else its
    /// map's `value`.
    pub fn decision_word(&self) -> Option<&str> {
        match &self.decision {
            Value::Text(t) => Some(t),
            Value::Map(m) => m.get("value")?.as_text(),
            _ => None,
        }
    }

    /// The decision map's `scope`, for the halt and resume kinds.
    pub fn decision_scope(&self) -> Option<&str> {
        self.decision.as_map()?.get("scope")?.as_text()
    }
}

/// The record a relay carries beside the act (platform draft 010 B-9): the
/// human-act attestation's id, the scope entry that records it, and the
/// objects the check reads, keyed by CID: the entry's `attestation.issued`
/// fact, the attestation and its claim, and the act bytes under their raw
/// CID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The attestation's id.
    pub attestation: Hash,
    /// The entry's canonical bytes.
    pub entry: Vec<u8>,
    /// The objects by CID string key.
    pub objects: BTreeMap<String, Vec<u8>>,
}

/// What a record that checks says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The record's assurance: `idp` or `passkey` for a granting act,
    /// `session` for a withdrawing one.
    pub assurance: Assurance,
    /// The issuer's `verified_at`, Unix milliseconds.
    pub verified_at: u64,
    /// For `passkey`, the id of the credential whose assertion verified;
    /// `None` at any other assurance.
    pub credential: Option<Vec<u8>>,
}

/// Why a record does not check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The record is present and does not verify (`signature-invalid`).
    Invalid(String),
    /// A `passkey` record's assertion fails step 3, by the step's word.
    Assertion(AssertionRefusal),
}

impl Refusal {
    /// The word a refusal is answered with on the wire: `signature-invalid`
    /// for any record that is present and does not verify, a failed
    /// assertion included (spec 121 section 3.6 rule 4).
    #[must_use]
    pub fn word(&self) -> &'static str {
        "signature-invalid"
    }

    /// For a failed assertion, its step's word by platform draft 009
    /// section 3.5 (`client-data-mismatch` to `counter-regressed`).
    #[must_use]
    pub fn step(&self) -> Option<AssertionRefusal> {
        match self {
            Refusal::Invalid(_) => None,
            Refusal::Assertion(r) => Some(*r),
        }
    }
}

fn invalid(why: impl Into<String>) -> Refusal {
    Refusal::Invalid(why.into())
}

fn key_for(pinned: &VerifiedRootSet, key: &KeyId, at: Hlc) -> Result<PublicKey, Refusal> {
    match pinned.eligibility(key, at, PLATFORM_SCOPE) {
        IssuerEligibility::Eligible { .. } => pinned
            .issuer_public_key(key)
            .ok_or_else(|| invalid("the pinned root set holds no key for an eligible issuer")),
        IssuerEligibility::Refused(why) => Err(invalid(format!(
            "the signing key is refused by the pinned root set: {why}"
        ))),
        IssuerEligibility::Unknown => {
            Err(invalid("the signing key is unknown to the pinned root set"))
        }
    }
}

fn object<'r>(record: &'r Record, cid: &Cid, what: &str) -> Result<&'r [u8], Refusal> {
    let bytes = record
        .objects
        .get(&cid.to_string_key())
        .ok_or_else(|| invalid(format!("the record carries no {what}")))?;
    if Hash::of(bytes) != cid.hash {
        return Err(invalid(format!(
            "the {what} does not hash to its identifier"
        )));
    }
    Ok(bytes)
}

/// A `passkey` claim's `assertion` and `credential` maps.
pub(crate) fn passkey_members(
    claim: &BTreeMap<String, Value>,
) -> Option<(passkey::Assertion, passkey::Credential)> {
    let bytes = |m: &BTreeMap<String, Value>, k: &str| match m.get(k) {
        Some(Value::Bytes(b)) => Some(b.clone()),
        _ => None,
    };
    let a = claim.get("assertion")?.as_map()?;
    let c = claim.get("credential")?.as_map()?;
    Some((
        passkey::Assertion {
            credential_id: bytes(a, "credential_id")?,
            authenticator_data: bytes(a, "authenticator_data")?,
            client_data_json: bytes(a, "client_data_json")?,
            signature: bytes(a, "signature")?,
        },
        passkey::Credential {
            id: bytes(c, "id")?,
            cose_key: bytes(c, "cose_key")?,
        },
    ))
}

/// The claim of the human-act attestation `record` carries about `act`: the
/// objects hash to their identifiers, the entry records the attestation, and
/// the attestation is about this act and links its exact bytes (platform
/// draft 009 section 3.10 steps 1 and 2). The entry's and the attestation's
/// signatures are verified only under a `pinned` root set.
fn claim_of(
    act: &Act,
    record: &Record,
    pinned: Option<&VerifiedRootSet>,
) -> Result<BTreeMap<String, Value>, Refusal> {
    for key in record.objects.keys() {
        let cid = parse_object_key(key)
            .ok_or_else(|| invalid(format!("object {key} is not an object identifier")))?;
        object(record, &cid, "object")?;
    }
    // Step 1: the entry, then the attestation it records, each under a key
    // the pinned set makes eligible at its own time.
    let entry = Entry::decode(&record.entry)
        .map_err(|e| invalid(format!("the entry does not decode: {e}")))?;
    if let Some(pinned) = pinned {
        let key = key_for(pinned, &entry.body.issuer, entry.body.hlc)?;
        entry
            .verify_signature(&key)
            .map_err(|_| invalid("the entry's signature does not recompute"))?;
    }
    let fact = FactEnvelope::decode(object(record, &entry.body.payload, "entry payload")?)
        .map_err(|e| invalid(format!("the entry payload does not decode: {e}")))?;
    if fact.kind != "attestation.issued" {
        return Err(invalid("the entry does not record an attestation"));
    }
    let Some(Value::Link(att_cid)) = fact.body.get("attestation") else {
        return Err(invalid("the entry's fact names no attestation"));
    };
    let a = Attestation::decode(object(record, att_cid, "attestation")?)
        .map_err(|e| invalid(format!("the attestation does not decode: {e}")))?;
    if a.id().0 != record.attestation {
        return Err(invalid("the entry records another attestation"));
    }
    if let Some(pinned) = pinned {
        let key = key_for(pinned, &a.issuer_key, a.body.at)?;
        a.verify_signature(&key)
            .map_err(|_| invalid("the attestation's signature does not recompute"))?;
    }
    if a.body.predicate.0 != HUMAN_ACT {
        return Err(invalid("the attestation is not a human act"));
    }
    // Step 2: the attestation is about this act, and its claim links these
    // exact bytes.
    if a.body.subject != act.id {
        return Err(invalid("the attestation is about another act"));
    }
    let claim = crate::cbor::decode(object(record, &a.body.claim, "claim")?)
        .map_err(|e| invalid(format!("the claim does not decode: {e}")))?;
    let claim = claim
        .as_map()
        .ok_or_else(|| invalid("the claim is not a map"))?;
    match claim.get("act") {
        Some(Value::Link(c)) if c.codec == Codec::Raw && c.hash == act.id => {}
        _ => return Err(invalid("the claim does not link the act's bytes")),
    }
    Ok(claim.clone())
}

/// [`claim_of`] with no signature of the issuer verified, for a caller that
/// decides by a credential it pins itself (statecraft-cli spec 172 section
/// 3.4).
pub(crate) fn unsigned_claim(
    act: &Act,
    record: &Record,
) -> Result<BTreeMap<String, Value>, Refusal> {
    claim_of(act, record, None)
}

/// Check `record` as the record of `act` under the `pinned` root set, by
/// platform draft 009 section 3.10 steps 1 to 4.
pub fn check(act: &Act, record: &Record, pinned: &VerifiedRootSet) -> Result<Checked, Refusal> {
    let claim = claim_of(act, record, Some(pinned))?;
    let assurance = claim
        .get("assurance")
        .and_then(Value::as_text)
        .and_then(Assurance::parse)
        .ok_or_else(|| invalid("the claim's assurance is not idp, passkey or session"))?;
    let verified_at = match claim.get("verified_at") {
        Some(Value::Int(n)) if *n >= 0 => *n as u64,
        _ => {
            return Err(invalid(
                "the claim's verified_at is not a non-negative integer",
            ));
        }
    };
    // Step 3: a passkey record's assertion, under the key it carries, with
    // no stored counter.
    let mut credential_id = None;
    if assurance == Assurance::Passkey {
        let (assertion, credential) = passkey_members(&claim)
            .ok_or_else(|| invalid("the claim's passkey members are malformed"))?;
        passkey::verify(
            &passkey::challenge(&act.bytes),
            &act.cell,
            &assertion,
            Some(&credential),
            None,
        )
        .map_err(Refusal::Assertion)?;
        credential_id = Some(credential.id);
    }
    // Step 4: the issuer's time, never this host's clock.
    if verified_at < act.issued_at || verified_at > act.not_after {
        return Err(invalid(
            "the issuer's verified_at lies outside [issued_at, not_after]",
        ));
    }
    Ok(Checked {
        assurance,
        verified_at,
        credential: credential_id,
    })
}
