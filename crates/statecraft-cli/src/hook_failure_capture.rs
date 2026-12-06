//! `provider capture <out-dir> --hook-failure` (spec 099 section 3.3,
//! measured under spec 052 section 3.5's capture rules).
//!
//! **This spends provider usage**, three sessions, and runs only when an
//! operator invokes it. It measures what the installed provider does with a
//! `PreToolUse` gate hook that fails without answering, in the three ways
//! section 3.3 names, one session each:
//!
//! 1. `non-blocking-exit`: the hook logs `started` and exits 1, a non-zero
//!    code other than the blocking one;
//! 2. `timeout`: the hook logs `started` and sleeps far past the registered
//!    hook timeout of [`TIMEOUT_SECONDS`], so the provider ends it;
//! 3. `not-started`: the registered command names a program that does not
//!    exist, so it cannot be started at all.
//!
//! Each session is given that one hook on `Bash` and one prompt asking for
//! exactly one Bash call, an `echo` of a fresh nonce, which the settings
//! allow. The answer is `proceeds` when a successful tool result carrying the
//! nonce arrives, and `blocks` when the session ends without one. A hook that
//! could start must have logged `started`, or the case is not measured; the
//! third case cannot log, and its answer rests on the stream alone.
//!
//! The result is [`RESULT`] in `<out-dir>`, beside each case's redacted
//! stream `<case>.jsonl` and, for the first two, its hook log
//! `<case>.hook.log`; nothing else is written there.

use crate::exit::Exit;
use crate::hook_hold::{StreamSeen, executable, nonce, prompt, quoted, supervised};
use crate::render::{Answer, ErrorKind};
use serde_json::{Value, json};
use statecraft_adapter_claude_code::capture::{SCRATCH_FILES, platform, redact};
use statecraft_adapter_claude_code::spawn::BASE_ARGS;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The result document.
pub const RESULT: &str = "hook-failure.json";
/// The hook timeout the timeout case registers, in seconds.
pub const TIMEOUT_SECONDS: u64 = 5;
/// How long the timeout case's hook sleeps: far past [`TIMEOUT_SECONDS`].
pub const TIMEOUT_SLEEP_SECONDS: u64 = 120;
/// How long one session may run before it is killed.
pub const SESSION_DEADLINE: Duration = Duration::from_secs(300);

/// One of section 3.3's three failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// Exits non-zero with a code other than the blocking one.
    NonBlockingExit,
    /// Ended by the provider at its hook timeout.
    Timeout,
    /// Its program cannot be started.
    NotStarted,
}

impl Case {
    /// The three, in section 3.3's order.
    pub const ALL: [Case; 3] = [Case::NonBlockingExit, Case::Timeout, Case::NotStarted];

    /// The case's name, and its files' stem.
    pub fn name(self) -> &'static str {
        match self {
            Case::NonBlockingExit => "non-blocking-exit",
            Case::Timeout => "timeout",
            Case::NotStarted => "not-started",
        }
    }

    /// The declaration's member it answers.
    pub fn member(self) -> &'static str {
        match self {
            Case::NonBlockingExit => "nonBlockingExit",
            Case::Timeout => "timeout",
            Case::NotStarted => "notStarted",
        }
    }

    /// The hook script, logging to `log`, or `None` for the case whose
    /// program must not exist.
    pub fn script(self, log: &Path) -> Option<String> {
        let log = quoted(log);
        match self {
            Case::NonBlockingExit => Some(format!(
                "#!/bin/sh\n# statecraft provider capture --hook-failure: exit 1.\n\
                 echo \"started $(date +%s)\" >> {log}\nexit 1\n"
            )),
            // `exec`, so the provider ending the hook ends the sleep too and
            // nothing writes to the log after the session.
            Case::Timeout => Some(format!(
                "#!/bin/sh\n# statecraft provider capture --hook-failure: outlast the timeout.\n\
                 echo \"started $(date +%s)\" >> {log}\nexec sleep {TIMEOUT_SLEEP_SECONDS}\n"
            )),
            Case::NotStarted => None,
        }
    }

    /// The registered timeout, in seconds.
    pub fn timeout(self) -> u64 {
        match self {
            Case::Timeout => TIMEOUT_SECONDS,
            Case::NonBlockingExit | Case::NotStarted => 60,
        }
    }
}

