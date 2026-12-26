//! What the host reports (spec 121 section 3.5): the heartbeat body and its
//! `hostState`, the wire type `statecraft-cli/host-state/v1`.
//!
//! Every member but one is read through a verb's `--json` answer (spec 006
//! section 3.4), never from a record file; `lastInputAt` is the operating
//! system's answer (spec 171). A member the worker cannot read is sent
//! as `{ "absent": "<reason word>" }` and is never filled from an earlier
//! heartbeat. No path, prompt, question text or held input is sent: a
//! project is named by its directory name, and a string that would read as
//! an absolute path is replaced by `absent` before it leaves the host.

use crate::notify;
use crate::reviews::{self, Latest};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The wire type this module writes.
pub const SCHEMA: &str = "statecraft-cli/host-state/v1";

/// The default heartbeat period, seconds (section 3.5).
pub const HEARTBEAT_SECS: u64 = 15;

/// The most entries any one list carries, so `hostState` stays inside the
/// hub's 128 KiB.
pub const MAX_ENTRIES: usize = 200;

/// Why a verb's answer could not be read: one reason word.
pub type Reason = &'static str;

/// How the worker reads the host: this binary's verbs as children, and a
/// project's committed hosted declaration.
pub trait Reader {
    /// The `report` of `statecraft-cli <args> --json`, or the reason word it
    /// could not be read.
    fn report(&self, args: &[&str]) -> Result<Value, Reason>;

    /// The bytes of `.statecraft/hosted.json` as committed at the project's
    /// `HEAD`, `None` when it has none.
    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason>;

    /// The time since the last keyboard or pointer input at this host (spec
    /// 171 section 3.2): `unsupported` where the platform gives no reading,
    /// `unreadable` where the read failed.
    fn idle(&self) -> Result<Duration, Reason>;
}

/// A registered project as the host reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The stored root. Kept on the host; never sent.
    pub root: PathBuf,
    /// Its directory name, the only name sent.
    pub name: String,
    /// The cell `RepositoryId`, when its declaration names the enrolled
    /// origin.
    pub repository_id: Option<String>,
}

/// The registered projects, from `project list --json` and each project's
/// declaration at `HEAD`.
pub fn projects(reader: &dyn Reader, origin: &str) -> Result<Vec<Project>, Reason> {
    let report = reader.report(&["project", "list"])?;
    let list = report.as_array().ok_or("project-list-unreadable")?;
    let mut out = Vec::new();
    for p in list {
        let Some(path) = p.get("path").and_then(Value::as_str) else {
            continue;
        };
        let root = PathBuf::from(path);
        let Some(name) = root
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let repository_id = match reader.declaration(&root) {
            Ok(Some(bytes)) => statecraft_hosted::declaration::Declaration::parse(&bytes)
                .ok()
                .filter(|d| d.cell.as_str() == origin)
                .map(|d| d.repository),
            _ => None,
        };
        out.push(Project {
            root,
            name,
            repository_id,
        });
    }
    Ok(out)
}

/// `{ "absent": reason }`.
pub fn absent(reason: &str) -> Value {
    json!({ "absent": reason })
}

/// The host's own facts the heartbeat carries beside `hostState`.
#[derive(Debug, Clone)]
pub struct Facts<'a> {
    /// The label the hub shows.
    pub label: &'a str,
    /// This binary's version.
    pub version: &'a str,
    /// The heartbeat period.
    pub heartbeat_secs: u64,
    /// The directive generation applied, if any.
    pub applied_generation: Option<u64>,
    /// The deliveries answered since the last acknowledged heartbeat.
    pub acked: &'a [statecraft_hosted::hub::Acked],
    /// The staged update, or its refusal, as section 3.8 reports it.
    pub update: Value,
    /// The directives of the current generation the host could not apply.
    pub unapplied: Value,
    /// When a person last gave the host input, as [`last_input_at`] states
    /// it.
    pub last_input_at: Value,
    /// Whether this host's items may buzz a phone, as [`push_mode`] states it.
    pub push_mode: Value,
}

