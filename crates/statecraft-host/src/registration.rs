//! The host service's registration as its service manager answers it (spec
//! 175 section 3.4).
//!
//! Every command goes through [`Runner`], so what an answer means is decided
//! here and tested on either platform. A command that does not run, or whose
//! answer does not parse, is `unknown`: it is never read as `no`.

use crate::service::Platform;
use crate::update::WORKER_ID;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The systemd user unit's name.
pub const UNIT: &str = "statecraft-host.service";

/// What a command that ran answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// Its exit code; `None` when a signal ended it.
    pub code: Option<i32>,
    /// Its standard output.
    pub stdout: String,
    /// Its standard error.
    pub stderr: String,
}

/// Runs one command to its end. An error is a command that did not run or
/// whose output is not text.
pub trait Runner {
    /// Run `program` with `args`, with no shell.
    fn run(&self, program: &str, args: &[&str]) -> Result<Ran, String>;
}

/// Runs the command found on `PATH`, untranslated and with no input.
#[derive(Clone, Copy, Debug, Default)]
pub struct Commands;

impl Runner for Commands {
    fn run(&self, program: &str, args: &[&str]) -> Result<Ran, String> {
        let out = std::process::Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("{program} did not run: {}", e.kind()))?;
        Ok(Ran {
            code: out.status.code(),
            stdout: String::from_utf8(out.stdout)
                .map_err(|_| format!("{program} answered bytes that are not text"))?,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// The effective user id, or `None` when `id` does not tell it.
pub fn user_id(runner: &dyn Runner) -> Option<u32> {
    let ran = runner.run("id", &["-u"]).ok()?;
    if ran.code != Some(0) {
        return None;
    }
    number(ran.stdout.strip_suffix('\n')?)
}

/// Decimal digits alone: no sign, no space.
fn number(text: &str) -> Option<u32> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A question the service manager may leave open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// It is so.
    Yes,
    /// It is not so.
    No,
    /// It cannot be told.
    Unknown,
}

impl Known {
    /// Its word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Known::Yes => "yes",
            Known::No => "no",
            Known::Unknown => "unknown",
        }
    }
}

/// A value that may not exist, or may exist and not be readable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read<T> {
    /// The value.
    Value(T),
    /// There is none.
    None,
    /// Whether there is one, or what it is, cannot be told.
    Unreadable,
}

impl<T: Into<Value> + Clone> Read<T> {
    fn json(&self) -> Value {
        match self {
            Read::Value(v) => v.clone().into(),
            Read::None => json!("none"),
            Read::Unreadable => json!({ "absent": "unreadable" }),
        }
    }
}

impl<T: std::fmt::Display> Read<T> {
    fn text(&self) -> String {
        match self {
            Read::Value(v) => v.to_string(),
            Read::None => "none".into(),
            Read::Unreadable => "unreadable".into(),
        }
    }
}

/// The registration as `host service status` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Whose service manager was asked.
    pub platform: Platform,
    /// Whether the service is registered.
    pub registered: Known,
    /// `enabled`, `disabled`, `none` or `unknown`. `requires-approval` and
    /// `disabled-by-user` are macOS's, which `launchctl print` cannot tell.
    pub state: &'static str,
    /// Whether the service manager runs the worker now.
    pub running: Known,
    /// The worker's process id.
    pub pid: Read<u32>,
    /// Whether the user manager starts before login; `None` on macOS.
    pub linger: Option<Known>,
    /// The registered program.
    pub program: Read<String>,
}

impl Status {
    fn unknown(platform: Platform, linger: Option<Known>) -> Status {
        Status {
            platform,
            registered: Known::Unknown,
            state: "unknown",
            running: Known::Unknown,
            pid: Read::Unreadable,
            linger,
            program: Read::Unreadable,
        }
    }

    /// Its JSON members.
    pub fn json(&self) -> Value {
        json!({
            "manager": manager(self.platform),
            "registered": self.registered.as_str(),
            "state": self.state,
            "running": self.running.as_str(),
            "pid": self.pid.json(),
            "linger": self.linger.map_or("none", Known::as_str),
            "program": self.program.json(),
        })
    }

