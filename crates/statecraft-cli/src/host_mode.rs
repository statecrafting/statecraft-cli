//! The host verbs of spec 121 section 3.2: `host login`, `host logout` and
//! `host status`; and spec 181's `host notify`.
//!
//! A host is not a project: none of these reads a project's `hosted.json`,
//! and the client id and scope are `statecraft-hosted`'s host constants. The
//! grant, the routes and credential custody are that crate's; the host
//! directory and the issuer root pin are `statecraft-host`'s. No token
//! reaches an answer, a message or a file this module writes.

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::{Enrolment, WorkerState, person_of};
use statecraft_host::questions::{self, Questions};
use statecraft_host::registration::Commands;
use statecraft_host::service::installed_bundle;
use statecraft_host::state::Reason;
use statecraft_host::stop::{self, EndsOn, Signals, Sink, Stopper};
use statecraft_host::worker::{self, Stop};
use statecraft_host::{lock, pin};
use statecraft_host::{notify as push, prototype};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::discovery::discover;
use statecraft_hosted::grant::{self, Revocation};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::{self, HOST_CLIENT_ID, HOST_SCOPE};
use statecraft_hosted::{Error as HostedError, Origin, SystemClock};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::exit::Exit;
use crate::host_key;
use crate::render::{Answer, ErrorKind};
use crate::trust::{parse_opts, refused, require};

/// What a host verb returns: an answer, or a usage message.
pub type Outcome = Result<Answer<Value>, String>;

/// `host login`'s usage line.
pub const LOGIN_USAGE: &str = "usage: host login --hub <origin> [--issuer-root <file>]";
/// `host logout`'s usage line.
pub const LOGOUT_USAGE: &str = "usage: host logout";
/// `host status`'s usage line.
pub const STATUS_USAGE: &str = "usage: host status [--json]";
/// `host notify`'s usage line.
pub const NOTIFY_USAGE: &str = "usage: host notify <auto|always|never>";

fn hosted(e: &HostedError) -> Answer<Value> {
    match e.exit_code() {
        4 => Answer::new(json!({}), Exit::Failed, e.to_string()).with_kind(ErrorKind::Io),
        _ => Answer::new(json!({}), Exit::Refused, e.to_string()).with_kind(ErrorKind::Refused),
    }
}

pub(crate) fn no_arguments(rest: &[String], usage: &str) -> Result<(), String> {
    match rest.iter().find(|a| a.as_str() != "--json") {
        Some(arg) => Err(format!("unexpected argument `{arg}`\n{usage}")),
        None => Ok(()),
    }
}

fn host_dir() -> Result<HostDir, Answer<Value>> {
    host_key::the_host_dir().map(HostDir::new)
}

/// Revoke and delete the sign-in for session events, with one line when there
/// was one.
fn forget_session_events(home: &std::path::Path) -> Result<(), String> {
    match crate::session_events::forget(home) {
        Ok(None) => Ok(()),
        Ok(Some(word)) => {
            eprintln!(
                "the sign-in for session events is deleted, since a host keeps none; its \
                 revocation: {word}"
            );
            Ok(())
        }
        Err(why) => Err(format!(
            "the sign-in for session events could not be deleted: {why}"
        )),
    }
}

fn now() -> u64 {
    host_key::unix_now().as_secs()
}

