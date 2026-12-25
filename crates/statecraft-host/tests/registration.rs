//! What a service manager's answers mean, and the systemd unit's steps (spec
//! 175 section 3.4). Every command is answered by a stand-in.

#[path = "support/manager.rs"]
mod manager;

use manager::{Systemd, ran};
use serde_json::json;
use statecraft_host::registration::{
    Fault, Known, Ran, Runner, UNIT, disable, enable, launchd_status, linger, parse_unit, status,
    systemd_status, unit_path, user_id,
};
use statecraft_host::service::Platform;
use std::path::Path;

const TARGET: &str = "gui/501/ing.statecraft.app.worker";

fn launchd(answer: Result<Ran, String>) -> serde_json::Value {
    launchd_status(&answer, TARGET).json()
}

fn systemd(stdout: &str) -> serde_json::Value {
    systemd_status(parse_unit(&ran(0, stdout, "")).as_ref(), Known::No).json()
}

fn unknown(manager: &str, linger: &str) -> serde_json::Value {
    json!({
        "manager": manager, "registered": "unknown", "state": "unknown",
        "running": "unknown", "pid": { "absent": "unreadable" }, "linger": linger,
        "program": { "absent": "unreadable" },
    })
}

#[test]
fn a_loaded_agent_is_registered_and_deeper_members_are_not_its_own() {
    let print = |own: &str| {
        launchd(ran(
            0,
            &format!(
                "{TARGET} = {{\n\tactive count = 1\n\tpath = (submitted by smd.546)\n{own}\n\
                 \tenvironment = {{\n\t\tpid = 9\n\t\tstate = running\n\t}}\n\tjob state = x\n}}\n"
            ),
            "",
        ))
    };
    assert_eq!(
        print("\tstate = running\n\tprogram = /Applications/a b/worker\n\tpid = 77"),
        json!({
            "manager": "launchd", "registered": "yes", "state": "enabled", "running": "yes",
            "pid": 77, "linger": "none", "program": "/Applications/a b/worker",
        })
    );
    // As macOS prints an agent registered from a bundle: no program path.
    let bundled = "\tprogram identifier = Contents/MacOS/statecraft-host-worker (mode: 2)";
    for state in ["not running", "spawn scheduled", "waiting"] {
        let v = print(&format!("\tstate = {state}\n{bundled}"));
        assert_eq!(v["running"], "no", "{state}");
        assert_eq!(v["pid"], "none");
        assert_eq!(v["program"], json!({ "absent": "unreadable" }));
    }
    for own in [
        "",
        "\tstate = running",
        "\tstate = running\n\tpid = -1",
        "\tstate = not running\n\tpid = 7",
        "\tstate = novel",
        "\tstate = running\n\tstate = running\n\tpid = 7",
    ] {
        let v = print(own);
        assert_eq!(v["registered"], "yes", "{own}");
        assert_eq!(v["running"], "unknown", "{own}");
        assert_eq!(v["pid"], json!({ "absent": "unreadable" }), "{own}");
    }
}

#[test]
fn an_agent_launchd_does_not_hold_leaves_the_registration_unknown() {
    let v = launchd(ran(
        113,
        "",
        "Bad request.\nCould not find service \"x\" in domain for user gui: 501\n",
    ));
    assert_eq!(v["registered"], "unknown");
    assert_eq!(v["state"], "unknown");
    assert_eq!(v["running"], "no");
    assert_eq!(v["pid"], "none");
    for answer in [
        Err("launchctl did not run".to_string()),
        ran(112, "", "Could not find domain for user gui: 501\n"),
        ran(113, "", "something else\n"),
        ran(0, "", ""),
        ran(
            0,
            "gui/501/another = {\n\tstate = running\n\tpid = 7\n}\n",
            "",
        ),
        Ok(Ran {
            code: None,
            stdout: String::new(),
            stderr: String::new(),
        }),
    ] {
        assert_eq!(
            launchd(answer.clone()),
            unknown("launchd", "none"),
            "{answer:?}"
        );
    }
}

