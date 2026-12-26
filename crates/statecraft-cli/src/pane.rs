//! The `pane` verbs of spec 194 sections 3.2 and 3.3: a tool in a `tmux`
//! session of the person's own, outside any run. `statecraft-host` holds what
//! is asked of `tmux`, and each adapter its tool's arguments.
//!
//! No verb here answers a question a pane's tool asks (section 3.6).

use crate::application::Response;
use crate::commands::Verb;
use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use crate::trust::{failed, refused};
use serde_json::{Value, json};
use statecraft_adapter_claude_code::pane as claude_code;
use statecraft_environment::time::rfc3339_utc;
use statecraft_host::pane::{self, NotStarted, Pane, Start, Tmux};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;

const START: &str =
    "usage: pane start <path> --tool <claude> [--name <suffix>] [--bypass] [--json]";
const LIST: &str = "usage: pane list [--json]";
const ATTACH: &str = "usage: pane attach <pane>";
const SHOW: &str = "usage: pane show <pane> [--lines <1 to 200>] [--json]";
const STOP: &str = "usage: pane stop <pane> [--json]";

/// How many lines `pane show` gives unasked, and at most.
const LINES: usize = 40;
const MOST_LINES: usize = 200;

/// A tool a pane can start: its word, which is also its program's name, and
/// the arguments that set its mode.
struct Tool {
    word: &'static str,
    args: fn(bool) -> &'static [&'static str],
}

const TOOLS: [Tool; 1] = [Tool {
    word: claude_code::TOOL,
    args: claude_code::args,
}];

/// Run one verb. `registered` gives a typed path's registered project, or the
/// refusal every project verb has.
///
/// # Errors
/// The usage line, for operands the verb does not take.
pub fn run(
    verb: Verb,
    rest: &[String],
    json: bool,
    registered: &dyn Fn(&str) -> Result<PathBuf, Response>,
) -> Result<Response, String> {
    let words: Vec<&str> = rest.iter().map(String::as_str).collect();
    let one = |usage: &str| match words[..] {
        [pane] if !pane.starts_with('-') => Ok(pane),
        _ => Err(usage.to_string()),
    };
    let answer = match verb {
        Verb::PaneStart => start(&asked(&words)?, registered),
        Verb::PaneList if words.is_empty() => list(),
        Verb::PaneList => return Err(LIST.into()),
        // It becomes tmux, which gives no envelope.
        Verb::PaneAttach if json => return Err(ATTACH.into()),
        Verb::PaneAttach => attach(one(ATTACH)?),
        Verb::PaneShow => {
            let (pane, lines) = match words[..] {
                [pane, "--lines", n] | ["--lines", n, pane] => (pane, n.parse().unwrap_or(0)),
                [pane] => (pane, LINES),
                _ => return Err(SHOW.into()),
            };
            if pane.starts_with('-') || !(1..=MOST_LINES).contains(&lines) {
                return Err(SHOW.into());
            }
            show(pane, lines)
        }
        _ => stop(one(STOP)?),
    };
    Ok(answer.unwrap_or_else(|refusal| refusal))
}

struct Asked<'a> {
    path: &'a str,
    tool: &'static Tool,
    suffix: Option<&'a str>,
    bypass: bool,
}

fn asked<'a>(words: &[&'a str]) -> Result<Asked<'a>, String> {
    let (mut path, mut tool, mut suffix, mut bypass) = (None, None, None, false);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let again = match word {
            "--tool" => {
                let named = words
                    .next()
                    .and_then(|w| TOOLS.iter().find(|t| t.word == w));
                tool.replace(named.ok_or(START)?).is_some()
            }
            "--name" => {
                let named = words.next().filter(|n| !n.is_empty());
                suffix.replace(named.ok_or(START)?).is_some()
            }
            "--bypass" => std::mem::replace(&mut bypass, true),
            flag if flag.starts_with('-') => return Err(START.into()),
            typed => path.replace(typed).is_some(),
        };
        if again {
            return Err(START.into());
        }
    }
    Ok(Asked {
        path: path.ok_or(START)?,
        tool: tool.ok_or(START)?,
        suffix,
        bypass,
    })
}

fn no(reason: &str, summary: impl Into<String>) -> Response {
    refused(ErrorKind::Refused, summary, json!({ "reason": reason }))
}

/// The first program named `name` on the person's `PATH`, by an absolute path.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

fn tmux() -> Result<Tmux, Response> {
    on_path("tmux")
        .map(Tmux::new)
        .ok_or_else(|| no("tmux-missing", "tmux is not on PATH\n"))
}

fn unreadable(why: &str) -> Response {
    no(
        "panes-unreadable",
        format!("the panes could not be read: {why}\n"),
    )
}