/// `host login --hub <origin> [--issuer-root <file>]` (section 3.2).
///
/// A sign-in for session events under the product home `home` is revoked and
/// deleted first (spec 182 section 3.7): no refresh token of the person's
/// stays on a machine bound to them.
///
/// The origin and the pin file are judged before anything is sent or
/// stored: an origin with a path, userinfo or a non-loopback `http` is a
/// usage refusal, and a pin file that is a link, not regular, over 1 MiB or
/// not a root set is refused `issuer-root-invalid`.
pub fn login(rest: &[String], home: &std::path::Path) -> Outcome {
    let args: Vec<String> = rest
        .iter()
        .filter(|a| a.as_str() != "--json")
        .cloned()
        .collect();
    let o = parse_opts(&args, &["hub", "issuer-root"], &[], LOGIN_USAGE)?;
    require(&o, &["hub"], LOGIN_USAGE)?;
    let origin = Origin::parse(o.get("hub").expect("required"))
        .map_err(|e| format!("--hub: {e}\n{LOGIN_USAGE}"))?;
    let named_pin = match o.path("issuer-root") {
        None => None,
        Some(p) => match pin::read_named(&p) {
            Ok(pin) => Some(pin),
            Err(why) => {
                return Ok(refused(
                    ErrorKind::Validation,
                    format!("{}: {why}; nothing was sent or stored", pin::INVALID),
                    json!({ "reason": pin::INVALID }),
                ));
            }
        },
    };
    let dir = match host_dir() {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    if let Err(why) = dir.ensure() {
        return Ok(refused(ErrorKind::Config, why, Value::Null));
    }
    match Enrolment::read(&dir) {
        Ok(Some(e)) if e.origin != origin.as_str() => {
            return Ok(refused(
                ErrorKind::Refused,
                format!(
                    "this host is enrolled with {}; `host logout` first",
                    e.origin
                ),
                json!({ "enrolled": e.origin }),
            ));
        }
        Ok(_) => {}
        Err(why) => return Ok(refused(ErrorKind::Config, why, Value::Null)),
    }
    let host_id = match host_key::host_id_or_new(dir.root()) {
        Ok(id) => id,
        Err(a) => return Ok(a),
    };
    if let Err(why) = forget_session_events(home) {
        return Ok(refused(ErrorKind::Io, why, Value::Null));
    }
    let http = Http::new();
    let clock = SystemClock;
    let run = || -> Result<Credential, HostedError> {
        let endpoints = discover(&http, &origin)?;
        let scopes = [HOST_SCOPE.to_string()];
        let start = grant::start(&http, &endpoints, HOST_CLIENT_ID, &scopes)?;
        // The person acts now; the answer comes when the grant ends.
        eprintln!(
            "To log this host in to {origin}, visit {} and enter the code {}",
            start
                .verification_uri_complete
                .as_deref()
                .unwrap_or(&start.verification_uri),
            start.user_code
        );
        let c = grant::poll(&http, &endpoints, &origin, HOST_CLIENT_ID, &start, &clock)?;
        Store::at(&dir.hub_credentials()).save(&origin, &c)?;
        Ok(c)
    };
    let credential = match run() {
        Ok(c) => c,
        Err(e) => return Ok(hosted(&e)),
    };
    // The pin follows this login: one named now replaces any kept copy, and
    // a login that names none keeps none, so every granting act is refused
    // until a login names one (section 3.2 rule 7).
    let kept = match &named_pin {
        Some(p) => pin::store(&dir, p).map(|()| Some(p.digest())),
        None => pin::remove(&dir).map(|_| None),
    };
    // A credential that no enrolment records could never be logged out:
    // when what follows the grant cannot be written, the credential is
    // revoked and deleted before the refusal.
    let undo = |what: String| {
        let _ = grant::revoke(&http, &origin, &credential);
        let _ = Store::at(&dir.hub_credentials()).delete(&origin);
        let _ = pin::remove(&dir);
        Ok(refused(
            ErrorKind::Io,
            format!("{what}; the new credential is revoked and deleted"),
            Value::Null,
        ))
    };
    let digest = match kept {
        Ok(d) => d,
        Err(e) => return undo(format!("the issuer root pin cannot be kept: {}", e.kind())),
    };
    let enrolment = Enrolment {
        origin: origin.to_string(),
        person: person_of(credential.access_token.expose()),
        enrolled_at: now(),
    };
    if let Err(e) = enrolment.write(&dir) {
        return undo(format!("the enrolment cannot be recorded: {}", e.kind()));
    }
    // One stored while this grant waited; from here `events login` refuses.
    if let Err(why) = forget_session_events(home) {
        eprintln!("{why}");
    }
    Ok(Answer::new(
        json!({
            "hub": origin.as_str(),
            "hostId": host_id,
            "person": enrolment.person,
            "scope": credential.scope,
            "issuerRoot": digest.clone().unwrap_or_else(|| "none".into()),
            "expiresAt": credential.expires_at(),
        }),
        Exit::Ok,
        format!(
            "host {host_id} logged in to {origin}; issuer root {}\n",
            digest.unwrap_or_else(|| "none: granting acts are refused".into())
        ),
    ))
}

/// `host logout` (section 3.2 rule 5): retire the host id, then revoke and
/// delete the credential, the pin and the enrolment. A retire the hub does
/// not answer is reported, and everything is still deleted.
pub fn logout(rest: &[String]) -> Outcome {
    no_arguments(rest, LOGOUT_USAGE)?;
    let dir = match host_dir() {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let enrolment = match Enrolment::read(&dir) {
        Ok(Some(e)) => e,
        Ok(None) => {
            return Ok(Answer::new(
                json!({ "enrolled": false }),
                Exit::Ok,
                "this host is not logged in to a hub\n",
            ));
        }
        Err(why) => return Ok(refused(ErrorKind::Config, why, Value::Null)),
    };
    let origin = match Origin::parse(&enrolment.origin) {
        Ok(o) => o,
        Err(e) => return Ok(hosted(&e)),
    };
    let store = Store::at(&dir.hub_credentials());
    let held = match store.load(&origin) {
        Ok(h) => h,
        Err(e) => return Ok(hosted(&e)),
    };
    let http = Http::new();
    let host_id = host_key::read_host_id(dir.root()).ok().flatten();
    // Each outcome, and why a retire was not confirmed, is one word: no
    // message, route or token reaches the answer.
    let (retired, why, revocation) = match &held {
        None => ("no-credential", None, "no-credential"),
        Some(c) => {
            let (retired, why) = match &host_id {
                None => ("no-host-id", None),
                Some(id) => match hub::retire(&http, &origin, c, id) {
                    Ok(()) => ("retired", None),
                    Err(e) => ("not-retired", Some(retire_word(&e))),
                },
            };
            let revocation = match grant::revoke(&http, &origin, c) {
                Revocation::Confirmed => "confirmed",
                Revocation::NotConfirmed(_) => "not-confirmed",
                Revocation::Unreachable => "unreachable",
            };
            (retired, why, revocation)
        }
    };
    let deleted = store
        .delete(&origin)
        .map_err(|e| e.to_string())
        .and_then(|_| pin::remove(&dir).map_err(|e| e.kind().to_string()))
        .and_then(|_| Enrolment::remove(&dir).map_err(|e| e.kind().to_string()));
    if let Err(why) = deleted {
        return Ok(refused(
            ErrorKind::Io,
            format!("the host's credential or enrolment cannot be removed: {why}"),
            Value::Null,
        ));
    }
    Ok(Answer::new(
        json!({
            "hub": origin.as_str(),
            "enrolled": true,
            "retire": retired,
            "retireReason": why.unwrap_or("none"),
            "revocation": revocation,
            "deleted": true,
        }),
        Exit::Ok,
        format!(
            "logged out of {origin}: retire {retired}{}, revocation {revocation}; the host's credential, pin and enrolment are deleted\n",
            why.map(|w| format!(" ({w})")).unwrap_or_default()
        ),
    ))
}

/// Why a retire was not confirmed, as one word.
fn retire_word(e: &HostedError) -> &'static str {
    match e {
        HostedError::Failed { .. } => "failed",
        HostedError::LoginRequired(_) => "login-required",
        HostedError::InsufficientScope(_) => "insufficient-scope",
        HostedError::Refused(_) => "refused",
        // No retire registers a revision.
        HostedError::Unregistered(answer) => retire_word(&answer.error),
        HostedError::Delegation(refusal) => refusal.word,
    }
}

/// `host status [--json]` (section 3.2 rule 6): read only the host
/// directory, and send nothing.
pub fn status(rest: &[String]) -> Outcome {
    no_arguments(rest, STATUS_USAGE)?;
    let dir = match host_dir() {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    Ok(status_in(&dir))
}

fn status_in(dir: &HostDir) -> Answer<Value> {
    let root: &Path = dir.root();
    if std::fs::symlink_metadata(root).is_err() {
        return Answer::new(
            json!({ "enrolled": false, "hub": "none", "hostId": "none", "pushMode": push::read(dir) }),
            Exit::Ok,
            "no host directory: this host is not logged in to a hub\n",
        );
    }
    let read = || -> Result<Value, String> {
        dir.check_owner_only()?;
        let enrolment = Enrolment::read(dir)?;
        let host_id = host_key::read_host_id(root)
            .map_err(|a| a.summary)?
            .unwrap_or_else(|| "none".into());
        let pin = pin::load(dir)?.map_or_else(|| "none".to_string(), |p| p.digest());
        let worker = WorkerState::read(dir)?.unwrap_or_default();
        let origin = enrolment
            .as_ref()
            .and_then(|e| Origin::parse(&e.origin).ok());
        let unreadable = || json!({ "absent": "unreadable" });
        // Spec 180 section 3.7: the lock decides whether the recorded id is
        // a running worker's.
        let (running, pid) = match lock::held(dir) {
            Some(true) => (
                "yes",
                lock::recorded_pid(dir).map_or_else(unreadable, |pid| json!(pid)),
            ),
            Some(false) => ("no", json!("none")),
            None => ("unknown", unreadable()),
        };
        Ok(json!({
            "enrolled": enrolment.is_some(),
            "hub": enrolment.as_ref().map_or("none", |e| e.origin.as_str()),
            "person": enrolment.as_ref().and_then(|e| e.person.clone()).unwrap_or_else(|| "none".into()),
            "hostId": host_id,
            "issuerRoot": pin,
            "workerRunning": running,
            "workerPid": pid,
            "lastStop": worker.last_stop.as_deref().unwrap_or("none"),
            "lastContact": worker.last_contact.map_or(json!("none"), |t| json!(t)),
            "appliedGeneration": worker.applied_generation.map_or(json!("none"), |g| json!(g)),
            "update": statecraft_host::update::report(dir),
            "publisher": statecraft_host::publish::Report::status(dir, origin.as_ref()),
            "pushMode": push::read(dir),
        }))
    };
    match read() {
        Ok(v) => {
            let text = format!(
                "hub {}\nperson {}\nhost id {}\nissuer root {}\nworker running {}\nlast stop {}\nlast contact {}\napplied generation {}\nstaged update {}\nlast update {}\npublisher {}\npush mode {}\n",
                v["hub"].as_str().unwrap_or("none"),
                v["person"].as_str().unwrap_or("none"),
                v["hostId"].as_str().unwrap_or("none"),
                v["issuerRoot"].as_str().unwrap_or("none"),
                v["workerRunning"].as_str().unwrap_or("unknown"),
                v["lastStop"].as_str().unwrap_or("none"),
                v["lastContact"],
                v["appliedGeneration"],
                staged_text(&v["update"]["staged"]),
                last_text(&v["update"]["last"]),
                publisher_text(&v["publisher"]),
                v["pushMode"].as_str().unwrap_or("unreadable"),
            )
            .replace('"', "");
            Answer::new(v, Exit::Ok, text)
        }
        Err(why) => refused(ErrorKind::Config, why, Value::Null),
    }
}

/// `host notify <auto|always|never>` (spec 181 section 3.1): store whether this
/// host's items may buzz a phone. It needs no enrolment and sends nothing.
pub fn notify(rest: &[String]) -> Outcome {
    let [mode] = rest else {
        return Err(NOTIFY_USAGE.into());
    };
    if !push::MODES.contains(&mode.as_str()) {
        return Err(NOTIFY_USAGE.into());
    }
    let dir = match host_dir() {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    if let Err(why) = dir.ensure() {
        return Ok(refused(ErrorKind::Config, why, Value::Null));
    }
    if let Err(e) = push::write(&dir, mode) {
        let why = format!("the choice was not stored: {}", e.kind());
        return Ok(Answer::new(json!({}), Exit::Failed, why).with_kind(ErrorKind::Io));
    }
    let text = format!("push mode {mode}: a running worker sends it with its next heartbeat\n");
    Ok(Answer::new(json!({ "pushMode": mode }), Exit::Ok, text))
}

/// The staged update in one line: its version and release, or the refusal.
fn staged_text(v: &Value) -> String {
    match (
        v["version"].as_str(),
        v["release"].as_str(),
        v["refused"].as_str(),
    ) {
        (Some(version), Some(release), _) => format!("{version} release {release}"),
        (_, _, Some(reason)) => format!("refused {reason}"),
        _ => "none".into(),
    }
}

/// The last apply in one line.
fn last_text(v: &Value) -> String {
    match (v["from"].as_str(), v["to"].as_str()) {
        (Some(from), Some(to)) => format!("{from} to {to} at {}", v["at"]),
        _ => "none".into(),
    }
}

/// The publisher in one line: its last cycle, what its projects hold, and each
/// item sent without its attempt (spec 209 R-3).
fn publisher_text(v: &Value) -> String {
    let Some(projects) = v["projects"].as_array() else {
        return v["absent"].as_str().unwrap_or("none").to_string();
    };
    let sum = |member: &str| -> u64 { projects.iter().filter_map(|p| p[member].as_u64()).sum() };
    let refusals: usize = projects
        .iter()
        .filter_map(|p| p["refusals"].as_array())
        .chain(v["unregistered"].as_array())
        .map(Vec::len)
        .sum();
    let word = statecraft_host::publish::ATTEMPT_NOT_ADMITTED;
    let said: String = projects
        .iter()
        .filter_map(|p| p["refusals"].as_array())
        .flatten()
        .filter(|r| r["word"] == word)
        .map(|r| {
            let of = |member: &str| r[member].as_str().unwrap_or("none").to_string();
            format!(", {word} {} {}", of("member"), of("record"))
        })
        .collect();
    format!(
        "at {}, stopped {}, open {}, unacknowledged {}, refusals {refusals}{said}",
        v["at"],
        v["stopped"].as_str().unwrap_or("none"),
        sum("open"),
        sum("unacknowledged"),
    )
}

/// `host run`'s usage line.
pub const RUN_USAGE: &str = "usage: host run [--json]";

/// Reads the host through this binary's verbs, each a child process with an
/// argument vector and no shell (section 3.4 rule 3), and a project's
/// committed `hosted.json` through the trusted Git.
struct Children {
    program: std::path::PathBuf,
    /// Runs each child, so that a stop can end it (spec 176).
    stopper: Arc<Stopper>,
    /// Which stop ends one: any, for a heartbeat's reads; a forced one alone,
    /// for an act's.
    ends_on: EndsOn,
    /// The time since the last input at this host (spec 171).
    idle: fn() -> Result<Duration, Reason>,
}

impl Children {
    /// The `--json` envelope of `statecraft-cli <args> --json`.
    ///
    /// `verb-not-started` is a verb that did not run at all; every other error
    /// leaves open what it did.
    fn envelope(&self, args: &[&str]) -> Result<Value, &'static str> {
        let mut command = std::process::Command::new(&self.program);
        command.args(args).arg("--json");
        let out = self
            .stopper
            .run(&mut command, self.ends_on)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::Interrupted => "verb-stopped",
                _ => "verb-not-started",
            })?;
        serde_json::from_slice(&out.stdout).map_err(|_| "verb-unreadable")
    }
}

