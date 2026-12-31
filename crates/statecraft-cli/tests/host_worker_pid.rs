//! Spec 180 section 3.7 through the binary: `host status --json` answers the
//! running worker's process id in `workerPid`, and never an ended worker's.
//! The host directory is under a temporary `HOME`; the hub is a scripted cell
//! on a loopback port.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/launchd.rs"]
mod launchd;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Cell, discovery, json as answer, jwt};
use serde_json::{Value, json};
use statecraft_host::dir::{HostDir, WORKER_LOCK};
use statecraft_host::lock;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Host {
    home: tempfile::TempDir,
}

impl Host {
    fn new() -> Host {
        Host {
            home: tempfile::tempdir().unwrap(),
        }
    }

    fn dir(&self) -> HostDir {
        HostDir::new(self.home.path().join(".statecraft-host"))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"));
        command
            .args(args)
            .env_clear()
            .envs(cell::DEAD_PROXY)
            .env("STATECRAFT_HOME", self.home.path().join("product"))
            .env("HOME", self.home.path())
            .env("PATH", launchd::path(self.home.path()));
        command
    }

    /// `workerRunning` and `workerPid` as `host status --json` answers them.
    fn worker(&self) -> (Value, Value) {
        let out = self
            .command(&["host", "status", "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        let r = &v["report"];
        (r["workerRunning"].clone(), r["workerPid"].clone())
    }
}

/// A worker, killed when the test ends whichever way it does.
struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A hub that grants every login and answers each heartbeat with nothing to do.
fn hub() -> Cell {
    Cell::start(Box::new(|origin, req, _| {
        if let Some(a) = discovery(origin, &req.path) {
            return a;
        }
        match req.path.as_str() {
            "/auth/v1/oidc/device" => answer(
                200,
                json!({
                    "device_code": "device-secret-0180",
                    "user_code": "ABCD-0180",
                    "verification_uri": format!("{origin}/auth/v1/device"),
                    "expires_in": 60,
                    "interval": 1,
                }),
            ),
            "/auth/v1/oidc/token" => answer(
                200,
                json!({
                    "access_token": jwt("RS256", json!([origin])),
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": "refresh-secret-0180",
                    "scope": "hub:host",
                }),
            ),
            path if path.ends_with("/heartbeat") => answer(
                200,
                json!({
                    "serverTime": 1, "storeEpoch": "0123456789abcdef0123456789abcdef",
                    "directives": { "paused": false, "laneLimit": null, "quotaLimits": {} },
                    "generation": 1, "setBy": null, "deliveries": [],
                }),
            ),
            _ => answer(404, json!({})),
        }
    }))
}

/// V-2: the running worker's id while it holds the lock, and `"none"` once it
/// was killed, although its id is still recorded.
#[test]
fn worker_pid_is_the_running_workers_and_none_once_it_ended() {
    let c = hub();
    let h = Host::new();
    let login = h
        .command(&["host", "login", "--hub", &c.origin, "--json"])
        .output()
        .unwrap();
    assert_eq!(login.status.code(), Some(0), "{login:?}");
    assert_eq!(h.worker(), (json!("no"), json!("none")));

    let worker = Worker(
        h.command(&["host", "run", "--json"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // The worker holds the lock once it has sent a heartbeat.
    let deadline = Instant::now() + Duration::from_secs(60);
    while c.requests().iter().all(|r| !r.path.ends_with("/heartbeat")) {
        assert!(Instant::now() < deadline, "no heartbeat");
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = worker.0.id();
    assert_eq!(h.worker(), (json!("yes"), json!(pid)));

    drop(worker);
    assert_eq!(lock::recorded_pid(&h.dir()), Some(pid));
    assert_eq!(h.worker(), (json!("no"), json!("none")));
}

/// V-2: under a held lock, a record that is empty, incomplete or not a
/// process id is answered as unreadable, never as a number.
#[test]
fn worker_pid_is_absent_when_the_record_under_a_held_lock_is_no_process_id() {
    let h = Host::new();
    let dir = h.dir();
    dir.ensure().unwrap();
    let _held = lock::acquire(&dir).unwrap();
    assert_eq!(h.worker(), (json!("yes"), json!(std::process::id())));
    for record in [
        "",
        "\n",
        "42",
        "-42\n",
        "0\n",
        "worker\n",
        "42\n43\n",
        "99999999999\n",
    ] {
        std::fs::write(dir.file(WORKER_LOCK), record).unwrap();
        assert_eq!(
            h.worker(),
            (json!("yes"), json!({ "absent": "unreadable" })),
            "{record:?}"
        );
    }
}

/// Section 3.7: a worker clears the id it finds, however long, and records its
/// own; and a reader of the lock is not taken for a worker by another reader.
#[test]
fn worker_pid_record_is_replaced_and_no_reader_reads_as_a_worker() {
    let h = Host::new();
    let dir = h.dir();
    dir.ensure().unwrap();
    std::fs::write(dir.file(WORKER_LOCK), "4294967295\n").unwrap();
    let reader = std::fs::File::open(dir.file(WORKER_LOCK)).unwrap();
    reader.try_lock_shared().unwrap();
    assert_eq!(h.worker(), (json!("no"), json!("none")));
    assert_eq!(lock::recorded_pid(&dir), Some(u32::MAX));
    // A worker that starts while a reader has the lock waits for it.
    let reading = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        drop(reader);
    });
    let _held = lock::acquire(&dir).unwrap();
    reading.join().unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.file(WORKER_LOCK)).unwrap(),
        format!("{}\n", std::process::id())
    );
}
