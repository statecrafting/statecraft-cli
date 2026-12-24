//! Plain session events to the person's own aicortex (spec 182): which
//! records become events, the local log, the send after a verb, and the
//! `events` verbs.
//!
//! Off unless `home.json` names a destination and lists the repository. A send
//! runs after the verb's answer is written, takes at most [`LIMIT`], and
//! changes no answer, record or exit code: a failure is one line on standard
//! error. An event is an unsigned report and proves nothing about a run.

use crate::exit::Exit;
use crate::record_submission::Known;
use crate::render::{Answer, ErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use statecraft_environment::registry::Registry;
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::Enrolment;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::discovery::discover;
use statecraft_hosted::grant::{self, Revocation};
use statecraft_hosted::http::Http;
use statecraft_hosted::session_events::{self as client, Config, Sent};
use statecraft_hosted::{Clock, Error as HostedError, Origin, SystemClock};
use statecraft_run::record::{Chain, Entry, Kind};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long all the requests of one verb may take together.
pub const LIMIT: Duration = Duration::from_secs(5);

/// The most events one verb sends.
pub const BATCH: usize = 20;

/// `events login`'s usage line.
pub const LOGIN_USAGE: &str = "usage: events login";
/// `events logout`'s usage line.
pub const LOGOUT_USAGE: &str = "usage: events logout";
/// `events show`'s usage line.
pub const SHOW_USAGE: &str = "usage: events show <path>";

/// The refusal's reason on a machine `host login` has bound.
pub const HOST_BOUND: &str = "host-bound";

const PRODUCER: &str = "statecraft-cli";

/// What an `events` verb returns: an answer, or a usage message.
pub type Outcome = Result<Answer<Value>, String>;

// ---------------------------------------------------------------------------
// Where events go
// ---------------------------------------------------------------------------

/// Whether this machine is bound to a person by `host login` (section 3.7).
/// An enrolment that cannot be read counts as one.
fn host_bound() -> bool {
    statecraft_home::home::host_directory()
        .is_some_and(|dir| !matches!(Enrolment::read(&HostDir::new(dir)), Ok(None)))
}

/// `home.json`'s configuration; `None` when it has none.
fn configured(home: &Path) -> Result<Option<Config>, String> {
    let layout = statecraft_home::home::Layout::new(home);
    let personal = statecraft_home::home::Personal::read(&layout).map_err(|e| e.to_string())?;
    personal
        .session_events
        .as_ref()
        .map(Config::parse)
        .transpose()
}

/// Whether `root`'s committed declaration carries the member, which only the
/// person's own `home.json` may.
fn in_declaration(root: &Path) -> bool {
    statecraft_environment::manifest::Manifest::read(root)
        .ok()
        .flatten()
        .is_some_and(|m| m.project.session_events.is_some())
}

const PROJECT_LAYER: &str = "the project declaration carries sessionEvents; where records are \
                             sent is the operator's choice, in home.json";

// ---------------------------------------------------------------------------
// The events
// ---------------------------------------------------------------------------

/// One event the chain owes, as it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Event {
    /// Its source record's hash.
    id: String,
    value: Value,
}

impl Event {
    /// The exact bytes. An object's members are in name order, so an event
    /// kept in the log and read back has the same ones.
    fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&self.value).expect("an event serializes")
    }

    /// The same, for `events show`: its member names are aicortex's, so an
    /// answer of this product's carries the event as one string.
    fn text(&self) -> String {
        self.value.to_string()
    }
}

