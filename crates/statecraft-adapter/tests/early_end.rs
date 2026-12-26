//! Spec 147 section 3.1: what a supervised child that ends before its first
//! event leaves behind, and what any other child does not.
#![cfg(unix)]

use statecraft_adapter::capability::Requested;
use statecraft_adapter::early_end::{ERROR_TAIL_LIMIT, Exit};
use statecraft_adapter::environment::{Blueprint, CheckSuiteCommands, construct};
use statecraft_adapter::protocol::{AttemptIdentity, Request, StreamError};
use statecraft_adapter::supervisor::{Supervised, supervise};
use statecraft_run::attempt::Outcome;
use std::path::Path;

/// Supervise `script` for at most `deadline_seconds`.
fn run(script: &str, deadline_seconds: u64) -> Supervised {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("adapter.sh"), script).unwrap();
    let request = Request {
        context: None,
        documentation: None,
        workspace: dir.path().to_path_buf(),
        base_commit: "0".repeat(40),
        prompt: b"fixture prompt".to_vec(),
        capabilities: Requested::none(),
        deadline_seconds,
        restricted_to_reading: false,
        attempt: AttemptIdentity {
            run_id: "early-end-fixture".into(),
            number: 1,
        },
    };
    let environment = construct(
        &Blueprint::empty().allowing("PATH", "/usr/bin:/bin"),
        &CheckSuiteCommands(vec![]),
    );
    supervise(
        Path::new("/bin/sh"),
        &["adapter.sh"],
        &request,
        &environment,
    )
    .unwrap()
}

#[test]
fn an_early_end_keeps_the_exit_and_the_error_output() {
    let run = run("echo 'cannot start' >&2; exit 71", 60);
    let early = run.early_end.expect("no event was read");
    assert_eq!(early.exit, Exit::Code(71));
    assert_eq!(early.stderr.bytes(), 13);
    assert_eq!(early.stderr.kept(), b"cannot start\n");
    assert_eq!(run.outcome, Outcome::Interrupted);
    assert_eq!(run.stream_error, Some(StreamError::NoResult { events: 0 }));
}

#[test]
fn an_early_end_keeps_the_signal_and_no_output_where_there_was_none() {
    let early = run("kill -9 $$", 60).early_end.unwrap();
    assert_eq!(early.exit, Exit::Signal(9));
    assert_eq!(early.stderr.bytes(), 0);
    assert!(early.stderr.kept().is_empty());
}

/// More than a pipe holds: the child is never blocked on its error stream.
#[test]
fn an_early_end_keeps_only_the_last_bytes_of_a_long_stream() {
    let early = run(
        "head -c 300000 /dev/zero | tr '\\0' a >&2; printf end >&2; exit 3",
        60,
    )
    .early_end
    .unwrap();
    assert_eq!(early.exit, Exit::Code(3));
    assert_eq!(early.stderr.bytes(), 300_003);
    let kept = early.stderr.kept();
    assert_eq!(kept.len(), ERROR_TAIL_LIMIT);
    assert!(kept.ends_with(b"aend"));
}

#[test]
fn a_child_with_one_event_has_no_early_end() {
    let run = run(
        "echo 'secret' >&2\n\
         echo '{\"event\":\"init\",\"applied\":[],\"adapterVersion\":\"1.0\",\"providerVersion\":\"fixture\"}'\n\
         exit 71",
        60,
    );
    assert_eq!(run.events.len(), 1, "{:?}", run.stream_error);
    assert_eq!(run.early_end, None);
}

/// The deadline ended it, so nothing says how it would have ended.
#[test]
fn a_child_the_deadline_stopped_has_no_early_end() {
    let run = run("echo waiting >&2; sleep 300", 1);
    assert!(run.timed_out);
    assert_eq!(run.early_end, None);
}