impl statecraft_host::state::Reader for Children {
    fn idle(&self) -> Result<Duration, Reason> {
        (self.idle)()
    }

    fn report(&self, args: &[&str]) -> Result<Value, &'static str> {
        let v = self.envelope(args)?;
        match v.get("exitCode").and_then(Value::as_i64) {
            Some(0 | 1) => v.get("report").cloned().ok_or("verb-unreadable"),
            _ => Err("verb-refused"),
        }
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, &'static str> {
        let path = statecraft_hosted::declaration::PATH;
        let git = |args: &[&str]| -> Result<Vec<u8>, &'static str> {
            let mut command =
                statecraft_run::trusted_git::command(root).map_err(|_| "git-unreadable")?;
            command.args(args).current_dir(root);
            match self.stopper.run(&mut command, self.ends_on) {
                Ok(out) if out.status.success() => Ok(out.stdout),
                _ => Err("git-unreadable"),
            }
        };
        if git(&["ls-tree", "--name-only", "HEAD", "--", path])?.is_empty() {
            return Ok(None);
        }
        git(&["show", &format!("HEAD:{path}")]).map(Some)
    }
}

/// Answers each delivery by section 3.6's table, invoking the verb through
/// the same children that read the host.
struct Relay<'a> {
    dir: &'a HostDir,
    origin: &'a str,
    children: &'a Children,
    host_id: &'a str,
    /// The updater of a binary installed from a bundle.
    updater: Option<&'a statecraft_host::update::Updater<'a>>,
    /// Set when an approved update replaced the bundle.
    replaced: std::cell::Cell<bool>,
}

