//! The hub's item routes for a host (spec 129, platform spec 011 sections 3.1
//! and 3.2): one `open`, `resolve` or `withdraw` of one "Needs you" item, and
//! the read of the open items the hub holds as published by this host.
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

const PUBLISHED: Route = Route {
    method: "GET",
    template: "/api/hub/items/published",
};

/// The most entries on one page of [`published`] (platform B-13).
pub const PAGE: usize = 200;
/// The most pages [`published`] asks for: ten thousand items, ten times what
/// one host tracks.
pub const MAX_PAGES: usize = 50;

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

/// The member a cell from before 2026-12-23 does not know, and refuses by
/// this name (platform spec 011 section 5).
pub const RECORDED_AT: &str = "recordedAt";

/// The `detail` member of a candidate that names the attempt whose acceptance
/// the item cites (spec 209 R-1).
pub const ATTEMPT: &str = "attempt";
/// What a hub that does not know [`ATTEMPT`] refuses it by (spec 209 R-2).
pub const DETAIL_ATTEMPT: &str = "detail.attempt";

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

/// The item kinds this crate can send. The platform has one more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A held question (spec 080 section 3.4).
    #[default]
    Question,
    /// A failed or unreviewed delivery (spec 087 section 3.2).
    DeliveryFailed,
    /// A loop that stopped (spec 083 section 3.8).
    LoopStopped,
    /// An accepted candidate that waits on a person (spec 082 section 3.11).
    Candidate,
    /// A draft spec at a commit (spec 192 section 3.3).
    Ratify,
}

/// The `nextReason` words a `candidate` item is raised for and may carry.
pub const CANDIDATE_REASONS: [&str; 5] = [
    "mode-operator",
    "hold-not-reworkable",
    "rework-bound",
    "authority-change",
    "not-accepted",
];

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

/// What ended a need: a record, or for a [`Kind::Ratify`] a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cited {
    /// A record.
    Record(Cite),
    /// A commit, by its full id.
    Commit {
        /// The id.
        commit: String,
    },
}

impl From<Cite> for Cited {
    fn from(record: Cite) -> Cited {
        Cited::Record(record)
    }
}

impl Cited {
    fn name(&self) -> &str {
        match self {
            Cited::Record(record) => &record.digest,
            Cited::Commit { commit } => commit,
        }
    }

    fn is_of(&self, kind: Kind) -> bool {
        match self {
            Cited::Record(record) => kind != Kind::Ratify && is_cite(record),
            Cited::Commit { commit } => kind == Kind::Ratify && is_commit(commit),
        }
    }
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
    /// The record the need is about, or a draft's spec id and file digest.
    pub subject: Cite,
    /// The operator the record names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// The expiry, Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    /// The time in the record a stop's subject names, Unix milliseconds.
    #[serde(
        default,
        rename = "recordedAt",
        skip_serializing_if = "Option::is_none"
    )]
    pub recorded_at: Option<u64>,
    /// The source's closed words.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub detail: BTreeMap<String, String>,
    /// What ended the need, for a `resolve` or a `withdraw`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<Cited>,
    /// How a `resolve` closes the item.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    pub closes: Option<As>,
}

impl Publish {
    /// The item's key on this host: its repository, kind and source, as one
    /// string. The tenant is the hub's.
    pub fn key(&self) -> String {
        key(&self.repository, self.kind, &self.source)
    }

    /// The publish id (spec 129 R-4): SHA-256 over the kind, key, action,
    /// subject digest and cited digest, in that order. It holds no time and
    /// no counter, so the same need gives the same id from any replay.
    pub fn id(&self) -> String {
        let cited = self.record.as_ref().map(Cited::name);
        let parts = json!([self.kind, self.key(), self.op, self.subject.digest, cited]);
        crate::sha256_hex(parts.to_string().as_bytes())
    }