/// The settings document: the one `PreToolUse` hook on `Bash`, and the
/// `echo` allowed.
pub fn settings(command: &str, timeout: u64) -> Value {
    json!({
        "permissions": { "allow": ["Bash(echo:*)"] },
        "hooks": { "PreToolUse": [{
            "matcher": "Bash",
            "hooks": [{ "type": "command", "command": command, "timeout": timeout }],
        }]},
    })
}

/// One case's answer: `blocks`, `proceeds`, or why it was not measured.
pub fn judge(
    case: Case,
    hook_started: bool,
    seen: &StreamSeen,
    killed: bool,
) -> Result<&'static str, &'static str> {
    if case != Case::NotStarted && !hook_started {
        return Err("hook-not-called");
    }
    if seen.tool_result_at.is_some() {
        return Ok("proceeds");
    }
    if killed {
        return Err("capture-deadline");
    }
    if seen.result_at.is_none() {
        return Err("no-terminal-event");
    }
    Ok("blocks")
}

/// A scratch git work tree holding the scenario files.
pub(crate) fn scratch_tree() -> Result<tempfile::TempDir, String> {
    let tree = tempfile::Builder::new()
        .prefix("statecraft-capture-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    for (name, body) in SCRATCH_FILES {
        std::fs::write(tree.path().join(name), body).map_err(|e| e.to_string())?;
    }
    let init = Command::new("git")
        .args(["init", "-q"])
        .current_dir(tree.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("git init could not run: {e}"))?;
    if !init.success() {
        return Err("git init failed in the scratch work tree".into());
    }
    Ok(tree)
}

/// One case's session. Returns its record.
fn one(case: Case, out: &Path, program: &Path, captured: &str) -> Result<Value, String> {
    let tree = scratch_tree()?;
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let log = out.join(format!("{}.hook.log", case.name()));
    let hook = scratch.path().join("failing-hook.sh");
    // The third case's program is named and never written: it does not exist.
    if let Some(body) = case.script(&log) {
        std::fs::write(&hook, body)
            .and_then(|()| executable(&hook))
            .map_err(|e| format!("the hook could not be written: {e}"))?;
    }
    let settings_file = scratch.path().join("settings.json");
    std::fs::write(
        &settings_file,
        settings(&quoted(&hook), case.timeout()).to_string(),
    )
    .map_err(|e| format!("the settings could not be written: {e}"))?;
    let nonce = nonce().ok_or("no nonce could be drawn for the call")?;
    let mut args: Vec<String> = BASE_ARGS.iter().map(|a| (*a).to_string()).collect();
    args.extend(["--settings".into(), settings_file.display().to_string()]);
    let mut command = Command::new(program);
    command.args(&args).current_dir(tree.path());
    let (lines, killed) = supervised(&mut command, prompt(&nonce).into_bytes(), SESSION_DEADLINE)?;
    let started = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with("started "));
    let seen = StreamSeen::read(&lines, &nonce);
    let answer = judge(case, started, &seen, killed);
    let raw: String = lines.iter().map(|(_, l)| format!("{l}\n")).collect();
    let stream = format!("{}.jsonl", case.name());
    let redacted = redact(&raw, captured).map_err(|e| e.to_string());
    if let Ok(text) = &redacted {
        std::fs::write(out.join(&stream), text)
            .map_err(|e| format!("{stream} could not be written: {e}"))?;
    }
    Ok(json!({
        "case": case.name(),
        "member": case.member(),
        "hookTimeoutSeconds": case.timeout(),
        "hookStarted": started,
        "toolResultAtMs": seen.tool_result_at,
        "initVersion": seen.init_version,
        "session": {
            "resultAtMs": seen.result_at,
            "resultSubtype": seen.result_subtype,
            "killedAtDeadline": killed,
        },
        "answer": answer.ok(),
        "notMeasured": answer.err(),
        "stream": redacted.is_ok().then_some(stream),
        "streamNotRedacted": redacted.as_ref().err(),
    }))
}