/// A word a record holds that may stand in an event: short and plain, so text
/// someone wrote can never pass as one.
fn plain(word: Option<&str>) -> Option<&str> {
    word.filter(|w| {
        (1..=64).contains(&w.len())
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
}

/// The adapter an attempt ran: its outcome's own, or its work order's.
fn adapter(chain: &Chain, entry: &Entry) -> String {
    let of_order = || {
        statecraft_run::work_order::recorded(chain, &entry.run_id)
            .ok()?
            .into_iter()
            .find(|(attempt, _)| *attempt == entry.attempt)
            .map(|(_, order)| order.adapter)
    };
    let own = entry
        .detail
        .pointer("/providerSession/adapter")
        .and_then(Value::as_str)
        .map(str::to_string);
    let found = own.or_else(of_order);
    plain(found.as_deref())
        .unwrap_or(statecraft_home::home::NOT_RECORDED)
        .to_string()
}

/// The event a record gives (sections 3.2 and 3.3); most give none.
fn event_of(chain: &Chain, hash: &str, at: &str, payload: &Value, project: &str) -> Option<Event> {
    let entry: Entry = serde_json::from_value(payload.clone()).ok()?;
    let seconds = statecraft_trace::projection::unix_nanos(at)? / 1_000_000_000;
    let (run, attempt) = (&entry.run_id, entry.attempt);
    let word = |key: &str| entry.detail.get(key).and_then(Value::as_str);
    let agent = json!({ "kind": "agent", "id": PRODUCER });
    let (kind, actor, body) = match (entry.kind, entry.subject.as_str()) {
        (Kind::Outcome, statecraft_run::session::OUTCOME_SUBJECT) => {
            let outcome = word("outcome")?;
            if !["completed", "failed", "refused", "interrupted", "cancelled"].contains(&outcome) {
                return None;
            }
            let mut body = format!(
                "Attempt {attempt} of run {run} in {project} ended {outcome} at {at}, adapter {}.",
                adapter(chain, &entry)
            );
            if outcome == "completed" {
                body.push_str(
                    " Completed means the attempt ran to its end, not that its work was accepted.",
                );
            }
            ("outcome", agent, body)
        }
        (Kind::Evidence, statecraft_run::review::DECISION_SUBJECT) => {
            let value = word("value").filter(|v| matches!(*v, "land" | "hold"))?;
            let (actor, by) = match entry.detail.pointer("/by/kind").and_then(Value::as_str)? {
                "operator" => (json!({ "kind": "human", "id": "operator" }), "an operator"),
                "policy" => (agent, "policy"),
                _ => return None,
            };
            let body = format!(
                "Attempt {attempt} of run {run} in {project} was decided {value} at {at} by {by}."
            );
            ("decision", actor, body)
        }
        _ => return None,
    };
    Some(Event {
        id: hash.to_string(),
        value: json!({
            "producer": { "id": PRODUCER, "version": env!("CARGO_PKG_VERSION") },
            "event_id": hash,
            "session_id": format!("{run}/{attempt}"),
            "project": project,
            "spec": statecraft_run::spec_return::spec_of_run(chain, run),
            "kind": kind,
            "actor": actor,
            "timestamp": seconds,
            "body": body,
        }),
    })
}

// ---------------------------------------------------------------------------
// The log (section 3.6)
// ---------------------------------------------------------------------------

/// The log's first line: nothing recorded before it is ever sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Begun {
    version: u32,
    /// When, RFC 3339 UTC.
    began: String,
    /// The chain's last record at that moment; none for an empty chain.
    after: Option<String>,
}

/// One attempted or withheld event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Line {
    event_id: String,
    at: String,
    result: String,
    /// The event as sent. A withheld one is not kept: what it held is why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memory_id: Option<String>,
    /// The problem's code, or why it was not sent or withheld.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

const NOT_SENT: &str = "not-sent";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Log {
    begun: Begun,
    lines: Vec<Line>,
}

impl Log {
    fn path(home: &Path, root: &Path) -> PathBuf {
        client::directory(home).join(format!("{}.jsonl", statecraft_run::repository::key(root)))
    }

    /// `Ok(None)` when there is none. A line cut short makes the whole
    /// unreadable: what it settled is not known.
    fn read(path: &Path) -> Result<Option<Log>, String> {
        use std::os::unix::fs::PermissionsExt;
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.kind().to_string()),
        };
        if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
            return Err("it is not an owner-only regular file".to_string());
        }
        let text = std::fs::read_to_string(path).map_err(|e| e.kind().to_string())?;
        let malformed = || "it is malformed".to_string();
        let whole = text.strip_suffix('\n').ok_or_else(malformed)?;
        let mut lines = whole.split('\n');
        let begun: Begun =
            serde_json::from_str(lines.next().unwrap_or_default()).map_err(|_| malformed())?;
        if begun.version != 1 {
            return Err(format!("its version is {}", begun.version));
        }
        let lines = lines
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()
            .map_err(|_| malformed())?;
        Ok(Some(Log { begun, lines }))
    }

    /// Begin a log at now, on `chain`.
    fn begin(path: &Path, chain: &Chain) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let dir = path.parent().expect("a log has a directory");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        let begun = Begun {
            version: 1,
            began: now(),
            after: chain.records().last().map(|r| r.record_hash.clone()),
        };
        write_line(path, &begun, true)
    }

    fn append(path: &Path, line: &Line) -> std::io::Result<()> {
        write_line(path, line, false)
    }

    /// The events recorded since the log began that have no final result,
    /// oldest first.
    fn owed(&self, chain: &Chain, project: &str) -> Vec<Event> {
        let settled: BTreeSet<&str> = self
            .lines
            .iter()
            .filter(|l| l.result != NOT_SENT)
            .map(|l| l.event_id.as_str())
            .collect();
        // An event tried before goes again as the bytes it went as.
        let tried: BTreeMap<&str, &Value> = self
            .lines
            .iter()
            .filter_map(|l| Some((l.event_id.as_str(), l.event.as_ref()?)))
            .collect();
        let nanos = statecraft_trace::projection::unix_nanos;
        let began = nanos(&self.begun.began);
        let records = chain.records();
        // By place where the chain still holds the record the log began after,
        // since a time names a second and not a record; and by time always.
        let after = self
            .begun
            .after
            .as_ref()
            .map(|after| records.iter().position(|r| r.record_hash == *after));
        let from = after.flatten().map_or(0, |at| at + 1);
        // Where it does not, a record of that very second may be older.
        let placed = after != Some(None);
        records[from..]
            .iter()
            .filter(|r| {
                let at = nanos(&r.timestamp);
                at > began || (placed && at == began)
            })
            .filter(|r| !settled.contains(r.record_hash.as_str()))
            .filter_map(|r| {
                let mut event = event_of(chain, &r.record_hash, &r.timestamp, &r.payload, project)?;
                if let Some(value) = tried.get(r.record_hash.as_str()) {
                    event.value = (*value).clone();
                }
                Some(event)
            })
            .collect()
    }
}

