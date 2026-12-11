//! The ratification record (spec 130 section 3.3).
//!
//! `spec ratify` records which bytes of a draft the owner ratified: the
//! SHA-256 of `specs/<spec-id>/spec.md` at a named commit of the default
//! branch. The record is its own kind in the repository's run record, beside
//! the `halt` kind of spec 050: hash-linked, fsynced before acknowledge, and
//! out of a supervised process's reach. The run fold skips the kind; the fold
//! here reads nothing else.
//!
//! The record ratifies nothing (spec 130 section 3.9, I-1). It is evidence of
//! which text was read, beside the owner's approval of the review exception,
//! which stays the ratification of record.
//!
//! `land ratify` delivers the record in force as one commit, one branch and
//! one pull request (section 3.6). Each of those effects is bracketed here by
//! a `ratification-delivery` record of the same kind: an `intent`, then
//! `done` or `failed`.
//!
//! The fold fails closed, as the halt fold does: a ratification record that
//! does not parse, or a chain that ended mid-record, is unreadable, and no
//! record is then in force.

use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde::{Deserialize, Serialize};

/// The subject a ratification record carries.
pub const SUBJECT: &str = "ratification";

/// The construction of the binding digest: platform draft 012's `specDigest`
/// construction, the SHA-256 of the file's bytes.
pub const CONSTRUCTION: &str = "file-bytes-sha256";

/// The reason word of a record that cannot be folded.
pub const UNREADABLE: &str = "ratification-state-unreadable";

/// Where `spec_id`'s text lives in a tree.
#[must_use]
pub fn spec_path(spec_id: &str) -> String {
    format!("specs/{spec_id}/spec.md")
}

/// Whether `spec_id` is one path component a tree can hold: not empty, no
/// separator, no `.` or `..`, and nothing a Git revision expression reads as
/// syntax. An id outside that set names no spec.
#[must_use]
pub fn is_spec_id(spec_id: &str) -> bool {
    !spec_id.is_empty()
        && spec_id != "."
        && spec_id != ".."
        && spec_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The SHA-256 of some `spec.md` bytes, lowercase hex: the binding.
#[must_use]
pub fn file_digest(bytes: &[u8]) -> String {
    statecraft_environment::digest::digest_bytes(bytes)
}

/// Whether `value` is a SHA-256 as this record spells one: 64 lowercase
/// hexadecimal digits.
#[must_use]
pub fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The one word an `act` member holds when no act was carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unsigned {
    /// A desk ratification: the operator is a typed name and no act verified.
    #[serde(rename = "not-recorded")]
    NotRecorded,
}

/// A relayed act this host verified (section 3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifiedAct {
    /// The act's id.
    pub id: String,
    /// `idp` or `passkey` (platform draft 009 B-7).
    pub assurance: String,
    /// The credential id, for `passkey` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    /// The digest of the human-act record the host verified.
    pub record: String,
}

/// The record's `act` member: `not-recorded`, or the act this host verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Act {
    /// No act was carried.
    Unsigned(Unsigned),
    /// The verified act.
    Verified(VerifiedAct),
}

impl Act {
    /// A desk ratification's member.
    #[must_use]
    pub fn not_recorded() -> Self {
        Act::Unsigned(Unsigned::NotRecorded)
    }

    /// The value of the pull request's `Statecraft-Ratification-Act` line
    /// (section 3.7): an identifier and a closed word, or `not-recorded`.
    #[must_use]
    pub fn body_value(&self) -> String {
        match self {
            Act::Unsigned(_) => "not-recorded".to_string(),
            Act::Verified(act) => format!("{} assurance {}", act.id, act.assurance),
        }
    }
}

