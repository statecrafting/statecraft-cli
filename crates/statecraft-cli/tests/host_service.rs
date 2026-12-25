//! Spec 175 section 3.4: `host service enable`, `status` and `disable`, with
//! every service manager command answered by a stand-in and every path under
//! a temporary directory.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "../../statecraft-host/tests/support/manager.rs"]
mod manager;

use manager::Systemd;
use serde_json::{Value, json};
use statecraft_cli::host_service::{self, Machine};
use statecraft_cli::render::Answer;
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::Enrolment;
use statecraft_host::prototype;
use statecraft_host::registration::{Ran, Runner, UNIT};
use statecraft_host::service::Platform;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Scratch {
    home: tempfile::TempDir,
    systemd: Systemd,
}

impl Scratch {
    fn new() -> Scratch {
        let home = tempfile::tempdir().unwrap();
        let unit = home.path().join(".config/systemd/user").join(UNIT);
        Scratch {
            home,
            systemd: Systemd::new(unit),
        }
    }

    fn enrolled() -> Scratch {
        let s = Scratch::new();
        let dir = s.dir();
        dir.ensure().unwrap();
        Enrolment {
            origin: "https://hub.example".into(),
            person: None,
            enrolled_at: 1,
        }
        .write(&dir)
        .unwrap();
        s
    }

    fn dir(&self) -> HostDir {
        HostDir::new(self.home.path().join(".statecraft-host"))
    }

    /// A Linux machine on which every precondition but the enrolment holds.
    fn machine(&self) -> Machine<'_> {
        Machine {
            platform: Platform::Linux,
            runner: &self.systemd,
            inside_run_attempt: false,
            stdin_is_terminal: true,
            stdout_is_terminal: true,
            host_dir: Some(self.dir()),
            program: Ok(PathBuf::from("/opt/statecraft-cli")),
            bundle: PathBuf::from("/nonexistent/Statecraft.app"),
            unit: Some(self.systemd.path.clone()),
            lang: Some("en_US.UTF-8".into()),
        }
    }
}

fn enable(machine: &Machine, typed: &str) -> (Answer<Value>, String) {
    let mut shown = Vec::new();
    let answer = host_service::enable(&[], machine, &mut typed.as_bytes(), &mut shown).unwrap();
    (answer, String::from_utf8(shown).unwrap())
}

