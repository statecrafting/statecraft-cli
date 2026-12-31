//! The inbox publisher (spec 129): `question`, `delivery-failed`,
//! `loop-stopped` and `candidate` items, derived from the records, and
//! `ratify` items, from the corpus, compared with what the hub acknowledged.
//! The worker runs one [`Publisher::cycle`] after each heartbeat the hub
//! acknowledged and keeps its [`Report`] for `host status`. A `host-update`
//! item is not built.
//!
//! It is level-triggered (section 3.3): each cycle folds a repository's whole
//! record, through `record events --json`, into the needs that stand open and
//! the record that ended each other one, and sends the difference against the
//! ledger. Nothing is remembered as an event, so an outage loses nothing.
//!
//! What it reads of a question is its identity, tool name, input digest and
//! expiry; the held input is never bound to a name here, so it cannot be
//! sent. Every value then passes [`Publish::check`].

use crate::dir::{HostDir, owner_only_dir};
use crate::state::{self, Project, Reader, Reason};
use crate::stop::Stopper;
use crate::worker::{MAX_BACKOFF, backoff};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{
    self, ATTEMPT, As, Cite, DETAIL_ATTEMPT, Kind, Listing, NotRead, NotTaken, Op, OpenItem,
    Publish, RECORDED_AT, WITHHELD,
};
use statecraft_hosted::moves::{self, Landed};
use statecraft_hosted::{Clock, Origin, sha256_hex};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

mod candidate;
mod corpus;
mod delivery;
mod landed;
mod stopped;

pub use candidate::Candidates;
pub use corpus::Corpus;
pub use delivery::{Deliveries, NO_ITEM_KIND, Need};
pub use landed::{Lines, MAX_LINES, RETENTION_SECS};
pub use stopped::{Stops, settled};

/// The ledgers' directory, under the host directory (section 3.1).
pub const PUBLISH: &str = "publish";

/// The longest time between two replays, seconds (section 3.5 R-5).
pub const REPLAY_SECS: u64 = 24 * 3600;

/// How long a `delivery-failed` or `candidate` need holds before it is
/// opened, seconds (section 3.3 rule 1).
pub const SETTLE_SECS: u64 = 10;

/// The most open items tracked per host (section 3.7).
pub const MAX_OPEN: usize = 1000;

/// The records asked for in one `record events` call: the verb's most.
const PAGE: &str = "10000";

/// The longest one request of the publisher may take, so that a hub that
/// answers heartbeats and not this holds the next heartbeat no longer.
pub const REQUEST: std::time::Duration = std::time::Duration::from_secs(10);

/// The word for an item sent without its attempt, because the hub refused the
/// member (spec 209 R-3).
pub const ATTEMPT_NOT_ADMITTED: &str = "attempt-not-admitted";

const MAX_LEDGER: u64 = 16 << 20;

/// The [`Report`], beside the ledgers of its origin.
const REPORT: &str = "report.json";

/// A place in a repository's chain, as `record events` answers one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cursor {
    /// The record's zero-based position.
    pub position: u64,
    /// Its hash.
    pub record_hash: String,
}

/// Something not sent, or not explained, and why (section 3.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Refused {
    /// The reason word.
    pub word: String,
    /// The record it concerns, or none for the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// The entry the hub refused, by its publish id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_id: Option<String>,
    /// The member the hub named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    /// How many entries wait, where a bound holds them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<usize>,
    /// One of the ledgers to delete, where only that ends the refusal (spec 197
    /// section 3.2 rule 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ledger: Option<String>,
}

impl Refused {
    fn of(word: &str, record: Option<&str>) -> Refused {
        Refused {
            word: word.to_string(),
            record: record.map(str::to_string),
            publish_id: None,
            member: None,
            waiting: None,
            ledger: None,
        }
    }
}

/// What the hub acknowledged for one repository (section 3.1): a cache, never
/// evidence. One that is absent or unreadable is replaced by a replay.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ledger {
    /// The repository the last pass published under.
    pub repository: String,
    /// The hub's store epoch it was acknowledged in.
    pub store_epoch: String,
    /// The last record whose every need is acknowledged or refused.
    pub cursor: Option<Cursor>,
    /// The open items the hub acknowledged, by key.
    pub open: BTreeMap<String, Publish>,
    /// An entry sent whose answer was lost; sent again before anything else.
    pub pending: Option<Publish>,
    /// The entries the hub refused, by publish id, not sent again while the
    /// records still ask for them.
    pub refused: BTreeMap<String, Refused>,
    /// What the last pass refused or could not explain.
    pub refusals: Vec<Refused>,
    /// What the last replay's read of the hub's open items left to say.
    pub notes: Vec<Refused>,
    /// The hub holds this host and answered this repository `404`.
    pub repository_not_held: bool,
    /// The chain is not the one the cursor was taken from; nothing is
    /// published until a replay succeeds.
    pub chain_mismatch: bool,
    /// A replay is owed.
    pub replay_due: bool,
    /// What the replay owed has done so far, since one can outlast a cycle.
    pub replay: Progress,
    /// When the last replay succeeded, Unix seconds.
    pub replayed_at: Option<u64>,
    /// Consecutive calls the hub did not acknowledge.
    pub failures: u32,
    /// When the next call may be made, Unix seconds.
    pub retry_at: u64,
    /// The needs seen placed and not yet opened, by their record's hash, with
    /// the time each was first read so. A ledger written before this member
    /// existed has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settling: BTreeMap<String, u64>,
    /// The position of the `loop` record whose moved line was last answered,
    /// none until one is after a replay came due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<u64>,
    /// The candidate items sent without their attempt, by the hash of the
    /// acceptance each cites (spec 209 R-3).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unadmitted: BTreeMap<String, Refused>,
    /// The corpus published.
    #[serde(default, skip_serializing_if = "Corpus::is_empty")]
    pub corpus: Corpus,
}

/// How far a replay has come.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Progress {
    /// The hub's open items were read.
    pub listed: bool,
    /// The entries answered, by publish id.
    pub sent: BTreeSet<String>,
}

/// Write `value` in the publisher's directory of one origin, owner-only and
/// as one replacement: the worker can be ended at any point of it.
fn keep<T: Serialize>(dir: &HostDir, path: &std::path::Path, value: &T) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    let origin = path.parent().ok_or("the file has no directory")?;
    for d in [dir.file(PUBLISH), origin.to_path_buf()] {
        match std::fs::DirBuilder::new().mode(0o700).create(&d) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(format!("{}: {}", d.display(), e.kind()));
            }
            _ => owner_only_dir(&d)?,
        }
    }
    let mut bytes = serde_json::to_vec_pretty(value).expect("serializable");
    bytes.push(b'\n');
    crate::write_owner_only(path, &bytes).map_err(|e| format!("{}", e.kind()))
}

impl Ledger {
    /// Where the ledger of `project` for `origin` is: by the origin's digest
    /// and the stored root's, since two projects can share a directory name.
    pub fn path(dir: &HostDir, origin: &Origin, project: &Project) -> PathBuf {
        let root = sha256_hex(project.root.as_os_str().as_encoded_bytes());
        dir.file(PUBLISH)
            .join(origin.digest())
            .join(format!("{root}.json"))
    }

