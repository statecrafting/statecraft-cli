//! The hub's item publish route (spec 129, platform spec 011 sections 3.1 and
//! 3.2): one `open`, `resolve` or `withdraw` of one "Needs you" item.
//!
//! The body is platform spec 011's, which refuses any member it does not
//! name: one entry per call, at most [`MAX_BODY`] bytes, and no publish id.
//! [`Publish::id`] is therefore the publisher's own name for an entry, kept in
//! its ledger. Every value is held to the platform's patterns before it is
//! sent ([`Publish::check`]), so nothing with a space in it, no path and no
//! sentence can leave through here.

use crate::credential::Credential;
use crate::http::{Body, Http, Route};
use crate::{Error, Origin};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const ITEMS: Route = Route {
    method: "POST",
    template: "/api/hub/items",
};

/// The largest publish body the hub reads, in bytes.
pub const MAX_BODY: usize = 64 * 1024;
/// The longest identifier, in bytes.
pub const MAX_IDENT: usize = 256;
/// The longest closed word, in bytes.
pub const MAX_WORD: usize = 64;
/// The longest operator string, in bytes.
pub const MAX_OPERATOR: usize = 254;

/// What a value that fails its pattern is sent as (spec 129 section 3.4).
pub const WITHHELD: &str = "withheld";

/// The three publish operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// The need exists.
    Open,
    /// A record resolved it, or recorded its expiry.
    Resolve,
    /// The need went away.
    Withdraw,
}

/// The item kinds this crate can send. The platform has five more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A held question (spec 080 section 3.4).
    Question,
}

/// How a `resolve` closes the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum As {
    /// A record resolved it with no act from the inbox.
    ResolvedElsewhere,
    /// The source recorded its expiry.
    Expired,
}

/// A record by identity and digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cite {
    /// The record's identity.
    pub id: String,
    /// Its hash, `sha256:<hex>`.
    pub digest: String,
}

/// One entry, as the hub reads it, without the publishing host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publish {
    /// What is published.
    pub op: Op,
    /// The kind.
    pub kind: Kind,
    /// The repository.
    pub repository: String,
    /// The spec, where the record names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    /// The members that key the item within its repository and kind.
    pub source: BTreeMap<String, String>,
    /// The record the need is about.
    pub subject: Cite,
    /// The operator the record names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// The expiry, Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    /// The source's closed words.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub detail: BTreeMap<String, String>,
    /// The record that ended the need, for a `resolve` or a `withdraw`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<Cite>,
    /// How a `resolve` closes the item.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    pub closes: Option<As>,
}

impl Publish {
    /// The item's key on this host: its repository, kind and source, as one
    /// string. The tenant is the hub's.
    pub fn key(&self) -> String {
        json!([self.repository, self.kind, self.source]).to_string()
    }

    /// The publish id (spec 129 R-4): SHA-256 over the kind, key, action,
    /// subject digest and cited digest, in that order. It holds no time and
    /// no counter, so the same need gives the same id from any replay.
    pub fn id(&self) -> String {
        let cited = self.record.as_ref().map(|r| r.digest.as_str());
        let parts = json!([self.kind, self.key(), self.op, self.subject.digest, cited]);
        crate::sha256_hex(parts.to_string().as_bytes())
    }

    /// The first member that breaks the hub's rules for it, if any.
    pub fn check(&self) -> Result<(), &'static str> {
        let rule = |ok: bool, member: &'static str| if ok { Ok(()) } else { Err(member) };
        rule(is_ident(&self.repository), "repository")?;
        rule(self.spec.as_deref().is_none_or(is_ident), "spec")?;
        let members: Vec<&str> = self.source.keys().map(String::as_str).collect();
        rule(
            members == ["attempt", "question", "run"]
                && self.source.values().all(|v| is_ident(v))
                && is_question_id(&self.source["question"]),
            "source",
        )?;
        rule(is_cite(&self.subject), "subject")?;
        rule(self.assignee.as_deref().is_none_or(is_operator), "assignee")?;
        rule(
            self.detail.iter().all(|(k, v)| match k.as_str() {
                "tool" => is_word(v),
                "inputDigest" => is_digest(v),
                _ => false,
            }),
            "detail",
        )?;
        rule(
            self.record.is_some() == (self.op != Op::Open)
                && self.record.as_ref().is_none_or(is_cite),
            "record",
        )?;
        rule(self.closes.is_some() == (self.op == Op::Resolve), "as")
    }
}