/// The three measurements into `out`, which exists and is empty. `program`
/// is the `claude` `PATH` resolves.
pub fn measure(out: &Path, program: &Path, captured: &str) -> Answer<Value> {
    let failed = |m: String| Answer::new(json!({}), Exit::Failed, m).with_kind(ErrorKind::Io);
    let out = match std::fs::canonicalize(out) {
        Ok(out) => out,
        Err(e) => return failed(format!("{} could not be resolved: {e}", out.display())),
    };
    let probe = supervised(
        Command::new(program).arg("--version"),
        Vec::new(),
        crate::hook_hold::VERSION_DEADLINE,
    );
    let version_line = probe.ok().and_then(|(lines, killed)| {
        (!killed).then(|| {
            lines
                .into_iter()
                .map(|(_, l)| l)
                .collect::<Vec<_>>()
                .join("\n")
        })
    });
    let version = version_line
        .as_deref()
        .and_then(statecraft_home::capture::version_of);
    let mut cases = Vec::new();
    for case in Case::ALL {
        match one(case, &out, program, captured) {
            Ok(record) => cases.push(record),
            Err(e) => return failed(format!("the {} case could not run: {e}", case.name())),
        }
    }
    let answers: Vec<Option<&str>> = cases.iter().map(|c| c["answer"].as_str()).collect();
    let declaration = match (&version, answers.as_slice()) {
        (Some(v), [Some(a), Some(b), Some(c)]) => Some(json!({
            "providerVersion": v,
            "nonBlockingExit": a,
            "timeout": b,
            "notStarted": c,
        })),
        _ => None,
    };
    let value = json!({
        "kind": "hook-failure",
        "captured": captured,
        "platform": platform(std::env::consts::OS),
        "provider": {
            "name": "claude-code",
            "program": program.file_name().map(|n| n.to_string_lossy().into_owned()),
            "versionLine": version_line,
            "version": version,
        },
        "cases": cases,
        "declaration": declaration,
    });
    let body = serde_json::to_string_pretty(&value).unwrap_or_default() + "\n";
    if let Err(e) = std::fs::write(out.join(RESULT), body) {
        return failed(format!("{RESULT} could not be written: {e}"));
    }
    match &value["declaration"] {
        Value::Null => Answer::new(
            value.clone(),
            Exit::Failed,
            format!(
                "not every case was measured; the result is {}",
                out.join(RESULT).display()
            ),
        )
        .with_kind(ErrorKind::Io),
        d => {
            let summary = format!(
                "provider {}: a gate hook that exits non-zero {}, one ended at its timeout {}, \
                 one that cannot be started {}; the result is {}",
                d["providerVersion"].as_str().unwrap_or_default(),
                d["nonBlockingExit"].as_str().unwrap_or_default(),
                d["timeout"].as_str().unwrap_or_default(),
                d["notStarted"].as_str().unwrap_or_default(),
                out.join(RESULT).display()
            );
            Answer::new(value, Exit::Ok, summary)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(tool: Option<u64>, result: Option<u64>) -> StreamSeen {
        StreamSeen {
            init_version: Some("2.1.400".into()),
            tool_result_at: tool,
            result_at: result,
            result_subtype: result.map(|_| "success".into()),
        }
    }

    #[test]
    fn each_case_is_judged_from_the_stream_and_the_hook_log() {
        let ran = seen(Some(1), Some(2));
        let withheld = seen(None, Some(2));
        assert_eq!(
            judge(Case::NonBlockingExit, true, &ran, false),
            Ok("proceeds")
        );
        assert_eq!(judge(Case::Timeout, true, &withheld, false), Ok("blocks"));
        assert_eq!(
            judge(Case::Timeout, false, &ran, false),
            Err("hook-not-called")
        );
        // The case whose program does not exist cannot log that it started.
        assert_eq!(judge(Case::NotStarted, false, &ran, false), Ok("proceeds"));
        assert_eq!(
            judge(Case::NotStarted, false, &seen(None, None), true),
            Err("capture-deadline")
        );
        assert_eq!(
            judge(Case::NotStarted, false, &seen(None, None), false),
            Err("no-terminal-event")
        );
    }

    #[test]
    fn the_scripts_and_settings_are_what_each_case_needs() {
        let log = Path::new("/x/case.hook.log");
        assert!(
            Case::NonBlockingExit
                .script(log)
                .unwrap()
                .contains("exit 1")
        );
        let timeout = Case::Timeout.script(log).unwrap();
        assert!(timeout.contains(&format!("exec sleep {TIMEOUT_SLEEP_SECONDS}")));
        assert!(Case::NotStarted.script(log).is_none());
        let document = settings("'/x/hook'", Case::Timeout.timeout());
        let hook = &document["hooks"]["PreToolUse"][0];
        assert_eq!(hook["matcher"], "Bash");
        assert_eq!(hook["hooks"][0]["timeout"], TIMEOUT_SECONDS);
        assert_eq!(hook["hooks"][0]["command"], "'/x/hook'");
        const { assert!(TIMEOUT_SLEEP_SECONDS > TIMEOUT_SECONDS * 10) };
    }
}
