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
use statecraft_adapter_claude_code::{pane as claude_code, pane_hook as claude_hook};
use statecraft_environment::time::rfc3339_utc;
use statecraft_host::dir::HostDir;
use statecraft_host::pane::{self, NotStarted, Pane, Start, Tmux};
use statecraft_host::questions::{self, LIMIT, Question};
use statecraft_host::{pane_settings, state};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    /// The versions trusted with hooks (spec 200 section 3.3).
    measured: &'static [&'static str],
    /// The settings that register a command as its hooks, where a question may
    /// wait for some seconds.
    settings: fn(&str, u64) -> Value,
}

const TOOLS: [Tool; 1] = [Tool {
    word: claude_code::TOOL,
    args: claude_code::args,
    measured: &claude_hook::MEASURED,
    settings: claude_hook::settings,
}];

/// How long a tool may take to say its version.
const VERSION_WITHIN: Duration = Duration::from_secs(10);

/// How much longer than a question's limit the tool lets its hook run, so that
/// the hook ends by itself.
const HOOK_MARGIN: u64 = 60;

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

fn host_dir() -> Option<HostDir> {
    crate::host_key::the_host_dir().ok().map(HostDir::new)
}

/// The version `program` states, as the first word of its output.
fn version(program: &Path) -> Option<String> {
    let mut child = Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let began = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if began.elapsed() > VERSION_WITHIN {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let word = text.split_whitespace().next().map(str::to_owned);
    word.filter(|_| out.status.success())
}

/// The settings file that gives pane `id` its hooks, or why it gets none.
fn hooks(tool: &Tool, program: &Path, id: &str) -> Result<PathBuf, (&'static str, String)> {
    let version = version(program)
        .ok_or_else(|| ("version-unreadable", "its version could not be read".into()))?;
    if !tool.measured.contains(&version.as_str()) {
        let why = format!("version {version} was not measured");
        return Err(("version-not-measured", why));
    }
    let directory = |why: String| ("host-directory", why);
    let own = std::env::current_exe().map_err(|e| directory(e.to_string()))?;
    let command = format!(
        "{} {} {} {id}",
        crate::hook_hold::quoted(&own),
        crate::pane_hook::WORD,
        tool.word
    );
    let settings = (tool.settings)(&command, LIMIT.as_secs() + HOOK_MARGIN);
    let dir = host_dir().ok_or_else(|| directory("HOME is not set".into()))?;
    pane_settings::write(&dir, id, settings.to_string().as_bytes()).map_err(directory)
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
    // A pane in bypass asks nothing.
    let hooks = (!asked.bypass).then(|| hooks(asked.tool, &program, &id));
    let mut args = (asked.tool.args)(asked.bypass).to_vec();
    let settings = match &hooks {
        Some(Ok(path)) => path.to_str(),
        _ => None,
    };
    if let Some(path) = settings {
        args.extend(["--settings", path]);
    }
    let started = tmux.start(&Start {
        id: &id,
        name: &name,
        root: &root,
        shell: &pane::shell(std::env::var_os("SHELL").as_deref()),
        tool: word,
        program: &program,
        args: &args,
        bypass: asked.bypass,
    });
    if let Some(dir) = host_dir() {
        if matches!(started, Err(NotStarted::NameTaken | NotStarted::Invalid(_))) {
            pane_settings::remove(&dir, &id);
        }
        if let Ok(listed) = tmux.list() {
            pane_settings::sweep(&dir, &listed);
        }
    }
    match started {
        Ok(pane) => {
            let mut report = told(&pane);
            let mut text = format!(
                "started {} in {} mode as {}\nwatch it: statecraft-cli pane attach {}\n",
                pane.tool,
                mode(&pane),
                pane.name,
                pane.name,
            );
            report["hooks"] = json!("registered");
            match hooks {
                None => report["hooks"] = state::absent("bypass"),
                Some(Err((reason, why))) => {
                    report["hooks"] = state::absent(reason);
                    text.push_str(&format!(
                        "it has no hooks: {why}; its questions are asked in the terminal alone\n"
                    ));
                }
                Some(Ok(_)) => {}
            }
            Ok(Answer::new(report, Exit::Ok, text))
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
    let open = host_dir().and_then(|dir| questions::list(&dir));
    let of = |p: &Pane| -> Vec<&Question> {
        let open = open.iter().flatten();
        open.filter(|q| q.ask.pane == p.id).collect()
    };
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
        for q in of(p) {
            let tool: String = q.ask.tool.chars().filter(|c| !c.is_control()).collect();
            text.push_str(&format!("  asks to use {tool}\n"));
        }
    }
    if panes.is_empty() {
        text.push_str("no panes\n");
    } else if open.is_none() {
        text.push_str("no worker answers, so open questions are not known\n");
    }
    let panes: Vec<Value> = panes
        .iter()
        .map(|p| {
            let mut told = told(p);
            told["openQuestions"] = match &open {
                None => state::absent("no-worker"),
                Some(_) => of(p).into_iter().map(question).collect(),
            };
            told
        })
        .collect();
    Ok(Answer::new(json!({ "panes": panes }), Exit::Ok, text))
}

fn question(q: &Question) -> Value {
    json!({
        "id": q.id,
        "tool": q.ask.tool,
        "input": q.ask.input,
        "expires": time(q.expires),
    })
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
