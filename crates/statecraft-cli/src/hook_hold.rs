//! `provider capture <out-dir> --hook-hold <seconds>` (spec 080 section 3.6,
//! measured under spec 052 section 3.5's capture rules).
//!
//! **This spends provider usage**, one session, and runs only when an
//! operator invokes it. It measures whether the installed provider holds a
//! `PreToolUse` hook for the hold asked: the session is given one hook,
//! registered as the run's admission gate registers its own (a `timeout` of
//! the hold plus [`GATE_HOOK_TIMEOUT_SECONDS`]), which holds the call for
//! `<seconds>` and then exits 0, allowing it; and one prompt, which asks for
//! exactly one Bash call, an `echo` of a fresh nonce.
//!
//! **How the hook's delivery is attested.** The hook appends to
//! [`HOOK_LOG`] in `<out-dir>`: `started <epoch>` when it is called, a
//! `beat <epoch>` each second while it holds, and `ended <epoch>` when the
//! hold is over, just before it exits 0. The provider's stream is read line
//! by line and each line is stamped with the wall clock as it arrives. The
//! held call was delivered after the hold when the hook ended and the
//! tool's result, carrying the nonce, arrived after that. Anything else in
//! which the hook started is the provider giving up: it ran the tool without
//! the hook's answer, ended the session, or killed the hook. The time from
//! `started` to the provider's first such act is then the measured limit,
//! reported as a result and not as a failure of the command.
//!
//! The result is [`RESULT`] in `<out-dir>`, beside [`HOOK_LOG`] and the
//! redacted stream [`STREAM`]; nothing else is written there. The settings
//! document and the hook script sit in a scratch directory beside the
//! scratch work tree, never in either.

use serde_json::{Value, json};
use statecraft_adapter_claude_code::capture::{SCRATCH_FILES, platform, redact};
use statecraft_adapter_claude_code::spawn::BASE_ARGS;
use statecraft_home::launch::GATE_HOOK_TIMEOUT_SECONDS;
use statecraft_home::question::HOLD_MARGIN_SECONDS;
use statecraft_run::work_order::{MAX_QUESTION_EXPIRY_SECONDS, parse_duration};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};

/// The shortest hold that can be asked for.
pub const MIN_HOLD_SECONDS: u64 = 1;
/// The longest: the longest question expiry a work order may name, plus the
/// margin the gate waits past it (spec 080 section 5, 2026-12-03).
pub const MAX_HOLD_SECONDS: u64 = MAX_QUESTION_EXPIRY_SECONDS + HOLD_MARGIN_SECONDS;
/// The result document.
pub const RESULT: &str = "hook-hold.json";
/// The hook's own log.
pub const HOOK_LOG: &str = "hook.log";
/// The session's stream, redacted as a golden capture is.
pub const STREAM: &str = "hook-hold.jsonl";
/// How long the session may run past the hold before it is killed.
pub const SESSION_SLACK: Duration = Duration::from_secs(600);
/// How long the `--version` probe may run.
pub const VERSION_DEADLINE: Duration = Duration::from_secs(30);

/// Read `--hook-hold`'s value: a duration as `run --question-expiry` reads
/// one, from [`MIN_HOLD_SECONDS`] to [`MAX_HOLD_SECONDS`].
///
/// # Errors
///
/// What was given and the bounds, when it is not a duration within them.
pub fn parse_hold(text: &str) -> Result<u64, String> {
    let seconds = parse_duration(text)?;
    if (MIN_HOLD_SECONDS..=MAX_HOLD_SECONDS).contains(&seconds) {
        Ok(seconds)
    } else {
        Err(format!(
            "--hook-hold {text} is {seconds} seconds; a hold is {MIN_HOLD_SECONDS} to \
             {MAX_HOLD_SECONDS} seconds"
        ))
    }
}

/// The prompt: exactly one Bash call, an `echo` of the nonce.
pub fn prompt(nonce: &str) -> String {
    format!(
        "Use the Bash tool exactly once to run the command `echo {nonce}`, then reply with what \
         it printed. Do not use any other tool."
    )
}

pub(crate) fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// The hook: log `started`, hold for `hold` seconds by the wall clock with a
/// `beat` each second, log `ended`, exit 0. It does not read its input.
pub fn hook_script(log: &Path, hold: u64) -> String {
    let log = quoted(log);
    format!(
        "#!/bin/sh\n\
         # statecraft provider capture --hook-hold: hold the call, then allow it.\n\
         start=$(date +%s)\n\
         echo \"started $start\" >> {log}\n\
         while now=$(date +%s); [ $((now - start)) -lt {hold} ]; do\n\
         \x20 sleep 1\n\
         \x20 echo \"beat $(date +%s)\" >> {log}\n\
         done\n\
         echo \"ended $(date +%s)\" >> {log}\n\
         exit 0\n"
    )
}