fn write_line(path: &Path, line: &impl Serialize, new: bool) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut bytes = serde_json::to_vec(line)?;
    bytes.push(b'\n');
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create_new(new).mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(&bytes)?;
    file.sync_all()
}

fn now() -> String {
    statecraft_environment::time::rfc3339_utc(SystemClock.now() as i64)
}

// ---------------------------------------------------------------------------
// The send after a verb (sections 3.2, 3.5 and 3.6)
// ---------------------------------------------------------------------------

/// What a verb notes before it runs.
pub struct Watch {
    armed: Option<Armed>,
}

struct Armed {
    home: PathBuf,
    root: PathBuf,
    config: Config,
    project: String,
    /// The chain's length before the verb.
    from: usize,
}

fn say(stderr: &mut dyn Write, line: &str) {
    let _ = writeln!(stderr, "statecraft-cli: session events: {line}");
}

/// Note the chain before a verb that may append to it, and begin the
/// repository's log if it has none. Whatever turns the sending off is one
/// line, and the verb goes on.
pub fn watch(home: &Path, typed: &Path, stderr: &mut dyn Write) -> Watch {
    let armed = armed(home, typed, stderr).unwrap_or_else(|line| {
        say(stderr, &format!("nothing is sent: {line}"));
        None
    });
    Watch { armed }
}