impl statecraft_host::relay::Invoke for Children {
    fn invoke(&self, argv: &[String]) -> statecraft_host::relay::Answered {
        let args: Vec<&str> = argv.iter().map(String::as_str).collect();
        match self.envelope(&args) {
            Err(why) => statecraft_host::relay::Answered {
                exit: 4,
                reason: Some("verb-unreadable".into()),
                undecided: why != "verb-not-started",
            },
            Ok(v) => {
                let exit = v.get("exitCode").and_then(Value::as_i64).unwrap_or(4) as i32;
                let error = v.get("error");
                let reason = error
                    .and_then(|e| e.pointer("/details/reason"))
                    .and_then(Value::as_str)
                    .filter(|r| hub::is_word(r))
                    .or_else(|| error.and_then(|e| e.get("kind")).and_then(Value::as_str))
                    .map(str::to_string);
                // `run answer` writes `true`, `halt` and `resume` the change's
                // name (spec 189 section 3.2).
                let queued = v
                    .pointer("/report/queued")
                    .is_some_and(|queued| queued != &Value::Bool(false));
                statecraft_host::relay::Answered {
                    exit,
                    reason,
                    undecided: exit == 0 && queued,
                }
            }
        }
    }
}

impl statecraft_host::worker::Answerer for Relay<'_> {
    fn answer(&self, d: &hub::Delivery) -> statecraft_host::relay::Reply {
        use statecraft_host::state::Reader;
        let projects = statecraft_host::state::projects(self.children as &dyn Reader, self.origin)
            .unwrap_or_default();
        let cx = statecraft_host::relay::Context {
            dir: self.dir,
            origin: self.origin,
            projects: &projects,
            invoke: self.children,
            reader: self.children,
            update: self
                .updater
                .map(|updater| statecraft_host::relay::HostUpdate {
                    updater,
                    host_id: self.host_id,
                    reader: self.children,
                    clock: &SystemClock,
                    replaced: &self.replaced,
                }),
        };
        statecraft_host::relay::answer(&cx, d)
    }

    fn replaced(&self) -> bool {
        self.replaced.get()
    }
}