fn find(tmux: &Tmux, target: &str) -> Result<Pane, Response> {
    tmux.find(target)
        .map_err(|e| unreadable(&e))?
        .ok_or_else(|| {
            no(
                "pane-unknown",
                format!("no pane has the id or the name {target}; `pane list` names them\n"),
            )
        })
}

fn mode(pane: &Pane) -> &'static str {
    if pane.bypass { "bypass" } else { "ask" }
}

fn time(seconds: u64) -> String {
    rfc3339_utc(i64::try_from(seconds).unwrap_or(i64::MAX))
}

fn told(pane: &Pane) -> Value {
    json!({
        "id": pane.id,
        "name": pane.name,
        "project": pane.root.to_string_lossy(),
        "tool": pane.tool,
        "mode": mode(pane),
        "created": time(pane.created),
        "lastActivity": time(pane.last_activity),
        "running": pane.running,
        "attached": pane.attached,
    })
}

fn start(
    asked: &Asked<'_>,
    registered: &dyn Fn(&str) -> Result<PathBuf, Response>,
) -> Result<Response, Response> {
    let root = registered(asked.path)?;
    let tmux = tmux()?;
    let word = asked.tool.word;
    let program =
        on_path(word).ok_or_else(|| no("tool-missing", format!("{word} is not on PATH\n")))?;
    let id = crate::host_key::new_uuid()
        .map_err(|e| failed(format!("no pane id could be made: {e}\n"), Value::Null))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // `HH:MM:SS` of the time in UTC, without its colons.
    let clock = time(now)[11..19].replace(':', "");
    let name = pane::name(&root, asked.suffix.unwrap_or(&clock));
    let started = tmux.start(&Start {
        id: &id,
        name: &name,
        root: &root,
        shell: &pane::shell(std::env::var_os("SHELL").as_deref()),
        tool: word,
        program: &program,
        args: (asked.tool.args)(asked.bypass),
        bypass: asked.bypass,
    });
    match started {
        Ok(pane) => {
            let text = format!(
                "started {} in {} mode as {}\nwatch it: statecraft-cli pane attach {}\n",
                pane.tool,
                mode(&pane),
                pane.name,
                pane.name,
            );
            Ok(Answer::new(told(&pane), Exit::Ok, text))
        }
        Err(NotStarted::NameTaken) => Err(no(
            "name-taken",
            format!("a tmux session is already named {name}; nothing was started\n"),
        )),
        // The id and the name are made above and the word is the table's.
        Err(NotStarted::Invalid(what)) => Err(failed(
            format!("the pane's {what} cannot be used; nothing was started\n"),
            Value::Null,
        )),
        Err(NotStarted::Unknown(why)) => Err(failed(
            format!("whether the pane started is unknown: {why}\n`pane list` shows it if it did\n"),
            json!({ "pane": id, "name": name }),
        )),
    }
}

fn list() -> Result<Response, Response> {
    let panes = tmux()?.list().map_err(|e| unreadable(&e))?;
    let mut text = String::new();
    for p in &panes {
        let runs = if p.running { "running" } else { "ended" };
        let seen = if p.attached { ", attached" } else { "" };
        text.push_str(&format!(
            "{}  {}  {}  {runs}{seen}  last activity {}\n  {}  {}\n",
            p.name,
            p.tool,
            mode(p),
            time(p.last_activity),
            p.id,
            p.root.display(),
        ));
    }
    if panes.is_empty() {
        text.push_str("no panes\n");
    }
    let panes: Vec<Value> = panes.iter().map(told).collect();
    Ok(Answer::new(json!({ "panes": panes }), Exit::Ok, text))
}

/// Become `tmux`, attached to the pane. It returns only when that failed.
fn attach(target: &str) -> Result<Response, Response> {
    let tmux = tmux()?;
    let e = tmux.attach(&find(&tmux, target)?).exec();
    Err(failed(
        format!("tmux did not run: {}\n", e.kind()),
        Value::Null,
    ))
}

fn show(target: &str, lines: usize) -> Result<Response, Response> {
    let tmux = tmux()?;
    let pane = find(&tmux, target)?;
    let lines = tmux.screen(&pane, lines).map_err(|e| unreadable(&e))?;
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    Ok(Answer::new(
        json!({ "id": pane.id, "lines": lines }),
        Exit::Ok,
        text,
    ))
}

fn stop(target: &str) -> Result<Response, Response> {
    let tmux = tmux()?;
    let pane = find(&tmux, target)?;
    let told = |result: &str| json!({ "id": pane.id, "name": pane.name, "result": result });
    match tmux.stop(&pane) {
        Ok(true) => Ok(Answer::new(
            told("stopped"),
            Exit::Ok,
            format!("stopped {}\n", pane.name),
        )),
        Ok(false) => Err(failed(
            format!("{} is still listed\n", pane.name),
            told("failed"),
        )),
        Err(why) => Err(failed(
            format!("{} may still run: {why}\n", pane.name),
            told("failed"),
        )),
    }
}