fn armed(home: &Path, typed: &Path, stderr: &mut dyn Write) -> Result<Option<Armed>, String> {
    // The supervised session's own invocations send nothing (section 3.2).
    if crate::delivery::inside_run_attempt().is_some() {
        return Ok(None);
    }
    // An unreadable home or register, or no such project, is the verb's own
    // answer.
    let Ok(registry) = Registry::read(home) else {
        return Ok(None);
    };
    let Ok(root) = crate::application::registered(&registry, typed) else {
        return Ok(None);
    };
    if in_declaration(&root) {
        return Err(PROJECT_LAYER.to_string());
    }
    let Some(config) = configured(home)? else {
        return Ok(None);
    };
    let Some(project) = config.project(&root).map(str::to_string) else {
        return Ok(None);
    };
    if host_bound() {
        return Ok(None);
    }
    let chain = read_chain(home, &root)?;
    let path = Log::path(home, &root);
    let begin = match Log::read(&path) {
        Ok(Some(_)) => None,
        Ok(None) => Some("there is no log yet".to_string()),
        Err(why) => {
            let aside = path.with_extension(format!("unreadable-{}", SystemClock.now()));
            std::fs::rename(&path, &aside)
                .map_err(|e| format!("the log cannot be set aside: {}", e.kind()))?;
            Some(format!("the log cannot be read ({why}) and is set aside"))
        }
    };
    if let Some(why) = begin {
        Log::begin(&path, &chain).map_err(|e| format!("the log cannot begin: {}", e.kind()))?;
        say(
            stderr,
            &format!("{why}; events start now, and nothing recorded before is sent"),
        );
    }
    Ok(Some(Armed {
        home: home.to_path_buf(),
        root,
        config,
        project,
        from: chain.records().len(),
    }))
}

fn read_chain(home: &Path, root: &Path) -> Result<Chain, String> {
    Chain::read(home, root)
        .map(|(chain, _)| chain)
        .map_err(|_| "the run record cannot be read".to_string())
}

impl Watch {
    /// Send what the chain owes, if the verb appended to it. Called after its
    /// answer is written.
    pub fn send(self, stderr: &mut dyn Write) {
        let Some(armed) = self.armed else {
            return;
        };
        if let Err(line) = armed.send() {
            say(stderr, &line);
        }
    }
}

impl Armed {
    /// The line for what was not sent.
    fn send(&self) -> Result<(), String> {
        let chain = read_chain(&self.home, &self.root)?;
        // Nothing is sent while an attempt runs, this verb's or another's.
        if chain.records().len() <= self.from
            || statecraft_run::session::live_attempt(&chain).is_some()
        {
            return Ok(());
        }
        if host_bound() {
            return Ok(());
        }
        let host = statecraft_trace::config::host_of(self.config.origin.as_str());
        let held = statecraft_run::lock::try_acquire_file(&lock_path(&self.home));
        let path = Log::path(&self.home, &self.root);
        let log = Log::read(&path)
            .and_then(|log| log.ok_or_else(|| "it is gone".to_string()))
            .map_err(|why| format!("nothing is sent: the log cannot be read: {why}"))?;
        let owed = log.owed(&chain, &self.project);
        if owed.is_empty() {
            return Ok(());
        }
        let not_sent = |left: usize, why: &str| {
            Err(format!(
                "{left} event(s) not sent to {host}: {why}; a later verb sends them"
            ))
        };
        if held.is_err() {
            return not_sent(owed.len(), "another verb is sending");
        }
        let mut left = owed.len();
        let mut session = Session::new(self);
        let batch = &owed[..owed.len().min(BATCH)];
        for (event, reason) in batch.iter().zip(withheld(&self.home, &self.root, batch)) {
            let bytes = event.bytes();
            let mut line = Line {
                event_id: event.id.clone(),
                at: now(),
                result: NOT_SENT.to_string(),
                event: Some(event.value.clone()),
                memory_id: None,
                reason: None,
            };
            if let Some(reason) = reason {
                line.result = "withheld".to_string();
                line.reason = Some(reason.to_string());
                line.event = None;
            } else {
                // No request was made for the event, so it has no line.
                let sent = match session.post(&bytes) {
                    Ok(sent) => sent,
                    Err(why) => return not_sent(left, &why),
                };
                match sent {
                    Sent::Answered { state, memory } => {
                        line.result = state.to_string();
                        line.memory_id = memory;
                    }
                    Sent::Rejected(code) => {
                        line.result = "rejected".to_string();
                        line.reason = code;
                    }
                    Sent::Unauthorized => line.reason = Some(LOG_IN.to_string()),
                    Sent::NotSent(why) => line.reason = Some(why),
                }
            }
            Log::append(&path, &line)
                .map_err(|e| format!("the log cannot be written: {}", e.kind()))?;
            if line.result == NOT_SENT {
                return not_sent(left, line.reason.as_deref().unwrap_or_default());
            }
            left -= 1;
        }
        Ok(())
    }
}