    /// Its lines for a person.
    pub fn text(&self) -> String {
        format!(
            "manager {}\nregistered {}\nstate {}\nrunning {}\npid {}\nlinger {}\nprogram {}\n",
            manager(self.platform),
            self.registered.as_str(),
            self.state,
            self.running.as_str(),
            self.pid.text(),
            self.linger.map_or("none", Known::as_str),
            self.program.text(),
        )
    }
}

/// The service manager's name.
pub const fn manager(platform: Platform) -> &'static str {
    match platform {
        Platform::MacOs => "launchd",
        Platform::Linux => "systemd",
    }
}

/// Ask this platform's service manager. Nothing is changed. `bundle` is the
/// installed application, which only macOS reads.
pub fn status(platform: Platform, runner: &dyn Runner, bundle: &Path) -> Status {
    let uid = user_id(runner);
    match platform {
        Platform::MacOs => match uid {
            None => Status::unknown(platform, None),
            Some(uid) => {
                let target = format!("gui/{uid}/{WORKER_ID}");
                let answer = runner.run("launchctl", &["print", &target]);
                let found = launchd_status(&answer, &target);
                // The agent is the bundle's own file, so with no bundle and
                // nothing loaded, nothing is registered to start.
                let bundle = std::fs::symlink_metadata(bundle);
                if found.running == Known::No
                    && found.registered == Known::Unknown
                    && bundle.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    return Status {
                        registered: Known::No,
                        state: "none",
                        program: Read::None,
                        ..found
                    };
                }
                found
            }
        },
        Platform::Linux => {
            let linger = uid.map_or(Known::Unknown, |uid| {
                linger(&runner.run(
                    "loginctl",
                    &["show-user", &uid.to_string(), "--property=Linger"],
                ))
            });
            systemd_status(show(runner).as_ref(), linger)
        }
    }
}

/// What `launchctl print gui/<uid>/<label>` says.
///
/// It prints loaded agents alone. One waiting for approval, or switched off
/// by the person, is not loaded, so an absent one leaves the registration
/// `unknown`.
pub fn launchd_status(answer: &Result<Ran, String>, target: &str) -> Status {
    let unknown = Status::unknown(Platform::MacOs, None);
    let Ok(ran) = answer else {
        return unknown;
    };
    if ran.code == Some(113) && ran.stderr.contains("Could not find service") {
        return Status {
            running: Known::No,
            pid: Read::None,
            ..unknown
        };
    }
    let mut lines = ran.stdout.lines();
    if ran.code != Some(0) || lines.next() != Some(&format!("{target} = {{")) {
        return unknown;
    }
    // The agent's own members are one tab deep; deeper ones are of a block.
    let members: Vec<(&str, &str)> = lines
        .filter_map(|l| l.strip_prefix('\t'))
        .filter(|l| !l.starts_with(char::is_whitespace))
        .filter_map(|l| l.split_once(" = "))
        .collect();
    let pid = one(&members, "pid");
    let (running, pid) = match (one(&members, "state"), pid.map(number)) {
        (Some("running"), Some(Some(pid))) => (Known::Yes, Read::Value(pid)),
        (Some("not running" | "waiting" | "spawn scheduled"), None) => (Known::No, Read::None),
        _ => (Known::Unknown, Read::Unreadable),
    };
    Status {
        registered: Known::Yes,
        state: "enabled",
        running,
        pid,
        // An agent registered from a bundle is printed with a program
        // identifier relative to the bundle, and no path.
        program: one(&members, "program")
            .filter(|p| p.starts_with('/'))
            .map_or(Read::Unreadable, |p| Read::Value(p.to_string())),
        ..unknown
    }
}

/// The one value of `name`; `None` when it is absent or given twice.
fn one<'a>(members: &[(&'a str, &'a str)], name: &str) -> Option<&'a str> {
    let mut found = members.iter().filter(|(n, _)| *n == name);
    match (found.next(), found.next()) {
        (Some((_, value)), None) => Some(value),
        _ => None,
    }
}

/// What the user manager says of [`UNIT`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    load: String,
    active: String,
    pid: u32,
    file_state: String,
    fragment: String,
    exec: String,
}