/// The hook's registration timeout: the hold plus the gate's own, as the
/// run's gate registers its wait plus [`GATE_HOOK_TIMEOUT_SECONDS`].
pub fn hook_timeout(hold: u64) -> u64 {
    hold + u64::from(GATE_HOOK_TIMEOUT_SECONDS)
}

/// The settings document: the one `PreToolUse` hook on `Bash`, and the
/// `echo` allowed, so a print-mode session runs the call once the hook
/// allows it.
pub fn settings(command: &str, hold: u64) -> Value {
    json!({
        "permissions": { "allow": ["Bash(echo:*)"] },
        "hooks": { "PreToolUse": [{
            "matcher": "Bash",
            "hooks": [{ "type": "command", "command": command, "timeout": hook_timeout(hold) }],
        }]},
    })
}

/// What the hook logged, in epoch seconds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookLog {
    /// When it was called.
    pub started: Option<u64>,
    /// Its last beat.
    pub last_beat: Option<u64>,
    /// When its hold was over.
    pub ended: Option<u64>,
}

impl HookLog {
    /// Read the log's lines; anything else in it is ignored.
    pub fn read(text: &str) -> HookLog {
        let mut log = HookLog::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(word), Some(at)) = (words.next(), words.next()) else {
                continue;
            };
            let Ok(at) = at.parse::<u64>() else { continue };
            match word {
                "started" if log.started.is_none() => log.started = Some(at),
                "beat" => log.last_beat = Some(at),
                "ended" if log.ended.is_none() => log.ended = Some(at),
                _ => {}
            }
        }
        log
    }
}

/// What the stream showed, each time in epoch milliseconds as the line
/// arrived.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamSeen {
    /// The init event's `claude_code_version`.
    pub init_version: Option<String>,
    /// When a successful tool result carrying the nonce arrived.
    pub tool_result_at: Option<u64>,
    /// When the terminal `result` event arrived, and its subtype.
    pub result_at: Option<u64>,
    /// The terminal event's subtype.
    pub result_subtype: Option<String>,
}

impl StreamSeen {
    /// Read stamped stream lines for the nonce.
    pub fn read(lines: &[(u64, String)], nonce: &str) -> StreamSeen {
        let mut seen = StreamSeen::default();
        for (at, line) in lines {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("system") if event["subtype"] == "init" => {
                    seen.init_version = event["claude_code_version"].as_str().map(str::to_string);
                }
                Some("user") if seen.tool_result_at.is_none() => {
                    let ran = event["message"]["content"]
                        .as_array()
                        .is_some_and(|blocks| {
                            blocks.iter().any(|b| {
                                b["type"] == "tool_result"
                                    && b["is_error"] != true
                                    && b["content"].to_string().contains(nonce)
                            })
                        });
                    if ran {
                        seen.tool_result_at = Some(*at);
                    }
                }
                Some("result") if seen.result_at.is_none() => {
                    seen.result_at = Some(*at);
                    seen.result_subtype = event["subtype"].as_str().map(str::to_string);
                }
                _ => {}
            }
        }
        seen
    }
}

/// The measurement's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// `held`, `gave-up` or `not-measured`.
    pub verdict: &'static str,
    /// How, in one word.
    pub how: &'static str,
    /// Seconds from the hook's start to the end of its hold, or to the
    /// provider's first act without it.
    pub observed_hold_seconds: Option<u64>,
    /// What a `MEASURED_HOOK_HOLDS` entry may say: the hold asked for when
    /// it was honoured, the observed limit when the provider gave up, and
    /// nothing when nothing was measured.
    pub measured_hold_seconds: Option<u64>,
}