/// What a ratification record holds (section 3.3). Decoded strictly, so a
/// record with a member this product does not know is unreadable rather than
/// half-read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ratification {
    /// The spec id.
    pub spec: String,
    /// The commit `--head` resolved to.
    pub head: String,
    /// The SHA-256 of the file's bytes at that commit: the binding.
    pub sha256: String,
    /// The file's Git blob identifier at that commit, in the repository's
    /// object format. Recorded for Git readers; nothing compares on it.
    pub blob: String,
    /// As supplied, and not authenticated.
    pub operator: String,
    /// As supplied.
    pub reason: String,
    /// `not-recorded`, or the act this host verified.
    pub act: Act,
    /// The time of the append, RFC 3339 UTC.
    pub at: String,
}

/// A ratification record as the fold read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorded {
    /// The record's position in the chain.
    pub position: usize,
    /// The record digest: the SHA-256 of the record's payload as stored.
    pub digest: String,
    /// What it holds.
    #[serde(flatten)]
    pub detail: Ratification,
}

/// Why no ratification state can be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the ratification record cannot be read: {detail}")]
pub struct Unreadable {
    /// What does not read.
    pub detail: String,
}

pub(crate) fn digest(payload: &serde_json::Value) -> String {
    statecraft_environment::digest::digest_bytes(&serde_json::to_vec(payload).unwrap_or_default())
}

/// Every ratification record in the chain, oldest first.
///
/// Reads the raw records, not [`Chain::entries`]: that decoder discards what
/// it cannot decode, and a ratification record that does not decode is the
/// very thing this fold must report.
///
/// # Errors
///
/// [`Unreadable`] for a torn tail or a ratification record that does not
/// parse.
pub fn fold(chain: &Chain) -> Result<Vec<Recorded>, Unreadable> {
    if let Some(t) = chain.torn_tail() {
        return Err(Unreadable {
            detail: format!(
                "the record ends mid-entry: {} incomplete byte(s) at offset {}",
                t.bytes, t.offset
            ),
        });
    }
    let mut out = Vec::new();
    for (position, record) in chain.records().iter().enumerate() {
        if record.payload.get("kind").and_then(|k| k.as_str()) != Some("ratification") {
            continue;
        }
        let unreadable = |what: String| Unreadable {
            detail: format!("ratification entry at record {position} {what}"),
        };
        let entry: Entry = serde_json::from_value(record.payload.clone())
            .map_err(|e| unreadable(format!("does not parse: {e}")))?;
        if entry.subject != SUBJECT {
            continue;
        }
        let detail: Ratification = serde_json::from_value(entry.detail)
            .map_err(|e| unreadable(format!("does not parse: {e}")))?;
        if !is_sha256(&detail.sha256) {
            return Err(unreadable("binds no sha256".into()));
        }
        out.push(Recorded {
            position,
            digest: digest(&record.payload),
            detail,
        });
    }
    Ok(out)
}

/// The record in force for `spec_id`: its latest ratification record
/// (section 3.3). A later `spec ratify` of the same spec replaces an earlier
/// one, which is how the owner ratifies again after the text moved.
#[must_use]
pub fn in_force<'a>(records: &'a [Recorded], spec_id: &str) -> Option<&'a Recorded> {
    records.iter().rfind(|r| r.detail.spec == spec_id)
}

/// Append one ratification record and answer it as the fold reads it. The
/// caller holds the repository lock and has made every check of section 3.2;
/// exactly one record is appended and nothing else is written.
///
/// # Errors
///
/// [`RecordError`]; nothing was appended.
pub fn append(chain: &mut Chain, ratification: &Ratification) -> Result<Recorded, RecordError> {
    let unreadable = |detail: String| RecordError::Unreadable {
        path: String::new(),
        line: 0,
        detail,
    };
    if !is_sha256(&ratification.sha256) {
        return Err(unreadable("a ratification binds a sha256".into()));
    }
    let position = chain.records().len();
    let detail = serde_json::to_value(ratification).map_err(|e| unreadable(e.to_string()))?;
    chain.append(
        &format!("{SUBJECT}/{position}"),
        &ratification.at,
        &Entry {
            kind: Kind::Ratification,
            run_id: String::new(),
            attempt: 0,
            subject: SUBJECT.to_string(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        },
    )?;
    Ok(Recorded {
        position,
        digest: digest(&chain.records()[position].payload),
        detail: ratification.clone(),
    })
}

// ------------------------------------------------------------- delivery

/// The subject a `ratification-delivery` record carries (section 3.6).
pub const DELIVERY_SUBJECT: &str = "ratification-delivery";

/// Which effect of `land ratify` a delivery record brackets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    /// The one ratification commit.
    Commit,
    /// The push of `statecraft/ratify/<spec-id>`.
    Push,
    /// The pull request.
    PullRequest,
}

