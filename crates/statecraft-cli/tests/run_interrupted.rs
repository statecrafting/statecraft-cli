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
use run_path_fixture::{Fixture, RUN, text};
use statecraft_run::attempt::Outcome;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The file `name` below `dir`, wherever it is. What disappears while the
/// folders are read, as a file being replaced does, is passed over.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    entries
        .iter()
        .find(|e| e.file_name() == name)
        .map(std::fs::DirEntry::path)
        .or_else(|| {
            let folders = entries
                .iter()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
            folders.map(|e| find(&e.path(), name)).find_map(|f| f)
        })
}

/// `run`, started through `sh` so a disposition can be set before it.
fn command(f: &Fixture, before: &str) -> Command {
    let mut run = Command::new("/bin/sh");
    run.args(["-c", &format!("{before} exec \"$@\""), "sh"])
        .arg(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["run", &f.root(), RUN, "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        // As a shell starts a foreground job.
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run
}

/// [`command`], once its provider has been admitted and holds its session
/// open; and the provider's process group.
fn holding(f: &Fixture, before: &str) -> (Child, u32) {
    std::fs::write(f.bin().join("mode"), "block").unwrap();
    let run = command(f, before).spawn().unwrap();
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
/// `interrupted` and names a signal of `sent`, and nothing is left live.
fn assert_ended(f: &Fixture, out: &std::process::Output, group: u32, sent: &[&str]) {
    let lives = group_lives(group);
    interrupt::end_group(group);
    assert!(!lives, "{sent:?} left the provider running");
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
    let named = &outcome.detail["interruption"]["signal"];
    assert!(
        sent.iter().any(|s| *named == format!("SIG{s}")),
        "{named}, not one of {sent:?}"
    );
    // Each is read or written by a helper after the provider has gone.
    assert_eq!(outcome.detail["baseMoved"], false);
    assert_eq!(outcome.detail["refusals"], 0);
    let transfer = &outcome.detail["objectTransfer"];
    assert!(transfer.get("Ok").is_some(), "{transfer}");
}

fn one_signal(signal: &str) {
    let f = Fixture::new();
    let (run, group) = holding(&f, "");
    send(run.id(), signal);
    let out = ended(run, group);
    assert_ended(&f, &out, group, &[signal]);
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

/// Other signals keep arriving while one is acted on, until `run` has gone:
/// the outcome is still recorded, and names one of them. Which one is the
/// kernel's choice where the first still waits when the next is sent.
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
    assert_ended(&f, &out, group, &["TERM", "INT", "HUP"]);
}

/// A terminal sends Control+C to `run`'s whole group, so to every helper it
/// has running too. Pressed again and again until `run` has gone, it ends no
/// helper that concludes the attempt, so the record stays true.
#[test]
fn control_c_repeated_to_the_whole_group_leaves_a_true_record() {
    let f = Fixture::new();
    let (run, group) = holding(&f, "");
    let own = run.id();
    let stop = Arc::new(AtomicBool::new(false));
    let pressed = std::thread::spawn({
        let stop = stop.clone();
        move || {
            while !stop.load(Ordering::SeqCst) {
                interrupt::try_send_group(own, "INT");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    });
    let out = ended(run, group);
    stop.store(true, Ordering::SeqCst);
    pressed.join().unwrap();
    assert_ended(&f, &out, group, &["INT"]);
}

/// Before an attempt is held a signal ends `run` as it always did, each time:
/// the handler takes nothing for itself and ignores nothing afterwards.
#[test]
fn a_signal_outside_an_attempt_ends_the_process_by_itself() {
    let f = Fixture::new();
    let here = f.dir.path().join("asked");
    // `run` asks spec-spine before any intent; this one never answers.
    statecraft_adapter::fixture::install_script(
        &f.bin().join("spec-spine"),
        format!(
            "#!/bin/sh\necho $$ > '{0}.partial' && /bin/mv '{0}.partial' '{0}'\nexec /bin/sleep 60\n",
            here.display()
        ),
        0o755,
    )
    .unwrap();
    for round in 0..15 {
        for (signal, number) in [("HUP", 1), ("INT", 2), ("TERM", 15)] {
            let _ = std::fs::remove_file(&here);
            let mut run = command(&f, "").spawn().unwrap();
            let own = run.id();
            let started = Instant::now();
            while !here.exists() {
                assert!(started.elapsed() < Duration::from_secs(60), "never asked");
                std::thread::sleep(Duration::from_millis(5));
            }
            send(own, signal);
            let sent = Instant::now();
            let status = loop {
                if let Some(status) = run.try_wait().unwrap() {
                    break Some(status);
                }
                if sent.elapsed() > Duration::from_secs(10) {
                    break None;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            interrupt::end_group(own);
            let status = status.unwrap_or_else(|| panic!("SIG{signal} was lost, round {round}"));
            assert_eq!(status.signal(), Some(number), "SIG{signal}, round {round}");
        }
    }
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
    assert_ended(&f, &out, group, &["TERM"]);
}