#[test]
fn a_unit_is_reported_as_the_user_manager_holds_it() {
    let exec = "ExecStart={ path=/opt/a b ; argv[]=/opt/a b host run ; ignore_errors=no }\n";
    assert_eq!(
        systemd(&format!(
            "LoadState=loaded\nActiveState=active\nMainPID=5\nUnitFileState=enabled\n{exec}"
        )),
        json!({
            "manager": "systemd", "registered": "yes", "state": "enabled", "running": "yes",
            "pid": 5, "linger": "no", "program": "/opt/a b",
        })
    );
    assert_eq!(
        systemd("LoadState=not-found\nActiveState=inactive\nMainPID=0\nUnitFileState=\n"),
        json!({
            "manager": "systemd", "registered": "no", "state": "none", "running": "no",
            "pid": "none", "linger": "no", "program": "none",
        })
    );
    // Between restarts.
    let v =
        systemd("LoadState=loaded\nActiveState=activating\nMainPID=0\nUnitFileState=disabled\n");
    assert_eq!(
        (&v["state"], &v["running"]),
        (&json!("disabled"), &json!("no"))
    );
    assert_eq!(v["program"], json!({ "absent": "unreadable" }));
    // Loaded, but neither enabled nor disabled for good.
    let v = systemd("LoadState=loaded\nActiveState=active\nMainPID=0\nUnitFileState=static\n");
    assert_eq!(
        (&v["state"], &v["running"]),
        (&json!("unknown"), &json!("unknown"))
    );
    // Masked: whether the unit is under the mask cannot be told.
    let v = systemd("LoadState=masked\nActiveState=inactive\nMainPID=0\nUnitFileState=masked\n");
    assert_eq!(
        (&v["registered"], &v["running"]),
        (&json!("unknown"), &json!("no"))
    );
}

#[test]
fn a_systemd_answer_that_cannot_be_read_is_unknown() {
    for answer in [
        Err("systemctl did not run".to_string()),
        ran(1, "", "Failed to connect to bus\n"),
        ran(
            1,
            "LoadState=not-found\nActiveState=inactive\nMainPID=0\n",
            "",
        ),
        ran(0, "", ""),
        ran(0, "LoadState=\nActiveState=inactive\nMainPID=0\n", ""),
        ran(0, "LoadState=loaded\nMainPID=0\n", ""),
        ran(0, "LoadState=loaded\nActiveState=active\nMainPID=+5\n", ""),
        ran(
            0,
            "LoadState=a\nLoadState=b\nActiveState=active\nMainPID=5\n",
            "",
        ),
    ] {
        assert_eq!(
            systemd_status(parse_unit(&answer).as_ref(), Known::Unknown).json(),
            unknown("systemd", "unknown"),
            "{answer:?}"
        );
    }
    assert_eq!(linger(&ran(0, "Linger=yes\n", "")), Known::Yes);
    assert_eq!(linger(&ran(0, "Linger=no\n", "")), Known::No);
    for answer in [
        ran(0, "", ""),
        ran(1, "Linger=no\n", "not logged in\n"),
        Err(String::new()),
    ] {
        assert_eq!(linger(&answer), Known::Unknown);
    }
}