    /// The ledger at `path`, `None` when it is absent or cannot be read.
    pub fn read(path: &std::path::Path) -> Option<Ledger> {
        let bytes = crate::read_owner_only(path, MAX_LEDGER).ok().flatten()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Owe a replay, from its start.
    fn owe_replay(&mut self) {
        self.replay_due = true;
        self.replay = Progress::default();
        self.moved = None;
        self.corpus.owed = true;
        self.corpus.ready = None;
        let drafts = self.open.iter().filter(|(_, i)| i.kind == Kind::Ratify);
        self.corpus
            .unsure
            .extend(drafts.map(|(key, _)| key.clone()));
    }
}

/// A question as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The entry that opens it, or the word it is refused under.
    pub open: Result<Publish, &'static str>,
    /// Its record's position.
    pub position: u64,
    /// Its record's identity.
    pub record: String,
    /// The entry's closing members, once a record ended it.
    pub ended: Option<Ended>,
    run: String,
    attempt: u64,
    id: String,
}

/// What ended a need: the position of the record, the record, and how.
pub type Ended = (u64, Cite, End);

/// How a need ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Its `question-answer` record.
    Answered,
    /// Its `question-state` record of `expired`.
    Expired,
    /// The record that gave its attempt an outcome while it was open.
    AttemptEnded,
    /// The `review-decision` on its delivery's result, or the one in force on
    /// its candidate.
    Decided,
    /// The `delivery` record of its pull request merged or closed.
    Landed,
    /// A later `delivery` record naming another head.
    HeadReplaced,
    /// A new attempt's intent, or an acceptance of another candidate.
    CandidateReplaced,
    /// The record that settled a loop's stop.
    StopSettled,
}

/// One repository's record, folded for the rows of section 3.3 built here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fold {
    /// Every question, in the order raised.
    pub questions: Vec<Question>,
    /// The deliveries.
    pub deliveries: Deliveries,
    /// The loop's stops.
    pub stops: Stops,
    /// The candidates.
    pub candidates: Candidates,
    /// The runs that landed.
    pub landed: Lines,
    /// The chain's last complete record.
    pub head: Option<Cursor>,
    /// Whether the record at the cursor given is the cursor's.
    pub continues: bool,
    /// The records that do not decode, by identity.
    pub undecodable: Vec<String>,
    /// Whether the chain ends in an incomplete record, which is none.
    pub torn: bool,
    /// Each run's operator and spec, from its first intent.
    runs: BTreeMap<String, (Option<String>, Option<String>)>,
}

fn text<'a>(v: &'a Value, pointer: &str) -> Option<&'a str> {
    v.pointer(pointer).and_then(Value::as_str)
}

/// `s`, or [`WITHHELD`] where it fails its pattern.
fn held(s: &str, ok: fn(&str) -> bool) -> String {
    if ok(s) { s } else { WITHHELD }.to_string()
}

/// An operator as it is sent. `not-recorded` is the work order's word for
/// nobody.
fn assignee(operator: Option<String>) -> Option<String> {
    operator
        .filter(|o| o != "not-recorded")
        .map(|o| held(&o, items::is_operator))
}

/// Read a repository's whole record through `record events --json`.
/// `cursor` is where the ledger stands.
pub fn read(
    reader: &dyn Reader,
    repository: &str,
    root: &str,
    cursor: Option<&Cursor>,
) -> Result<Fold, Reason> {
    let mut fold = Fold {
        continues: cursor.is_none(),
        ..Fold::default()
    };
    fold.torn = events(reader, root, None, |at, event| {
        fold.take(repository, at, event, cursor)
    })?;
    Ok(fold)
}

/// Give each record after `after` to `each`, in chain order, through `record
/// events --json`; whether the chain ends in an incomplete record. `each`
/// answers `None` for a record that is not one of the verb's.
pub(crate) fn events(
    reader: &dyn Reader,
    root: &str,
    after: Option<Cursor>,
    mut each: impl FnMut(&Cursor, &Value) -> Option<()>,
) -> Result<bool, Reason> {
    let mut head = after;
    loop {
        let after = head
            .as_ref()
            .map(|c| format!("{}:{}", c.position, c.record_hash));
        let mut args = vec!["record", "events", root, "--limit", PAGE];
        if let Some(after) = &after {
            args.extend(["--after", after]);
        }
        let page = reader.report(&args)?;
        let events = page
            .get("events")
            .and_then(Value::as_array)
            .ok_or("verb-unreadable")?;
        for event in events {
            let at = cursor_of(event)
                .filter(|at| at.position == head.as_ref().map_or(0, |h| h.position + 1))
                .ok_or("verb-unreadable")?;
            each(&at, event).ok_or("verb-unreadable")?;
            head = Some(at);
        }
        match page.get("more").and_then(Value::as_bool) {
            Some(false) => return Ok(page.get("tornTail").is_some_and(|t| !t.is_null())),
            Some(true) if !events.is_empty() => {}
            _ => return Err("verb-unreadable"),
        }
    }
}

/// A record's own place in the chain.
fn cursor_of(event: &Value) -> Option<Cursor> {
    Some(Cursor {
        position: event.get("position")?.as_u64()?,
        record_hash: text(event, "/recordHash")?.to_string(),
    })
}

/// Whether a record gives its attempt an outcome: the two that do (spec 003
/// sections 3.4 and 3.6.1 rule 4; an older reconciliation, with no `basis`,
/// gives none).
pub(crate) fn ends_attempt(of: (&str, &str), detail: &Value) -> bool {
    match of {
        ("outcome", "attempt") => text(detail, "/outcome").is_some(),
        ("reconciliation", _) => {
            text(detail, "/basis").is_some()
                && matches!(text(detail, "/verdict"), Some("confirmed" | "absent"))
        }
        _ => false,
    }
}

