//! `host service enable`, `status` and `disable` (spec 175 section 3.4).
//!
//! The rules, the unit and what a service manager's answer means are
//! `statecraft-host`'s. This module reads the machine, asks the person and
//! reports. Each verb takes its [`Machine`], so a test names its own and no
//! test reaches a real service manager.

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::Enrolment;
use statecraft_host::prototype;
use statecraft_host::registration::{self, Commands, Fault, Known, Runner, UNIT, manager};
use statecraft_host::service::{
    Platform, Preconditions, Refusal, check_preconditions, confirms_enable, installed_bundle,
    installed_from_bundle, render_linux_unit,
};
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::PathBuf;

use crate::exit::Exit;
use crate::host_key;
use crate::host_mode::{Outcome, no_arguments};
use crate::render::{Answer, ErrorKind};
use crate::trust::refused;

/// `host service enable`'s usage line.
pub const ENABLE_USAGE: &str = "usage: host service enable";
/// `host service status`'s usage line.
pub const STATUS_USAGE: &str = "usage: host service status [--json]";
/// `host service disable`'s usage line.
pub const DISABLE_USAGE: &str = "usage: host service disable";

/// The answer other than `enable` at the prompt.
pub const NOT_CONFIRMED: &str = "not-confirmed";
/// macOS registration through `SMAppService` does not exist in this build.
pub const NOT_BUILT: &str = "registration-not-built";

/// What the verbs read of this machine.
pub struct Machine<'a> {
    /// The platform whose service manager is used.
    pub platform: Platform,
    /// Runs its commands.
    pub runner: &'a dyn Runner,
    /// Either variable of a run attempt is set.
    pub inside_run_attempt: bool,
    /// Standard input is a terminal.
    pub stdin_is_terminal: bool,
    /// Standard output is a terminal.
    pub stdout_is_terminal: bool,
    /// The host directory.
    pub host_dir: Option<HostDir>,
    /// The canonical path of this program, or why there is none.
    pub program: Result<PathBuf, String>,
    /// The installed application (macOS).
    pub bundle: PathBuf,
    /// Where the systemd user unit belongs.
    pub unit: Option<PathBuf>,
    /// The person's `LANG`.
    pub lang: Option<String>,
}

impl Machine<'_> {
    /// This machine; `None` where neither service manager exists.
    pub fn this() -> Option<Machine<'static>> {
        let platform = match std::env::consts::OS {
            "macos" => Platform::MacOs,
            "linux" => Platform::Linux,
            _ => return None,
        };
        let path = |name| std::env::var_os(name).map(PathBuf::from);
        Some(Machine {
            platform,
            runner: &Commands,
            inside_run_attempt: ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"]
                .iter()
                .any(|name| std::env::var_os(name).is_some()),
            stdin_is_terminal: std::io::stdin().is_terminal(),
            stdout_is_terminal: std::io::stdout().is_terminal(),
            host_dir: host_key::the_host_dir().ok().map(HostDir::new),
            program: std::env::current_exe()
                .and_then(std::fs::canonicalize)
                .map_err(|e| format!("the running program has no canonical path: {}", e.kind())),
            bundle: installed_bundle(),
            unit: registration::unit_path(
                path("XDG_CONFIG_HOME").as_deref(),
                path("HOME").as_deref(),
            ),
            lang: std::env::var("LANG").ok().filter(|l| !l.is_empty()),
        })
    }
}

fn no(reason: &str, why: impl Into<String>) -> Answer<Value> {
    refused(ErrorKind::Refused, why, json!({ "reason": reason }))
}

/// The refusal where there is neither launchd nor systemd.
pub fn refuse_unsupported() -> Answer<Value> {
    no(
        "no-service-manager",
        "the host service needs launchd or a systemd user manager, which this platform does not have",
    )
}

fn fault(fault: Fault, outcome: &str) -> Answer<Value> {
    match fault {
        Fault::Refused(why) => no("unit-not-ours", format!("{outcome}: {why}")),
        Fault::Step { step, why } => Answer::new(
            json!({ "reason": "step-failed", "step": step }),
            Exit::Failed,
            format!("{outcome}: the step {step} failed: {why}"),
        )
        .with_kind(ErrorKind::Io),
    }
}

fn no_unit_directory() -> Answer<Value> {
    no(
        "no-unit-directory",
        "HOME names no absolute directory, so there is no systemd user directory",
    )
}