/// The lock on the credential and the logs. One sender at a time: it renews
/// the credential and appends results.
fn lock_path(home: &Path) -> PathBuf {
    client::directory(home).join("sending")
}

/// Wait for a send in progress to end, which its own limit bounds, so that it
/// cannot store a renewed credential after this one is changed.
fn exclusive(home: &Path) -> Result<statecraft_run::lock::Held, String> {
    let until = std::time::Instant::now() + 2 * LIMIT;
    loop {
        match statecraft_run::lock::try_acquire_file(&lock_path(home)) {
            Ok(held) => return Ok(held),
            Err(e) if std::time::Instant::now() >= until => return Err(e.to_string()),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

const LOG_IN: &str = "log in with `events login`";

/// The credential and the client of one send.
struct Session<'a> {
    armed: &'a Armed,
    http: Http,
    credential: Option<Credential>,
    renewed: bool,
}

impl<'a> Session<'a> {
    fn new(armed: &'a Armed) -> Self {
        Session {
            armed,
            http: Http::until(LIMIT),
            credential: None,
            renewed: false,
        }
    }

    /// Post one event, renewing the credential once when it has lapsed or is
    /// refused. The error says why no request was made for it.
    fn post(&mut self, bytes: &[u8]) -> Result<Sent, String> {
        let origin = &self.armed.config.origin;
        let held = match self.credential.take() {
            Some(held) => held,
            None => client::store(&self.armed.home)
                .load(origin)
                .ok()
                .flatten()
                .ok_or(LOG_IN)?,
        };
        let held = if SystemClock.now() < held.expires_at() {
            held
        } else {
            self.renew(&held)?
        };
        let sent = client::post(&self.http, origin, held.access_token.expose(), bytes);
        if sent != Sent::Unauthorized || self.renewed {
            self.credential = Some(held);
            return Ok(sent);
        }
        let Ok(held) = self.renew(&held) else {
            return Ok(sent);
        };
        let sent = client::post(&self.http, origin, held.access_token.expose(), bytes);
        self.credential = Some(held);
        Ok(sent)
    }

    fn renew(&mut self, held: &Credential) -> Result<Credential, String> {
        if self.renewed {
            return Err(LOG_IN.to_string());
        }
        self.renewed = true;
        let Config {
            origin, client_id, ..
        } = &self.armed.config;
        let why = |e: HostedError| match e {
            HostedError::Failed { why, .. } => format!("the sign-in was not renewed: {why}"),
            _ => LOG_IN.to_string(),
        };
        let endpoints = discover(&self.http, origin).map_err(why)?;
        let renewed = grant::refresh(
            &self.http,
            &endpoints,
            origin,
            client_id,
            held,
            &SystemClock,
        )
        .map_err(why)?;
        client::writes_only(&renewed).map_err(|e| e.to_string())?;
        client::store(&self.armed.home)
            .save(origin, &renewed)
            .map_err(|e| e.to_string())?;
        Ok(renewed)
    }
}

/// Why each event is withheld, if it is (section 3.4), by the secrets this process can
/// obtain and the local paths spec 123 names.
fn withheld(home: &Path, root: &Path, events: &[Event]) -> Vec<Option<&'static str>> {
    let user = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from);
    let temporary = std::env::temp_dir();
    let mut prefixes: Vec<&Path> = vec![home, &temporary];
    prefixes.extend(user.as_deref());
    crate::trajectory::with_known_secrets(home, |secrets, _| {
        let secrets = secrets.iter().map(|(_, value)| *value);
        let known = Known::new(secrets, &prefixes, root);
        events
            .iter()
            .map(|e| known.withholds(&e.bytes(), false).map(|r| r.word()))
            .collect()
    })
}

// ---------------------------------------------------------------------------
// The verbs (section 3.7)
// ---------------------------------------------------------------------------

fn operands(rest: &[String], count: usize, usage: &str) -> Result<Vec<String>, String> {
    let words: Vec<String> = rest.iter().filter(|a| *a != "--json").cloned().collect();
    if words.len() != count || words.iter().any(|w| w.starts_with("--")) {
        return Err(usage.to_string());
    }
    Ok(words)
}

