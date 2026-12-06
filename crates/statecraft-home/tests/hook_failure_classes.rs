//! Spec 099 V-1: every hook event the product delivers or reads is classed,
//! and a gate refuses its call on each of the four failures.
//!
//! The gate is the shipped [`GATE_SCRIPT`] and the shipped harness hook, run
//! as programs. No provider is spawned.

use statecraft_adapter::hook_class::{
    BLOCKING_EXIT, HookClass, Source, TABLE, class_of, named, registered_command,
};
use statecraft_home::harness::{ADOPTED_HOOKS, shipped};
use statecraft_home::launch::{GATE_SCRIPT, files};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

// ---------------------------------------------------------------------------
// R-1: one closed table.
// ---------------------------------------------------------------------------

/// Spec 099 R-1, V-1: the table names every hook event the harness delivers
/// and the attempt registers, with its class; the harness's enforcing hook is
/// the gate and the others are not; an unnamed event is a gate.
#[test]
fn the_table_names_every_delivered_hook_event_and_its_class() {
    for hook in ADOPTED_HOOKS {
        assert!(
            named(Source::Harness, hook.event),
            "{} is unclassed",
            hook.event
        );
        assert_eq!(
            hook.class() == HookClass::Gate,
            hook.enforcing,
            "{} is enforcing={} and classed {}",
            hook.event,
            hook.enforcing,
            hook.class().word()
        );
    }
    // The registration file the harness ships names the same events.
    let events = shipped()
        .into_iter()
        .find(|f| f.rel_path == "hooks/events.json")
        .map(|f| f.contents)
        .unwrap_or_else(|| include_str!("../harness/hooks/events.json").to_string());
    let events: serde_json::Value = serde_json::from_str(&events).unwrap();
    for event in events.as_object().unwrap().keys() {
        assert!(named(Source::Harness, event), "{event} is unclassed");
    }
    // The attempt registers the startup hook and the admission gate, and reads
    // the startup hook's responses back: both are gates.
    for event in ["SessionStart", "PreToolUse"] {
        assert!(named(Source::Attempt, event));
        assert_eq!(class_of(Source::Attempt, event), HookClass::Gate);
    }
    // Stop is advisory, as spec 008 section 3.23 settled it.
    assert_eq!(class_of(Source::Harness, "Stop"), HookClass::Advisory);
    // Closed default.
    for unnamed in [
        "UserPromptSubmit",
        "SubagentStop",
        "Notification",
        "PreCompact",
    ] {
        assert_eq!(class_of(Source::Harness, unnamed), HookClass::Gate);
        assert_eq!(class_of(Source::Attempt, unnamed), HookClass::Gate);
    }
    assert_eq!(TABLE.len(), ADOPTED_HOOKS.len() + 2);
}

// ---------------------------------------------------------------------------
// R-2: a gate refuses on each of the four failures.
// ---------------------------------------------------------------------------

/// An attempt's exchange directory holding the gate, its log and, unless
/// `decision` is `None`, a decision.
struct Exchange {
    dir: tempfile::TempDir,
}

impl Exchange {
    fn new(decision: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        statecraft_adapter::fixture::install_script(
            &dir.path().join(files::GATE),
            GATE_SCRIPT,
            0o755,
        )
        .unwrap();
        std::fs::write(dir.path().join(files::GATE_LOG), "").unwrap();
        if let Some(decision) = decision {
            std::fs::write(
                dir.path().join(files::ADMISSION),
                format!("{{\"decision\":\"{decision}\"}}\n"),
            )
            .unwrap();
        }
        Self { dir }
    }

    fn gate(&self) -> PathBuf {
        self.dir.path().join(files::GATE)
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join(files::GATE_LOG)).unwrap()
    }

    /// The command the launcher registers, run as the provider's shell runs
    /// it, with `payload` on stdin and `path` as its PATH.
    fn consult_with(&self, command: &str, payload: &str, path: &str) -> Output {
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .env_clear()
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn command(&self, wait_tenths: u32) -> String {
        registered_command(
            class_of(Source::Attempt, "PreToolUse"),
            &format!("'{}' {wait_tenths}", self.gate().display()),
        )
    }

    fn consult(&self, payload: &str) -> Output {
        self.consult_with(&self.command(20), payload, SYSTEM_PATH)
    }
}

