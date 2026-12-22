//! The inbox publisher (spec 129): question items, derived from the records
//! and compared with what the hub acknowledged. **The worker's cycle does not
//! call this yet**, and no other item kind, moved line or `host status`
//! member is built.
//!
//! It is level-triggered (section 3.3): each cycle folds a repository's whole
//! record, through `record events --json`, into the questions that stand open
//! and the record that ended each other one, and sends the difference against
//! the ledger. Nothing is remembered as an event, so an outage loses nothing.
//!
//! What it reads of a question is its identity, tool name, input digest and
//! expiry; the held input is never bound to a name here, so it cannot be
//! sent. Every value then passes [`Publish::check`].

use crate::dir::{HostDir, owner_only_dir};
use crate::state::{self, Project, Reader, Reason};
use crate::worker::{MAX_BACKOFF, backoff};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{self, As, Cite, Kind, NotTaken, Op, Publish, WITHHELD};
use statecraft_hosted::{Clock, Origin, sha256_hex};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The ledgers' directory, under the host directory (section 3.1).
pub const PUBLISH: &str = "publish";

/// The longest time between two replays, seconds (section 3.5 R-5).
pub const REPLAY_SECS: u64 = 24 * 3600;

/// The most open items tracked per host (section 3.7).
pub const MAX_OPEN: usize = 1000;

/// The records asked for in one `record events` call: the verb's most.
const PAGE: &str = "10000";

const MAX_LEDGER: u64 = 16 << 20;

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
}

impl Refused {
    fn of(word: &str, record: Option<&str>) -> Refused {
        Refused {
            word: word.to_string(),
            record: record.map(str::to_string),
            publish_id: None,
            member: None,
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
    /// The chain is not the one the cursor was taken from; nothing is
    /// published until a replay succeeds.
    pub chain_mismatch: bool,
    /// A replay is owed.
    pub replay_due: bool,
    /// When the last replay succeeded, Unix seconds.
    pub replayed_at: Option<u64>,
    /// Consecutive calls the hub did not acknowledge.
    pub failures: u32,
    /// When the next call may be made, Unix seconds.
    pub retry_at: u64,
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

    fn write(&self, dir: &HostDir, path: &std::path::Path) -> Result<(), String> {
        use std::os::unix::fs::DirBuilderExt;
        let origin = path.parent().ok_or("the ledger has no directory")?;
        for d in [dir.file(PUBLISH), origin.to_path_buf()] {
            match std::fs::DirBuilder::new().mode(0o700).create(&d) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                    return Err(format!("{}: {}", d.display(), e.kind()));
                }
                _ => owner_only_dir(&d)?,
            }
        }
        let mut bytes = serde_json::to_vec_pretty(self).expect("serializable");
        bytes.push(b'\n');
        crate::write_owner_only(path, &bytes).map_err(|e| format!("{}", e.kind()))
    }
}

/// A question as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The entry that opens it, or the word it is refused under.
    pub open: Result<Publish, &'static str>,
    /// Its record's identity.
    pub record: String,
    /// The entry's closing members, once a record ended it: the position of
    /// that record, the record and how it closes the item.
    pub ended: Option<(u64, Cite, End)>,
    run: String,
    attempt: u64,
    id: String,
}

/// How a question left `open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Its `question-answer` record.
    Answered,
    /// Its `question-state` record of `expired`.
    Expired,
    /// The record that gave its attempt an outcome while it was open.
    AttemptEnded,
}

/// One repository's record, folded for section 3.3's `question` row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fold {
    /// Every question, in the order raised.
    pub questions: Vec<Question>,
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
    loop {
        let after = fold
            .head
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
            fold.take(repository, event, cursor)
                .ok_or("verb-unreadable")?;
        }
        fold.torn = page.get("tornTail").is_some_and(|t| !t.is_null());
        match page.get("more").and_then(Value::as_bool) {
            Some(false) => return Ok(fold),
            Some(true) if !events.is_empty() => {}
            _ => return Err("verb-unreadable"),
        }
    }
}

