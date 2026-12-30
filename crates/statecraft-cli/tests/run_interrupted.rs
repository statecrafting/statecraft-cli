//! Spec 004 section 5, 2026-12-30: a `run` that is asked to end by SIGINT,
//! SIGTERM or SIGHUP ends its provider first. The process group is gone when
//! `run` returns, the attempt has its outcome, and a second signal does not
//! leave either half done. The provider is `run_startup`'s fake one.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/fake_provider.rs"]
mod fake_provider;

#[path = "support/run_path_fixture.rs"]
mod run_path_fixture;

#[path = "support/interrupt.rs"]
mod interrupt;

use interrupt::{ended, group_lives, send};
use run_path_fixture::{Fixture, RUN, snapshot, text};
use statecraft_run::attempt::Outcome;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The file `name` below `dir`, wherever it is.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    snapshot(dir)
        .into_keys()
        .find(|rel| rel.file_name().is_some_and(|n| n == name))
        .map(|rel| dir.join(rel))
}

/// `run`, started through `sh` so a disposition can be set before it, once
/// its provider has been admitted and holds its session open; and the
/// provider's process group.
fn holding(f: &Fixture, before: &str) -> (Child, u32) {
    std::fs::write(f.bin().join("mode"), "block").unwrap();
    let run = Command::new("/bin/sh")
        .args(["-c", &format!("{before} exec \"$@\""), "sh"])
        .arg(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["run", &f.root(), RUN, "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let order = f
        .project()
        .join(".statecraft/state/workspaces")
        .join(RUN)
        .join(".fixture-output/order");
    while !std::fs::read_to_string(&order).is_ok_and(|o| o.contains("blocked"))
        || find(&f.home(), "admission.json").is_none()
    {
        assert!(started.elapsed() < Duration::from_secs(90), "never blocked");
        std::thread::sleep(Duration::from_millis(50));
    }
    let launched: serde_json::Value =
        serde_json::from_slice(&std::fs::read(find(&f.home(), "launched.json").unwrap()).unwrap())
            .unwrap();
    let group = u32::try_from(launched["pid"].as_u64().unwrap()).unwrap();
    assert!(group_lives(group), "the provider is running");
    (run, group)
}

/// After `run` ended: its provider's group is gone, the attempt is recorded
/// `interrupted` and names the signal, and nothing is left live.
fn assert_ended(f: &Fixture, out: &std::process::Output, group: u32, signal: &str) {
    let lives = group_lives(group);
    interrupt::end_group(group);
    assert!(!lives, "SIG{signal} left the provider running");
    assert_eq!(out.status.code(), Some(1), "{}", text(out));
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let runs = statecraft_run::session::runs(&chain);
    let attempt = runs[0].attempts.last().unwrap();
    assert_eq!(attempt.outcome, Some(Outcome::Interrupted));
    assert!(statecraft_run::session::live_attempt(&chain).is_none());
    let outcome = chain
        .entries()
        .into_iter()
        .rev()
        .find(|e| e.detail.get("interruption").is_some())
        .expect("the outcome names the interruption");
    assert_eq!(
        outcome.detail["interruption"]["signal"],
        format!("SIG{signal}")
    );
}

fn one_signal(signal: &str) {
    let f = Fixture::new();
    let (run, group) = holding(&f, "");
    send(run.id(), signal);
    let out = ended(run, group);
    assert_ended(&f, &out, group, signal);
}

#[test]
fn sigint_ends_the_provider_and_records_the_attempt() {
    one_signal("INT");
}

#[test]
fn sigterm_ends_the_provider_and_records_the_attempt() {
    one_signal("TERM");
}

#[test]
fn sighup_ends_the_provider_and_records_the_attempt() {
    one_signal("HUP");
}

/// Every signal after the first arrives while the first is acted on, until
/// `run` has gone: the outcome is still recorded, and names the first.
#[test]
fn signals_that_follow_do_not_leave_the_attempt_half_done() {
    let f = Fixture::new();
    let (run, group) = holding(&f, "");
    let pid = run.id();
    send(pid, "TERM");
    let more = std::thread::spawn(move || {
        for _ in 0..40 {
            for signal in ["INT", "HUP", "TERM"] {
                interrupt::try_send(pid, signal);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let out = ended(run, group);
    more.join().unwrap();
    assert_ended(&f, &out, group, "TERM");
}

/// A signal the caller had ignored stays ignored, as `nohup` means it to.
#[test]
fn a_hangup_ignored_at_the_start_stays_ignored() {
    let f = Fixture::new();
    let (mut run, group) = holding(&f, "trap '' HUP;");
    send(run.id(), "HUP");
    std::thread::sleep(Duration::from_secs(1));
    let went_on = run.try_wait().unwrap().is_none() && group_lives(group);
    send(run.id(), "TERM");
    let out = ended(run, group);
    assert!(went_on, "an ignored SIGHUP ended the run");
    assert_ended(&f, &out, group, "TERM");
}
