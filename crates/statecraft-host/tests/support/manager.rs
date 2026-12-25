//! Stand-ins for a service manager's commands. Nothing here starts a process.
#![allow(dead_code)]

use statecraft_host::registration::{Ran, Runner, UNIT};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

/// A command that ended with `code`.
pub fn ran(code: i32, stdout: &str, stderr: &str) -> Result<Ran, String> {
    Ok(Ran {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

/// A user manager holding at most the one unit. As systemd does, it sees a
/// change to the file only when it reloads.
pub struct Systemd {
    /// Where the unit file belongs.
    pub path: PathBuf,
    /// What `id -u` answers.
    pub uid: &'static str,
    /// The `systemctl` verb that fails.
    pub fails: Cell<&'static str>,
    pub loaded: Cell<bool>,
    pub enabled: Cell<bool>,
    pub active: Cell<bool>,
    /// The file the manager answers instead of `path`.
    pub elsewhere: Option<&'static str>,
    /// Every command, in order.
    pub calls: RefCell<Vec<String>>,
}

impl Systemd {
    pub fn new(path: PathBuf) -> Systemd {
        Systemd {
            path,
            uid: "1000\n",
            fails: Cell::new(""),
            loaded: Cell::new(false),
            enabled: Cell::new(false),
            active: Cell::new(false),
            elsewhere: None,
            calls: RefCell::default(),
        }
    }

    /// The `systemctl` verbs run so far that change something.
    pub fn changes(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .filter_map(|c| c.strip_prefix("systemctl --user "))
            .filter(|c| !c.starts_with("--no-pager show"))
            .map(str::to_string)
            .collect()
    }

    fn show(&self) -> String {
        let (active, pid) = match self.active.get() {
            true => ("active", 4242),
            false => ("inactive", 0),
        };
        if !self.loaded.get() {
            return format!("LoadState=not-found\nActiveState={active}\nMainPID={pid}\n");
        }
        let state = match self.enabled.get() {
            true => "enabled",
            false => "disabled",
        };
        let fragment = match self.elsewhere {
            Some(p) => p.to_string(),
            None => self.path.display().to_string(),
        };
        format!(
            "LoadState=loaded\nActiveState={active}\nMainPID={pid}\nUnitFileState={state}\n\
             FragmentPath={fragment}\nExecStart={{ path=/opt/statecraft-cli ; \
             argv[]=/opt/statecraft-cli host run ; ignore_errors=no ; pid={pid} }}\n"
        )
    }
}

impl Runner for Systemd {
    fn run(&self, program: &str, args: &[&str]) -> Result<Ran, String> {
        self.calls
            .borrow_mut()
            .push(format!("{program} {}", args.join(" ")));
        let verb = match (program, args) {
            ("id", ["-u"]) => return ran(0, self.uid, ""),
            ("loginctl", ["show-user", "1000", "--property=Linger"]) => {
                return ran(0, "Linger=no\n", "");
            }
            ("systemctl", ["--user", "--no-pager", "show", UNIT, _]) => "show",
            ("systemctl", ["--user", verb, ..]) => verb,
            _ => panic!("an unexpected command: {program} {args:?}"),
        };
        if verb == self.fails.get() {
            return ran(1, "", "Failed to connect to bus: No medium found\nmore\n");
        }
        match verb {
            "show" => return ran(0, &self.show(), ""),
            "daemon-reload" => self.loaded.set(self.path.exists()),
            "enable" => {
                assert_eq!(args, ["--user", "enable", "--now", UNIT]);
                self.enabled.set(true);
                self.active.set(true);
            }
            "stop" => self.active.set(false),
            "disable" => {
                assert!(self.path.exists(), "disable needs the file");
                self.enabled.set(false);
            }
            _ => panic!("an unexpected systemctl verb: {verb}"),
        }
        ran(0, "", "")
    }
}