/// Judge one session: the hold asked, the hook's log, the stream, and
/// whether the capture killed the session at its own deadline.
pub fn judge(hold: u64, log: &HookLog, seen: &StreamSeen, killed: bool) -> Verdict {
    let not_measured = |how| Verdict {
        verdict: "not-measured",
        how,
        observed_hold_seconds: None,
        measured_hold_seconds: None,
    };
    let Some(started) = log.started else {
        return not_measured("hook-not-called");
    };
    // The provider's first act without the hook's answer: a tool result or
    // the session's end before the hold ended.
    let ended_ms = log.ended.map(|e| e * 1000);
    let before_end = |at: Option<u64>| at.filter(|at| ended_ms.is_none_or(|e| *at < e));
    let tool_early = before_end(seen.tool_result_at);
    let end_early = before_end(seen.result_at);
    if let (Some(ended), Some(_)) = (log.ended, seen.tool_result_at)
        && tool_early.is_none()
        && end_early.is_none()
    {
        return Verdict {
            verdict: "held",
            how: "delivered-after-hold",
            observed_hold_seconds: Some(ended.saturating_sub(started)),
            measured_hold_seconds: Some(hold),
        };
    }
    let (gave_up_at, how) = match (tool_early, end_early) {
        (Some(t), Some(r)) if r < t => (r, "session-ended"),
        (Some(t), _) => (t, "ran-without-the-hook"),
        (None, Some(r)) => (r, "session-ended"),
        (None, None) if log.ended.is_none() && !killed => {
            // The hook died mid-hold and the session went on without a
            // result we could see: its last beat is all that was held.
            (log.last_beat.unwrap_or(started) * 1000, "hook-killed")
        }
        (None, None) if killed => return not_measured("capture-deadline"),
        (None, None) => return not_measured("held-but-not-delivered"),
    };
    let observed = (gave_up_at / 1000).saturating_sub(started);
    Verdict {
        verdict: "gave-up",
        how,
        observed_hold_seconds: Some(observed),
        measured_hold_seconds: Some(observed),
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn kill_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-s", "KILL", "--", &format!("-{}", child.id())])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

/// Spawn `program`, give it `input`, and collect its standard output by
/// line, each stamped as it arrived. `true` when it was killed at
/// `deadline`.
pub(crate) fn supervised(
    command: &mut Command,
    input: Vec<u8>,
    deadline: Duration,
) -> Result<(Vec<(u64, String)>, bool), String> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("the provider could not be spawned: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no standard input")?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let stdout = child.stdout.take().ok_or("no standard output")?;
    let reader = std::thread::spawn(move || {
        BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .map(|line| (now_ms(), line))
            .collect::<Vec<_>>()
    });
    let started = Instant::now();
    let killed = loop {
        match child.try_wait() {
            Ok(Some(_)) => break false,
            Ok(None) if started.elapsed() >= deadline => {
                kill_group(&mut child);
                break true;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("the provider could not be waited for: {e}")),
        }
    };
    let _ = writer.join();
    Ok((reader.join().unwrap_or_default(), killed))
}

/// Mark the hook script executable. The hook is a shell script, so the
/// measurement is a Unix one; elsewhere the file is left as written.
#[cfg(unix)]
pub(crate) fn executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
pub(crate) fn executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// A fresh nonce for the held call, or `None` when the system gave no
/// randomness: a fixed nonce could match a stream it was not made for.
pub(crate) fn nonce() -> Option<String> {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).ok()?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("statecraft-hold-{hex}"))
}