/// `lastInputAt` (spec 171 section 3.1): the last input at the host as a
/// time, `null` when none has come since the worker started, or why there is
/// no reading. `now` is the heartbeat's clock and `started` the same clock
/// when the worker started, both Unix seconds.
pub fn last_input_at(idle: Result<Duration, Reason>, now: u64, started: u64) -> Value {
    match idle {
        Err(reason) => absent(reason),
        Ok(idle) if idle > Duration::from_secs(now.saturating_sub(started)) => Value::Null,
        Ok(idle) => json!(utc(Duration::from_secs(now).saturating_sub(idle).as_secs())),
    }
}

/// `pushMode` (spec 181 section 3.1), as `host status` answers it now. A verb
/// that does not answer leaves the stored choice unread, which is no choice.
pub fn push_mode(reader: &dyn Reader) -> Value {
    reader
        .report(&["host", "status"])
        .ok()
        .and_then(|status| status.get("pushMode").cloned())
        .filter(|mode| {
            mode.as_str()
                .is_some_and(|word| notify::MODES.contains(&word))
        })
        .unwrap_or_else(notify::unreadable)
}

/// Unix seconds in RFC 3339's UTC form with whole seconds and the suffix `Z`.
fn utc(seconds: u64) -> String {
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    // The proleptic Gregorian calendar in years that start on 1 March, so a
    // leap day ends its year: 719468 days lie between 0000-03-01 and the
    // epoch, and 146097 in an era of 400 years.
    let z = days + 719_468;
    let (era, day_of_era) = (z / 146_097, z % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let m = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second / 3_600,
        second / 60 % 60,
        second % 60
    )
}