/// Answers `id` with one text and refuses every other command.
struct Id(&'static str);

impl Runner for Id {
    fn run(&self, program: &str, _: &[&str]) -> Result<Ran, String> {
        match program {
            "id" => ran(0, self.0, ""),
            _ => Err(format!("{program} did not run")),
        }
    }
}

#[test]
fn a_user_id_is_digits_alone_and_without_one_everything_is_unknown() {
    assert_eq!(user_id(&Id("501\n")), Some(501));
    assert_eq!(user_id(&Id("0\n")), Some(0));
    for text in ["", "\n", "501", "+1\n", "-1\n", "1 2\n", "99999999999\n"] {
        assert_eq!(user_id(&Id(text)), None, "{text:?}");
    }
    for id in ["bad\n", "501\n"] {
        assert_eq!(
            status(Platform::MacOs, &Id(id), Path::new("/")).json(),
            unknown("launchd", "none")
        );
        assert_eq!(
            status(Platform::Linux, &Id(id), Path::new("/")).json(),
            unknown("systemd", "unknown")
        );
    }
}

#[test]
fn the_unit_belongs_in_the_user_directory_systemd_reads() {
    let at = |x: Option<&str>, h: Option<&str>| unit_path(x.map(Path::new), h.map(Path::new));
    let under = |p: &str| Some(Path::new(p).join("systemd/user").join(UNIT));
    assert_eq!(at(Some("/x"), Some("/h")), under("/x"));
    assert_eq!(at(None, Some("/h")), under("/h/.config"));
    assert_eq!(at(Some("rel"), Some("/h")), under("/h/.config"));
    assert_eq!(at(Some(""), Some("")), None);
    assert_eq!(at(None, None), None);
}

fn scratch() -> (tempfile::TempDir, Systemd) {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("systemd/user").join(UNIT);
    (t, Systemd::new(path))
}

#[test]
fn enable_then_disable_leaves_nothing_and_disable_repeats() {
    let (_t, m) = scratch();
    assert_eq!(enable(&m, &m.path, "one"), Ok(false));
    assert_eq!(std::fs::read_to_string(&m.path).unwrap(), "one");
    assert_eq!(
        m.changes(),
        ["daemon-reload", &format!("enable --now {UNIT}")]
    );
    // Again with the same text, then with another.
    assert_eq!(enable(&m, &m.path, "one"), Ok(false));
    assert_eq!(enable(&m, &m.path, "two"), Ok(true));
    assert_eq!(std::fs::read_to_string(&m.path).unwrap(), "two");

    m.calls.borrow_mut().clear();
    assert_eq!(disable(&m, &m.path), Ok(true));
    assert!(!m.path.exists());
    let expected = [
        format!("stop {UNIT}"),
        format!("disable {UNIT}"),
        "daemon-reload".to_string(),
    ];
    assert_eq!(m.changes(), expected);
    m.calls.borrow_mut().clear();
    assert_eq!(disable(&m, &m.path), Ok(false));
    assert_eq!(m.changes(), [""; 0]);
}

#[test]
fn a_failed_step_is_named_and_a_second_disable_finishes() {
    let named = |r: Result<bool, Fault>| match r {
        Err(Fault::Step { step, why }) => {
            assert!(!why.contains('\n'), "{why}");
            step
        }
        other => panic!("{other:?}"),
    };
    for (fails, step) in [
        ("daemon-reload", "daemon-reload"),
        ("enable", "enable"),
        ("show", "read-back"),
    ] {
        let (_t, m) = scratch();
        m.fails.set(fails);
        assert_eq!(named(enable(&m, &m.path, "one")), step);
    }
    for (fails, step) in [
        ("show", "read-state"),
        ("stop", "stop"),
        ("disable", "disable"),
        ("daemon-reload", "daemon-reload"),
    ] {
        let (_t, m) = scratch();
        enable(&m, &m.path, "one").unwrap();
        m.fails.set(fails);
        assert_eq!(named(disable(&m, &m.path)), step);
        assert_eq!(m.path.exists(), fails != "daemon-reload", "{fails}");
        m.fails.set("");
        assert_eq!(disable(&m, &m.path), Ok(true), "after {fails}");
        assert!(!m.path.exists() && !m.loaded.get() && !m.active.get());
    }
}

#[test]
fn a_link_a_directory_and_a_unit_from_elsewhere_are_left_alone() {
    let (t, m) = scratch();
    std::fs::create_dir_all(m.path.parent().unwrap()).unwrap();
    let target = t.path().join("target");
    std::fs::write(&target, "kept").unwrap();
    let refused = |m: &Systemd| {
        assert!(matches!(enable(m, &m.path, "one"), Err(Fault::Refused(_))));
        assert!(matches!(disable(m, &m.path), Err(Fault::Refused(_))));
        assert_eq!(m.changes(), [""; 0]);
    };
    std::os::unix::fs::symlink(&target, &m.path).unwrap();
    refused(&m);
    assert_eq!(std::fs::read_link(&m.path).unwrap(), target);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "kept");
    std::fs::remove_file(&m.path).unwrap();
    std::fs::create_dir(&m.path).unwrap();
    refused(&m);

    let (_t, mut m) = scratch();
    m.elsewhere = Some("/etc/systemd/user/statecraft-host.service");
    m.loaded.set(true);
    assert!(matches!(disable(&m, &m.path), Err(Fault::Refused(_))));
    assert_eq!(m.changes(), [""; 0]);
    // Another file answering for the name is not this registration.
    assert!(matches!(
        enable(&m, &m.path, "one"),
        Err(Fault::Step {
            step: "read-back",
            ..
        })
    ));
}