impl Fold {
    /// Fold one record. `None` when the answer is not one of `record events`:
    /// a position out of order, or a member missing.
    fn take(&mut self, repository: &str, event: &Value, cursor: Option<&Cursor>) -> Option<()> {
        let at = Cursor {
            position: event.get("position")?.as_u64()?,
            record_hash: text(event, "/recordHash")?.to_string(),
        };
        if at.position != self.head.as_ref().map_or(0, |h| h.position + 1) {
            return None;
        }
        let id = text(event, "/id")?;
        if cursor == Some(&at) {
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
        match (text(entry, "/kind")?, text(entry, "/subject")?) {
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
            // The two records that give an attempt an outcome (spec 003
            // sections 3.4 and 3.6.1 rule 4; an older reconciliation, with no
            // `basis`, gives none).
            ("outcome", "attempt") if text(detail, "/outcome").is_some() => {
                self.end_attempt(at.position, record, run, attempt);
            }
            ("reconciliation", _)
                if text(detail, "/basis").is_some()
                    && matches!(text(detail, "/verdict"), Some("confirmed" | "absent")) =>
            {
                self.end_attempt(at.position, record, run, attempt);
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
        let held = |s: &str, ok: fn(&str) -> bool| if ok(s) { s } else { WITHHELD }.to_string();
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
            // `not-recorded` is the work order's word for nobody.
            assignee: operator
                .filter(|o| o != "not-recorded")
                .map(|o| held(&o, items::is_operator)),
            expires: Some(expires),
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

/// The entry that closes `item`, opened by [`Fold`], citing what ended it.
fn close(item: &Publish, record: &Cite, how: End) -> Publish {
    let (op, closes) = match how {
        End::Answered => (Op::Resolve, Some(As::ResolvedElsewhere)),
        End::Expired => (Op::Resolve, Some(As::Expired)),
        End::AttemptEnded => (Op::Withdraw, None),
    };
    Publish {
        op,
        closes,
        record: Some(record.clone()),
        assignee: None,
        expires: None,
        detail: BTreeMap::new(),
        ..item.clone()
    }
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

/// Whether `entry` opens an item whose expiry is at or before `now`, Unix
/// seconds: the hub would close it at once, and keep another row of it for
/// every replay.
fn stale_open(entry: &Publish, now: u64) -> bool {
    entry.op == Op::Open && entry.expires.is_some_and(|e| e <= now.saturating_mul(1000))
}

/// Compare the questions with the ledger at `now`, Unix seconds. A replay
/// sends the open of every question that stands open, whether or not the
/// ledger holds it; one past its expiry is never opened.
pub fn compare(
    fold: &Fold,
    open: &BTreeMap<String, Publish>,
    replay: bool,
    now: u64,
) -> Difference {
    let mut out = Difference::default();
    let mut closes = Vec::new();
    let opens: BTreeSet<String> = fold
        .questions
        .iter()
        .filter(|q| q.ended.is_none())
        .filter_map(|q| q.open.as_ref().ok())
        .filter(|p| !stale_open(p, now))
        .map(Publish::key)
        .collect();
    for (key, item) in open {
        let same = |q: &&Question| {
            q.open
                .as_ref()
                .is_ok_and(|o| o.source == item.source && o.subject == item.subject)
        };
        match fold.questions.iter().find(same) {
            Some(q) => {
                if let Some((position, record, how)) = &q.ended {
                    closes.push((*position, close(item, record, *how)));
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
    for q in fold.questions.iter().filter(|q| q.ended.is_none()) {
        match &q.open {
            Err(word) => out.refusals.push(Refused::of(word, Some(&q.record))),
            Ok(p) if stale_open(p, now) => {}
            Ok(p) => {
                let held = open.get(&p.key()).is_some_and(|h| h.subject == p.subject);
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
    /// Per registered project, those not reached after a stop left out.
    pub steps: Vec<Step>,
    /// Why it stopped early, if it did.
    pub stopped: Option<Stopped>,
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
}

impl Publisher<'_> {
    /// One publish cycle, under the `storeEpoch` of the last heartbeat's
    /// acknowledgement. `started` is the worker's first, which replays.
    pub fn cycle(&self, store_epoch: &str, started: bool) -> Result<Cycle, Reason> {
        let projects = state::projects(self.reader, self.origin.as_str())?;
        let mut held: Vec<(PathBuf, Option<Ledger>)> = projects
            .iter()
            .map(|p| Ledger::path(self.dir, self.origin, p))
            .map(|path| (path.clone(), Ledger::read(&path)))
            .collect();
        let mut total: usize = held
            .iter()
            .filter_map(|(_, l)| Some(l.as_ref()?.open.len()))
            .sum();
        let mut out = Cycle::default();
        for (project, (path, ledger)) in projects.iter().zip(&mut held) {
            let ledger = ledger.take().unwrap_or_else(|| Ledger {
                replay_due: true,
                ..Ledger::default()
            });
            let before = ledger.open.len();
            let mut pass = Pass {
                cx: self,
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
                ledger,
            };
            let done = pass.run(project, store_epoch, started);
            total = pass.elsewhere + pass.ledger.open.len();
            out.steps.push(pass.report(done.err()));
            if let Err(Hold::Host(stopped)) = done {
                out.stopped = Some(stopped);
                break;
            }
        }
        Ok(out)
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

struct Pass<'a> {
    cx: &'a Publisher<'a>,
    path: &'a std::path::Path,
    ledger: Ledger,
    /// The open items of the host's other repositories.
    elsewhere: usize,
    step: Step,
}

impl Pass<'_> {
    fn save(&self) -> Result<(), Hold> {
        self.ledger
            .write(self.cx.dir, self.path)
            .map_err(|_| Hold::Repository(Some("ledger-unwritable")))
    }

    fn run(&mut self, project: &Project, epoch: &str, started: bool) -> Result<(), Hold> {
        let now = self.cx.clock.now();
        // No `--json` answer names a project's `origin` remote, so only a
        // repository id names it here.
        let Some(repository) = &project.repository_id else {
            return Err(Hold::Repository(Some("no-repository")));
        };
        let l = &mut self.ledger;
        l.replay_due |= started
            || l.store_epoch != epoch
            || l.repository != *repository
            || l.replayed_at
                .is_none_or(|at| at > now || now - at >= REPLAY_SECS);
        l.store_epoch = epoch.to_string();
        l.repository.clone_from(repository);
        if l.chain_mismatch && !l.replay_due {
            return Err(Hold::Repository(Some("chain-mismatch")));
        }
        // A `retry_at` further off than any backoff is a clock set back.
        if l.retry_at > now && l.retry_at - now <= MAX_BACKOFF {
            // The replay owed is kept for the cycle that may send.
            self.save()?;
            return Err(Hold::Repository(None));
        }
        let root = project.root.to_string_lossy();
        if self.unchanged(&root) {
            return Ok(());
        }
        let cursor = self.ledger.cursor.clone();
        let fold = read(self.cx.reader, repository, &root, cursor.as_ref())
            .map_err(|reason| Hold::Repository(Some(reason)))?;
        self.step.undecodable.clone_from(&fold.undecodable);
        self.step.torn = fold.torn;
        let replay = self.ledger.replay_due;
        if !fold.continues && !replay {
            self.ledger.chain_mismatch = true;
            self.save()?;
            return Err(Hold::Repository(Some("chain-mismatch")));
        }
        match self.ledger.pending.take() {
            // Taken or not, the hub holds no open item of it any more.
            Some(pending) if stale_open(&pending, now) => {}
            Some(pending) => self.send(pending, false)?,
            None => {}
        }
        self.send_all(&fold, replay)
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

    fn send_all(&mut self, fold: &Fold, replay: bool) -> Result<(), Hold> {
        let Difference { send, refusals } =
            compare(fold, &self.ledger.open, replay, self.cx.clock.now());
        self.ledger.refusals = refusals;
        // A refusal stands while the records still ask for the same entry.
        let wanted: BTreeSet<String> = send.iter().map(Publish::id).collect();
        self.ledger.refused.retain(|id, _| wanted.contains(id));
        let mut bound = false;
        self.step.unacknowledged = send.len();
        for entry in send {
            if self.ledger.refused.contains_key(&entry.id()) {
                self.step.unacknowledged -= 1;
                continue;
            }
            let new = entry.op == Op::Open && !self.ledger.open.contains_key(&entry.key());
            if new && self.elsewhere + self.ledger.open.len() >= MAX_OPEN {
                bound = true;
                continue;
            }
            self.send(entry, true)?;
            self.step.unacknowledged -= 1;
        }
        if bound {
            self.ledger
                .refusals
                .push(Refused::of("bound-reached", None));
        }
        // With opens waiting, no cursor: the next cycle reads the whole
        // record again.
        self.ledger.cursor = fold.head.clone().filter(|_| !bound);
        self.ledger.chain_mismatch = false;
        if replay {
            self.ledger.replay_due = false;
            self.ledger.replayed_at = Some(self.cx.clock.now());
        }
        self.save()
    }

    /// Send one entry. It is written to the ledger first, and stays there
    /// while the hub may have taken it without this host learning so. An
    /// entry that is not `fresh` was already sent once: only an answer about
    /// the entry itself clears it.
    fn send(&mut self, entry: Publish, fresh: bool) -> Result<(), Hold> {
        self.ledger.pending = Some(entry.clone());
        self.save()?;
        let cx = self.cx;
        let answer = items::publish(cx.http, cx.origin, cx.credential, cx.host_id, &entry);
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
                return Ok(());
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
        let hold = match why {
            NotTaken::LoggedOut => Hold::Host(Stopped::LoggedOut),
            NotTaken::NotFound => Hold::Host(Stopped::HostNotRegistered),
            NotTaken::Caller(status) => Hold::Host(Stopped::CallerRefused(status)),
            NotTaken::Unsent => Hold::Host(Stopped::Unreachable),
            _ => Hold::Repository(None),
        };
        if matches!(hold, Hold::Repository(_) | Hold::Host(Stopped::Unreachable)) {
            self.ledger.failures = self.ledger.failures.saturating_add(1);
            self.ledger.retry_at = cx.clock.now() + backoff(cx.period, self.ledger.failures);
        }
        self.save()?;
        Err(hold)
    }

    fn report(self, hold: Option<Hold>) -> Step {
        let mut step = self.step;
        let l = self.ledger;
        step.cursor = l.cursor;
        step.open = l.open.len();
        step.unacknowledged = step.unacknowledged.max(usize::from(l.pending.is_some()));
        step.replayed_at = l.replayed_at;
        step.refusals = l.refusals;
        step.refusals.extend(l.refused.into_values());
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