impl Fold {
    /// Fold one record. `None` when the answer is not one of `record events`:
    /// a member is missing.
    fn take(
        &mut self,
        repository: &str,
        at: &Cursor,
        event: &Value,
        cursor: Option<&Cursor>,
    ) -> Option<()> {
        let id = text(event, "/id")?;
        if cursor == Some(at) {
            self.continues = true;
        }
        let record = Cite {
            id: id.to_string(),
            digest: at.record_hash.clone(),
        };
        self.head = Some(at.clone());
        let entry = event.get("entry")?;
        if entry.is_null() {
            self.undecodable.push(record.id);
            return Some(());
        }
        let run = text(entry, "/run_id")?;
        let attempt = entry.get("attempt")?.as_u64()?;
        let detail = entry.get("detail").unwrap_or(&Value::Null);
        let of = (text(entry, "/kind")?, text(entry, "/subject")?);
        let placed = (at.position, record.clone());
        let time = text(event, "/at");
        self.take_stop(repository, of, (run, attempt), detail, &placed, time);
        self.take_candidate(repository, of, (run, attempt), detail, &placed);
        self.take_landed(repository, of, run, detail, &placed, time);
        match of {
            ("intent", "prepare-workspace") => {
                self.runs.entry(run.to_string()).or_insert_with(|| {
                    let specs = detail.pointer("/contract/request/specs");
                    let one = match specs.and_then(Value::as_array).map(Vec::as_slice) {
                        Some([one]) => one.as_str().filter(|s| items::is_ident(s)),
                        _ => None,
                    };
                    (
                        text(detail, "/workOrder/operator").map(str::to_string),
                        one.map(str::to_string),
                    )
                });
            }
            ("evidence", "question") => {
                let question = text(detail, "/id").unwrap_or_default();
                // As spec 080's fold: an identity is raised once.
                if question.is_empty() || !self.questions.iter().any(|q| q.id == question) {
                    self.questions.push(Question {
                        open: self.entry(repository, run, attempt, detail, &record),
                        position: at.position,
                        record: record.id,
                        ended: None,
                        run: run.to_string(),
                        attempt,
                        id: question.to_string(),
                    });
                }
            }
            ("evidence", "question-answer")
                if matches!(text(detail, "/decision"), Some("allow" | "deny")) =>
            {
                let id = text(detail, "/questionId");
                self.end(at.position, record, End::Answered, |q| Some(&*q.id) == id);
            }
            ("evidence", "question-state") if text(detail, "/state") == Some("expired") => {
                let id = text(detail, "/id");
                self.end(at.position, record, End::Expired, |q| Some(&*q.id) == id);
            }
            of if ends_attempt(of, detail) => {
                self.end_attempt(at.position, record, run, attempt);
            }
            ("evidence", subject) => {
                let at = (at.position, record);
                self.take_delivery(repository, (run, attempt), subject, detail, at);
            }
            _ => {}
        }
        Some(())
    }

    fn end(&mut self, position: u64, record: Cite, how: End, which: impl Fn(&Question) -> bool) {
        for q in &mut self.questions {
            if q.ended.is_none() && which(q) {
                q.ended = Some((position, record.clone(), how));
            }
        }
    }

    fn end_attempt(&mut self, position: u64, record: Cite, run: &str, attempt: u64) {
        self.end(position, record, End::AttemptEnded, |q| {
            q.run == run && q.attempt == attempt
        });
    }

    /// The entry that opens a question (sections 3.3, 3.4 and 3.6).
    fn entry(
        &self,
        repository: &str,
        run: &str,
        attempt: u64,
        detail: &Value,
        record: &Cite,
    ) -> Result<Publish, &'static str> {
        const FIELD: &str = "unpublishable-field";
        if !items::is_ident(&record.id) || !items::is_digest(&record.digest) {
            return Err("no-subject");
        }
        let (operator, spec) = self.runs.get(run).cloned().unwrap_or_default();
        let expires = detail
            .get("expiresAt")
            .and_then(Value::as_u64)
            .and_then(|s| s.checked_mul(1000))
            .ok_or(FIELD)?;
        let publish = Publish {
            op: Op::Open,
            kind: Kind::Question,
            repository: repository.to_string(),
            spec,
            source: BTreeMap::from([
                ("run".to_string(), run.to_string()),
                ("attempt".to_string(), attempt.to_string()),
                (
                    "question".to_string(),
                    text(detail, "/id").ok_or(FIELD)?.to_string(),
                ),
            ]),
            subject: record.clone(),
            assignee: assignee(operator),
            expires: Some(expires),
            recorded_at: None,
            detail: BTreeMap::from([
                (
                    "tool".to_string(),
                    held(
                        text(detail, "/call/toolName").unwrap_or_default(),
                        items::is_word,
                    ),
                ),
                (
                    "inputDigest".to_string(),
                    // The record holds the bare digits; the hub names a codec.
                    format!("sha256:{}", text(detail, "/call/inputDigest").ok_or(FIELD)?),
                ),
            ]),
            record: None,
            closes: None,
        };
        publish.check().map(|()| publish).map_err(|_| FIELD)
    }
}

/// The entry that closes the item `opened` opened, citing what ended it.
fn close(opened: Publish, record: &Cite, how: End) -> Publish {
    let (op, closes) = match how {
        End::Answered | End::Decided | End::Landed => (Op::Resolve, Some(As::ResolvedElsewhere)),
        End::Expired => (Op::Resolve, Some(As::Expired)),
        End::AttemptEnded | End::HeadReplaced | End::CandidateReplaced | End::StopSettled => {
            (Op::Withdraw, None)
        }
    };
    Publish {
        op,
        closes,
        record: Some(record.clone().into()),
        assignee: None,
        expires: None,
        recorded_at: None,
        detail: BTreeMap::new(),
        ..opened
    }
}

/// `item` with no attempt.
fn without_attempt(mut item: Publish) -> Publish {
    item.detail.remove(ATTEMPT);
    item
}

/// What a repository needs sent, in order: closes, then opens, each in the
/// chain order of the record cited (section 3.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Difference {
    /// The entries.
    pub send: Vec<Publish>,
    /// What is refused here, or left open unexplained.
    pub refusals: Vec<Refused>,
}

impl Fold {
    /// The need an item is about, by its key and its record's hash: what ended
    /// it, and the entry that opened it.
    fn about(
        &self,
        source: &BTreeMap<String, String>,
        digest: &str,
    ) -> Option<(Option<&Ended>, &Publish)> {
        let questions = self.questions.iter().map(|q| (&q.ended, &q.open));
        let asked = self.asked().map(|n| (&n.ended, &n.open));
        let stops = self.stops.needs.iter().map(|n| (&n.ended, &n.open));
        let opened = questions
            .chain(asked)
            .chain(stops)
            .filter_map(|(ended, open)| Some((ended, open.as_ref().ok()?)));
        let earlier = self.candidates.needs.iter();
        let earlier = earlier.flat_map(|n| n.earlier.iter().map(|open| (&n.ended, open)));
        opened
            .chain(earlier)
            .find(|(_, open)| open.source == *source && open.subject.digest == digest)
            .map(|(ended, open)| (ended.as_ref(), open))
    }

    /// The needs `review show` answers for.
    fn asked(&self) -> impl Iterator<Item = &Need> {
        self.deliveries.needs.iter().chain(&self.candidates.needs)
    }

    /// The needs that stand, each as its entry or the word it is refused
    /// under, in chain order. One `review show` answers for is one only once
    /// it has settled.
    fn standing(&self) -> Vec<(&str, &Result<Publish, &'static str>)> {
        let questions = self
            .questions
            .iter()
            .filter(|q| q.ended.is_none())
            .map(|q| (q.position, &*q.record, &q.open));
        let asked = self
            .asked()
            .filter(|n| n.ended.is_none() && (n.ready || n.open.is_err()))
            .map(|n| (n.position, &*n.record.id, &n.open));
        let stops = self
            .stops
            .needs
            .iter()
            .filter(|n| n.ended.is_none())
            .map(|n| (n.position, &*n.record, &n.open));
        let mut all: Vec<_> = questions.chain(asked).chain(stops).collect();
        all.sort_by_key(|(position, ..)| *position);
        all.into_iter().map(|(_, id, open)| (id, open)).collect()
    }
}

