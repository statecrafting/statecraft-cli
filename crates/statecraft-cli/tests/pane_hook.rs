//! Spec 194 section 3.5 through the binary as a tool starts it: it prints a
//! person's decision, and in every other case nothing.

#![cfg(unix)]

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::questions::{Decision, LIMIT, Question, Questions};
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PANE: &str = "01234567-89ab-4def-8123-456789abcdef";

fn document(tool: &str) -> String {
    event("PermissionRequest", tool)
}

fn event(name: &str, tool: &str) -> String {
    json!({
        "hook_event_name": name,
        "tool_name": tool,
        "tool_input": { "command": "true" },
    })
    .to_string()
}

/// The hook, given `document` as a tool gives it.
fn hook(home: &Path, args: [&str; 2], document: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .arg("__pane_hook")
        .args(args)
        .env_clear()
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // One that asks nothing may end before it reads all.
    let _ = stdin.write_all(document.as_bytes());
    child
}

/// What it printed. It always exits 0 and never writes an error.
fn said(child: Child) -> String {
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(out.stderr, b"");
    String::from_utf8(out.stdout).unwrap()
}

fn serve(home: &Path) -> Questions {
    let dir = HostDir::new(home.join(".statecraft-host"));
    dir.ensure().unwrap();
    Questions::serve(&dir, LIMIT, Box::new(|| Some("q-1".into()))).unwrap()
}

fn asked(questions: &Questions) -> Question {
    let began = Instant::now();
    loop {
        if let Some(question) = questions.open().pop() {
            return question;
        }
        assert!(began.elapsed() < Duration::from_secs(60), "nothing asked");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn it_prints_the_decision_for_its_own_question() {
    let home = tempfile::tempdir().unwrap();
    let questions = serve(home.path());
    for (decision, behavior) in [(Decision::Allow, "allow"), (Decision::Deny, "deny")] {
        let child = hook(home.path(), ["claude", PANE], &document("Bash"));
        let question = asked(&questions);
        assert_eq!((&*question.ask.pane, &*question.ask.tool), (PANE, "Bash"));
        let seen = Some(("Bash", &*question.ask.input));
        assert_eq!(questions.decide(PANE, "q-1", decision, seen), Ok(()));
        let printed: Value = serde_json::from_str(&said(child)).unwrap();
        let printed = &printed["hookSpecificOutput"]["decision"]["behavior"];
        assert_eq!(printed, behavior);
    }
}

#[test]
fn it_prints_nothing_when_nobody_decided() {
    let home = tempfile::tempdir().unwrap();
    let bash = document("Bash");
    assert_eq!(
        said(hook(home.path(), ["claude", PANE], &bash)),
        "",
        "no worker"
    );

    let questions = serve(home.path());
    for (args, document) in [
        (["other", PANE], bash.as_str()),
        (["claude", "sc-w-1"], &bash),
        (["claude", PANE], &document("AskUserQuestion")),
        (["claude", PANE], "{"),
        (["claude", PANE], ""),
    ] {
        assert_eq!(said(hook(home.path(), args, document)), "", "{args:?}");
    }
    assert_eq!(questions.open(), []);

    let child = hook(home.path(), ["claude", PANE], &bash);
    asked(&questions);
    drop(questions);
    assert_eq!(said(child), "", "the worker stopped");
}

#[test]
fn a_hook_the_tool_ends_withdraws_its_question() {
    let home = tempfile::tempdir().unwrap();
    let questions = serve(home.path());
    let mut child = hook(home.path(), ["claude", PANE], &document("Bash"));
    asked(&questions);
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(questions.open(), []);
}

/// Spec 200 sections 3.1 and 3.2: each signal prints nothing and withdraws.
#[test]
fn signal_hooks_print_nothing_and_withdraw_the_question() {
    let home = tempfile::tempdir().unwrap();
    let claude = |document: &str| hook(home.path(), ["claude", PANE], document);
    let signals = [
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "UserPromptSubmit",
    ];
    for name in signals {
        assert_eq!(said(claude(&event(name, "Bash"))), "", "no worker");
    }
    let questions = serve(home.path());
    for name in signals {
        let asking = claude(&document("Bash"));
        asked(&questions);
        assert_eq!(said(claude(&event(name, "Bash"))), "", "{name}");
        assert_eq!(said(asking), "", "{name}");
        assert_eq!(questions.open(), []);
    }
}