/// What `host run` asks of the operating system that only a C call gives
/// (specs 171 and 176). The binary supplies it, because this library forbids `unsafe`.
pub struct System {
    /// Handle SIGINT and SIGTERM from now on, calling what it is given with
    /// each.
    pub listen: fn(Sink) -> std::io::Result<()>,
    /// Send SIGTERM to a child not yet reaped.
    pub terminate: fn(u32),
    /// The time since the last keyboard or pointer input at this host, or why
    /// there is no reading.
    pub idle: fn() -> Result<Duration, Reason>,
}

/// The worker's cycle until it stops, with everything it reads and sends
/// through owned by its own thread.
fn cycle(
    dir: &HostDir,
    origin: &Origin,
    host_id: &str,
    program: &Path,
    stopper: &Arc<Stopper>,
    idle: fn() -> Result<Duration, Reason>,
) -> Stop {
    let http = Http::new();
    // Section 3.8: only a binary installed from a bundle looks at the
    // channel; a development build never updates itself (rule 6).
    let version = env!("CARGO_PKG_VERSION");
    let channel = statecraft_host::update::GitHubReleases::default();
    let verify = statecraft_host::update::verify_real(version);
    let updater = statecraft_host::update::bundle_of(program).map(|installed| {
        statecraft_host::update::Updater {
            dir,
            running_version: version,
            channel: &channel,
            verify: &verify,
            installed: Some(installed),
        }
    });
    let children = |ends_on| Children {
        program: program.to_path_buf(),
        stopper: Arc::clone(stopper),
        ends_on,
        idle,
    };
    worker::Worker {
        dir,
        http: &http,
        origin,
        host_id,
        version,
        heartbeat_secs: statecraft_host::state::HEARTBEAT_SECS,
        clock: &SystemClock,
        reader: &children(EndsOn::Requested),
        answerer: &Relay {
            dir,
            origin: origin.as_str(),
            children: &children(EndsOn::Forced),
            host_id,
            updater: updater.as_ref(),
            replaced: std::cell::Cell::new(false),
        },
        updater: updater.as_ref(),
        cycles: None,
        stopper,
    }
    .cycle_until_stopped()
}