/// Whether `entry` opens an item whose expiry is at or before `now`, Unix
/// seconds: the hub would close it at once, and keep another row of it for
/// every replay.
fn stale_open(entry: &Publish, now: u64) -> bool {
    entry.op == Op::Open && entry.expires.is_some_and(|e| e <= now.saturating_mul(1000))
}

/// Compare the needs with the ledger at `now`, Unix seconds. A replay sends
/// the open of every one that stands, whether or not the ledger
/// holds it; one past its expiry is never opened.
pub fn compare(
    fold: &Fold,
    open: &BTreeMap<String, Publish>,
    replay: bool,
    now: u64,
) -> Difference {
    let mut out = Difference::default();
    let mut closes = Vec::new();
    let standing = fold.standing();
    let opens: BTreeSet<String> = standing
        .iter()
        .filter_map(|(_, open)| open.as_ref().ok())
        .filter(|p| !stale_open(p, now))
        .map(Publish::key)
        .collect();
    // A draft is no record's to explain.
    for (key, item) in open.iter().filter(|(_, i)| i.kind != Kind::Ratify) {
        match fold.about(&item.source, &item.subject.digest) {
            Some((ended, asked)) => {
                if let Some((position, record, how)) = ended {
                    // Under the repository it was opened under.
                    let opened = Publish {
                        repository: item.repository.clone(),
                        ..asked.clone()
                    };
                    closes.push((*position, close(opened, record, *how)));
                }
            }
            // Another record now holds this key: its open supersedes the
            // item at the hub.
            None if opens.contains(key) => {}
            // Nothing is closed by inference (R-2).
            None => out
                .refusals
                .push(Refused::of("unexplained", Some(&item.subject.id))),
        }
    }
    closes.sort_by_key(|(position, _)| *position);
    out.send.extend(closes.into_iter().map(|(_, p)| p));
    for (record, open_or) in standing {
        match open_or {
            Err(word) => out.refusals.push(Refused::of(word, Some(record))),
            Ok(p) if stale_open(p, now) => {}
            Ok(p) => {
                let held = open
                    .get(&p.key())
                    .is_some_and(|h| h.subject.digest == p.subject.digest);
                if replay || !held {
                    out.send.push(p.clone());
                }
            }
        }
    }
    out
}

/// Why nothing more is sent to the hub this cycle, for any repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The hub asked for a login: the worker stops.
    LoggedOut,
    /// The hub answers `404` for the host, until a heartbeat registers it.
    HostNotRegistered,
    /// The hub refused the caller with this status.
    CallerRefused(u16),
    /// No connection could be made.
    Unreachable,
    /// The step used the heartbeat period; the next cycle goes on from here.
    PeriodUsed,
    /// The worker was asked to stop (spec 176): nothing more is sent or kept.
    Asked,
}

impl Stopped {
    /// Its word in `host status`.
    pub fn word(self) -> String {
        match self {
            Stopped::LoggedOut => "logged-out".into(),
            Stopped::HostNotRegistered => "host-not-registered".into(),
            Stopped::CallerRefused(status) => format!("refused-{status}"),
            Stopped::Unreachable => "unreachable".into(),
            Stopped::PeriodUsed => "period-used".into(),
            Stopped::Asked => "asked".into(),
        }
    }
}

/// What one repository's step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The project's name.
    pub project: String,
    /// The ledger's cursor after it.
    pub cursor: Option<Cursor>,
    /// The open items the hub acknowledged.
    pub open: usize,
    /// The entries acknowledged by this step.
    pub acknowledged: usize,
    /// The entries this step knows are still owed.
    pub unacknowledged: usize,
    /// When the last replay succeeded.
    pub replayed_at: Option<u64>,
    /// Section 3.8's refusals, the hub's included.
    pub refusals: Vec<Refused>,
    /// The records that did not decode, when this step read the chain.
    pub undecodable: Vec<String>,
    /// Whether that read ended in an incomplete record.
    pub torn: bool,
}

/// What a cycle did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cycle {
    /// Per registered project; one not reached after a stop as its ledger
    /// stands.
    pub steps: Vec<Step>,
    /// Why it stopped early, if it did.
    pub stopped: Option<Stopped>,
    /// The open items of repositories no registered project names, as the
    /// last read of the hub's list in this cycle held them: left open and
    /// unexplained. `None` when this cycle did not read the list.
    pub unregistered: Option<Vec<OpenItem>>,
}

/// The publisher as `host status` reports it (section 3.8): what the last
/// cycle left, kept by the worker for a verb that sends no request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    /// When the last cycle ran, Unix seconds.
    pub at: u64,
    /// Why it stopped early, or why it could not read the projects.
    pub stopped: Option<String>,
    /// Per registered project, as last known.
    pub projects: Vec<Reported>,
    /// [`Cycle::unregistered`], as last read.
    pub unregistered: Vec<OpenItem>,
}

/// One project of a [`Report`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reported {
    /// The project's name.
    pub project: String,
    /// The ledger's cursor.
    pub cursor: Option<Cursor>,
    /// The open items the hub acknowledged.
    pub open: usize,
    /// The entries known to be owed.
    pub unacknowledged: usize,
    /// When the last replay succeeded.
    pub last_replay: Option<u64>,
    /// Section 3.8's refusals.
    pub refusals: Vec<Refused>,
}

impl Report {
    fn path(dir: &HostDir, origin: &Origin) -> PathBuf {
        dir.file(PUBLISH).join(origin.digest()).join(REPORT)
    }

    fn read(dir: &HostDir, origin: &Origin) -> Result<Option<Report>, String> {
        crate::read_owner_only(&Report::path(dir, origin), MAX_LEDGER)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
            .transpose()
    }

    /// Keep what a cycle at `at` did. What it did not learn stays as the
    /// report before it had it.
    pub fn keep(
        dir: &HostDir,
        origin: &Origin,
        at: u64,
        done: Result<Cycle, Reason>,
    ) -> Result<(), String> {
        let mut report = Report::read(dir, origin).ok().flatten().unwrap_or_default();
        report.at = at;
        match done {
            Err(reason) => report.stopped = Some(reason.to_string()),
            Ok(cycle) => {
                report.stopped = cycle.stopped.map(Stopped::word);
                report.projects = cycle.steps.into_iter().map(Reported::from).collect();
                if let Some(unregistered) = cycle.unregistered {
                    report.unregistered = unregistered;
                }
            }
        }
        keep(dir, &Report::path(dir, origin), &report)
    }

