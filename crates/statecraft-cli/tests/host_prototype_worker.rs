//! Spec 193 section 3.6: `host run` and `host service enable` refuse while the
//! prototype's worker is on this Mac, or when that cannot be told. Every home
//! is a temporary directory and every answer about a login item a stand-in's,
//! so no test sees or touches a worker of the machine it runs on.

#![cfg(unix)]

#[cfg(target_os = "macos")]
#[path = "support/json_naming.rs"]
mod json_naming;

#[cfg(target_os = "macos")]
#[path = "support/launchd.rs"]
mod launchd;

use statecraft_cli::host_service::{self, Machine};
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::Enrolment;
use statecraft_host::prototype::{self, Prototype};
use statecraft_host::registration::{Ran, Runner};
use statecraft_host::service::Platform;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const LABEL: &str = "ing.statecraft.app.worker";
const OLD_LABEL: &str = "ing.statecraft.seat-worker";

/// Held while a test needs its closed listener gone, and while one starts a
/// child. macOS makes a socket and marks it close-on-exec in two steps, so a
/// child started between them inherits it and keeps it listening.
static LISTENER_OR_CHILD: Mutex<()> = Mutex::new(());

fn listener_or_child() -> MutexGuard<'static, ()> {
    LISTENER_OR_CHILD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn ran(code: i32, stdout: &str, stderr: &str) -> Result<Ran, String> {
    Ok(Ran {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

/// launchd's answer for a label it has not loaded.
fn none() -> Result<Ran, String> {
    ran(
        113,
        "",
        "Bad request.\nCould not find service \"x\" in domain for user gui: 501\n",
    )
}

/// launchd's answer for a loaded agent with these arguments.
fn loaded(label: &str, arguments: &[&str]) -> Result<Ran, String> {
    let entries: String = arguments.iter().map(|a| format!("\t\t{a}\n")).collect();
    let text = format!(
        "gui/501/{label} = {{\n\tactive count = 1\n\tstate = running\n\n\
         \targuments = {{\n{entries}\t}}\n\n\tenvironment = {{\n\t\tLANG => en_US.UTF-8\n\t}}\n\n\
         \tpid = 4242\n}}\n"
    );
    ran(0, &text, "")
}

/// `id`, and `launchctl print` for the two labels: no other command runs.
struct Launchd {
    user: Result<Ran, String>,
    item: Result<Ran, String>,
    old: Result<Ran, String>,
}

impl Runner for Launchd {
    fn run(&self, program: &str, args: &[&str]) -> Result<Ran, String> {
        match (program, args) {
            ("id", ["-u"]) => self.user.clone(),
            ("launchctl", ["print", "gui/501/ing.statecraft.app.worker"]) => self.item.clone(),
            ("launchctl", ["print", "gui/501/ing.statecraft.seat-worker"]) => self.old.clone(),
            _ => panic!("an unexpected command: {program} {args:?}"),
        }
    }
}

/// A Mac with nothing of either product loaded.
fn clean() -> Launchd {
    Launchd {
        user: ran(0, "501\n", ""),
        item: none(),
        old: none(),
    }
}

struct Mac {
    home: tempfile::TempDir,
}

impl Mac {
    fn new() -> Mac {
        let mac = Mac {
            home: tempfile::tempdir().unwrap(),
        };
        mac.dir().ensure().unwrap();
        mac
    }

    fn at(&self, path: &str) -> PathBuf {
        self.home.path().join(path)
    }

    fn dir(&self) -> HostDir {
        HostDir::new(self.at(".statecraft-host"))
    }

    /// An empty file at `path`, and the directories above it.
    fn put(&self, path: &str) {
        let path = self.at(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    /// What is found, with the application at `Statecraft.app` in the home.
    fn look(&self, launchd: &Launchd) -> Prototype {
        prototype::look(&self.dir(), launchd, &self.at("Statecraft.app"))
    }

    fn present(&self, launchd: &Launchd) {
        let found = self.look(launchd);
        assert!(matches!(found, Prototype::Present(_)), "{found:?}");
    }

    fn untold(&self, launchd: &Launchd) {
        let found = self.look(launchd);
        assert!(matches!(found, Prototype::Untold(_)), "{found:?}");
        let why = found.refusal().unwrap();
        assert!(why.contains("could not be told"), "{why}");
    }
}

#[test]
fn a_mac_without_the_prototype_goes_on() {
    let mac = Mac::new();
    assert_eq!(mac.look(&clean()), Prototype::Absent);
    assert_eq!(mac.look(&clean()).refusal(), None);
}

/// The first row, in both forms, and the last: a socket something listens on
/// is the prototype, and one left behind by an ended worker is not.
#[test]
fn a_socket_that_takes_a_connection_is_refused_and_receives_no_byte() {
    let _alone = listener_or_child();
    for dir in [".statecraft-host", ".statecraft-seat"] {
        let mac = Mac::new();
        std::fs::create_dir_all(mac.at(dir)).unwrap();
        let path = mac.at(dir).join("worker.sock");
        let listener = UnixListener::bind(&path).unwrap();
        mac.present(&clean());
        let (mut connection, _) = listener.accept().unwrap();
        let mut received = Vec::new();
        std::io::Read::read_to_end(&mut connection, &mut received).unwrap();
        assert_eq!(received, b"");

        drop((connection, listener));
        assert!(path.exists());
        assert_eq!(mac.look(&clean()), Prototype::Absent);
        assert!(path.exists(), "nothing is deleted");

        // A file that is no socket says nothing about a worker.
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        mac.untold(&clean());
    }
}

/// The second row: a loaded item is told from this bundle's own by its
/// arguments, and any under the old label is the prototype's.
#[test]
fn a_loaded_login_item_that_is_not_this_bundles_is_refused() {
    let mac = Mac::new();
    let item = |arguments: &[&str]| Launchd {
        item: loaded(LABEL, arguments),
        ..clean()
    };
    let ours = item(&["statecraft-host-worker", "host", "run"]);
    assert_eq!(mac.look(&ours), Prototype::Absent);
    // This bundle's own item is there, so the application says nothing more.
    std::fs::create_dir(mac.at("Statecraft.app")).unwrap();
    assert_eq!(mac.look(&ours), Prototype::Absent);

    for theirs in [
        &["statecraft-host-worker", "run"][..],
        &["statecraft-host-worker", "host", "run", "x"],
        &["statecraft-host-worker"],
        &[],
    ] {
        mac.present(&item(theirs));
    }
    mac.present(&Launchd {
        old: loaded(OLD_LABEL, &["x", "host", "run"]),
        ..clean()
    });
}

/// An item that is not loaded: its file starts it at the next login, and one
/// of an installed application may be switched off or wait for approval.
#[test]
fn an_item_that_is_not_loaded_is_refused_when_it_is_there_or_cannot_be_told() {
    for label in [LABEL, OLD_LABEL] {
        let mac = Mac::new();
        mac.put(&format!("Library/LaunchAgents/{label}.plist"));
        mac.present(&clean());
    }
    let mac = Mac::new();
    std::fs::create_dir(mac.at("Statecraft.app")).unwrap();
    mac.untold(&clean());
}

/// The third row: an answer that does not say is never read as "none".
#[test]
fn an_answer_that_cannot_be_read_is_refused() {
    let mac = Mac::new();
    let failed = || Err("launchctl did not run: not found".to_string());
    let answers = [
        failed(),
        ran(113, "", "something else\n"),
        ran(1, "", "Could not find service\n"),
        ran(0, "", ""),
        ran(0, "gui/501/another = {\n}\n", ""),
    ];
    for answer in answers {
        mac.untold(&Launchd {
            item: answer.clone(),
            ..clean()
        });
        mac.untold(&Launchd {
            old: answer,
            ..clean()
        });
    }
    let block = "\targuments = {\n\t\tx\n\t\thost\n\t\trun\n\t}\n";
    for body in [
        "\tstate = running\n}\n".to_string(),
        "\targuments = {\n\t\tx\n\t\thost\n\t\trun\n".to_string(),
        format!("{block}{block}}}\n"),
    ] {
        mac.untold(&Launchd {
            item: ran(0, &format!("gui/501/{LABEL} = {{\n{body}"), ""),
            ..clean()
        });
    }
    mac.untold(&Launchd {
        user: failed(),
        ..clean()
    });
    // What is found counts before what cannot be told.
    mac.present(&Launchd {
        user: ran(0, "501\n", ""),
        item: failed(),
        old: loaded(OLD_LABEL, &["seat-worker", "run"]),
    });
}

/// Every path under `home`, with its bytes.
fn tree(home: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![home.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
        }
    }
    found.sort();
    found
}

fn enrol(mac: &Mac) {
    Enrolment {
        origin: "https://hub.example".into(),
        person: None,
        enrolled_at: 1,
    }
    .write(&mac.dir())
    .unwrap();
}

/// `host service enable` refuses after its own preconditions, asks nothing and
/// changes nothing.
#[test]
fn host_service_enable_refuses_and_changes_nothing() {
    let mac = Mac::new();
    let launchd = Launchd {
        old: loaded(OLD_LABEL, &["seat-worker", "run"]),
        ..clean()
    };
    let enable = || {
        let machine = Machine {
            platform: Platform::MacOs,
            runner: &launchd,
            inside_run_attempt: false,
            stdin_is_terminal: true,
            stdout_is_terminal: true,
            host_dir: Some(mac.dir()),
            program: Ok("/Applications/Statecraft.app/Contents/MacOS/statecraft-cli".into()),
            bundle: mac.at("Statecraft.app"),
            unit: None,
            lang: None,
        };
        let mut shown = Vec::new();
        let answer =
            host_service::enable(&[], &machine, &mut "enable\n".as_bytes(), &mut shown).unwrap();
        assert_eq!((answer.exit.code(), shown.as_slice()), (2, &b""[..]));
        answer
    };
    assert_eq!(enable().value["reason"], "not-enrolled");
    enrol(&mac);
    let before = tree(mac.home.path());
    let answer = enable();
    assert_eq!(answer.value["reason"], prototype::PRESENT);
    for part in [
        prototype::PRESENT,
        OLD_LABEL,
        "statecraft-host-worker retire",
    ] {
        assert!(answer.summary.contains(part), "{}", answer.summary);
    }
    assert_eq!(tree(mac.home.path()), before);
}

/// `host run`, through the binary, refuses before it takes its lock.
#[cfg(target_os = "macos")]
#[test]
fn host_run_refuses_before_it_takes_the_lock() {
    let _alone = listener_or_child();
    let mac = Mac::new();
    enrol(&mac);
    let id = mac.at(".statecraft-host/host-id");
    std::fs::write(&id, "0f0e0d0c-0b0a-4908-8706-050403020100\n").unwrap();
    std::fs::set_permissions(&id, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    std::fs::create_dir(mac.at(".statecraft-seat")).unwrap();
    let _worker = UnixListener::bind(mac.at(".statecraft-seat/worker.sock")).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["host", "run", "--json"])
        .env_clear()
        .env("HOME", mac.home.path())
        .env("STATECRAFT_HOME", mac.at("product"))
        .env("PATH", launchd::path(mac.home.path()))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
    assert_eq!(v["error"]["details"]["reason"], prototype::PRESENT, "{v}");
    assert!(!mac.at(".statecraft-host/worker.lock").exists());
}
