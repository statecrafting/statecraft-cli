//! Whether the prototype's host worker is still on this Mac (spec 193 section
//! 3.6). It is looked for in both of its forms and never touched: a socket is
//! connected to and closed without a byte, and launchd is only asked.

use crate::dir::HostDir;
use crate::registration::{Ran, Runner, user_id};
use crate::update::WORKER_ID;
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The refusal's word.
pub const PRESENT: &str = "prototype-worker-present";
/// Version 0.4's directory under the person's home.
const OLD_DIR: &str = ".statecraft-seat";
/// Version 0.4's launchd label.
const OLD_LABEL: &str = "ing.statecraft.seat-worker";
/// The socket both versions listen on, in their own directory.
const SOCKET: &str = "worker.sock";

/// What was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prototype {
    /// None of it.
    Absent,
    /// Its worker runs or is registered, as the text says.
    Present(String),
    /// Whether it is there cannot be told, and why.
    Untold(String),
}

impl Prototype {
    /// Why a verb refuses, for a person; `None` when it goes on.
    pub fn refusal(&self) -> Option<String> {
        let found = match self {
            Prototype::Absent => return None,
            Prototype::Present(found) => found.clone(),
            Prototype::Untold(why) => format!("it could not be told whether it is there: {why}"),
        };
        Some(format!(
            "{PRESENT}: the prototype's host worker cannot run beside this one, and {found}. \
             Remove it with its own `statecraft-host-worker retire`, then run this again; nothing \
             was changed"
        ))
    }
}

/// Look in every place. What is found counts before what cannot be told.
/// `bundle` is where the application is installed.
pub fn look(dir: &HostDir, runner: &dyn Runner, bundle: &Path) -> Prototype {
    let Some(home) = dir.root().parent() else {
        return Prototype::Untold("the host directory has no parent".into());
    };
    let mut seen = vec![
        socket(&dir.file(SOCKET)),
        socket(&home.join(OLD_DIR).join(SOCKET)),
    ];
    match user_id(runner) {
        None => seen.push(Prototype::Untold("`id -u` did not tell the user".into())),
        Some(uid) => seen.extend([WORKER_ID, OLD_LABEL].map(|label| {
            let target = format!("gui/{uid}/{label}");
            let answer = runner.run("launchctl", &["print", &target]);
            login_item(home, bundle, label, &target, &answer)
        })),
    }
    let found = |p: &&Prototype| matches!(p, Prototype::Present(_));
    let untold = |p: &&Prototype| matches!(p, Prototype::Untold(_));
    seen.iter()
        .find(found)
        .or_else(|| seen.iter().find(untold))
        .cloned()
        .unwrap_or(Prototype::Absent)
}

/// Whether something listens at `path`.
fn socket(path: &Path) -> Prototype {
    match UnixStream::connect(path) {
        Ok(_) => Prototype::Present(format!("it answers at {}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Prototype::Absent,
        // Linux refuses a connection to any other file in the same words.
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => match std::fs::metadata(path) {
            Ok(file) if !file.file_type().is_socket() => {
                Prototype::Untold(format!("{} is no socket", path.display()))
            }
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Prototype::Untold(format!("{}: {}", path.display(), e.kind()))
            }
            _ => Prototype::Absent,
        },
        Err(e) => Prototype::Untold(format!("{}: {}", path.display(), e.kind())),
    }
}

/// Whether anything is at `path`, or why that cannot be told.
fn there(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {}", path.display(), e.kind())),
    }
}

/// What launchd and the person's own agents say of `label`.
fn login_item(
    home: &Path,
    bundle: &Path,
    label: &str,
    target: &str,
    answer: &Result<Ran, String>,
) -> Prototype {
    let ran = match answer {
        Ok(ran) => ran,
        Err(why) => return Prototype::Untold(why.clone()),
    };
    if ran.code == Some(113) && ran.stderr.contains("Could not find service") {
        // launchd has loaded none. One whose file is here starts at the next
        // login.
        let agent = home.join(format!("Library/LaunchAgents/{label}.plist"));
        return match there(&agent) {
            Ok(true) => Prototype::Present(format!("its login item is {}", agent.display())),
            Err(why) => Prototype::Untold(why),
            // An installed application's item that is switched off or waits
            // for approval is not loaded, and launchd does not tell of it.
            Ok(false) if label == WORKER_ID => match there(bundle) {
                Ok(false) => Prototype::Absent,
                Ok(true) => Prototype::Untold(format!(
                    "{} is installed, and launchd does not tell of a login item that is switched \
                     off or waits for approval",
                    bundle.display()
                )),
                Err(why) => Prototype::Untold(why),
            },
            Ok(false) => Prototype::Absent,
        };
    }
    let mut lines = ran.stdout.lines();
    if ran.code != Some(0) || lines.next() != Some(&format!("{target} = {{")) {
        return Prototype::Untold(format!("launchd does not say whether {label} is loaded"));
    }
    let present = Prototype::Present(format!("its login item {label} is loaded"));
    if label != WORKER_ID {
        return present;
    }
    // Both products' agents have this label and program. Only the arguments
    // differ: this bundle's agent runs `host run`, the prototype's `run`.
    match arguments(lines).as_deref() {
        None => Prototype::Untold(format!("launchd does not give the arguments of {label}")),
        Some([_, "host", "run"]) => Prototype::Absent,
        Some(_) => present,
    }
}

/// The one `arguments` block of `launchctl print`, a tab deep, its entries
/// two; `None` when it is missing, given twice or not closed.
fn arguments<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<Vec<&'a str>> {
    lines.find(|l| *l == "\targuments = {")?;
    let mut found = Vec::new();
    loop {
        match lines.next()? {
            "\t}" => break,
            line => found.push(line.strip_prefix("\t\t")?),
        }
    }
    (!lines.any(|l| l == "\targuments = {")).then_some(found)
}