    /// `host status`'s `publisher` member for the enrolled origin: `none`
    /// before a cycle has run.
    pub fn status(dir: &HostDir, origin: Option<&Origin>) -> Value {
        let none = |v: Value| if v.is_null() { json!("none") } else { v };
        let report = match origin.map(|o| Report::read(dir, o)) {
            None | Some(Ok(None)) => return json!("none"),
            Some(Err(_)) => return state::absent("report-unreadable"),
            Some(Ok(Some(report))) => report,
        };
        let projects: Vec<Value> = report
            .projects
            .iter()
            .map(|p| {
                json!({
                    "project": p.project, "cursor": none(json!(p.cursor)), "open": p.open,
                    "unacknowledged": p.unacknowledged,
                    "lastReplay": none(json!(p.last_replay)), "refusals": p.refusals,
                })
            })
            .collect();
        let unregistered: Vec<Value> = report
            .unregistered
            .iter()
            .map(|q| {
                json!({ "word": "unexplained", "repository": q.repository, "source": q.source,
                    "record": q.subject_digest })
            })
            .collect();
        json!({
            "at": report.at, "stopped": none(json!(report.stopped)),
            "projects": projects, "unregistered": unregistered,
        })
    }
}

impl From<Step> for Reported {
    fn from(step: Step) -> Reported {
        Reported {
            project: step.project,
            cursor: step.cursor,
            open: step.open,
            unacknowledged: step.unacknowledged,
            last_replay: step.replayed_at,
            refusals: step.refusals,
        }
    }
}

/// What the publisher needs, all of it the worker's.
pub struct Publisher<'a> {
    /// The host directory.
    pub dir: &'a HostDir,
    /// The transport.
    pub http: &'a Http,
    /// The enrolled origin.
    pub origin: &'a Origin,
    /// The host's credential.
    pub credential: &'a Credential,
    /// This host's id.
    pub host_id: &'a str,
    /// How the host is read.
    pub reader: &'a dyn Reader,
    /// The clock.
    pub clock: &'a dyn Clock,
    /// The heartbeat period, which a backoff doubles.
    pub period: u64,
    /// What a signal asks to stop (spec 176).
    pub stopper: &'a Stopper,
}

impl Publisher<'_> {
    /// One publish cycle, under the `storeEpoch` of the last heartbeat's
    /// acknowledgement. `started` is the worker's first, which replays; it is
    /// taken up once this answers `Ok`. The cycle starts no request once it
    /// has run for the period, and none after a requested stop.
    pub fn cycle(&self, store_epoch: &str, started: bool) -> Result<Cycle, Reason> {
        let projects = state::projects(self.reader, self.origin.as_str())?;
        let until = self.clock.now().saturating_add(self.period);
        let mut held: Vec<(PathBuf, Option<Ledger>)> = projects
            .iter()
            .map(|p| Ledger::path(self.dir, self.origin, p))
            .map(|path| (path.clone(), Ledger::read(&path)))
            .collect();
        if started && self.stopper.requested().is_none() {
            // Each now, since this cycle may not reach them all.
            for (path, ledger) in &mut held {
                if let Some(ledger) = ledger {
                    ledger.owe_replay();
                    // One that cannot be written says so at its own step.
                    let _ = keep(self.dir, path, ledger);
                }
            }
        }
        let mut total: usize = held
            .iter()
            .filter_map(|(_, l)| Some(l.as_ref()?.open.len()))
            .sum();
        let named: Vec<&String> = projects
            .iter()
            .filter_map(|p| p.repository_id.as_ref())
            .collect();
        let mut listing: Option<Listing> = None;
        // The items a ledger holds under a repository id since changed.
        let accounted: BTreeSet<String> = held
            .iter()
            .filter_map(|(_, l)| Some(l.as_ref()?.open.keys().cloned()))
            .flatten()
            .collect();
        let mut out = Cycle::default();
        for (n, project) in projects.iter().enumerate() {
            let siblings: Vec<Ledger> = held
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != n)
                .filter_map(|(_, (_, l))| l.as_ref())
                .filter(|l| Some(&l.repository) == project.repository_id.as_ref())
                .cloned()
                .collect();
            let (path, ledger) = &mut held[n];
            let ledger = ledger.take().unwrap_or_else(|| Ledger {
                replay_due: true,
                ..Ledger::default()
            });
            let before = ledger.open.len();
            let mut pass = Pass {
                cx: self,
                until,
                path,
                step: Step {
                    project: project.name.clone(),
                    cursor: None,
                    open: 0,
                    acknowledged: 0,
                    unacknowledged: 0,
                    replayed_at: None,
                    refusals: Vec::new(),
                    undecodable: Vec::new(),
                    torn: false,
                },
                elsewhere: total - before,
                shared: named
                    .iter()
                    .filter(|n| Some(**n) == project.repository_id.as_ref())
                    .count()
                    > 1,
                siblings,
                listing: None,
                ledger,
            };
            let done = match out.stopped {
                None => pass.run(project, store_epoch),
                Some(_) => Ok(()),
            };
            total = pass.elsewhere + pass.ledger.open.len();
            listing = pass.listing.take().or(listing);
            let after = pass.ledger.clone();
            out.steps.push(pass.report(done.err()));
            if let Err(Hold::Host(stopped)) = done {
                out.stopped = Some(stopped);
            }
            held[n].1 = Some(after);
        }
        // With no project left to replay, a start still reads the list.
        if started && named.is_empty() && self.stopper.requested().is_none() {
            match self.listing(until) {
                Ok(read) => listing = Some(read),
                Err(NotRead::Not(NotTaken::NotFound)) => {
                    out.stopped = Some(Stopped::HostNotRegistered);
                }
                Err(NotRead::Not(why)) => out.stopped = stops(&why),
                Err(NotRead::Unreadable) => {}
            }
        }
        out.unregistered = listing.map(|l| {
            l.items
                .into_iter()
                .filter(|q| !named.contains(&&q.repository) && !accounted.contains(&q.key()))
                .collect()
        });
        Ok(out)
    }

    /// The hub's open items, no page asked for after `until` or a stop.
    fn listing(&self, until: u64) -> Result<Listing, NotRead> {
        let more = || self.stopper.requested().is_none() && self.clock.now() < until;
        items::published(self.http, self.origin, self.credential, self.host_id, &more)
    }
}

/// Whether an answer stops the whole cycle. A `404` is not decided here.
fn stops(why: &NotTaken) -> Option<Stopped> {
    match why {
        NotTaken::LoggedOut => Some(Stopped::LoggedOut),
        NotTaken::Caller(status) => Some(Stopped::CallerRefused(*status)),
        NotTaken::Unsent => Some(Stopped::Unreachable),
        _ => None,
    }
}

/// Why a repository's step ended before everything was acknowledged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// This repository alone, under a word where section 3.8 has one.
    Repository(Option<&'static str>),
    /// Every repository.
    Host(Stopped),
}

/// What asking `review show` left.
#[derive(Default)]
struct Judged {
    /// What is said of them in `host status`; none is owed to the hub.
    notes: Vec<Refused>,
    /// Whether one could not be asked about.
    unread: bool,
}