/// `host run [--json]` (section 3.4): the worker, in the foreground until it
/// stops or a signal asks it to (spec 176).
pub fn run(rest: &[String], system: &System) -> Outcome {
    no_arguments(rest, RUN_USAGE)?;
    let no =
        |reason: &str, why: &str| refused(ErrorKind::Refused, why, json!({ "reason": reason }));
    let dir = match host_dir() {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let enrolment = match Enrolment::read(&dir) {
        Ok(Some(e)) => e,
        Ok(None) => {
            return Ok(no(
                "not-enrolled",
                "this host is not logged in to a hub; run `host login --hub <origin>` first",
            ));
        }
        Err(e) => return Ok(no("host-directory", &e)),
    };
    let origin = match Origin::parse(&enrolment.origin) {
        Ok(o) => o,
        Err(e) => return Ok(hosted(&e)),
    };
    let host_id = match host_key::read_host_id(dir.root()) {
        Ok(Some(id)) => id,
        Ok(None) => return Ok(no("no-host-id", "this host has no host id; log in again")),
        Err(a) => return Ok(a),
    };
    let program = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return Ok(no("no-program", &e.to_string())),
    };
    // Spec 193 section 3.6: the prototype ran on macOS only.
    if cfg!(target_os = "macos")
        && let Some(why) = prototype::look(&dir, &Commands, &installed_bundle()).refusal()
    {
        return Ok(no(prototype::PRESENT, &why));
    }
    let signals = Signals::default();
    if let Err(e) = (system.listen)(signals.sink()) {
        return Ok(Answer::new(
            json!({}),
            Exit::Failed,
            format!("SIGINT and SIGTERM cannot be handled: {}", e.kind()),
        )
        .with_kind(ErrorKind::Io));
    }
    // Held until this process ends, after the stop word is recorded.
    let _lock = match worker::begin(&dir) {
        Ok(lock) => lock,
        Err(worker::Refusal::Running) => {
            return Ok(no(
                worker::RUNNING,
                "another worker runs for this host user",
            ));
        }
        Err(worker::Refusal::Directory(e)) => return Ok(no("host-directory", &e)),
    };
    // Spec 194 section 3.4. Without the socket every pane's terminal decides,
    // and the runs this worker reports are not affected.
    let new_id = Box::new(|| host_key::new_uuid().ok());
    let questions = Questions::serve(&dir, questions::LIMIT, new_id);
    if let Err(e) = &questions {
        eprintln!("host run: no pane can ask: {e}");
    }
    eprintln!("host run: reporting to {origin} as host {host_id}; interrupt to stop");
    let stopper = Arc::new(Stopper::default());
    let idle = system.idle;
    let stop = {
        let (dir, origin, shared) = (dir.clone(), origin.clone(), Arc::clone(&stopper));
        stop::supervise(
            &stopper,
            signals,
            system.terminate,
            stop::BOUND,
            move || cycle(&dir, &origin, &host_id, &program, &shared, idle),
        )
    };
    let word = stop.word();
    if let Err(e) = WorkerState::record_stop(&dir, word) {
        eprintln!(
            "host run: the last stop could not be recorded: {}",
            e.kind()
        );
    }
    let mut report = json!({ "hub": origin.as_str(), "stopped": word });
    let why = match &stop {
        Stop::RenewalRefused(w) | Stop::Refused(w) => format!(": {w}"),
        Stop::Requested(asked) | Stop::Forced(asked) => {
            report["signal"] = json!(asked.signal.name());
            report["unacked"] = json!(asked.unacked);
            format!(
                " by {}; {} answer(s) the hub did not take",
                asked.signal.name(),
                asked.unacked
            )
        }
        _ => String::new(),
    };
    let exit = match stop {
        Stop::LoggedOut | Stop::Updated | Stop::Requested(_) => Exit::Ok,
        Stop::Forced(_) => Exit::Finding,
        _ => Exit::Refused,
    };
    Ok(Answer::new(
        report,
        exit,
        format!("host run stopped: {word}{why}\n"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 209 R-3: the text names each item sent without its attempt, by
    /// its member and its acceptance.
    #[test]
    fn the_publishers_line_names_an_item_sent_without_its_attempt() {
        let refusal = json!({ "word": "attempt-not-admitted", "member": "detail.attempt",
            "record": "r1/evidence/4" });
        let project = |refusals: Value| {
            json!({ "at": 5, "stopped": "none", "unregistered": [],
                "projects": [{ "open": 1, "unacknowledged": 0, "refusals": refusals }] })
        };
        let line = "at 5, stopped none, open 1, unacknowledged 0, refusals";
        assert_eq!(
            publisher_text(&project(json!([refusal, { "word": "undecodable" }]))),
            format!("{line} 2, attempt-not-admitted detail.attempt r1/evidence/4")
        );
        assert_eq!(publisher_text(&project(json!([]))), format!("{line} 0"));
    }
}