impl Unit {
    /// Whether nothing of it is running or about to be started again.
    fn at_rest(&self) -> bool {
        self.pid == 0 && matches!(self.active.as_str(), "inactive" | "failed")
    }

    /// Whether the manager loaded it from `path`.
    fn is_at(&self, path: &Path) -> bool {
        let fragment = Path::new(&self.fragment);
        let real = |p: &Path| p.parent().and_then(|d| std::fs::canonicalize(d).ok());
        fragment == path
            || (fragment.file_name() == path.file_name()
                && real(fragment).is_some()
                && real(fragment) == real(path))
    }
}

/// Read `systemctl show`'s properties. `None` when one that every unit has
/// is absent or given twice.
pub fn parse_unit(answer: &Result<Ran, String>) -> Option<Unit> {
    let ran = answer.as_ref().ok().filter(|r| r.code == Some(0))?;
    let members: Vec<(&str, &str)> = ran
        .stdout
        .lines()
        .filter_map(|l| l.split_once('='))
        .collect();
    let word = |name| one(&members, name).filter(|v| !v.is_empty());
    let text = |name| one(&members, name).unwrap_or_default().to_string();
    Some(Unit {
        load: word("LoadState")?.into(),
        active: word("ActiveState")?.into(),
        pid: number(word("MainPID")?)?,
        file_state: text("UnitFileState"),
        fragment: text("FragmentPath"),
        exec: text("ExecStart"),
    })
}

fn show(runner: &dyn Runner) -> Option<Unit> {
    parse_unit(&runner.run(
        "systemctl",
        &[
            "--user",
            "--no-pager",
            "show",
            UNIT,
            "--property=LoadState,ActiveState,MainPID,UnitFileState,FragmentPath,ExecStart",
        ],
    ))
}

/// The program of `{ path=<program> ; argv[]=... }`, when it is unambiguous.
fn exec_program(exec: &str) -> Option<String> {
    let (program, rest) = exec.strip_prefix("{ path=")?.split_once(" ; argv[]=")?;
    (program.starts_with('/') && !rest.contains(" ; argv[]=")).then(|| program.to_string())
}

/// The status one unit's properties make.
pub fn systemd_status(unit: Option<&Unit>, linger: Known) -> Status {
    let unknown = Status::unknown(Platform::Linux, Some(linger));
    let Some(unit) = unit else {
        return unknown;
    };
    let (registered, state, program) = match unit.load.as_str() {
        "not-found" => (Known::No, "none", Read::None),
        "loaded" => (
            Known::Yes,
            match unit.file_state.as_str() {
                "enabled" => "enabled",
                "disabled" => "disabled",
                _ => "unknown",
            },
            exec_program(&unit.exec).map_or(Read::Unreadable, Read::Value),
        ),
        // Masked, or a file the manager cannot use.
        _ => (Known::Unknown, "unknown", Read::Unreadable),
    };
    let (running, pid) = match (unit.active.as_str(), unit.pid) {
        ("active" | "reloading" | "activating" | "deactivating", pid) if pid != 0 => {
            (Known::Yes, Read::Value(pid))
        }
        ("inactive" | "failed" | "activating" | "deactivating", 0) => (Known::No, Read::None),
        _ => (Known::Unknown, Read::Unreadable),
    };
    Status {
        registered,
        state,
        running,
        pid,
        program,
        ..unknown
    }
}

/// What `loginctl show-user <uid> --property=Linger` says.
pub fn linger(answer: &Result<Ran, String>) -> Known {
    match answer {
        Ok(ran) if ran.code == Some(0) => match ran.stdout.trim_end() {
            "Linger=yes" => Known::Yes,
            "Linger=no" => Known::No,
            _ => Known::Unknown,
        },
        _ => Known::Unknown,
    }
}

/// Where the unit belongs: `systemd/user` under `XDG_CONFIG_HOME`, or under
/// `~/.config` when that is unset or, as systemd reads it, not absolute.
pub fn unit_path(xdg_config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let absolute = |p: Option<&Path>| p.filter(|p| p.is_absolute()).map(Path::to_path_buf);
    absolute(xdg_config_home)
        .or_else(|| absolute(home).map(|h| h.join(".config")))
        .map(|config| config.join("systemd/user").join(UNIT))
}