fn is_absolute_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with('/')
        || s.starts_with("~/")
        || s.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

/// An identifier: 1 to [`MAX_IDENT`] bytes of printable ASCII, no whitespace,
/// not an absolute path.
pub fn is_ident(s: &str) -> bool {
    (1..=MAX_IDENT).contains(&s.len())
        && s.bytes().all(|c| c.is_ascii_graphic())
        && !is_absolute_path(s)
}

/// `question-` and digits (spec 080 section 3.4).
pub fn is_question_id(s: &str) -> bool {
    is_ident(s)
        && s.strip_prefix("question-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

/// A tool's name as it may be sent: spec 129 section 3.4's pattern, starting
/// with a letter or digit as the hub requires of a word.
pub fn is_word(s: &str) -> bool {
    s.len() <= MAX_WORD
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'-'))
}

/// `sha256:` and 64 lowercase hexadecimal digits.
pub fn is_digest(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

/// An operator string as it may be sent: 1 to [`MAX_OPERATOR`] bytes of
/// printable ASCII, no whitespace, not an absolute path.
pub fn is_operator(s: &str) -> bool {
    s.len() <= MAX_OPERATOR && is_ident(s)
}

fn is_cite(c: &Cite) -> bool {
    is_ident(&c.id) && is_digest(&c.digest)
}

/// What the hub did with an entry it took: `opened`, `unchanged`,
/// `superseded`, `resolved`, `expired`, `withdrawn`, `attached` or `none`,
/// the last two for a close of an item no longer open.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Published {
    /// The hub's word.
    pub outcome: String,
}

/// Why an entry was not acknowledged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotTaken {
    /// `401`: the hub asks for a login.
    LoggedOut,
    /// `404`: the hub does not hold this host for this caller, or the
    /// repository is another tenant's. The hub answers both alike.
    NotFound,
    /// `413` or `422`: this entry is refused, naming its member.
    Entry {
        /// The status.
        status: u16,
        /// The member the hub named, when it is one.
        member: Option<String>,
    },
    /// Any other `4xx`: the caller is refused, not the entry.
    Caller(u16),
    /// `429`: not taken; try later.
    Busy,
    /// No connection was made, so the hub did not receive it.
    Unsent,
    /// A lost, unreadable or `5xx` answer: the hub may have taken it.
    Unanswered,
}

/// Publish one entry for `host_id`. An entry that breaks the hub's own rules
/// is refused here as the hub would refuse it, and not sent.
pub fn publish(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    entry: &Publish,
) -> Result<Published, NotTaken> {
    let refused = |member: &str| NotTaken::Entry {
        status: 422,
        member: Some(member.to_string()),
    };
    if !crate::hub::is_uuid(host_id) {
        return Err(refused("host"));
    }
    entry.check().map_err(refused)?;
    let mut body = serde_json::to_value(entry).expect("serializable");
    body["host"] = json!(host_id);
    let bytes = serde_json::to_vec(&body).expect("serializable");
    if bytes.len() > MAX_BODY {
        return Err(NotTaken::Entry {
            status: 413,
            member: Some("body".to_string()),
        });
    }
    let reply = http
        .send(
            ITEMS,
            &origin.url(ITEMS.template),
            Some(credential.access_token.expose()),
            &[("Accept", "application/json")],
            Body::Bytes {
                content_type: "application/json",
                bytes: &bytes,
            },
        )
        .map_err(|e| match e {
            Error::Failed { why, .. } if never_connected(&why) => NotTaken::Unsent,
            _ => NotTaken::Unanswered,
        })?;
    match reply.status {
        200..=299 => serde_json::from_slice(&reply.body).map_err(|_| NotTaken::Unanswered),
        401 => Err(NotTaken::LoggedOut),
        404 => Err(NotTaken::NotFound),
        429 => Err(NotTaken::Busy),
        status @ (413 | 422) => Err(NotTaken::Entry {
            status,
            member: member_of(&reply.body),
        }),
        status @ 400..=499 => Err(NotTaken::Caller(status)),
        _ => Err(NotTaken::Unanswered),
    }
}

/// Whether [`Http::send`]'s reason says no request left: anything else may
/// have reached the hub.
fn never_connected(why: &str) -> bool {
    [
        "host not found",
        "connection failed",
        "transport: connection refused",
    ]
    .contains(&why)
}

/// The `member` of a refusal, kept only when it reads as a member's name.
fn member_of(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    v.get("member")?
        .as_str()
        .filter(|m| is_word(m))
        .map(str::to_string)
}