fn call(id: &str) -> String {
    serde_json::json!({
        "session_id": "s-1",
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "touch x" },
        "tool_use_id": id,
    })
    .to_string()
}

/// The admitted path the failures are measured against: the call runs, and
/// its answer is logged with its identity.
#[test]
fn an_admitted_call_runs_and_its_answer_names_the_call() {
    let x = Exchange::new(Some("admitted"));
    let out = x.consult(&call("toolu_1"));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        x.log().lines().any(|l| l == "call toolu_1 admitted"),
        "{}",
        x.log()
    );
}

/// Failure 1: a non-zero exit the gate did not write as its answer. The
/// registered command turns it into the blocking code.
#[test]
fn a_gate_that_exits_non_zero_without_answering_refuses() {
    let x = Exchange::new(Some("admitted"));
    let broken = x.dir.path().join("broken-gate");
    statecraft_adapter::fixture::install_script(&broken, "#!/bin/sh\nexit 1\n", 0o755).unwrap();
    let command = registered_command(HookClass::Gate, &format!("'{}'", broken.display()));
    let out = x.consult_with(&command, &call("toolu_1"), SYSTEM_PATH);
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
}

/// Failure 2: a timeout. The gate's own wait ends before the provider's and
/// refuses; a gate the provider ends with a signal leaves with the blocking
/// code and logs no answer, because it gave none.
#[test]
fn a_gate_that_times_out_refuses_and_one_ended_by_a_signal_answers_nothing() {
    let x = Exchange::new(None);
    let out = x.consult_with(&x.command(2), &call("toolu_1"), SYSTEM_PATH);
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
    assert!(x.log().contains("withheld: no decision"), "{}", x.log());
    assert!(x.log().contains("call toolu_1 refused"), "{}", x.log());

    let x = Exchange::new(None);
    let mut child = Command::new("/bin/sh")
        .arg(x.gate())
        .arg("600")
        .env_clear()
        .env("PATH", SYSTEM_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(call("toolu_2").as_bytes())
        .unwrap();
    // Wait until it is waiting for the decision: its input has been read.
    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(500));
    let pid = child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    let out = child.wait_with_output().unwrap();
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
    assert!(
        x.log().contains("withheld: ended by a signal"),
        "{}",
        x.log()
    );
    assert!(
        !x.log().lines().any(|l| l.starts_with("call ")),
        "an end by a signal is not an answer: {}",
        x.log()
    );
}

/// Failure 3: an input or a decision the gate cannot read or parse.
#[test]
fn a_gate_with_an_unreadable_input_or_decision_refuses() {
    for payload in ["", "not json", "[1,2]"] {
        let x = Exchange::new(Some("admitted"));
        let out = x.consult(payload);
        assert_eq!(
            out.status.code(),
            Some(BLOCKING_EXIT),
            "{payload:?}: {}",
            text(&out)
        );
        assert!(x.log().contains("withheld: the call is not a JSON object"));
    }

    // A decision that is not a decision.
    let x = Exchange::new(None);
    std::fs::write(x.dir.path().join(files::ADMISSION), "{garbage").unwrap();
    let out = x.consult(&call("toolu_1"));
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
    assert!(x.log().contains("call toolu_1 refused"), "{}", x.log());

    // A decision that is not a readable file.
    let x = Exchange::new(None);
    std::fs::create_dir(x.dir.path().join(files::ADMISSION)).unwrap();
    let out = x.consult(&call("toolu_1"));
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
}

