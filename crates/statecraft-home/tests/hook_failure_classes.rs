//! Spec 099 V-1: every hook event the product delivers or reads is classed,
//! a gate refuses its call on each of the four failures, an observation's
//! failure lets the call run and is recorded as lost, and a governed call the
//! gate never answered refuses the attempt as gate-bypassed.
//!
//! The gate is the shipped [`GATE_SCRIPT`] and the shipped harness hook, run
//! as programs; the stream is a recorded one. No provider is spawned.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_adapter::hook_class::{
    BLOCKING_EXIT, HookClass, Source, TABLE, class_of, named, registered_command,
};
use statecraft_home::harness::{ADOPTED_HOOKS, shipped};
use statecraft_home::hook_failure::{
    GATE_BYPASSED, Governance, OBSERVATION_LOST, Observed, StreamCalls, compare,
    count_observations, judge, observe, record_bypassed, record_observation_lost,
};
use statecraft_home::launch::{GATE_SCRIPT, files};
use statecraft_run::record::{Chain, Kind};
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
        // Its supervisor is this test, for as long as it runs.
        std::mem::forget(statecraft_home::sign::Sign::keep(dir.path()).unwrap());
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
        // A gate that cannot start, or ends before reading, closes its input
        // early; the provider's write then fails with a broken pipe, which is
        // not the test's failure. What the command answers is.
        match child.stdin.take().unwrap().write_all(payload.as_bytes()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
            Err(e) => panic!("writing the call to the gate: {e}"),
        }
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
        hermetic_git::command()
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

// ---------------------------------------------------------------------------
// R-2: an observation's failure lets the call run and is recorded as lost.
// ---------------------------------------------------------------------------

#[test]
fn a_failed_observation_lets_the_call_run_and_is_recorded_as_lost() {
    let dir = tempfile::tempdir().unwrap();
    let observed = dir.path().join("observed.log");
    // An observation hook whose only effect is a log line, made to fail
    // before writing it, with the code that would block a call.
    let hook = dir.path().join("observe.sh");
    statecraft_adapter::fixture::install_script(
        &hook,
        format!(
            "#!/bin/sh\nexit 2\nprintf 'seen\\n' >> '{}'\n",
            observed.display()
        ),
        0o755,
    )
    .unwrap();
    let command = registered_command(HookClass::Observation, &format!("'{}'", hook.display()));
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(&command)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "the call is let run");

    let lost = match observe(&observed, 4096) {
        Observed::Lost(why) => why,
        Observed::Made(bytes) => panic!("a lost observation read as made: {bytes:?}"),
    };
    assert!(lost.contains("absent"), "{lost}");

    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
    record_observation_lost(&mut chain, "run-1", 1, "PostToolUse", &lost, "t").unwrap();
    let entries = chain.entries();
    let entry = entries
        .iter()
        .find(|e| e.subject == OBSERVATION_LOST)
        .expect("an observation-lost record");
    assert_eq!(entry.kind, Kind::Evidence);
    assert_eq!(entry.detail["event"], "PostToolUse");
    assert_eq!(entry.detail["why"], lost.as_str());
    // A lost observation is reported beside the made ones, never as one.
    let counted = count_observations(&chain, "run-1", 1, 0);
    assert_eq!((counted.made, counted.lost), (0, 1));

    // An observation that was made reads as made.
    std::fs::write(&observed, "seen\n").unwrap();
    assert_eq!(observe(&observed, 4096), Observed::Made(b"seen\n".to_vec()));
}

// ---------------------------------------------------------------------------
// R-4: a governed call with no verdict refuses the attempt.
// ---------------------------------------------------------------------------