fn refused(reason: &str, summary: String) -> Answer<Value> {
    Answer::new(json!({ "reason": reason }), Exit::Refused, summary).with_kind(ErrorKind::Refused)
}

fn hosted(e: &HostedError) -> Answer<Value> {
    match e {
        HostedError::Failed { .. } => io(e.to_string()),
        _ => refused("refused", e.to_string()),
    }
}

fn io(why: String) -> Answer<Value> {
    Answer::new(json!({}), Exit::Failed, why).with_kind(ErrorKind::Io)
}

fn bound() -> Answer<Value> {
    refused(
        HOST_BOUND,
        "host-bound: `host login` has bound this machine to a person, so no sign-in for session \
         events is kept here"
            .to_string(),
    )
}

/// `events login`: the device grant against the configured origin, for writing
/// only.
pub fn login(home: &Path, rest: &[String]) -> Outcome {
    operands(rest, 0, LOGIN_USAGE)?;
    if host_bound() {
        return Ok(bound());
    }
    let config = match configured(home) {
        Ok(Some(config)) => config,
        Ok(None) => {
            return Ok(refused(
                "not-configured",
                "home.json has no sessionEvents: nothing says where to log in".to_string(),
            ));
        }
        Err(why) => return Ok(refused("not-configured", why)),
    };
    let Config {
        origin, client_id, ..
    } = &config;
    let http = Http::new();
    let run = || -> Result<Credential, HostedError> {
        let endpoints = discover(&http, origin)?;
        let start = grant::start(&http, &endpoints, client_id, &[client::SCOPE.to_string()])
            .map_err(|e| match e {
                HostedError::Refused(why) => HostedError::Refused(format!(
                    "the issuer refused the client {client_id}: {why}"
                )),
                e => e,
            })?;
        // The person acts now; the answer comes when the grant ends.
        eprintln!(
            "To let session events be written to {origin}, visit {} and enter the code {}",
            start
                .verification_uri_complete
                .as_deref()
                .unwrap_or(&start.verification_uri),
            start.user_code
        );
        let credential = grant::poll(&http, &endpoints, origin, client_id, &start, &SystemClock)?;
        client::writes_only(&credential)?;
        Ok(credential)
    };
    let credential = match run() {
        Ok(credential) => credential,
        Err(e) => return Ok(hosted(&e)),
    };
    let undo = |answer: Answer<Value>| {
        let _ = grant::revoke(&http, origin, &credential);
        Ok(answer)
    };
    let _held = match exclusive(home) {
        Ok(held) => held,
        Err(why) => return undo(io(why)),
    };
    // The person may have bound the machine while the grant waited.
    if host_bound() {
        return undo(bound());
    }
    if let Err(e) = client::store(home).save(origin, &credential) {
        return undo(hosted(&e));
    }
    Ok(Answer::new(
        json!({
            "origin": origin.as_str(),
            "clientId": client_id,
            "scope": client::SCOPE,
            "expiresAt": credential.expires_at(),
        }),
        Exit::Ok,
        format!(
            "logged in to {origin} as {client_id}, for {} only\n",
            client::SCOPE
        ),
    ))
}

/// Revoke and delete the credential, at the origin it was granted by. The word
/// for the revocation; `None` when none was held.
///
/// # Errors
///
/// The credential's file could not be removed.
pub fn forget(home: &Path) -> Result<Option<&'static str>, String> {
    // No directory, no credential: nothing is made to find that out.
    if !client::directory(home).exists() {
        return Ok(None);
    }
    let _held = exclusive(home)?;
    let store = client::store(home);
    let mut word = "unreadable";
    if let Ok(held) = store.held() {
        let Some(credential) = held.first() else {
            return Ok(None);
        };
        if let Ok(origin) = Origin::parse(&credential.origin) {
            word = match grant::revoke(&Http::new(), &origin, credential) {
                Revocation::Confirmed => "confirmed",
                Revocation::NotConfirmed(_) => "not-confirmed",
                Revocation::Unreachable => "unreachable",
            };
        }
    }
    // One file, whatever origin it names.
    let any = Origin::parse("https://localhost").expect("an origin");
    store
        .delete(&any)
        .map(|deleted| deleted.then_some(word))
        .map_err(|e| e.to_string())
}