struct Pass<'a> {
    cx: &'a Publisher<'a>,
    /// When this cycle has used its period.
    until: u64,
    path: &'a std::path::Path,
    ledger: Ledger,
    /// The open items of the host's other repositories.
    elsewhere: usize,
    /// Whether another registered project names the same repository.
    shared: bool,
    /// The ledgers of those projects.
    siblings: Vec<Ledger>,
    /// The hub's open items, where this step read them.
    listing: Option<Listing>,
    step: Step,
}

impl Pass<'_> {
    fn save(&self) -> Result<(), Hold> {
        keep(self.cx.dir, self.path, &self.ledger)
            .map_err(|_| Hold::Repository(Some("ledger-unwritable")))
    }

    /// Whether the worker was asked to stop. An answer read after that is an
    /// abandoned request's: the entry stays `pending` as it was kept before
    /// it was sent, and is sent again by the next worker.
    fn asked(&self) -> Result<(), Hold> {
        match self.cx.stopper.requested() {
            Some(_) => Err(Hold::Host(Stopped::Asked)),
            None => Ok(()),
        }
    }

    /// Whether another request may be made in this cycle.
    fn may_send(&self) -> Result<(), Hold> {
        self.asked()?;
        if self.cx.clock.now() < self.until {
            return Ok(());
        }
        self.save()?;
        Err(Hold::Host(Stopped::PeriodUsed))
    }

    fn run(&mut self, project: &Project, epoch: &str) -> Result<(), Hold> {
        let now = self.cx.clock.now();
        // No `--json` answer names a project's `origin` remote, so only a
        // repository id names it here.
        let Some(repository) = &project.repository_id else {
            return Err(Hold::Repository(Some("no-repository")));
        };
        let l = &mut self.ledger;
        if l.repository != *repository {
            // A commit was published for one repository.
            l.corpus = Corpus::default();
        }
        if l.store_epoch != epoch || l.repository != *repository {
            l.owe_replay();
        }
        let replayed = l.replayed_at.filter(|at| *at <= now);
        if !l.replay_due && replayed.is_none_or(|at| now - at >= REPLAY_SECS) {
            l.owe_replay();
        }
        l.repository_not_held &= l.repository == *repository;
        l.store_epoch = epoch.to_string();
        l.repository.clone_from(repository);
        if l.chain_mismatch && !l.replay_due {
            return Err(Hold::Repository(Some("chain-mismatch")));
        }
        self.may_send()?;
        // A `retry_at` further off than any backoff is a clock set back.
        let retry_at = self.ledger.retry_at;
        if retry_at > now && retry_at - now <= MAX_BACKOFF {
            // The replay owed is kept for the cycle that may send.
            self.save()?;
            return Err(Hold::Repository(self.waiting()));
        }
        let root = project.root.to_string_lossy();
        self.records(repository, &root, now)?;
        self.corpus(repository, &root)
    }

    /// The needs of the repository's record.
    fn records(&mut self, repository: &str, root: &str, now: u64) -> Result<(), Hold> {
        if self.unchanged(root) {
            return Ok(());
        }
        let cursor = self.ledger.cursor.clone();
        let mut fold = read(self.cx.reader, repository, root, cursor.as_ref())
            .map_err(|reason| Hold::Repository(Some(reason)))?;
        self.step.undecodable.clone_from(&fold.undecodable);
        self.step.torn = fold.torn;
        let replay = self.ledger.replay_due;
        if !fold.continues && !replay {
            self.ledger.chain_mismatch = true;
            self.save()?;
            return Err(Hold::Repository(Some("chain-mismatch")));
        }
        self.asked()?;
        match self.ledger.pending.clone() {
            // Taken or not, the hub holds no open item of it any more.
            Some(pending) if stale_open(&pending, now) => self.ledger.pending = None,
            Some(pending) => self.send(pending, false)?,
            None => {}
        }
        if replay && !self.ledger.replay.listed {
            self.may_send()?;
            self.adopt(&fold)?;
        }
        let judged = self.judge(&mut fold, root, replay)?;
        self.send_all(&fold, replay, judged)
    }

    /// Ask `review show` of each delivery and candidate that stands and is not
    /// known to be placed, and mark the ones that have held for
    /// [`SETTLE_SECS`] (section 3.3 rule 1). A need that has not is opened by
    /// a later cycle's read: nothing here waits. The reads take at most half of the time left, so
    /// that they delay a question by no more than that; the latest record is
    /// asked about first, so that old ones left open cannot hold it back.
    fn judge(&mut self, fold: &mut Fold, root: &str, replay: bool) -> Result<Judged, Hold> {
        let mut out = Judged::default();
        let start = self.cx.clock.now();
        let half = start.saturating_add(self.until.saturating_sub(start) / 2);
        let deliveries = std::mem::take(&mut fold.deliveries.needs);
        let first = deliveries.len();
        let mut needs = deliveries;
        needs.append(&mut fold.candidates.needs);
        let stands = |digest: &str| {
            let of = |n: &&Need| n.record.digest == digest;
            needs.iter().find(of).is_some_and(|n| n.ended.is_none())
        };
        self.ledger.settling.retain(|digest, _| stands(digest));
        let mut order: Vec<&mut Need> = needs.iter_mut().collect();
        order.sort_by_key(|n| std::cmp::Reverse(n.position));
        for need in order.into_iter().filter(|n| fold.open_to_answer(n)) {
            let Ok(open) = &need.open else { continue };
            let digest = &need.record.digest;
            let held = self.ledger.open.get(&open.key());
            let held = held.filter(|h| h.subject.digest == *digest);
            if let Some(known) = held.filter(|h| h.detail.contains_key("next")) {
                need.open = Ok(known.clone());
                need.ready = true;
                if need.answered(known) {
                    continue;
                }
            } else {
                // Refused once, it is not sent again; held, only a replay does.
                need.ready = self.ledger.refused.contains_key(&open.id());
                if need.ready || (held.is_some() && !replay && need.hold.is_none()) {
                    continue;
                }
            }
            let held = held.is_some();
            self.asked()?;
            let now = self.cx.clock.now();
            if now >= half {
                out.unread = true;
                break;
            }
            let shown = self.cx.reader.report(&["review", "show", root, &need.run]);
            self.asked()?;
            let shown = match shown {
                Ok(shown) => shown,
                Err(reason) => {
                    out.unread = true;
                    out.notes.push(Refused::of(reason, Some(&need.record.id)));
                    continue;
                }
            };
            if !fold.answers_for(need, &shown) {
                continue;
            }
            let settling = &mut self.ledger.settling;
            match fold.placed(need, &shown) {
                Ok(Some(mut open)) => {
                    let first = settling.get(digest).filter(|first| **first <= now);
                    let first = first.copied().unwrap_or(now);
                    need.ready = held || now - first >= SETTLE_SECS;
                    if !held {
                        settling.insert(digest.clone(), first);
                    } else if let Some(known) = self.ledger.open.get_mut(&open.key()) {
                        // The words it stands under now, so that they are not
                        // asked for again. Its key and subject are the same.
                        // One held without its attempt stays so (spec 209 I-1).
                        if !known.detail.contains_key(ATTEMPT) {
                            open.detail.remove(ATTEMPT);
                        }
                        known.clone_from(&open);
                    }
                    need.open = Ok(open);
                }
                Ok(None) => {
                    settling.remove(digest);
                    need.ready = false;
                    need.left();
                }
                Err(word) => {
                    settling.remove(digest);
                    out.notes.push(Refused::of(word, Some(&need.record.id)));
                }
            }
        }
        fold.candidates.needs = needs.split_off(first);
        fold.deliveries.needs = needs;
        // Named in the order recorded, as every other refusal is.
        out.notes.reverse();
        Ok(out)
    }

    /// Whether nothing is owed and no record follows the cursor. An error is
    /// `false`: the whole read then says what is wrong.
    fn unchanged(&self, root: &str) -> bool {
        let l = &self.ledger;
        let Some(c) = l.cursor.as_ref().filter(|_| !l.replay_due) else {
            return false;
        };
        let after = format!("{}:{}", c.position, c.record_hash);
        l.pending.is_none()
            && l.settling.is_empty()
            && self
                .cx
                .reader
                .report(&["record", "events", root, "--limit", "1", "--after", &after])
                .is_ok_and(|page| {
                    page.get("events")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                })
    }

    /// The word a repository waits under between two calls.
    fn waiting(&self) -> Option<&'static str> {
        self.ledger
            .repository_not_held
            .then_some("repository-not-held")
    }

    /// Replay step 3 (section 3.5): take the open items the hub holds for
    /// this repository into the ledger, so that the comparison closes those
    /// a record ended and names those no record explains. It runs before the
    /// opens are sent, since closes go first (section 3.7).
    fn adopt(&mut self, fold: &Fold) -> Result<(), Hold> {
        self.ledger.notes.clear();
        let read = self.cx.listing(self.until);
        self.asked()?;
        let listing = match read {
            Ok(listing) => listing,
            Err(NotRead::Unreadable) => {
                let note = Refused::of("published-unreadable", None);
                self.ledger.notes.push(note);
                self.ledger.replay.listed = true;
                return Ok(());
            }
            Err(NotRead::Not(NotTaken::NotFound)) => {
                self.save()?;
                return Err(Hold::Host(Stopped::HostNotRegistered));
            }
            Err(NotRead::Not(why)) => return Err(self.hold(&why)?),
        };
        let l = &mut self.ledger;
        let mut held = BTreeSet::new();
        for q in &listing.items {
            held.insert(q.key());
            let known = l.open.get(&q.key());
            if q.repository != l.repository
                || known.is_some_and(|k| k.subject.digest == q.subject_digest)
            {
                continue;
            }
            let subject = Cite {
                id: q.subject_digest.clone(),
                digest: q.subject_digest.clone(),
            };
            let item = match fold.about(&q.source, &q.subject_digest) {
                // The list does not say whether the hub's has an attempt.
                Some((_, asked)) => without_attempt(asked.clone()),
                // It may be the other project's to explain.
                None if self.shared && q.kind != Kind::Ratify => {
                    l.notes
                        .push(Refused::of("repository-shared", Some(&q.subject_digest)));
                    continue;
                }
                // The hub names a record by its hash alone.
                None => Publish {
                    op: Op::Open,
                    kind: q.kind,
                    repository: q.repository.clone(),
                    spec: None,
                    source: q.source.clone(),
                    subject,
                    assignee: None,
                    expires: None,
                    recorded_at: None,
                    detail: BTreeMap::new(),
                    record: None,
                    closes: None,
                },
            };
            l.open.insert(q.key(), item);
        }
        if listing.complete {
            // What no record explains and the hub no longer holds is not
            // open. One a record explains stays: its record is still owed.
            l.open.retain(|key, item| {
                held.contains(key) || fold.about(&item.source, &item.subject.digest).is_some()
            });
        } else {
            l.notes.push(Refused::of("published-incomplete", None));
        }
        l.replay.listed = true;
        self.listing = Some(listing);
        Ok(())
    }

    fn send_all(&mut self, fold: &Fold, replay: bool, judged: Judged) -> Result<(), Hold> {
        let now = self.cx.clock.now();
        let Difference { mut send, refusals } = compare(fold, &self.ledger.open, replay, now);
        self.ledger.refusals = refusals;
        self.ledger.refusals.extend(
            fold.undecodable
                .iter()
                .map(|id| Refused::of("undecodable", Some(id))),
        );
        self.ledger.refusals.extend(judged.notes);
        for l in &fold.landed.all {
            if let Err(word) = l.line {
                let refused = Refused::of(word, Some(&l.record));
                self.ledger.refusals.push(refused);
            }
        }
        let (lines, over) = fold.landed.owed(self.ledger.moved, now);
        if over > 0 {
            const WORD: &str = "moves-not-republished";
            self.ledger.notes.retain(|n| n.word != WORD);
            self.ledger.notes.push(Refused {
                waiting: Some(over),
                ..Refused::of(WORD, None)
            });
        }
        // A refusal stands while the records still ask for the same entry.
        let moved = fold.landed.all.iter().filter_map(|l| l.line.as_ref().ok());
        let wanted: BTreeSet<String> = send
            .iter()
            .map(Publish::id)
            .chain(moved.map(Landed::id))
            .collect();
        self.ledger.refused.retain(|id, _| wanted.contains(id));
        // A replay that outlasts a cycle goes on where it was.
        if replay {
            send.retain(|entry| !self.ledger.replay.sent.contains(&entry.id()));
        }
        let mut waiting = 0;
        self.step.unacknowledged = send.len() + lines.len();
        for entry in send {
            if self.ledger.refused.contains_key(&entry.id()) {
                self.step.unacknowledged -= 1;
                continue;
            }
            let new = entry.op == Op::Open && !self.ledger.open.contains_key(&entry.key());
            if new && self.elsewhere + self.ledger.open.len() >= MAX_OPEN {
                waiting += 1;
                continue;
            }
            let id = entry.id();
            self.send(entry, true)?;
            self.step.unacknowledged -= 1;
            if replay {
                self.ledger.replay.sent.insert(id);
            }
        }
        // After the items: a line asks nothing of anyone.
        for (position, line) in lines {
            let id = line.id();
            if !self.ledger.refused.contains_key(&id) {
                let cx = self.cx;
                let send = || moves::landed(cx.http, cx.origin, cx.credential, cx.host_id, &line);
                if let Some(refused) = self.send_line(&id, &line.loop_record.id, send)? {
                    self.ledger.refused.insert(id, refused);
                }
            }
            self.step.unacknowledged -= 1;
            self.ledger.moved = Some(position);
        }
        if waiting > 0 {
            self.ledger.refusals.push(Refused {
                waiting: Some(waiting),
                ..Refused::of("bound-reached", None)
            });
        }
        // What is opened or refused has settled.
        let l = &mut self.ledger;
        for n in fold.asked() {
            // An item can still be open on a candidate's earlier acceptance.
            let opened =
                |held: &Publish| !n.is_candidate() || held.subject.digest == n.record.digest;
            if let Ok(open) = &n.open
                && (l.open.get(&open.key()).is_some_and(opened)
                    || l.refused.contains_key(&open.id()))
            {
                l.settling.remove(&n.record.digest);
            }
        }
        let open: BTreeSet<&String> = l.open.values().map(|i| &i.subject.digest).collect();
        l.unadmitted.retain(|digest, _| open.contains(digest));
        // With opens or reads waiting, no cursor: the next cycle reads the
        // whole record again.
        self.ledger.cursor = fold.head.clone().filter(|_| waiting == 0 && !judged.unread);
        self.ledger.chain_mismatch = false;
        if replay {
            self.ledger.replay_due = false;
            self.ledger.replay = Progress::default();
            self.ledger.replayed_at = Some(self.cx.clock.now());
        }
        self.save()
    }

    /// Send one entry. It is written to the ledger first, and stays there
    /// while the hub may have taken it without this host learning so. An
    /// entry that is not `fresh` was already sent once: only an answer about
    /// the entry itself clears it.
    fn send(&mut self, entry: Publish, fresh: bool) -> Result<(), Hold> {
        self.may_send()?;
        self.ledger.pending = Some(entry.clone());
        self.save()?;
        let cx = self.cx;
        let answer = items::publish(cx.http, cx.origin, cx.credential, cx.host_id, &entry);
        self.asked()?;
        let why = match answer {
            Ok(_) => {
                match entry.op {
                    Op::Open => self.ledger.open.insert(entry.key(), entry),
                    _ => self.ledger.open.remove(&entry.key()),
                };
                self.step.acknowledged += 1;
                self.ledger.pending = None;
                self.ledger.failures = 0;
                self.ledger.retry_at = 0;
                self.ledger.repository_not_held = false;
                return Ok(());
            }
            // A cell from before the member. It took nothing, so the item is
            // opened without its time; one that has none is not refused so.
            Err(NotTaken::Entry {
                status: 422,
                member,
            }) if entry.recorded_at.is_some() && member.as_deref() == Some(RECORDED_AT) => {
                self.ledger.pending = None;
                let undated = Publish {
                    recorded_at: None,
                    ..entry
                };
                return self.send(undated, true);
            }
            // A hub from before the member. It took nothing, so the item is
            // sent once more without it, and that is said while it is open.
            Err(NotTaken::Entry {
                status: 422,
                member,
            }) if entry.kind == Kind::Candidate
                && entry.detail.contains_key(ATTEMPT)
                && member.as_deref() == Some(DETAIL_ATTEMPT) =>
            {
                let said = Refused {
                    member,
                    ..Refused::of(ATTEMPT_NOT_ADMITTED, Some(&entry.subject.id))
                };
                let of = entry.subject.digest.clone();
                self.ledger.unadmitted.insert(of, said);
                self.ledger.pending = None;
                return self.send(without_attempt(entry), true);
            }
            Err(NotTaken::Entry { status, member }) => {
                let refused = Refused {
                    publish_id: Some(entry.id()),
                    member,
                    ..Refused::of(&format!("refused-{status}"), Some(&entry.subject.id))
                };
                self.ledger.refused.insert(entry.id(), refused);
                self.ledger.pending = None;
                return Ok(());
            }
            Err(why) => why,
        };
        if fresh && why != NotTaken::Unanswered {
            self.ledger.pending = None;
        }
        Err(self.unanswered(&why)?)
    }

    /// Send one moved line, of publish id `id` and about `record`; its refusal
    /// where the hub refused it. Nothing is kept of it before its answer: one
    /// sent again is the hub's same line.
    fn send_line(
        &mut self,
        id: &str,
        record: &str,
        send: impl FnOnce() -> Result<(), NotTaken>,
    ) -> Result<Option<Refused>, Hold> {
        self.may_send()?;
        let answer = send();
        self.asked()?;
        match answer {
            Ok(()) => {
                self.step.acknowledged += 1;
                self.ledger.failures = 0;
                self.ledger.retry_at = 0;
                self.ledger.repository_not_held = false;
                Ok(None)
            }
            Err(NotTaken::Entry { status, member }) => Ok(Some(Refused {
                publish_id: Some(id.to_string()),
                member,
                ..Refused::of(&format!("refused-{status}"), Some(record))
            })),
            Err(why) => Err(self.unanswered(&why)?),
        }
    }

    /// What an answer that says nothing of the entry holds.
    fn unanswered(&mut self, why: &NotTaken) -> Result<Hold, Hold> {
        if *why != NotTaken::NotFound {
            return self.hold(why);
        }
        // The hub answers a host and a repository it does not hold alike.
        self.may_send()?;
        let cx = self.cx;
        let holds = items::holds_host(cx.http, cx.origin, cx.credential, cx.host_id);
        self.asked()?;
        match holds {
            Ok(false) => {
                self.save()?;
                Ok(Hold::Host(Stopped::HostNotRegistered))
            }
            Ok(true) => {
                self.ledger.repository_not_held = true;
                self.hold(&NotTaken::NotFound)
            }
            Err(why) => self.hold(&why),
        }
    }

    /// What an answer that is no acknowledgement holds, with the backoff
    /// before the next call where one is owed.
    fn hold(&mut self, why: &NotTaken) -> Result<Hold, Hold> {
        let stopped = stops(why);
        if matches!(stopped, None | Some(Stopped::Unreachable)) {
            let l = &mut self.ledger;
            l.failures = l.failures.saturating_add(1);
            l.retry_at = self.cx.clock.now() + backoff(self.cx.period, l.failures);
        }
        self.save()?;
        Ok(stopped.map_or(Hold::Repository(self.waiting()), Hold::Host))
    }

    fn report(self, hold: Option<Hold>) -> Step {
        let mut step = self.step;
        let l = self.ledger;
        let open: BTreeSet<&String> = l.open.values().map(|i| &i.subject.digest).collect();
        let unadmitted = l.unadmitted.into_iter();
        let unadmitted: Vec<Refused> = unadmitted
            .filter(|(digest, _)| open.contains(digest))
            .map(|(_, said)| said)
            .collect();
        step.cursor = l.cursor;
        step.open = l.open.len();
        step.unacknowledged = step.unacknowledged.max(usize::from(l.pending.is_some()));
        step.replayed_at = l.replayed_at;
        step.refusals = l.refusals;
        step.refusals.extend(l.notes);
        step.refusals.extend(unadmitted);
        step.refusals.extend(l.refused.into_values());
        step.refusals.extend(l.corpus.says);
        step.refusals.extend(l.corpus.refused.into_values());
        let word = match hold {
            Some(Hold::Repository(word)) => word,
            Some(Hold::Host(Stopped::LoggedOut)) => Some("logged-out"),
            Some(Hold::Host(Stopped::HostNotRegistered)) => Some("host-not-registered"),
            _ => None,
        };
        step.refusals.extend(word.map(|w| Refused::of(w, None)));
        step
    }
}