/// Failure 4: a program the gate needs is absent, the gate's own program
/// included.
#[test]
fn a_gate_missing_a_program_it_needs_refuses() {
    // No `grep`: the decision cannot be read.
    let x = Exchange::new(Some("admitted"));
    let bin = tempfile::tempdir().unwrap();
    for tool in [
        "cat", "dirname", "sleep", "sed", "wc", "tr", "date", "basename",
    ] {
        let found = ["/usr/bin", "/bin"]
            .iter()
            .map(|d| Path::new(d).join(tool))
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("no {tool} on the system path"));
        std::os::unix::fs::symlink(found, bin.path().join(tool)).unwrap();
    }
    let out = x.consult_with(
        &x.command(20),
        &call("toolu_1"),
        &bin.path().display().to_string(),
    );
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));

    // No gate at all: the provider's shell cannot start it.
    let x = Exchange::new(Some("admitted"));
    std::fs::remove_file(x.gate()).unwrap();
    let out = x.consult(&call("toolu_1"));
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT), "{}", text(&out));
}

/// The harness's push and pull-request gate is a gate too: it refuses a push
/// in a Statecraft project when `jq` is absent, and a pull request when
/// `spec-spine` is absent, instead of skipping the check.
#[test]
fn the_harness_gate_refuses_when_a_program_it_needs_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join(".statecraft")).unwrap();
    std::fs::write(repo.join(".statecraft/environment.json"), "{}").unwrap();
    assert!(
        Command::new("git")
            .args(["init", "--quiet", "--initial-branch=main"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success()
    );
    let hook = dir.path().join("statecraft-pre-bash.sh");
    let body = shipped()
        .into_iter()
        .find(|f| f.rel_path == "hooks/statecraft-pre-bash.sh")
        .unwrap()
        .contents;
    statecraft_adapter::fixture::install_script(&hook, &body, 0o755).unwrap();
    let run = |command: &str, path: &str, cwd: &Path| {
        let mut child = Command::new("/bin/sh")
            .arg(&hook)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", path)
            .env("HOME", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = serde_json::json!({
            "tool_input": { "command": command },
            "cwd": repo.display().to_string(),
        });
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    for d in ["/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
        assert!(!Path::new(d).join("spec-spine").exists(), "{d} holds one");
    }

    // No jq: the session's repository is a Statecraft project.
    let bin = dir.path().join("no-jq");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in ["cat", "git"] {
        let found = ["/usr/bin", "/bin"]
            .iter()
            .map(|d| Path::new(d).join(tool))
            .find(|p| p.exists())
            .unwrap();
        std::os::unix::fs::symlink(found, bin.join(tool)).unwrap();
    }
    let path = bin.display().to_string();
    let out = run("git push origin feature", &path, &repo);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("jq is missing"), "{}", text(&out));
    // A call that names no gated verb is not one this gate stands in front of.
    let out = run("ls", &path, &repo);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    // Outside a Statecraft project the hook stays inert.
    let out = run("git push origin feature", &path, dir.path());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));

    // No spec-spine: the pull-request gate's checks cannot run.
    let out = run("gh pr create --title x", SYSTEM_PATH, &repo);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("spec-spine is absent"),
        "{}",
        text(&out)
    );
}

/// A `tool_use_id` named inside a string, or more than once, is not the
/// call's identity: the gate logs `-`, and the call stays unanswered.
#[test]
fn an_identity_the_gate_cannot_attribute_is_logged_as_none() {
    let x = Exchange::new(Some("admitted"));
    let spoof = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": { "command": "echo '\"tool_use_id\":\"toolu_other\"'" },
    })
    .to_string();
    let out = x.consult(&spoof);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(x.log().contains("call - admitted"), "{}", x.log());

    let x = Exchange::new(Some("admitted"));
    let twice = serde_json::json!({
        "tool_name": "mcp",
        "tool_input": { "tool_use_id": "toolu_other" },
        "tool_use_id": "toolu_1",
    })
    .to_string();
    let out = x.consult(&twice);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(x.log().contains("call - admitted"), "{}", x.log());
}