    /// The first member that breaks the hub's rules for it, if any.
    pub fn check(&self) -> Result<(), &'static str> {
        let rule = |ok: bool, member: &'static str| if ok { Ok(()) } else { Err(member) };
        rule(is_ident(&self.repository), "repository")?;
        rule(self.spec.as_deref().is_none_or(is_ident), "spec")?;
        rule(self.kind.is_source(&self.source), "source")?;
        rule(is_cite(&self.subject), "subject")?;
        // The platform assigns a draft to nobody.
        rule(
            self.assignee
                .as_deref()
                .is_none_or(|a| self.kind != Kind::Ratify && is_operator(a)),
            "assignee",
        )?;
        // Spec 129 section 3.3 rule 2: only a question expires.
        rule(
            self.expires.is_none() || self.kind == Kind::Question,
            "expires",
        )?;
        rule(
            self.recorded_at.is_none() || self.kind == Kind::LoopStopped,
            RECORDED_AT,
        )?;
        rule(
            self.detail
                .iter()
                .all(|(k, v)| match (self.kind, k.as_str()) {
                    (Kind::Question, "tool") => is_word(v),
                    (Kind::Question, "inputDigest") => is_digest(v),
                    (Kind::DeliveryFailed, "result") => {
                        matches!(v.as_str(), "failed" | "unreviewed")
                    }
                    (Kind::DeliveryFailed | Kind::Candidate, "next") => {
                        matches!(v.as_str(), "decide" | "operator")
                    }
                    (Kind::DeliveryFailed, "nextReason") => is_word(v),
                    (Kind::Candidate, "nextReason") => CANDIDATE_REASONS.contains(&v.as_str()),
                    (Kind::Candidate, ATTEMPT) => is_attempt(v),
                    (Kind::LoopStopped, "stop") => matches!(
                        v.as_str(),
                        "waiting"
                            | "operator-required"
                            | "delivery-failed"
                            | "halted"
                            | "refused"
                            | "failed"
                    ),
                    (Kind::LoopStopped, "reason") => is_word(v),
                    (Kind::LoopStopped, "run") => is_ident(v),
                    (Kind::Ratify, "commit") => is_commit(v),
                    _ => false,
                })
                && (self.kind != Kind::Ratify
                    || self.op != Op::Open
                    || self.detail.contains_key("commit")),
            "detail",
        )?;
        rule(
            self.record.is_some() == (self.op != Op::Open)
                && self.record.as_ref().is_none_or(|r| r.is_of(self.kind)),
            "record",
        )?;
        rule(self.closes.is_some() == (self.op == Op::Resolve), "as")
    }
}

fn key(repository: &str, kind: Kind, source: &BTreeMap<String, String>) -> String {
    json!([repository, kind, source]).to_string()
}

impl Kind {
    /// The kind of the platform's word, where it is one built here.
    fn of(word: &str) -> Option<Kind> {
        match word {
            "question" => Some(Kind::Question),
            "delivery-failed" => Some(Kind::DeliveryFailed),
            "loop-stopped" => Some(Kind::LoopStopped),
            "candidate" => Some(Kind::Candidate),
            "ratify" => Some(Kind::Ratify),
            _ => None,
        }
    }

    fn is_question(&self) -> bool {
        *self == Kind::Question
    }