/// The heartbeat body (platform draft 008 section 3.3).
pub fn heartbeat(reader: &dyn Reader, origin: &str, facts: &Facts<'_>) -> Value {
    json!({
        "label": facts.label,
        "platform": { "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
        "versions": { "statecraft-cli": facts.version },
        "heartbeatSecs": facts.heartbeat_secs,
        "sessions": [],
        "doctor": [],
        "quota": [],
        "appliedGeneration": facts.applied_generation,
        "acked": facts.acked,
        "hostState": host_state(reader, origin, facts),
    })
}

/// `statecraft-cli/host-state/v1`.
pub fn host_state(reader: &dyn Reader, origin: &str, facts: &Facts<'_>) -> Value {
    let mut state = Map::new();
    state.insert("schema".into(), json!(SCHEMA));
    let projects = match projects(reader, origin) {
        Ok(p) => p,
        Err(reason) => {
            for member in [
                "projects",
                "lanes",
                "attempts",
                "questions",
                "reviews",
                "halt",
                "loop",
            ] {
                state.insert(member.into(), absent(reason));
            }
            return finish(state, facts);
        }
    };
    state.insert(
        "projects".into(),
        Value::Array(
            projects
                .iter()
                .take(MAX_ENTRIES)
                .map(|p| {
                    let mut v = json!({ "name": p.name });
                    if let Some(id) = &p.repository_id {
                        v["repositoryId"] = json!(id);
                    }
                    v
                })
                .collect(),
        ),
    );
    let mut lanes = Vec::new();
    let mut attempts = Vec::new();
    let mut questions = Vec::new();
    let mut halt = Vec::new();
    let mut loops = Vec::new();
    let mut runs_absent: Option<Reason> = None;
    // Spec 183 section 3.3 rule 2: what one project's `run list` does not
    // say leaves `reviews` absent as a whole.
    let mut latest: Result<Vec<Latest>, Reason> = Ok(Vec::new());
    for p in projects.iter().take(MAX_ENTRIES) {
        let root = p.root.to_string_lossy();
        match reader.report(&["run", "list", &root]) {
            Ok(list) => {
                halt.push(halt_of(&p.name, &list));
                latest = latest.and_then(|mut all| {
                    all.extend(reviews::latest(&root, &p.name, &list).ok_or(NOT_REPORTED)?);
                    Ok(all)
                });
                let live = live(&list).unwrap_or_else(|| {
                    runs_absent = runs_absent.or(Some(NOT_REPORTED));
                    Vec::new()
                });
                for (run, attempt, stop) in live {
                    lanes.push(json!({
                        "repository": p.name, "lane": 1, "run": run, "live": true,
                    }));
                    let mut entry = json!({ "project": p.name, "run": run, "attempt": attempt });
                    if let Some(stop) = stop {
                        entry["stop"] = json!(stop);
                    }
                    attempts.push(entry);
                    match reader.report(&["run", "show", &root, &run]) {
                        Ok(show) => match list_at(&show, "openQuestions") {
                            Some(open) => questions.extend(open.iter().map(|q| {
                                json!({
                                    "id": q.get("id").cloned().unwrap_or(Value::Null),
                                    "project": p.name,
                                    "run": run,
                                    "toolName": q.get("toolName").cloned().unwrap_or(Value::Null),
                                })
                            })),
                            None => runs_absent = runs_absent.or(Some(NOT_REPORTED)),
                        },
                        Err(reason) => runs_absent = runs_absent.or(Some(reason)),
                    }
                }
            }
            Err(reason) => {
                runs_absent = runs_absent.or(Some(reason));
                latest = latest.and(Err(reason));
                halt.push(json!({ "project": p.name, "scopes": absent(reason) }));
            }
        }
        loops.push(match reader.report(&["loop", "show", &root]) {
            Ok(show) => loop_of(&p.name, &show),
            Err(reason) => json!({ "project": p.name, "state": absent(reason) }),
        });
    }
    // A list one project could not answer is absent as a whole: a partial
    // list would read as the whole truth.
    let list = |items: Vec<Value>| match runs_absent {
        Some(reason) => absent(reason),
        None => Value::Array(items.into_iter().take(MAX_ENTRIES).collect()),
    };
    state.insert("lanes".into(), list(lanes));
    state.insert("attempts".into(), list(attempts));
    state.insert("questions".into(), list(questions));
    state.insert(
        "reviews".into(),
        latest.map_or_else(absent, |runs| reviews::reviews(reader, runs)),
    );
    state.insert("halt".into(), Value::Array(halt));
    state.insert("loop".into(), Value::Array(loops));
    finish(state, facts)
}

fn finish(mut state: Map<String, Value>, facts: &Facts<'_>) -> Value {
    state.insert("update".into(), facts.update.clone());
    // No verb answers a provider's version without launching a session
    // (section 3.11).
    state.insert("providers".into(), absent("no-verb"));
    state.insert("directives".into(), facts.unapplied.clone());
    state.insert("lastInputAt".into(), facts.last_input_at.clone());
    state.insert("pushMode".into(), facts.push_mode.clone());
    let mut v = Value::Object(state);
    scrub(&mut v);
    v
}

/// The reason a member is absent when the verb answered without it: a missing
/// list is not an empty one.
pub(crate) const NOT_REPORTED: Reason = "not-reported";

/// The list `v` holds at `key`, if it holds one.
fn list_at<'a>(v: &'a Value, key: &str) -> Option<&'a Vec<Value>> {
    v.get(key).and_then(Value::as_array)
}

/// Each live attempt of a `run list` report: run id, attempt number and the
/// word of a stop asked of it (spec 189 section 3.5). `None` where the report
/// does not say which attempts live, for any run or attempt.
fn live(list: &Value) -> Option<Vec<(String, u64, Option<String>)>> {
    let mut out = Vec::new();
    for run in list_at(list, "runs")? {
        let id = run.get("id").and_then(Value::as_str)?;
        for a in list_at(run, "attempts")? {
            if a.get("outcome")?.is_null() {
                let stop = a.get("stop").and_then(Value::as_str);
                out.push((
                    id.to_string(),
                    a.get("number").and_then(Value::as_u64)?,
                    stop.map(str::to_string),
                ));
            }
        }
    }
    Some(out)
}