/// One `ratification-delivery` record: an effect's intent, or its outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Delivery {
    /// The digest of the ratification record being delivered.
    pub record: String,
    /// The spec id.
    pub spec: String,
    /// Which effect.
    pub effect: Effect,
    /// `intent` before the effect; `done` or `failed` after it.
    pub state: String,
    /// What the effect records: the commit, its parent, the branch, the
    /// repository, the pull request, a failure's words. Identifiers,
    /// digests and closed words; never the operator's name or reason.
    #[serde(default)]
    pub facts: std::collections::BTreeMap<String, serde_json::Value>,
}

/// Every `ratification-delivery` record in the chain, oldest first.
///
/// # Errors
///
/// [`Unreadable`], as [`fold`].
pub fn deliveries(chain: &Chain) -> Result<Vec<Delivery>, Unreadable> {
    if let Some(t) = chain.torn_tail() {
        return Err(Unreadable {
            detail: format!(
                "the record ends mid-entry: {} incomplete byte(s) at offset {}",
                t.bytes, t.offset
            ),
        });
    }
    let mut out = Vec::new();
    for (position, record) in chain.records().iter().enumerate() {
        if record.payload.get("kind").and_then(|k| k.as_str()) != Some("ratification") {
            continue;
        }
        let unreadable = |what: String| Unreadable {
            detail: format!("ratification entry at record {position} {what}"),
        };
        let entry: Entry = serde_json::from_value(record.payload.clone())
            .map_err(|e| unreadable(format!("does not parse: {e}")))?;
        if entry.subject != DELIVERY_SUBJECT {
            continue;
        }
        let detail: Delivery = serde_json::from_value(entry.detail)
            .map_err(|e| unreadable(format!("does not parse: {e}")))?;
        if !matches!(detail.state.as_str(), "intent" | "done" | "failed") {
            return Err(unreadable(format!(
                "has the unknown state `{}`",
                detail.state
            )));
        }
        out.push(detail);
    }
    Ok(out)
}

/// The facts of the latest settled record of `effect` for the ratification
/// record `record`, when that record is `done` (spec 082 section 3.9's
/// resumption: an effect recorded done is not repeated). A later `failed`
/// outcome, or none, answers `None`; an `intent` alone settles nothing.
#[must_use]
pub fn done<'a>(
    deliveries: &'a [Delivery],
    record: &str,
    effect: Effect,
) -> Option<&'a std::collections::BTreeMap<String, serde_json::Value>> {
    deliveries
        .iter()
        .rfind(|d| d.record == record && d.effect == effect && d.state != "intent")
        .filter(|d| d.state == "done")
        .map(|d| &d.facts)
}

/// Append one `ratification-delivery` record. The caller holds the
/// repository lock.
///
/// # Errors
///
/// [`RecordError`]; nothing was appended.
pub fn append_delivery(
    chain: &mut Chain,
    delivery: &Delivery,
    timestamp: &str,
) -> Result<(), RecordError> {
    let position = chain.records().len();
    let detail = serde_json::to_value(delivery).map_err(|e| RecordError::Unreadable {
        path: String::new(),
        line: 0,
        detail: e.to_string(),
    })?;
    chain.append(
        &format!("{DELIVERY_SUBJECT}/{position}"),
        timestamp,
        &Entry {
            kind: Kind::Ratification,
            run_id: String::new(),
            attempt: 0,
            subject: DELIVERY_SUBJECT.to_string(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        },
    )
}