/// A recorded stream holding a governed call, matched against a gate log with
/// no line for it, ends the attempt refused under `gate-bypassed`, with the
/// call named in evidence; the same stream with the call answered does not,
/// whatever the answer was.
#[test]
fn a_governed_call_with_no_gate_verdict_refuses_the_attempt_as_gate_bypassed() {
    let recorded = include_str!(
        "../../statecraft-adapter-claude-code/testdata/stream/captures/2.1.318/denied.jsonl"
    );
    let events = statecraft_adapter_claude_code::stream::read_jsonl(recorded).unwrap();
    let calls = statecraft_adapter_claude_code::execution::tool_calls(&events).unwrap();
    assert!(!calls.is_empty(), "the recorded stream holds a call");
    let classes = statecraft_adapter_claude_code::capabilities::tool_classes();
    let governance = Governance {
        classes: Some(&classes),
        asking: false,
        pre_hook: &[],
    };
    let governed: Vec<_> = calls
        .iter()
        .filter(|c| governance.governs(&c.tool))
        .collect();
    assert!(!governed.is_empty(), "{calls:?}");

    // The gate log holds consultations, but no verdict for the call.
    let log: Vec<String> = vec!["admitted".into(), "call - admitted".into()];
    let bypassed = compare(&calls, governance, &log, false).expect("bypassed");
    assert_eq!(bypassed.calls.len(), governed.len());
    assert!(bypassed.reason().starts_with(GATE_BYPASSED));
    assert!(bypassed.reason().contains(&governed[0].id));

    let mut accounting = statecraft_run::refusal::Accounting::default();
    accounting.observe(statecraft_run::refusal::RefusalEvent {
        guard: GATE_BYPASSED.to_string(),
        detail: bypassed.reason(),
    });
    assert_eq!(
        statecraft_run::refusal::decide(statecraft_run::attempt::Outcome::Completed, &accounting),
        statecraft_run::attempt::Outcome::Refused
    );

    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
    record_bypassed(&mut chain, "run-1", 1, &bypassed, "t").unwrap();
    let entries = chain.entries();
    let named: Vec<_> = entries
        .iter()
        .filter(|e| e.kind == Kind::Evidence && e.subject == GATE_BYPASSED)
        .collect();
    assert_eq!(named.len(), governed.len());
    assert_eq!(named[0].detail["callId"], governed[0].id.as_str());
    assert_eq!(named[0].detail["tool"], governed[0].tool.as_str());

    // Answered, either way: never gate-bypassed.
    for word in ["admitted", "refused"] {
        let log: Vec<String> = governed
            .iter()
            .map(|c| format!("call {} {word}", c.id))
            .collect();
        assert_eq!(compare(&calls, governance, &log, false), None, "{word}");
    }

    // The gate the launcher writes logs the identity the provider gave it,
    // which is what the comparison reads.
    let x = Exchange::new(Some("refused"));
    let out = x.consult(&call(&governed[0].id));
    assert_eq!(out.status.code(), Some(BLOCKING_EXIT));
    let lines: Vec<String> = x.log().lines().map(str::to_string).collect();
    let only: Vec<_> = calls
        .iter()
        .filter(|c| c.id == governed[0].id)
        .cloned()
        .collect();
    assert_eq!(compare(&only, governance, &lines, false), None, "{lines:?}");
}