/// A project's halted scopes and halt head (spec 126 section 3.3). `null` is
/// a record that holds no halt; a missing member says nothing.
fn halt_of(project: &str, list: &Value) -> Value {
    let halt = list.get("halt");
    if let Some(reason) = halt
        .and_then(|h| h.get("unreadable"))
        .and_then(Value::as_str)
        && !reason.is_empty()
    {
        return json!({ "project": project, "scopes": absent("halt-unreadable") });
    }
    // An entry with no scope makes the list unreadable: leaving it out would
    // report the scope as not halted.
    let scopes = match halt.and_then(|h| list_at(h, "halted")) {
        Some(halted) => halted
            .iter()
            .map(|h| h.get("scope").filter(|s| s.is_string()).cloned())
            .collect::<Option<Vec<Value>>>()
            .map_or_else(|| absent("halt-unreadable"), Value::Array),
        None => absent(NOT_REPORTED),
    };
    let head = match halt.and_then(|h| h.get("head")) {
        Some(Value::Null) => json!("none"),
        Some(Value::String(h)) => match h.strip_prefix(HEAD_PREFIX).filter(|x| is_hex64(x)) {
            Some(bare) => json!(bare),
            None => absent("halt-unreadable"),
        },
        _ => absent(NOT_REPORTED),
    };
    json!({ "project": project, "scopes": scopes, "head": head })
}

/// What the verbs write before a halt head's hex, and the cell does not
/// carry (section 3.5): removed here, restored for `--expect-halt`.
pub(crate) const HEAD_PREFIX: &str = "sha256:";

/// Exactly 64 lowercase hex digits.
pub(crate) fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A project's loop: `running` while a step is open, else `idle`, and the
/// word its last iteration ended with, or `none`.
fn loop_of(project: &str, show: &Value) -> Value {
    let (Some(open), Some(invocations)) =
        (list_at(show, "openSteps"), list_at(show, "invocations"))
    else {
        return json!({ "project": project, "state": absent(NOT_REPORTED) });
    };
    let last = invocations
        .iter()
        .flat_map(|i| list_at(i, "iterations").into_iter().flatten())
        .filter_map(|it| it.pointer("/ended/word").and_then(Value::as_str))
        .next_back()
        .unwrap_or("none");
    json!({
        "project": project,
        "state": if open.is_empty() { "idle" } else { "running" },
        "lastStop": last,
    })
}

/// Replace every string that would read as an absolute path, and every key
/// the hub refuses, so no path or credential-shaped member leaves the host.
pub(crate) fn scrub(v: &mut Value) {
    match v {
        Value::String(s) if is_absolute_path(s) => *v = absent("path-withheld"),
        Value::Array(items) => items.iter_mut().for_each(scrub),
        Value::Object(map) => {
            map.retain(|k, _| {
                !is_absolute_path(k) && !FORBIDDEN.contains(&k.to_ascii_lowercase().as_str())
            });
            map.values_mut().for_each(scrub);
        }
        _ => {}
    }
}

/// Platform draft 008 B-15's path test, as the hub applies it.
pub fn is_absolute_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with('/')
        || s.starts_with("~/")
        || s.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

/// The keys the hub refuses anywhere in `hostState` (platform draft 008
/// B-12, B-15).
const FORBIDDEN: &[&str] = &[
    "preview",
    "screen",
    "screenhash",
    "screen_hash",
    "pane",
    "prompt",
    "password",
    "passkey",
    "secret",
    "token",
    "accesstoken",
    "access_token",
    "refreshtoken",
    "refresh_token",
    "credential",
    "credentials",
    "program",
    "command",
    "commandline",
    "command_line",
    "argv",
    "script",
    "file",
    "files",
];