/// `events logout`.
pub fn logout(home: &Path, rest: &[String]) -> Outcome {
    operands(rest, 0, LOGOUT_USAGE)?;
    Ok(match forget(home) {
        Ok(None) => Answer::new(
            json!({ "held": false }),
            Exit::Ok,
            "no sign-in for session events is held\n",
        ),
        Ok(Some(word)) => Answer::new(
            json!({ "held": true, "revocation": word, "deleted": true }),
            Exit::Ok,
            format!("the sign-in for session events is deleted; its revocation: {word}\n"),
        ),
        Err(why) => io(why),
    })
}

/// `events show <path>`: with no network request and no write, the
/// configuration, the log's results and the events a send would carry now.
pub fn show(
    home: &Path,
    registry: &Registry,
    rest: &[String],
    absolute: impl Fn(&str) -> PathBuf,
) -> Outcome {
    let words = operands(rest, 1, SHOW_USAGE)?;
    let root = match crate::application::registered(registry, &absolute(&words[0])) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let config = configured(home);
    let project = config
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(|c| c.project(&root));
    let off = if in_declaration(&root) {
        Some(PROJECT_LAYER.to_string())
    } else {
        match (&config, project) {
            (Err(why), _) => Some(why.clone()),
            (Ok(None), _) => Some("home.json has no sessionEvents".to_string()),
            (Ok(Some(_)), None) => Some("home.json does not list this repository".to_string()),
            _ if host_bound() => Some(format!("{HOST_BOUND}: this machine is a host")),
            _ => None,
        }
    };
    let log = Log::read(&Log::path(home, &root));
    let (results, began) = match &log {
        Ok(Some(log)) => {
            let lines = log.lines.iter().map(|line| {
                let mut shown = json!(line);
                if let Some(event) = &line.event {
                    shown["event"] = json!(event.to_string());
                }
                shown
            });
            (lines.collect(), json!(log.begun.began))
        }
        Ok(None) => (json!([]), json!(statecraft_home::home::NOT_RECORDED)),
        Err(why) => (json!([]), json!(format!("unreadable: {why}"))),
    };
    let mut events = Vec::new();
    let mut owed = 0;
    if let (None, Some(project), Ok(Some(log))) = (&off, project, &log) {
        let chain = match read_chain(home, &root) {
            Ok(chain) => chain,
            Err(why) => return Ok(io(why)),
        };
        let all = log.owed(&chain, project);
        owed = all.len();
        let batch = &all[..all.len().min(BATCH)];
        events = batch
            .iter()
            .zip(withheld(home, &root, batch))
            .map(|(e, reason)| match reason {
                Some(reason) => json!({ "eventId": e.id, "withheld": reason }),
                None => json!({ "eventId": e.id, "event": e.text() }),
            })
            .collect();
    }
    let credential = config.as_ref().ok().and_then(Option::as_ref).map(|c| {
        match client::store(home).load(&c.origin) {
            Ok(Some(held)) => json!({ "held": true, "expiresAt": held.expires_at() }),
            Ok(None) => json!({ "held": false }),
            Err(e) => json!({ "held": false, "why": e.to_string() }),
        }
    });
    let named = config.as_ref().ok().and_then(Option::as_ref);
    let summary = match &off {
        Some(why) => format!("session events are off here: {why}\n"),
        None => format!(
            "session events of {} go to {} as {}; log began {}, {} line(s); {owed} waiting\n",
            root.display(),
            named.map_or("", |c| c.origin.as_str()),
            project.unwrap_or_default(),
            began.as_str().unwrap_or_default(),
            results.as_array().map_or(0, Vec::len),
        ),
    };
    let mut text = summary;
    for event in &events {
        text.push_str(&format!("  {event}\n"));
    }
    Ok(Answer::new(
        json!({
            "on": off.is_none(),
            "off": off,
            "origin": named.map(|c| c.origin.as_str()),
            "clientId": named.map(|c| &c.client_id),
            "project": project,
            "credential": credential,
            "began": began,
            "results": results,
            "waiting": owed,
            "events": events,
        }),
        Exit::Ok,
        text,
    ))
}