/// Spec 099 section 5, 2026-12-06: each `gate-bypassed` record carries
/// what the stream shows about its call (whether a result exists, its error
/// flag and kind, the provider's error line redacted, a subagent's mark, and
/// whether the tool was offered), and the refusal says the calls have no
/// verdict rather than that they ran. What the record carries exempts
/// nothing: the comparison refuses the same calls with or without it.
#[test]
fn a_gate_bypassed_record_carries_what_the_stream_shows_about_its_call() {
    use serde_json::json;
    let lines = [
        json!({"type": "system", "subtype": "init", "claude_code_version": "2.1.337",
            "tools": ["Bash", "Read"]}),
        json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [
            {"type": "tool_use", "id": "t1", "name": "bash_placeholder", "input": {}},
            {"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": "sleep 30"}}]}}),
        json!({"type": "assistant", "parent_tool_use_id": "t0", "message": {"content": [
            {"type": "tool_use", "id": "t3", "name": "Bash", "input": {"command": "true"}}]}}),
        json!({"type": "user", "tool_use_result": "Error: No such tool available: bash_placeholder",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "is_error": true,
            "content": "<tool_use_error>Error: No such tool available: bash_placeholder</tool_use_error>"}]}}),
        json!({"type": "user", "tool_use_result": {"stdout": ""},
            "tool_result_meta": [{"id": "t3", "permission_decision": {"decision": "accept"}}],
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t3", "is_error": false,
            "content": "/Users/someone/.ssh/id_rsa contents"}]}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let events = statecraft_adapter_claude_code::stream::read_jsonl(&text).unwrap();
    let calls = statecraft_adapter_claude_code::execution::tool_calls(&events).unwrap();
    let classes = statecraft_adapter_claude_code::capabilities::tool_classes();
    let governance = Governance {
        classes: Some(&classes),
        asking: false,
        pre_hook: &[],
    };
    let bypassed = compare(&calls, governance, &[], false).expect("bypassed");
    // Every governed call is refused, whatever the stream shows about it.
    let bare: Vec<_> = calls
        .iter()
        .cloned()
        .map(|mut c| {
            c.seen = None;
            c
        })
        .collect();
    let without = compare(&bare, governance, &[], false).unwrap();
    let ids = |b: &statecraft_home::hook_failure::Bypassed| -> Vec<String> {
        b.calls.iter().map(|c| c.id.clone()).collect()
    };
    assert_eq!(ids(&bypassed), ["t1", "t2", "t3"]);
    assert_eq!(ids(&bypassed), ids(&without));
    let why = bypassed.reason();
    assert!(why.contains("have no gate verdict"), "{why}");
    assert!(!why.contains("ran without"), "{why}");

    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
    record_bypassed(&mut chain, "run-1", 1, &bypassed, "t").unwrap();
    record_bypassed(&mut chain, "run-2", 1, &without, "t").unwrap();
    let detail = |run: &str, id: &str| {
        chain
            .entries()
            .iter()
            .find(|e| e.subject == GATE_BYPASSED && e.run_id == run && e.detail["callId"] == id)
            .unwrap()
            .detail
            .clone()
    };

    // Not offered, answered by the provider's own wrapper before any tool ran.
    let d = detail("run-1", "t1");
    assert_eq!(d["tool"], "bash_placeholder");
    assert_eq!(d["offered"], false);
    assert_eq!(d["subagent"], false);
    assert_eq!(d["result"]["isError"], true);
    assert_eq!(d["result"]["kind"], "provider-error");
    assert_eq!(d["result"]["errorClass"], "unknown-tool");
    assert_eq!(
        d["result"]["errorLine"],
        "Error: No such tool available: bash_placeholder"
    );
    assert_eq!(d["result"]["detail"], "text");
    assert_eq!(d["result"]["permissionDecision"], false);

    // Offered, and no result in the stream at all.
    let d = detail("run-1", "t2");
    assert_eq!(
        (d["offered"].clone(), d["result"].clone()),
        (json!(true), json!("none"))
    );

    // A subagent's call that ran: its output is never carried.
    let d = detail("run-1", "t3");
    assert_eq!(d["subagent"], true);
    assert_eq!(d["result"]["kind"], "output");
    assert_eq!(d["result"]["permissionDecision"], true);
    assert!(d["result"].get("errorLine").is_none(), "{d}");
    assert!(!d.to_string().contains("someone"), "{d}");

    // An adapter that read nothing about its calls says so.
    let d = detail("run-2", "t1");
    for member in ["result", "subagent", "offered"] {
        assert_eq!(d[member], "not-recorded", "{member}");
    }
}

/// A gated attempt whose stream's tool calls could not be read cannot show
/// that any governed call had a verdict, so it is refused under
/// `gate-bypassed` with evidence saying why, even beside a gate log that
/// answered something: an unread stream is never a comparison that passed.
#[test]
fn a_stream_whose_calls_could_not_be_read_refuses_the_attempt() {
    let log: Vec<String> = vec!["admitted".into(), "call toolu_1 admitted".into()];
    let bypassed = judge(
        StreamCalls::Unreadable("a tool use carried no id"),
        &log,
        false,
    )
    .expect("an unread stream is not a pass");
    assert!(bypassed.calls.is_empty());
    let why = bypassed.reason();
    assert!(why.starts_with(GATE_BYPASSED), "{why}");
    assert!(why.contains("a tool use carried no id"), "{why}");

    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
    record_bypassed(&mut chain, "run-1", 1, &bypassed, "t").unwrap();
    let named: Vec<_> = chain
        .entries()
        .iter()
        .filter(|e| e.kind == Kind::Evidence && e.subject == GATE_BYPASSED)
        .cloned()
        .collect();
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].detail["unreadable"], "a tool use carried no id");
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
