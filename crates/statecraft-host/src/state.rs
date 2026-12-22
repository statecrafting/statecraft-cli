//! What the host reports (spec 121 section 3.5): the heartbeat body and its
//! `hostState`, the wire type `statecraft-cli/host-state/v1`.
//!
//! Every member is read through a verb's `--json` answer (spec 006 section
//! 3.4), never from a record file. A member the worker cannot read is sent
//! as `{ "absent": "<reason word>" }` and is never filled from an earlier
//! heartbeat. No path, prompt, question text or held input is sent: a
//! project is named by its directory name, and a string that would read as
//! an absolute path is replaced by `absent` before it leaves the host.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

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
            for member in ["projects", "lanes", "attempts", "questions", "halt", "loop"] {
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
    for p in projects.iter().take(MAX_ENTRIES) {
        let root = p.root.to_string_lossy();
        match reader.report(&["run", "list", &root]) {
            Ok(list) => {
                halt.push(halt_of(&p.name, &list));
                for (run, attempt) in live(&list) {
                    lanes.push(json!({
                        "repository": p.name, "lane": 1, "run": run, "live": true,
                    }));
                    attempts.push(json!({ "project": p.name, "run": run, "attempt": attempt }));
                    match reader.report(&["run", "show", &root, &run]) {
                        Ok(show) => {
                            for q in show
                                .get("openQuestions")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                            {
                                questions.push(json!({
                                    "id": q.get("id").cloned().unwrap_or(Value::Null),
                                    "project": p.name,
                                    "run": run,
                                    "toolName": q.get("toolName").cloned().unwrap_or(Value::Null),
                                }));
                            }
                        }
                        Err(reason) => runs_absent = runs_absent.or(Some(reason)),
                    }
                }
            }
            Err(reason) => {
                runs_absent = runs_absent.or(Some(reason));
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
    let mut v = Value::Object(state);
    scrub(&mut v);
    v
}

/// Each live attempt of a `run list` report: run id and attempt number.
fn live(list: &Value) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for run in list
        .get("runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = run.get("id").and_then(Value::as_str) else {
            continue;
        };
        for a in run
            .get("attempts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if a.get("outcome").is_some_and(Value::is_null)
                && let Some(n) = a.get("number").and_then(Value::as_u64)
            {
                out.push((id.to_string(), n));
            }
        }
    }
    out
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
    let scopes: Vec<Value> = halt
        .and_then(|h| h.get("halted"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|h| h.get("scope").cloned())
        .collect();
    let head = match halt.and_then(|h| h.get("head")) {
        Some(Value::Null) => json!("none"),
        Some(Value::String(h)) => match h.strip_prefix(HEAD_PREFIX).filter(|x| is_hex64(x)) {
            Some(bare) => json!(bare),
            None => absent("halt-unreadable"),
        },
        _ => absent("not-reported"),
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
    let open = show
        .get("openSteps")
        .and_then(Value::as_array)
        .is_some_and(|s| !s.is_empty());
    let last = show
        .get("invocations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|i| {
            i.get("iterations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(|it| {
            it.get("ended")
                .and_then(|e| e.get("word"))
                .and_then(Value::as_str)
        })
        .next_back()
        .unwrap_or("none");
    json!({
        "project": project,
        "state": if open { "running" } else { "idle" },
        "lastStop": last,
    })
}

/// Replace every string that would read as an absolute path, and every key
/// the hub refuses, so no path or credential-shaped member leaves the host.
fn scrub(v: &mut Value) {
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