    /// The members of the source that keys this kind: the platform's
    /// `source_members`, which refuses any other.
    pub fn source_members(self) -> &'static [&'static str] {
        match self {
            Kind::Question => &["run", "attempt", "question"],
            Kind::DeliveryFailed => &["run", "head"],
            Kind::LoopStopped => &["invocation"],
            Kind::Candidate => &["run", "candidate"],
            Kind::Ratify => &["spec"],
        }
    }

    /// Whether `source` has this kind's members and no other.
    fn is_source(self, source: &BTreeMap<String, String>) -> bool {
        let members = self.source_members();
        source.len() == members.len()
            && members.iter().all(|m| source.contains_key(*m))
            && source.values().all(|v| is_ident(v))
            && source.get("question").is_none_or(|q| is_question_id(q))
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

/// An attempt's number as it may be sent: 1 to 10 decimal digits, no leading
/// zero (spec 186 section 3.4).
pub fn is_attempt(s: &str) -> bool {
    (1..=10).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|c| c.is_ascii_digit())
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

/// A commit's full id: 40 or 64 lowercase hexadecimal digits.
pub fn is_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// An operator string as it may be sent: 1 to [`MAX_OPERATOR`] bytes of
/// printable ASCII, no whitespace, not an absolute path.
pub fn is_operator(s: &str) -> bool {
    s.len() <= MAX_OPERATOR && is_ident(s)
}

pub(crate) fn is_cite(c: &Cite) -> bool {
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

impl NotTaken {
    /// An entry refused here, before it was sent, for `member`.
    pub(crate) fn member(member: &str) -> NotTaken {
        NotTaken::Entry {
            status: 422,
            member: Some(member.to_string()),
        }
    }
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
    entry.check().map_err(NotTaken::member)?;
    let body = serde_json::to_value(entry).expect("serializable");
    let reply = post(http, ITEMS, origin, credential, host_id, body)?;
    serde_json::from_slice(&reply).map_err(|_| NotTaken::Unanswered)
}

/// Send `body` to `route` as `host_id`'s: the body of a `2xx`, or why not.
pub(crate) fn post(
    http: &Http,
    route: Route,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    mut body: Value,
) -> Result<Vec<u8>, NotTaken> {
    if !crate::hub::is_uuid(host_id) {
        return Err(NotTaken::member("host"));
    }
    body["host"] = json!(host_id);
    let bytes = serde_json::to_vec(&body).expect("serializable");
    if bytes.len() > MAX_BODY {
        return Err(NotTaken::Entry {
            status: 413,
            member: Some("body".to_string()),
        });
    }
    let body = Body::Bytes {
        content_type: "application/json",
        bytes: &bytes,
    };
    exchange(http, route, &origin.url(route.template), credential, body)
}

/// Send one request and read its status: the body of a `2xx`, or why not.
fn exchange(
    http: &Http,
    route: Route,
    url: &str,
    credential: &Credential,
    body: Body<'_>,
) -> Result<Vec<u8>, NotTaken> {
    let reply = http
        .send(
            route,
            url,
            Some(credential.access_token.expose()),
            &[("Accept", "application/json")],
            body,
        )
        .map_err(|e| match e {
            Error::Failed { why, .. } if never_connected(&why) => NotTaken::Unsent,
            _ => NotTaken::Unanswered,
        })?;
    match reply.status {
        200..=299 => Ok(reply.body),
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

/// An open item of a [`Kind`] the hub holds as published by this host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenItem {
    /// Its kind. One kept before there was a second kind is a question.
    #[serde(default, skip_serializing_if = "Kind::is_question")]
    pub kind: Kind,
    /// Its repository.
    pub repository: String,
    /// Its kind's source.
    pub source: BTreeMap<String, String>,
    /// The digest of the record it is about.
    pub subject_digest: String,
}

impl OpenItem {
    /// Its key, as [`Publish::key`] gives it.
    pub fn key(&self) -> String {
        key(&self.repository, self.kind, &self.source)
    }
}

/// What the hub holds open for this host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// The items. One of a kind that is no [`Kind`] is read and left out:
    /// nothing here derives one, so nothing here can judge it.
    pub items: Vec<OpenItem>,
    /// Whether the last page was reached, within [`MAX_PAGES`] and before
    /// the caller asked for no further one.
    pub complete: bool,
}

/// Why the open items were not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRead {
    /// The hub did not answer the read.
    Not(NotTaken),
    /// It answered something that is not platform B-13's page.
    Unreadable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPage {
    items: Vec<RawItem>,
    #[serde(deserialize_with = "present")]
    next: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawItem {
    item: String,
    kind: String,
    key: RawKey,
    subject_digest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKey {
    #[serde(deserialize_with = "present")]
    repository: Option<String>,
    source: BTreeMap<String, String>,
}

/// A member that may be `null` and may not be missing: a page without `next`
/// must not read as the last one.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(d)
}

const OTHER_KINDS: [&str; 1] = ["host-update"];

fn page(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    cursor: Option<&str>,
) -> Result<RawPage, NotRead> {
    if !crate::hub::is_uuid(host_id) {
        return Err(NotRead::Not(NotTaken::Caller(422)));
    }
    let mut url = origin.url(&format!("{}?state=open&host={host_id}", PUBLISHED.template));
    if let Some(cursor) = cursor {
        url.push_str("&cursor=");
        url.push_str(cursor);
    }
    let body = exchange(http, PUBLISHED, &url, credential, Body::None).map_err(|why| {
        NotRead::Not(match why {
            // The read names no entry: a refusal of it is the caller's.
            NotTaken::Entry { status, .. } => NotTaken::Caller(status),
            other => other,
        })
    })?;
    serde_json::from_slice(&body).map_err(|_| NotRead::Unreadable)
}

/// The open items the hub holds as published by `host_id` (platform B-13),
/// every page by its cursor, at most [`MAX_PAGES`], and none once `more`
/// says so. A page is taken whole or
/// not at all: an unknown member or kind, a key or digest outside its
/// pattern, or items out of the hub's order are [`NotRead::Unreadable`].
pub fn published(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    more: &dyn Fn() -> bool,
) -> Result<Listing, NotRead> {
    let mut out = Listing::default();
    let mut cursor: Option<String> = None;
    let mut last = String::new();
    for _ in 0..MAX_PAGES {
        if !more() {
            break;
        }
        let read = page(http, origin, credential, host_id, cursor.as_deref())?;
        if read.items.len() > PAGE || (read.items.is_empty() && read.next.is_some()) {
            return Err(NotRead::Unreadable);
        }
        for i in read.items {
            // In item-id order, so no page repeats and a cursor advances.
            if !crate::hub::is_uuid(&i.item) || i.item <= last {
                return Err(NotRead::Unreadable);
            }
            last = i.item;
            match (Kind::of(&i.kind), i.key.repository) {
                (Some(kind), Some(repository))
                    if is_ident(&repository)
                        && kind.is_source(&i.key.source)
                        && is_digest(&i.subject_digest) =>
                {
                    out.items.push(OpenItem {
                        kind,
                        repository,
                        source: i.key.source,
                        subject_digest: i.subject_digest,
                    });
                }
                // Only a kind this crate cannot send is passed over. An item
                // of a kind it can send came from this host, so one it cannot
                // read makes the page unreadable. Passed over, it would stay
                // open unseen once the host has lost its own ledger, when
                // this list is all that says what is still to close.
                (None, _) if OTHER_KINDS.contains(&i.kind.as_str()) => {}
                _ => return Err(NotRead::Unreadable),
            }
        }
        match read.next {
            None => {
                out.complete = true;
                break;
            }
            Some(next) if crate::hub::is_uuid(&next) => cursor = Some(next),
            Some(_) => return Err(NotRead::Unreadable),
        }
    }
    Ok(out)
}

/// Whether the hub holds `host_id` for this caller. The published read
/// checks the host and no repository, so after a `404` to a publish it says
/// which of the two was refused.
pub fn holds_host(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
) -> Result<bool, NotTaken> {
    match page(http, origin, credential, host_id, None) {
        Ok(_) | Err(NotRead::Unreadable) => Ok(true),
        Err(NotRead::Not(NotTaken::NotFound)) => Ok(false),
        Err(NotRead::Not(why)) => Err(why),
    }
}