#[test]
fn enable_shows_the_registration_and_registers_on_the_typed_word() {
    let s = Scratch::enrolled();
    let (a, shown) = enable(&s.machine(), "enable\n");
    assert_eq!(a.exit.code(), 0, "{}", a.summary);
    for part in [
        "systemd",
        UNIT,
        "/opt/statecraft-cli",
        "host run",
        "at each login",
        "after it exits",
        "systemctl --user status",
        "host service disable",
        s.systemd.path.to_str().unwrap(),
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert_eq!(
        a.value,
        json!({
            "manager": "systemd", "registered": "yes", "state": "enabled", "running": "yes",
            "pid": 4242, "linger": "no", "program": "/opt/statecraft-cli",
        })
    );
    let unit = std::fs::read_to_string(&s.systemd.path).unwrap();
    assert!(unit.contains("ExecStart=\"/opt/statecraft-cli\" host run\n"));
    assert!(unit.contains("Environment=\"LANG=en_US.UTF-8\"\n"));
    assert!(
        s.systemd
            .calls
            .borrow()
            .iter()
            .all(|c| !c.contains("enable-linger"))
    );

    assert_eq!(
        host_service::status(&[], &s.machine()).unwrap().value,
        a.value
    );
    for removed in [true, false] {
        let d = host_service::disable(&[], &s.machine()).unwrap();
        assert_eq!((d.exit.code(), d.value), (0, json!({ "removed": removed })));
        assert!(!s.systemd.path.exists());
    }
    let v = host_service::status(&[], &s.machine()).unwrap().value;
    assert_eq!(
        (&v["registered"], &v["state"]),
        (&json!("no"), &json!("none"))
    );
}

#[test]
fn any_other_answer_changes_nothing() {
    let s = Scratch::enrolled();
    for typed in ["", "\n", "yes\n", "Enable\n", "enable \n", "enable now\n"] {
        let (a, shown) = enable(&s.machine(), typed);
        assert!(shown.contains("Type `enable`"));
        assert_eq!(a.exit.code(), 2, "{typed:?}");
        assert_eq!(a.value["reason"], host_service::NOT_CONFIRMED);
    }
    assert!(!s.systemd.path.exists());
    assert_eq!(s.systemd.changes(), [""; 0]);
}

#[test]
fn each_precondition_refuses_with_its_word_in_order_before_the_prompt() {
    let mut s = Scratch::new();
    s.systemd.uid = "0\n";
    let refusal = |m: &Machine| {
        let (a, shown) = enable(m, "enable\n");
        assert_eq!(shown, "", "nothing is asked");
        assert_eq!(a.exit.code(), 2);
        let word = a.value["reason"].as_str().unwrap().to_string();
        assert!(a.summary.contains(&word), "{}", a.summary);
        word
    };
    let with = |s: &Scratch, attempt, terminal: (bool, bool)| {
        refusal(&Machine {
            inside_run_attempt: attempt,
            stdin_is_terminal: terminal.0,
            stdout_is_terminal: terminal.1,
            ..s.machine()
        })
    };
    assert_eq!(with(&s, true, (false, false)), "inside-run-attempt");
    assert_eq!(with(&s, false, (false, false)), "root-refused");
    s.systemd.uid = "not told\n";
    assert_eq!(with(&s, false, (true, true)), "root-refused");
    s.systemd.uid = "1000\n";
    assert_eq!(with(&s, false, (false, true)), "terminal-required");
    assert_eq!(with(&s, false, (true, false)), "terminal-required");
    assert_eq!(with(&s, false, (true, true)), "not-enrolled");
    assert!(!s.systemd.path.exists());
    assert_eq!(s.systemd.changes(), [""; 0]);
}

#[test]
fn a_failed_step_is_reported_and_no_registration_is_claimed() {
    let s = Scratch::enrolled();
    s.systemd.fails.set("enable");
    let (a, _) = enable(&s.machine(), "enable\n");
    assert_eq!(a.exit.code(), 4);
    assert_eq!(
        a.value,
        json!({ "reason": "step-failed", "step": "enable" })
    );
    assert!(
        a.summary.contains("Failed to connect to bus"),
        "{}",
        a.summary
    );
    assert!(a.summary.contains("not shown to be registered"));
    s.systemd.fails.set("show");
    let d = host_service::disable(&[], &s.machine()).unwrap();
    assert_eq!((d.exit.code(), &d.value["step"]), (4, &json!("read-state")));
}

#[test]
fn a_link_in_the_unit_s_place_is_refused_before_the_prompt() {
    let s = Scratch::enrolled();
    std::fs::create_dir_all(s.systemd.path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/dev/null", &s.systemd.path).unwrap();
    let (a, shown) = enable(&s.machine(), "enable\n");
    assert_eq!((a.exit.code(), shown.as_str()), (2, ""));
    assert_eq!(a.value["reason"], "unit-not-ours");
    let d = host_service::disable(&[], &s.machine()).unwrap();
    assert_eq!(
        (d.exit.code(), &d.value["reason"]),
        (2, &json!("unit-not-ours"))
    );
}

/// A macOS machine: `id` and `launchctl print` alone, and no other command.
struct Launchd;

impl Runner for Launchd {
    fn run(&self, program: &str, args: &[&str]) -> Result<Ran, String> {
        match (program, args) {
            ("id", ["-u"]) => manager::ran(0, "501\n", ""),
            (
                "launchctl",
                [
                    "print",
                    "gui/501/ing.statecraft.app.worker" | "gui/501/ing.statecraft.seat-worker",
                ],
            ) => manager::ran(113, "", "Could not find service \"x\" in domain\n"),
            _ => panic!("an unexpected command: {program} {args:?}"),
        }
    }
}

#[test]
fn macos_neither_registers_nor_claims_to_remove() {
    let s = Scratch::enrolled();
    let bundle = s.home.path().join("Statecraft.app");
    std::fs::create_dir(&bundle).unwrap();
    let machine = |program: &str| Machine {
        platform: Platform::MacOs,
        runner: &Launchd,
        bundle: bundle.clone(),
        program: Ok(PathBuf::from(program)),
        ..s.machine()
    };
    for (program, word) in [
        ("/usr/local/bin/statecraft-cli", "not-installed-from-bundle"),
        (
            "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli",
            // The application is there and no item is loaded, so whether the
            // prototype's is registered cannot be told (spec 193).
            prototype::PRESENT,
        ),
    ] {
        let (a, shown) = enable(&machine(program), "enable\n");
        assert_eq!((a.exit.code(), shown.as_str()), (2, ""));
        assert_eq!(a.value["reason"], word);
    }
    let d = host_service::disable(&[], &machine("/x")).unwrap();
    assert_eq!(
        (d.exit.code(), &d.value["reason"]),
        (2, &json!(host_service::NOT_BUILT))
    );
    assert!(d.summary.contains("nothing was removed"));
    let v = host_service::status(&[], &machine("/x")).unwrap().value;
    assert_eq!(v["registered"], "unknown");
    assert_eq!(v["running"], "no");
    assert_eq!(v["linger"], "none");

    // With no bundle there is nothing to register or to remove.
    std::fs::remove_dir(&bundle).unwrap();
    let app = "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli";
    let (a, shown) = enable(&machine(app), "enable\n");
    assert_eq!((a.exit.code(), shown.as_str()), (2, ""));
    assert_eq!(a.value["reason"], host_service::NOT_BUILT);
    let v = host_service::status(&[], &machine("/x")).unwrap().value;
    assert_eq!(
        (&v["registered"], &v["state"], &v["pid"], &v["program"]),
        (&json!("no"), &json!("none"), &json!("none"), &json!("none"))
    );
    let d = host_service::disable(&[], &machine("/x")).unwrap();
    assert_eq!((d.exit.code(), &d.value["removed"]), (0, &json!(false)));
}

/// The binary, with `bin` its whole `PATH`, so it finds only what the test
/// put there.
fn binary(home: &Path, bin: &Path, env: &[(&str, &str)], args: &[&str]) -> (Option<i32>, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["host", "service"])
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("STATECRAFT_HOME", home.join("product"))
        .env("PATH", bin)
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
    (out.status.code(), v)
}

#[test]
fn the_binary_refuses_and_reports_without_a_service_manager() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let run = |env: &[(&str, &str)], args: &[&str]| binary(home.path(), &bin, env, args);

    for name in ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"] {
        let (code, v) = run(&[(name, "")], &["enable", "--json"]);
        assert_eq!(code, Some(2), "{v}");
        assert_eq!(v["error"]["details"]["reason"], "inside-run-attempt");
    }
    let (code, v) = run(&[], &["enable", "--yes", "--json"]);
    assert_eq!((code, &v["error"]["kind"]), (Some(3), &json!("usage")));

    // No command is found, so nothing is claimed.
    let (code, v) = run(&[], &["status", "--json"]);
    assert_eq!(code, Some(0), "{v}");
    assert_eq!(v["report"]["registered"], "unknown");
    assert_eq!(v["report"]["running"], "unknown");
    let (code, v) = run(&[], &["disable", "--json"]);
    assert_ne!(code, Some(0), "{v}");

    // With a user that is not root, the missing terminal is what refuses.
    let id = bin.join("id");
    std::fs::write(&id, "#!/bin/sh\necho 501\n").unwrap();
    std::fs::set_permissions(&id, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, v) = run(&[], &["enable", "--json"]);
    assert_eq!(code, Some(2), "{v}");
    assert_eq!(v["error"]["details"]["reason"], "terminal-required");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);
}