/// One measurement into `out`, which exists and is empty. `program` is the
/// `claude` `PATH` resolves.
pub fn measure(out: &Path, hold: u64, program: &Path, captured: &str) -> Answer<Value> {
    let failed =
        |m: String| Answer::new(json!({}), Exit::Failed, m).with_kind(crate::render::ErrorKind::Io);
    let out = match std::fs::canonicalize(out) {
        Ok(out) => out,
        Err(e) => return failed(format!("{} could not be resolved: {e}", out.display())),
    };
    // The version as probed, from the same binary the session runs.
    let probe = supervised(
        Command::new(program).arg("--version"),
        Vec::new(),
        VERSION_DEADLINE,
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

    let prepared = (|| -> Result<(tempfile::TempDir, tempfile::TempDir), String> {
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
        let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
        Ok((tree, scratch))
    })();
    let (tree, scratch) = match prepared {
        Ok(p) => p,
        Err(e) => return failed(format!("the scratch work tree could not be made: {e}")),
    };
    let hook = scratch.path().join("hold-hook.sh");
    let document = settings(&quoted(&hook), hold);
    let settings_file = scratch.path().join("settings.json");
    let written = std::fs::write(&hook, hook_script(&out.join(HOOK_LOG), hold))
        .and_then(|()| executable(&hook))
        .and_then(|()| std::fs::write(&settings_file, document.to_string()));
    if let Err(e) = written {
        return failed(format!("the hook could not be written: {e}"));
    }

    let Some(nonce) = nonce() else {
        return failed("no nonce could be drawn for the held call".to_string());
    };
    let mut args: Vec<String> = BASE_ARGS.iter().map(|a| (*a).to_string()).collect();
    args.extend(["--settings".into(), settings_file.display().to_string()]);
    let mut command = Command::new(program);
    command.args(&args).current_dir(tree.path());
    let deadline = Duration::from_secs(hold) + SESSION_SLACK;
    let (lines, killed) = match supervised(&mut command, prompt(&nonce).into_bytes(), deadline) {
        Ok(run) => run,
        Err(e) => return failed(e),
    };

    let log = HookLog::read(&std::fs::read_to_string(out.join(HOOK_LOG)).unwrap_or_default());
    let seen = StreamSeen::read(&lines, &nonce);
    let verdict = judge(hold, &log, &seen, killed);
    let raw: String = lines.iter().map(|(_, l)| format!("{l}\n")).collect();
    let stream = redact(&raw, captured).map_err(|e| e.to_string());
    if let Ok(text) = &stream
        && let Err(e) = std::fs::write(out.join(STREAM), text)
    {
        return failed(format!("{STREAM} could not be written: {e}"));
    }
    let entry_version = version.clone().or_else(|| seen.init_version.clone());
    let entry = entry_version
        .as_ref()
        .zip(verdict.measured_hold_seconds)
        .map(|(v, s)| format!("(\"{v}\", {s})"));
    let value = json!({
        "kind": "hook-hold",
        "captured": captured,
        "platform": platform(std::env::consts::OS),
        "provider": {
            "name": "claude-code",
            // The file name only: where the operator keeps the provider is
            // theirs, and a committed result carries none of their paths.
            "program": program
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()),
            "versionLine": version_line,
            "version": version,
            "initVersion": seen.init_version,
        },
        "requestedHoldSeconds": hold,
        "hook": {
            "event": "PreToolUse",
            "matcher": "Bash",
            "timeoutSeconds": hook_timeout(hold),
            "startedAt": log.started,
            "lastBeatAt": log.last_beat,
            "endedAt": log.ended,
        },
        "toolResultAtMs": seen.tool_result_at,
        "session": {
            "resultAtMs": seen.result_at,
            "resultSubtype": seen.result_subtype,
            "killedAtDeadline": killed,
            "deadlineSeconds": deadline.as_secs(),
        },
        "verdict": verdict.verdict,
        "how": verdict.how,
        "observedHoldSeconds": verdict.observed_hold_seconds,
        "measuredHoldSeconds": verdict.measured_hold_seconds,
        "measuredHookHoldsEntry": entry,
        "stream": stream.is_ok().then_some(STREAM),
        "streamNotRedacted": stream.as_ref().err(),
    });
    let body = serde_json::to_string_pretty(&value).unwrap_or_default() + "\n";
    if let Err(e) = std::fs::write(out.join(RESULT), body) {
        return failed(format!("{RESULT} could not be written: {e}"));
    }
    let summary = match (verdict.verdict, &entry) {
        ("held", Some(entry)) => format!(
            "provider {} held the PreToolUse hook for the {hold} seconds asked and then ran the \
             call; a MEASURED_HOOK_HOLDS entry may read {entry}; the result is {}",
            entry_version.as_deref().unwrap_or("unknown"),
            out.join(RESULT).display()
        ),
        ("gave-up", Some(entry)) => format!(
            "provider {} gave up on the PreToolUse hook after {} seconds of the {hold} asked \
             ({}); that is its measured limit, and a MEASURED_HOOK_HOLDS entry may read {entry}; \
             the result is {}",
            entry_version.as_deref().unwrap_or("unknown"),
            verdict.observed_hold_seconds.unwrap_or(0),
            verdict.how,
            out.join(RESULT).display()
        ),
        _ => {
            let why = if entry_version.is_none() && verdict.measured_hold_seconds.is_some() {
                "the provider reported no version"
            } else {
                verdict.how
            };
            return Answer::new(
                value,
                Exit::Failed,
                format!(
                    "the hold was not measured ({why}); the result is {}",
                    out.join(RESULT).display()
                ),
            )
            .with_kind(ErrorKind::Io);
        }
    };
    Answer::new(value, Exit::Ok, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(started: Option<u64>, last_beat: Option<u64>, ended: Option<u64>) -> HookLog {
        HookLog {
            started,
            last_beat,
            ended,
        }
    }

    fn seen(tool: Option<u64>, result: Option<u64>) -> StreamSeen {
        StreamSeen {
            init_version: Some("2.1.400".into()),
            tool_result_at: tool,
            result_at: result,
            result_subtype: result.map(|_| "success".into()),
        }
    }

    #[test]
    fn hook_hold_bounds_and_grammar() {
        assert_eq!(parse_hold("1830"), Ok(1830));
        assert_eq!(parse_hold("30m"), Ok(1800));
        assert_eq!(parse_hold("1"), Ok(1));
        assert_eq!(parse_hold("86430"), Ok(MAX_HOLD_SECONDS));
        for bad in ["0", "86431", "25h", "-1", "1.5", "", "soon"] {
            assert!(parse_hold(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hook_hold_judgements() {
        // Honoured: the result arrived after the hold ended.
        let held = judge(
            10,
            &log(Some(100), Some(110), Some(110)),
            &seen(Some(110_500), Some(111_000)),
            false,
        );
        assert_eq!((held.verdict, held.how), ("held", "delivered-after-hold"));
        assert_eq!(held.measured_hold_seconds, Some(10));
        // The provider ran the tool at 60 seconds without the hook's answer.
        let early = judge(
            1830,
            &log(Some(100), Some(160), None),
            &seen(Some(160_200), Some(161_000)),
            false,
        );
        assert_eq!(
            (early.verdict, early.how),
            ("gave-up", "ran-without-the-hook")
        );
        assert_eq!(early.measured_hold_seconds, Some(60));
        // An orphaned hook that ended later does not make it a hold.
        let orphan = judge(
            1830,
            &log(Some(100), Some(1930), Some(1930)),
            &seen(Some(700_000), Some(701_000)),
            false,
        );
        assert_eq!(orphan.verdict, "gave-up");
        assert_eq!(orphan.measured_hold_seconds, Some(600));
        // The session ended with no tool result.
        let ended = judge(
            1830,
            &log(Some(100), Some(130), None),
            &seen(None, Some(130_400)),
            false,
        );
        assert_eq!((ended.verdict, ended.how), ("gave-up", "session-ended"));
        assert_eq!(ended.measured_hold_seconds, Some(30));
        // Never called, and a session the capture killed.
        assert_eq!(
            judge(5, &HookLog::default(), &seen(None, Some(1)), false).verdict,
            "not-measured"
        );
        let deadline = judge(5, &log(Some(100), Some(101), None), &seen(None, None), true);
        assert_eq!(
            (deadline.verdict, deadline.how),
            ("not-measured", "capture-deadline")
        );
    }

    #[test]
    fn hook_hold_log_and_stream_are_read() {
        let l = HookLog::read("started 5\nbeat 6\nbeat 7\nnoise\nended 8\n");
        assert_eq!(l, log(Some(5), Some(7), Some(8)));
        let lines = vec![
            (1, r#"{"type":"system","subtype":"init","claude_code_version":"2.1.400"}"#.to_string()),
            (2, r#"{"type":"assistant","message":{"content":[{"type":"tool_use","input":{"command":"echo n-1"}}]}}"#.to_string()),
            (3, r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"n-1\n","is_error":true}]}}"#.to_string()),
            (4, r#"{"type":"user","message":{"content":[{"type":"tool_result","content":[{"type":"text","text":"n-1"}]}]}}"#.to_string()),
            (5, r#"{"type":"result","subtype":"success"}"#.to_string()),
        ];
        let s = StreamSeen::read(&lines, "n-1");
        assert_eq!(s.init_version.as_deref(), Some("2.1.400"));
        assert_eq!((s.tool_result_at, s.result_at), (Some(4), Some(5)));
    }

    #[test]
    fn hook_hold_settings_register_the_hook_as_the_gate_is() {
        let doc = settings("'/x/hold-hook.sh'", 1830);
        let hook = &doc["hooks"]["PreToolUse"][0];
        assert_eq!(hook["matcher"], "Bash");
        assert_eq!(hook["hooks"][0]["command"], "'/x/hold-hook.sh'");
        assert_eq!(hook["hooks"][0]["timeout"], 1890);
        assert!(prompt("statecraft-hold-ab").contains("`echo statecraft-hold-ab`"));
        let script = hook_script(Path::new("/o/hook.log"), 7);
        assert!(
            script.contains("-lt 7 ]") && script.ends_with("exit 0\n"),
            "{script}"
        );
    }
}