/// `host service enable`: check, show, ask, then register.
pub fn enable(
    rest: &[String],
    machine: &Machine,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> Outcome {
    no_arguments(rest, ENABLE_USAGE)?;
    let uid = registration::user_id(machine.runner);
    let enrolled = match &machine.host_dir {
        None => Err("HOME is not set, so there is no host directory".to_string()),
        Some(dir) => Enrolment::read(dir).map(|e| e.is_some()),
    };
    let facts = Preconditions {
        inside_run_attempt: machine.inside_run_attempt,
        // A user that cannot be told is not shown to be other than root.
        effective_user_is_root: uid.is_none_or(|uid| uid == 0),
        stdin_is_terminal: machine.stdin_is_terminal,
        stdout_is_terminal: machine.stdout_is_terminal,
        enrolled: enrolled == Ok(true),
        installed_from_bundle: machine.program.as_deref().is_ok_and(installed_from_bundle),
    };
    if let Err(refusal) = check_preconditions(&facts, machine.platform) {
        let why = match refusal {
            Refusal::InsideRunAttempt => "a run attempt never registers a service".to_string(),
            Refusal::RootRefused if uid.is_none() => {
                "`id -u` did not tell the effective user, which must not be root".into()
            }
            Refusal::RootRefused => "the service is the person's own; run this as them".into(),
            Refusal::TerminalRequired => {
                "standard input and output must both be a terminal, where a person confirms".into()
            }
            Refusal::NotEnrolled => match &enrolled {
                Err(why) => format!("the enrolment cannot be read: {why}"),
                Ok(_) => "run `host login --hub <origin>` first".into(),
            },
            Refusal::NotInstalledFromBundle => {
                "on macOS the service is registered only from /Applications/Statecraft.app".into()
            }
        };
        return Ok(no(refusal.as_str(), format!("{}: {why}", refusal.as_str())));
    }
    if machine.platform == Platform::MacOs {
        // Without a host directory there was no enrolment, refused above.
        let Some(dir) = &machine.host_dir else {
            let word = Refusal::NotEnrolled.as_str();
            return Ok(no(word, format!("{word}: there is no host directory")));
        };
        // Spec 193 section 3.6.
        if let Some(why) = prototype::look(dir, machine.runner, &machine.bundle).refusal() {
            return Ok(no(prototype::PRESENT, why));
        }
        return Ok(no(
            NOT_BUILT,
            "registering a macOS login item is not built in this version; nothing was registered",
        ));
    }
    let program = match &machine.program {
        Err(why) => return Ok(no("no-program", why)),
        Ok(p) => match p.to_str() {
            Some(p) => p,
            None => return Ok(no("no-program", "the program's path is not text")),
        },
    };
    let text = match render_linux_unit(program, machine.lang.as_deref()) {
        Ok(text) => text,
        Err(e) => {
            return Ok(no(
                "unit-not-representable",
                format!("a systemd unit cannot name {program:?} and this LANG: {e:?}"),
            ));
        }
    };
    let Some(unit) = &machine.unit else {
        return Ok(no_unit_directory());
    };
    if let Err(e) = registration::unit_file(unit) {
        return Ok(fault(e, "nothing was registered"));
    }
    let shown = format!(
        "This registers the host worker as a service of your own user:\n\
         \n\
         \x20 service manager  {} (your user manager)\n\
         \x20 label            {UNIT}\n\
         \x20 program          {program}\n\
         \x20 arguments        host run\n\
         \x20 runs             now, at each login, and again 10 seconds after it exits\n\
         \x20 unit file        {}\n\
         \x20 see it           systemctl --user status {UNIT}\n\
         \x20 remove it        statecraft-cli host service disable\n\
         \n\
         Type `enable` to register it; anything else changes nothing: ",
        manager(machine.platform),
        unit.display(),
    );
    let mut line = String::new();
    // Longer than any accepted answer, so a cut line is never one.
    let asked = output
        .write_all(shown.as_bytes())
        .and_then(|()| output.flush())
        .and_then(|()| input.take(64).read_line(&mut line));
    if asked.is_err() || !confirms_enable(&line) {
        return Ok(no(NOT_CONFIRMED, "not confirmed; nothing was registered"));
    }
    let replaced = match registration::enable(machine.runner, unit, &text) {
        Ok(replaced) => replaced,
        Err(e) => {
            return Ok(fault(
                e,
                "the service is not shown to be registered; `host service disable` removes what \
                 was done",
            ));
        }
    };
    let status = registration::status(machine.platform, machine.runner, &machine.bundle);
    let mut text = format!("registered {UNIT}\n{}", status.text());
    if replaced {
        text.push_str(
            "the earlier unit was replaced; a worker already running under it keeps its program \
             until it stops\n",
        );
    }
    Ok(Answer::new(status.json(), Exit::Ok, text))
}

/// `host service status [--json]`: the registration as the service manager
/// sees it. It changes nothing.
pub fn status(rest: &[String], machine: &Machine) -> Outcome {
    no_arguments(rest, STATUS_USAGE)?;
    let status = registration::status(machine.platform, machine.runner, &machine.bundle);
    Ok(Answer::new(status.json(), Exit::Ok, status.text()))
}

/// `host service disable`: remove the registration, whether or not there is
/// one.
pub fn disable(rest: &[String], machine: &Machine) -> Outcome {
    no_arguments(rest, DISABLE_USAGE)?;
    if machine.platform == Platform::MacOs {
        let status = registration::status(machine.platform, machine.runner, &machine.bundle);
        if status.registered == Known::No {
            return Ok(Answer::new(
                json!({ "removed": false }),
                Exit::Ok,
                "no login item of Statecraft is registered; nothing was changed\n",
            ));
        }
        return Ok(no(
            NOT_BUILT,
            format!(
                "removing a macOS login item is not built in this version; nothing was removed. \
                 launchd says: registered {}, running {}. Remove Statecraft, if it is there, in \
                 System Settings, General, Login Items",
                status.registered.as_str(),
                status.running.as_str(),
            ),
        ));
    }
    let Some(unit) = &machine.unit else {
        return Ok(no_unit_directory());
    };
    Ok(match registration::disable(machine.runner, unit) {
        Ok(removed) => Answer::new(
            json!({ "removed": removed }),
            Exit::Ok,
            if removed {
                format!("{UNIT} is stopped, disabled and deleted\n")
            } else {
                format!("{UNIT} is not registered; nothing was changed\n")
            },
        ),
        Err(e) => fault(e, "the service is not shown to be removed"),
    })
}
