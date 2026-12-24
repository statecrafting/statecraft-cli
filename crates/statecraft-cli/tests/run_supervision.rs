//! Spec 125 section 3.6 through the binary: `run supervision` over a real
//! supervisor, one that was killed, a missing lock file and a reader's hold.
#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::{Fixture, RUN};
use serde_json::{Value, json};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// A run whose provider waits for the file `release`, both ended with it.
struct Running<'a>(&'a Fixture, Child);

impl<'a> Running<'a> {
    fn start(f: &'a Fixture) -> Self {
        let release = f.bin.path().join("release");
        std::fs::write(
            f.bin.path().join("session.sh"),
            format!(
                "n=0; while [ ! -f '{}' ] && [ $n -lt 600 ]; do n=$((n+1)); /bin/sleep 0.1; done\n",
                release.display()
            ),
        )
        .unwrap();
        let child = f
            .command(&["run", &f.root(), RUN])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self(f, child)
    }

    fn release(&self) {
        std::fs::write(self.0.bin.path().join("release"), "").unwrap();
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.release();
        let _ = self.1.kill();
        let _ = self.1.wait();
    }
}

fn read(f: &Fixture) -> (i32, Value) {
    f.json(&["run", "supervision", &f.root()])
}

/// The read once an attempt is live.
fn read_live(f: &Fixture) -> (i32, Value) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (code, v) = read(f);
        if v["attempts"].as_array().is_some_and(|a| !a.is_empty()) {
            return (code, v);
        }
        assert!(Instant::now() < deadline, "no attempt became live: {v}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn row(supervisor: &str) -> Value {
    json!({ "attempts": [{
        "run": RUN, "attempt": 1, "supervisor": supervisor, "detail": null,
        "reconciliation": null, "provider": null,
    }] })
}

fn lock(f: &Fixture) -> std::path::PathBuf {
    statecraft_run::record::chain_path(f.home.path(), f.target.path())
        .with_extension("supervision")
        .join(RUN)
        .join("1.lock")
}

/// A supervisor that is alive reads `running`, exit 0; the attempt it then
/// concludes is no longer listed, and its lock file stays.
#[test]
fn a_live_supervisor_reads_as_running_until_it_concludes() {
    let f = Fixture::new(None);
    assert_eq!(read(&f), (0, json!({ "attempts": [] })));
    assert!(!lock(&f).exists());
    let mut run = Running::start(&f);
    assert_eq!(read_live(&f), (0, row("running")));
    run.release();
    assert_eq!(run.1.wait().unwrap().code(), Some(0));
    assert_eq!(read(&f), (0, json!({ "attempts": [] })));
    assert!(lock(&f).is_file());
}

/// A supervisor killed with no outcome appended reads `ended`, exit 1, while
/// `run list` still shows the attempt live; a missing lock file reads
/// `not-recorded` and is not created; and a reader's shared hold refuses no
/// writer.
#[test]
fn a_killed_supervisor_reads_as_ended_and_a_reader_refuses_no_writer() {
    let f = Fixture::new(None);
    let mut run = Running::start(&f);
    assert_eq!(read_live(&f).1, row("running"));
    run.1.kill().unwrap();
    run.1.wait().unwrap();
    assert_eq!(read(&f), (1, row("ended")));
    let (_, listed) = f.json(&["run", "list", &f.root()]);
    assert_eq!(listed["runs"][0]["attempts"][0]["outcome"], Value::Null);

    let held = std::fs::File::open(lock(&f)).unwrap();
    held.lock_shared().unwrap();
    assert_eq!(read(&f), (1, row("ended")), "readers do not see each other");
    let reconcile = |finding: &str| {
        let words = [RUN, "1", finding, "unrecorded", "alice", "looked"];
        let root = f.root();
        let mut args = vec!["run", "reconcile", &root];
        args.extend(words);
        let (code, v) = f.json(&args);
        assert!(code <= 1, "{v}");
    };
    reconcile("unknown");
    let (code, v) = read(&f);
    assert_eq!(code, 1);
    assert_eq!(v["attempts"][0]["reconciliation"], "unknown");

    let path = lock(&f);
    std::fs::rename(&path, path.with_extension("aside")).unwrap();
    assert_eq!(read(&f).1["attempts"][0]["supervisor"], "not-recorded");
    assert!(!path.exists(), "the read created the lock file");
    reconcile("absent");
    assert_eq!(read(&f), (0, json!({ "attempts": [] })));
    drop(held);
}

/// A lock that cannot be created fails the verb before its intent.
#[test]
fn a_lock_that_cannot_be_taken_appends_nothing() {
    let f = Fixture::new(None);
    let records = f.records();
    let blocked = lock(&f).parent().unwrap().parent().unwrap().to_path_buf();
    std::fs::write(&blocked, "a file where the directory goes").unwrap();
    let out = f.cli(&["run", &f.root(), RUN]);
    assert_eq!(out.status.code(), Some(4), "{out:?}");
    assert_eq!(f.records(), records);
    assert_eq!(f.cli(&["run", "supervision"]).status.code(), Some(3));
}