/// Why a registration was not made or not removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// What is there is not this verb's to replace or remove; nothing changed.
    Refused(String),
    /// A step failed; the earlier ones stand.
    Step {
        /// The step.
        step: &'static str,
        /// What it said.
        why: String,
    },
}

fn step(step: &'static str, why: impl Into<String>) -> Fault {
    Fault::Step {
        step,
        why: why.into(),
    }
}

/// Whether a unit file is at `path`. A link, or anything but a regular file,
/// is refused.
pub fn unit_file(path: &Path) -> Result<bool, Fault> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err(Fault::Refused(format!(
            "{} is not a regular file, so it is left as it is",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Fault::Refused(format!("{}: {}", path.display(), e.kind()))),
    }
}

/// `systemctl --user <args>`, which must exit 0.
fn systemctl(runner: &dyn Runner, name: &'static str, args: &[&str]) -> Result<(), Fault> {
    let mut all = vec!["--user"];
    all.extend(args);
    let ran = runner.run("systemctl", &all).map_err(|e| step(name, e))?;
    if ran.code == Some(0) {
        return Ok(());
    }
    let said: String = ran
        .stderr
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect();
    let code = ran.code.map_or("a signal".into(), |c| format!("exit {c}"));
    Err(step(
        name,
        format!("systemctl --user {} ended with {code}: {said}", args[0]),
    ))
}

/// Write the unit at `path`, then enable and start it. `Ok` only when the
/// manager answers afterwards that it holds this file, enabled. Whether an
/// earlier unit with another text was replaced is the value.
pub fn enable(runner: &dyn Runner, path: &Path, text: &str) -> Result<bool, Fault> {
    let write = |e: std::io::Error| step("write-unit", format!("{}: {}", path.display(), e.kind()));
    let replaced =
        unit_file(path)? && std::fs::read(path).map_err(write)?.as_slice() != text.as_bytes();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(write)?;
    }
    // Staged beside it and renamed over it, so no link is ever followed.
    crate::write_owner_only(path, text.as_bytes()).map_err(write)?;
    systemctl(runner, "daemon-reload", &["daemon-reload"])?;
    systemctl(runner, "enable", &["enable", "--now", UNIT])?;
    match show(runner) {
        Some(u) if u.load == "loaded" && u.file_state == "enabled" && u.is_at(path) => Ok(replaced),
        _ => Err(step(
            "read-back",
            format!(
                "the user manager does not answer that {} is loaded and enabled",
                path.display()
            ),
        )),
    }
}

/// Stop, disable and delete the unit at `path` and reload the manager.
/// `Ok(false)` when there was nothing to remove. `Ok(true)` only when the
/// manager answers afterwards that it holds no such unit.
pub fn disable(runner: &dyn Runner, path: &Path) -> Result<bool, Fault> {
    let file = unit_file(path)?;
    let unit = show(runner).ok_or_else(|| {
        step(
            "read-state",
            "the user manager gave no answer that can be read; nothing was changed",
        )
    })?;
    if !file && unit.load == "not-found" && unit.at_rest() {
        return Ok(false);
    }
    if !unit.fragment.is_empty() && !unit.is_at(path) {
        return Err(Fault::Refused(format!(
            "the user manager holds {UNIT} from {}, not {}; nothing was changed",
            unit.fragment,
            path.display()
        )));
    }
    if !unit.at_rest() {
        systemctl(runner, "stop", &["stop", UNIT])?;
    }
    if file {
        systemctl(runner, "disable", &["disable", UNIT])?;
        crate::remove(path)
            .map_err(|e| step("delete-unit", format!("{}: {}", path.display(), e.kind())))?;
    }
    systemctl(runner, "daemon-reload", &["daemon-reload"])?;
    match show(runner) {
        Some(u) if u.load == "not-found" && u.at_rest() => Ok(true),
        _ => Err(step(
            "read-back",
            format!("the user manager does not answer that {UNIT} is gone"),
        )),
    }
}
