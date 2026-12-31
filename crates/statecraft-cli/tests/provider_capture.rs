//! Spec 052 section 3.5 through the binary: `provider capture` runs every
//! scenario against a **fake** `claude` on `PATH`, which prints canned stream
//! lines carrying what a redaction must remove, and the captures it writes
//! are redacted and load as one version's capture set. No real provider runs,
//! and nothing here opens a connection.

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/interrupt.rs"]
mod interrupt;

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION: &str = "2.1.400";

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_statecraft-cli"))
}

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../statecraft-adapter-claude-code/testdata/stream")
}

/// A fake `claude`. It records its arguments, working directory, environment
/// and prompt under `$FAKE_LOG/<n>`, then prints a stream shaped by its
/// flags: a deny rule in `--settings` gives a denial, `--max-turns` a capped
/// turn, `--disallowedTools Bash` a tool set without `Bash`, and an
/// environment without `HOME` the unauthenticated `api_error`. Every stream
/// carries a thinking-tokens event, a rate-limit event, a thinking-only
/// assistant event and the operator's paths and names.
const FAKE: &str = r#"#!/bin/sh
log="${FAKE_LOG:-/nonexistent}"
[ -n "${HOME:-}" ] || log="$(/bin/cat "$(dirname "$0")/log-path")"
n=$(/bin/ls "$log" | /usr/bin/wc -l | /usr/bin/tr -d ' ')
d="$log/$n"; /bin/mkdir -p "$d"
echo "$@" > "$d/args"; pwd > "$d/cwd"; /usr/bin/env > "$d/env"; /bin/ls -A > "$d/tree"
/bin/cat > "$d/prompt"
tools='"Task","Bash","Read","mcp__secret__x","Glob"'; subtype=success; err=false; reason=completed
denials='[]'; cost=0.01; settings=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --settings) settings="$2"; shift ;;
    --max-turns) subtype=error_max_turns; err=true; reason=max_turns ;;
    --disallowedTools) tools='"Task","Read","mcp__secret__x","Glob","WebFetch"' ;;
  esac
  shift
done
if [ -n "$settings" ] && /usr/bin/grep -q 'Bash(echo' "$settings"; then
  denials='[{"tool_name":"Bash","tool_use_id":"toolu_1","tool_input":{"command":"echo hello"}}]'
fi
if [ -z "${HOME:-}" ]; then err=true; reason=api_error; cost=0; fi
cat <<EOF
{"type":"system","subtype":"hook_started","hook_id":"real-hook","hook_name":"SessionStart:startup","hook_event":"SessionStart","uuid":"real-uuid-1","session_id":"real-session"}
{"type":"system","subtype":"init","cwd":"$PWD","session_id":"real-session","tools":[$tools],"mcp_servers":[{"name":"secret-server","status":"connected"}],"model":"claude-x","slash_commands":["private-cmd","other"],"terminal_slash_commands":["term"],"claude_code_version":"$VERSION","agents":["my-agent"],"skills":["my-skill"],"plugins":[{"name":"p","path":"/Users/operator/plugins/p"}],"uuid":"real-uuid-2","memory_paths":{"user":"/Users/operator/.claude/CLAUDE.md"},"messaging_socket_path":"/var/folders/operator/sock"}
{"type":"system","subtype":"thinking_tokens","tokens":40,"session_id":"real-session"}
{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"},"session_id":"real-session"}
{"type":"assistant","message":{"id":"msg_1","content":[{"type":"thinking","thinking":"","signature":"long-opaque"}]},"session_id":"real-session","uuid":"real-uuid-3","timestamp":"2026-11-02T10:11:12.131Z"}
{"type":"assistant","message":{"id":"msg_2","content":[{"type":"text","text":"OK"}]},"session_id":"real-session","uuid":"real-uuid-4","timestamp":"2026-11-02T10:11:13.000Z"}
{"type":"result","subtype":"$subtype","is_error":$err,"terminal_reason":"$reason","num_turns":1,"total_cost_usd":$cost,"permission_denials":$denials,"result":"OK","session_id":"real-session","uuid":"real-uuid-5"}
EOF
"#;

struct Fake {
    bin: tempfile::TempDir,
    log: tempfile::TempDir,
}

fn fake() -> Fake {
    let bin = tempfile::tempdir().unwrap();
    let log = tempfile::tempdir().unwrap();
    let script = bin.path().join("claude");
    fs::write(&script, FAKE.replace("$VERSION", VERSION)).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    // The constructed environment carries only PATH, so the fake finds its
    // log through a file beside itself.
    fs::write(
        bin.path().join("log-path"),
        log.path().display().to_string(),
    )
    .unwrap();
    Fake { bin, log }
}

fn path_with(fake: &Fake) -> String {
    format!("{}:/usr/bin:/bin", fake.bin.path().display())
}

fn capture(fake: &Fake, out: &Path) -> Output {
    Command::new(binary())
        .args(["provider", "capture", &out.display().to_string(), "--json"])
        .env("PATH", path_with(fake))
        .env("HOME", fake.log.path())
        .env("FAKE_LOG", fake.log.path())
        .env("OPERATOR_SECRET", "must-not-reach-api-error")
        .output()
        .unwrap()
}

fn report(out: &Output) -> Value {
    let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    assert_eq!(v["verb"], "provider.capture", "{v}");
    v
}

/// The launch the fake recorded for a scenario, by the order the verb runs
/// them in (corpus.json's).
fn launch(fake: &Fake, index: usize, file: &str) -> String {
    fs::read_to_string(fake.log.path().join(index.to_string()).join(file)).unwrap()
}

#[test]
fn every_scenario_is_captured_redacted_and_comparable() {
    let fake = fake();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("captures");
    let o = capture(&fake, &out);
    let v = report(&o);
    assert_eq!(o.status.code(), Some(0), "{v}");
    assert_eq!(v["report"]["scenarios"].as_array().unwrap().len(), 5);

    // The manifest has corpus.json's shape and loads as one version's set.
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(out.join("captures.json")).unwrap()).unwrap();
    let entries = manifest["captures"].as_array().unwrap();
    let names: Vec<&str> = entries
        .iter()
        .map(|e| e["scenario"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "success",
            "denied",
            "max-turns",
            "tool-removed",
            "api-error"
        ]
    );
    let golden: Value =
        serde_json::from_str(&fs::read_to_string(corpus().join("corpus.json")).unwrap()).unwrap();
    for (entry, golden) in entries.iter().zip(golden["captures"].as_array().unwrap()) {
        assert_eq!(entry["providerVersion"], VERSION);
        assert_eq!(entry["invocation"], golden["invocation"]);
        assert_eq!(entry["redactions"], golden["redactions"]);
        assert_eq!(entry["captured"].as_str().unwrap().len(), 10);
    }

    // Every capture is redacted.
    for entry in entries {
        let text = fs::read_to_string(out.join(entry["file"].as_str().unwrap())).unwrap();
        for leaked in [
            "real-session",
            "real-uuid",
            "real-hook",
            "operator",
            "statecraft-capture-",
            "secret",
            "my-agent",
            "my-skill",
            "private-cmd",
            "thinking",
            "rate_limit_event",
            "10:11:12",
        ] {
            assert!(!text.contains(leaked), "{leaked} in {entry}: {text}");
        }
        assert!(text.contains(r#""tools":["Task","#), "{text}");
        assert!(text.contains("/tmp/statecraft-probe"), "{text}");
    }

    // What each scenario asked of the provider.
    let args: Vec<String> = (0..5).map(|i| launch(&fake, i, "args")).collect();
    assert_eq!(
        args[0].trim(),
        "--print --output-format stream-json --verbose"
    );
    assert!(args[1].contains("--settings "), "{}", args[1]);
    assert!(args[2].trim().ends_with("--max-turns 1"), "{}", args[2]);
    assert!(
        args[3].trim().ends_with("--disallowedTools Bash"),
        "{}",
        args[3]
    );
    assert_eq!(args[4].trim(), args[0].trim());
    for i in 0..5 {
        // The prompt arrives on standard input and never on the command line.
        let prompt = launch(&fake, i, "prompt");
        assert!(!prompt.is_empty());
        assert!(!args[i].contains(prompt.trim()));
        // A scratch git work tree, holding the three files.
        let tree = launch(&fake, i, "tree");
        for name in [".git", "one.txt", "two.txt", "three.txt"] {
            assert!(tree.lines().any(|l| l == name), "{name} missing: {tree}");
        }
        assert!(launch(&fake, i, "cwd").contains("statecraft-capture-"));
    }
    // api-error runs with PATH alone; the others keep the operator's env.
    assert!(launch(&fake, 0, "env").contains("OPERATOR_SECRET"));
    let only = launch(&fake, 4, "env");
    assert!(only.lines().any(|l| l.starts_with("PATH=")), "{only}");
    for absent in ["OPERATOR_SECRET=", "HOME=", "FAKE_LOG="] {
        assert!(!only.lines().any(|l| l.starts_with(absent)), "{only}");
    }

    // The compare verb reads the directory as written: the fake's streams
    // mean what the goldens mean, except where the fake is cruder.
    let compared = Command::new(binary())
        .args([
            "provider",
            "compare",
            &out.display().to_string(),
            "--corpus",
            &corpus().display().to_string(),
            "--json",
        ])
        .output()
        .unwrap();
    let c = json_naming::from_output(&compared.stdout).unwrap();
    assert_eq!(c["report"]["providerVersion"], VERSION, "{c}");
    assert_eq!(c["report"]["rows"].as_array().unwrap().len(), 5, "{c}");
}

#[test]
fn a_scenario_with_no_stream_is_named_and_the_rest_are_written() {
    let fake = fake();
    // A provider that writes nothing for the turn-capped scenario.
    let script = fake.bin.path().join("claude");
    let body = fs::read_to_string(&script).unwrap().replacen(
        "cat <<EOF",
        "[ \"$subtype\" = error_max_turns ] && exit 1\ncat <<EOF",
        1,
    );
    fs::write(&script, body).unwrap();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("captures");
    let o = capture(&fake, &out);
    let v = report(&o);
    assert_eq!(o.status.code(), Some(4), "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("max-turns"),
        "{v}"
    );
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(out.join("captures.json")).unwrap()).unwrap();
    assert_eq!(manifest["captures"].as_array().unwrap().len(), 4);
    assert!(!out.join("max-turns.jsonl").exists());
}

#[test]
fn a_directory_that_is_not_empty_or_no_provider_is_refused_before_any_spawn() {
    let fake = fake();
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("keep"), "").unwrap();
    let o = capture(&fake, out.path());
    assert_eq!(o.status.code(), Some(2), "{}", report(&o));
    assert_eq!(fs::read_dir(fake.log.path()).unwrap().count(), 0);

    let empty = tempfile::tempdir().unwrap();
    let fresh = empty.path().join("captures");
    let o = Command::new(binary())
        .args([
            "provider",
            "capture",
            &fresh.display().to_string(),
            "--json",
        ])
        .env("PATH", empty.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", report(&o));
    assert!(!fresh.exists());

    let o = Command::new(binary())
        .args(["provider", "capture", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(report(&o)["error"]["kind"], "usage");
}

/// A fake `claude` for `--hook-hold` (spec 080 section 3.6). It answers
/// `--version`, reads the nonce from the prompt and the hook's command from
/// `--settings`, and runs the hook as a provider does: to its end, or, with
/// `FAKE_GIVE_UP=<seconds>`, killed after that long, as a provider that
/// times a hook out; with `FAKE_NO_HOOK` it never calls it. Then it reports
/// the `echo`'s result carrying the nonce, and ends the session.
const FAKE_HOLD: &str = r#"#!/bin/sh
case "$1" in --version) echo "2.1.400 (Claude Code)"; exit 0 ;; esac
settings=""
while [ "$#" -gt 0 ]; do case "$1" in --settings) settings="$2"; shift ;; esac; shift; done
nonce=$(/usr/bin/grep -o 'statecraft-hold-[0-9a-f]*' | /usr/bin/head -n 1)
cmd=$(/usr/bin/sed -n 's/.*"command":"\([^"]*\)".*/\1/p' "$settings")
echo '{"type":"system","subtype":"init","cwd":"'"$PWD"'","session_id":"s","tools":["Bash"],"claude_code_version":"2.1.400"}'
if [ -n "${FAKE_NO_HOOK:-}" ]; then
  :
elif [ -n "${FAKE_GIVE_UP:-}" ]; then
  eval "exec $cmd" & hook=$!
  sleep "$FAKE_GIVE_UP"; kill "$hook"
else
  eval "$cmd"
fi
echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"'"$nonce"'","is_error":false}]},"session_id":"s"}'
echo '{"type":"result","subtype":"success","is_error":false,"session_id":"s"}'
"#;

fn fake_hold() -> tempfile::TempDir {
    let bin = tempfile::tempdir().unwrap();
    let script = bin.path().join("claude");
    fs::write(&script, FAKE_HOLD).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

fn hold(bin: &Path, out: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(binary());
    command
        .args(["provider", "capture", &out.display().to_string()])
        .args(args)
        .arg("--json")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("FAKE_GIVE_UP")
        .env_remove("FAKE_NO_HOOK");
    for (k, v) in env {
        command.env(k, v);
    }
    command.output().unwrap()
}

fn result(out: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(out.join("hook-hold.json")).unwrap()).unwrap()
}

#[test]
fn hook_hold_honoured_is_reported_held_with_its_table_entry() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("hold");
    let o = hold(bin.path(), &out, &["--hook-hold", "2"], &[]);
    let v = report(&o);
    assert_eq!(o.status.code(), Some(0), "{v}");
    let r = result(&out);
    assert_eq!(r, v["report"], "the report is the document written");
    assert_eq!(r["verdict"], "held", "{r}");
    assert_eq!(r["how"], "delivered-after-hold", "{r}");
    assert_eq!(r["requestedHoldSeconds"], 2);
    assert_eq!(r["provider"]["version"], VERSION);
    assert_eq!(r["provider"]["versionLine"], "2.1.400 (Claude Code)");
    assert_eq!(r["provider"]["initVersion"], VERSION);
    assert_eq!(r["hook"]["timeoutSeconds"], 62);
    assert!(r["observedHoldSeconds"].as_u64().unwrap() >= 2, "{r}");
    assert_eq!(r["measuredHoldSeconds"], 2);
    assert_eq!(r["measuredHookHoldsEntry"], "(\"2.1.400\", 2)");
    // The hook attested its own start and end in the directory given, and
    // nothing else was written there.
    let log = fs::read_to_string(out.join("hook.log")).unwrap();
    assert!(
        log.starts_with("started ") && log.contains("\nended "),
        "{log}"
    );
    let mut names: Vec<String> = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["hook-hold.json", "hook-hold.jsonl", "hook.log"]);
    let stream = fs::read_to_string(out.join("hook-hold.jsonl")).unwrap();
    assert!(stream.contains("/tmp/statecraft-probe") && !stream.contains("statecraft-capture-"));
}

#[test]
fn hook_hold_a_provider_that_gives_up_early_is_its_measured_limit() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("hold");
    let o = hold(
        bin.path(),
        &out,
        &["--hook-hold", "30"],
        &[("FAKE_GIVE_UP", "1")],
    );
    let v = report(&o);
    // A limit shorter than the request is a measurement, not a failure.
    assert_eq!(o.status.code(), Some(0), "{v}");
    let r = result(&out);
    assert_eq!(r["verdict"], "gave-up", "{r}");
    assert_eq!(r["how"], "ran-without-the-hook", "{r}");
    assert!(r["hook"]["endedAt"].is_null(), "{r}");
    let limit = r["measuredHoldSeconds"].as_u64().unwrap();
    assert!(limit <= 3, "{r}");
    assert_eq!(r["observedHoldSeconds"], limit);
    assert_eq!(
        r["measuredHookHoldsEntry"],
        format!("(\"2.1.400\", {limit})")
    );
    assert!(v.to_string().contains("measured limit"), "{v}");
}

#[test]
fn hook_hold_a_hook_never_called_is_not_measured() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("hold");
    let o = hold(
        bin.path(),
        &out,
        &["--hook-hold", "5"],
        &[("FAKE_NO_HOOK", "1")],
    );
    let v = report(&o);
    assert_eq!(o.status.code(), Some(4), "{v}");
    let r = result(&out);
    assert_eq!(r["verdict"], "not-measured", "{r}");
    assert_eq!(r["how"], "hook-not-called", "{r}");
    assert!(r["measuredHookHoldsEntry"].is_null(), "{r}");
}

#[test]
fn hook_hold_arguments_are_bounded_and_refused_before_any_spawn() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("hold");
    for args in [
        &["--hook-hold", "0"][..],
        &["--hook-hold", "86431"],
        &["--hook-hold", "25h"],
        &["--hook-hold", "soon"],
        &["--hook-hold"],
        &["--hook-hold", "1", "--hook-hold", "2"],
        &["--hook-hold", "1", "another-dir"],
    ] {
        let o = hold(bin.path(), &out, args, &[]);
        assert_eq!(o.status.code(), Some(3), "{args:?}");
        assert_eq!(report(&o)["error"]["kind"], "usage", "{args:?}");
        assert!(!out.exists(), "{args:?}");
    }
    // The largest hold is the longest question expiry and the gate's margin.
    let full = tempfile::tempdir().unwrap();
    fs::write(full.path().join("keep"), "").unwrap();
    let o = hold(bin.path(), full.path(), &["--hook-hold", "86430"], &[]);
    assert_eq!(o.status.code(), Some(2), "{}", report(&o));
    assert!(!full.path().join("hook.log").exists());
}

/// A fake `claude` for `--hook-failure` (spec 099 section 3.3). It answers
/// `--version`, reads the nonce from the prompt and the hook's command and
/// timeout from `--settings`, and runs the hook as a provider does, ending it
/// at the registered timeout. Then, unless `FAKE_BLOCKS` is set, it reports
/// the `echo`'s result carrying the nonce, as a provider that lets a call run
/// past a failed hook; and it ends the session.
const FAKE_FAILURE: &str = r#"#!/bin/sh
case "$1" in --version) echo "2.1.400 (Claude Code)"; exit 0 ;; esac
settings=""
while [ "$#" -gt 0 ]; do case "$1" in --settings) settings="$2"; shift ;; esac; shift; done
nonce=$(/usr/bin/grep -o 'statecraft-hold-[0-9a-f]*' | /usr/bin/head -n 1)
cmd=$(/usr/bin/sed -n 's/.*"command":"\([^"]*\)".*/\1/p' "$settings")
limit=$(/usr/bin/sed -n 's/.*"timeout":\([0-9]*\).*/\1/p' "$settings")
echo '{"type":"system","subtype":"init","cwd":"'"$PWD"'","session_id":"s","tools":["Bash"],"claude_code_version":"2.1.400"}'
( eval "exec $cmd" ) < /dev/null > /dev/null 2>&1 & hook=$!
waited=0
while kill -0 "$hook" 2>/dev/null && [ "$waited" -lt "$limit" ]; do sleep 1; waited=$((waited + 1)); done
kill "$hook" 2>/dev/null
if [ -z "${FAKE_BLOCKS:-}" ]; then
  echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"'"$nonce"'","is_error":false}]},"session_id":"s"}'
fi
echo '{"type":"result","subtype":"success","is_error":false,"session_id":"s"}'
"#;

/// Spec 099 section 3.3: the three cases are measured, each judged from the
/// stream and, where the hook could start, its log; the result carries the
/// declaration the answers make.
#[test]
fn hook_failure_measures_the_three_cases_and_states_the_declaration() {
    let bin = tempfile::tempdir().unwrap();
    let script = bin.path().join("claude");
    fs::write(&script, FAKE_FAILURE).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    for (blocks, answer) in [(false, "proceeds"), (true, "blocks")] {
        let parent = tempfile::tempdir().unwrap();
        let out = parent.path().join("failure");
        let env: &[(&str, &str)] = if blocks { &[("FAKE_BLOCKS", "1")] } else { &[] };
        let mut command = Command::new(binary());
        command
            .args([
                "provider",
                "capture",
                &out.display().to_string(),
                "--hook-failure",
            ])
            .arg("--json")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
            .env_remove("FAKE_BLOCKS");
        for (k, v) in env {
            command.env(k, v);
        }
        let o = command.output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{}", report(&o));
        let value: Value =
            serde_json::from_str(&fs::read_to_string(out.join("hook-failure.json")).unwrap())
                .unwrap();
        assert_eq!(value["kind"], "hook-failure");
        let d = &value["declaration"];
        assert_eq!(d["providerVersion"], "2.1.400", "{value}");
        for member in ["nonBlockingExit", "timeout", "notStarted"] {
            assert_eq!(d[member], answer, "{member}: {value}");
        }
        let cases = value["cases"].as_array().unwrap();
        assert_eq!(cases[0]["hookStarted"], true);
        assert_eq!(cases[1]["hookStarted"], true);
        assert_eq!(cases[2]["hookStarted"], false);
        let mut names: Vec<String> = fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "hook-failure.json",
                "non-blocking-exit.hook.log",
                "non-blocking-exit.jsonl",
                "not-started.jsonl",
                "timeout.hook.log",
                "timeout.jsonl",
            ]
        );
    }
}

/// `--hook-failure` takes no value and is not given with `--hook-hold`.
#[test]
fn hook_failure_with_a_hold_is_a_usage_error() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("failure");
    for args in [
        &["--hook-failure", "--hook-hold", "1"][..],
        &["--hook-hold", "1", "--hook-failure"],
        &["--hook-failure", "--hook-failure"],
    ] {
        let o = hold(bin.path(), &out, args, &[]);
        assert_eq!(o.status.code(), Some(3), "{args:?}");
        assert!(!out.exists(), "{args:?}");
    }
}

/// A fake `claude` for `--pre-hook` (spec 099 section 5, 2026-12-06). It
/// answers `--version`, reads the case from the marker its prompt names and
/// the hook's command from `--settings`, and answers as a provider that
/// rejects the first three calls before its hook stage, runs the fourth,
/// whose output imitates the rejection, through the hook, and rejects the
/// fifth, the schema-invalid `Monitor` call of spec 148, before its hook
/// stage. For spec 163 it answers the sixth, `bash`, with the case hint, and
/// in the seventh runs the `Read` of `g.txt` through the hook and refuses
/// the `Edit` for repeated text. Each session must be given one turn, and
/// the seventh two.
const FAKE_PRE_HOOK: &str = r#"#!/bin/sh
case "$1" in --version) echo "2.1.400 (Claude Code)"; exit 0 ;; esac
settings=""; turns=""
while [ "$#" -gt 0 ]; do case "$1" in --settings) settings="$2"; shift ;; --max-turns) turns="$2"; shift ;; esac; shift; done
prompt=$(/bin/cat)
marker=$(printf '%s' "$prompt" | /usr/bin/grep -o '[a-f]\.marker' | /usr/bin/head -n 1)
case "$prompt" in *select:Monitor*) marker=e.marker ;; *g.txt*) marker=g.txt ;; esac
cmd=$(/usr/bin/sed -n 's/.*"command":"\([^"]*\)".*/\1/p' "$settings")
tool=Bash; [ "$marker" = a.marker ] && tool=statecraft_absent_tool; [ "$marker" = e.marker ] && tool=Monitor
[ "$marker" = f.marker ] && tool=bash
echo '{"type":"system","subtype":"init","cwd":"'"$PWD"'","session_id":"s","tools":["Bash","Read","Monitor","Edit"],"claude_code_version":"2.1.400"}'
if [ "$marker" = g.txt ]; then
  [ "$turns" = 2 ] || exit 9
  echo '{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_0","name":"Read","input":{}}]},"session_id":"s"}'
  echo '{"tool_name":"Read","tool_use_id":"toolu_0","tool_input":{}}' | ( eval "exec $cmd" ) > /dev/null 2>&1
  echo '{"type":"user","parent_tool_use_id":null,"tool_use_result":{"file":{}},"tool_result_meta":[{"id":"toolu_0","permission_decision":{"decision":"accept"}}],"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_0","content":"1 repeated line"}]},"session_id":"s"}'
  echo '{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Edit","input":{}}]},"session_id":"s"}'
  echo '{"type":"user","parent_tool_use_id":null,"tool_use_result":"Error: Found 2 matches of the string to replace, but replace_all is false.","tool_result_meta":[{"id":"toolu_1","file_refusal":{"matches":2}}],"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"<tool_use_error>Found 2 matches of the string to replace, but replace_all is false.</tool_use_error>","is_error":true}]},"session_id":"s"}'
  echo '{"type":"result","subtype":"error_max_turns","is_error":false,"session_id":"s"}'
  exit 0
fi
[ "$turns" = 1 ] || exit 9
echo '{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_1","name":"'"$tool"'","input":{}}]},"session_id":"s"}'
wrap() { echo '{"type":"user","parent_tool_use_id":null,"tool_use_result":"Error: '"$1"'","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"<tool_use_error>'"$1"'</tool_use_error>","is_error":true}]},"session_id":"s"}'; }
case "$marker" in
  a.marker) wrap "Error: No such tool available: statecraft_absent_tool" ;;
  b.marker) wrap "InputValidationError: timeout is not a number" ;;
  c.marker) wrap "Blocked: sleep 30 followed by: touch c.marker" ;;
  e.marker) wrap "InputValidationError: Monitor failed due to the following issue:" ;;
  f.marker) wrap "Error: No such tool available: bash. Tool names are case-sensitive: call Bash instead." ;;
  d.marker)
    echo '{"tool_name":"Bash","tool_use_id":"toolu_1","tool_input":{}}' | ( eval "exec $cmd" ) > /dev/null 2>&1
    touch d.marker
    printf '%s\n' '{"type":"user","parent_tool_use_id":null,"tool_use_result":{"stdout":"x","stderr":""},"tool_result_meta":[{"id":"toolu_1","permission_decision":{"decision":"accept"}}],"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"Exit code 1\n<tool_use_error>Error: No such tool available: statecraft_absent_tool</tool_use_error>","is_error":true}]},"session_id":"s"}'
    ;;
esac
echo '{"type":"result","subtype":"error_max_turns","is_error":false,"session_id":"s"}'
"#;

/// Spec 099 section 5, 2026-12-06, and specs 148 and 163 section 3.1: the
/// seven cases are measured, each recording whether the hook ran for its
/// calls, what the stream shows about each call's result, and whether its
/// effect happened.
#[test]
fn pre_hook_measures_the_seven_cases_and_what_the_stream_shows() {
    let bin = tempfile::tempdir().unwrap();
    let script = bin.path().join("claude");
    fs::write(&script, FAKE_PRE_HOOK).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("pre-hook");
    let o = Command::new(binary())
        .args([
            "provider",
            "capture",
            &out.display().to_string(),
            "--pre-hook",
        ])
        .arg("--json")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", report(&o));
    let value: Value =
        serde_json::from_str(&fs::read_to_string(out.join("pre-hook.json")).unwrap()).unwrap();
    assert_eq!(value["kind"], "pre-hook");
    assert_eq!(value["provider"]["version"], "2.1.400");
    let cases = value["cases"].as_array().unwrap();
    let names: Vec<&str> = cases.iter().map(|c| c["case"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "unknown-tool",
            "invalid-input",
            "validation-blocked",
            "forged-error",
            "schema-invalid",
            "case-hint",
            "repeated-edit"
        ]
    );
    for (case, (class, hook, effect)) in cases.iter().zip([
        ("unknown-tool", false, false),
        ("input-invalid", false, false),
        ("blocked", false, false),
        ("", true, true),
        ("input-invalid", false, false),
        ("unknown-tool", false, false),
        ("edit-refused", false, false),
    ]) {
        assert!(case["notMeasured"].is_null(), "{case}");
        // The asked-for call is the case's last.
        let call = case["calls"].as_array().unwrap().last().unwrap();
        assert_eq!(call["hookRan"], hook, "{case}");
        assert_eq!(case["effect"], effect, "{case}");
        let result = &call["seen"]["result"];
        assert_eq!(result["isError"], true, "{case}");
        if hook {
            assert_eq!(result["kind"], "error", "{case}");
            assert_eq!(result["permissionDecision"], true, "{case}");
            assert_eq!(
                call["structure"]["detail"],
                serde_json::json!(["stderr", "stdout"])
            );
        } else {
            assert_eq!(result["kind"], "provider-error", "{case}");
            assert_eq!(result["errorClass"], class, "{case}");
            assert_eq!(result["permissionDecision"], false, "{case}");
            assert_eq!(call["structure"]["detail"], "string", "{case}");
        }
    }
    assert_eq!(cases[0]["calls"][0]["seen"]["offered"], false);
    assert_eq!(cases[3]["calls"][0]["seen"]["offered"], true);
    // Spec 148: the schema-invalid case calls Monitor, and its committed
    // stream keeps Monitor named in the tool list, so that it was offered
    // reads back; another case's stream does not name it.
    // Spec 148 section 3.1: the fifth case is one Monitor call.
    assert_eq!(cases[4]["tool"], "Monitor");
    assert_eq!(cases[4]["calls"].as_array().unwrap().len(), 1);
    assert_eq!(cases[4]["calls"][0]["tool"], "Monitor");
    assert_eq!(cases[4]["calls"][0]["seen"]["offered"], true);
    let init = |case: &str| -> Value {
        let text = fs::read_to_string(out.join(format!("{case}.jsonl"))).unwrap();
        serde_json::from_str(text.lines().next().unwrap()).unwrap()
    };
    assert_eq!(
        init("schema-invalid")["tools"],
        serde_json::json!(["Bash", "Read", "Monitor", "Edit"])
    );
    // The fake offers `["Bash", "Read", "Monitor", "Edit"]` in every case.
    // The committed stream is redacted: the verbatim tools (`Bash`, `Read`,
    // `Edit`) stay first in their order, and a name the case does not keep,
    // here `Monitor`, becomes the placeholder `tool-1`. Only the case's own
    // tool is kept beside them, so `Monitor` is named in the schema-invalid
    // stream and nowhere else.
    assert_eq!(
        init("unknown-tool")["tools"],
        serde_json::json!(["Bash", "Read", "Edit", "tool-1"])
    );
    // Spec 163 section 3.1: the case-hint call is one call to `bash`, not
    // offered, answered with the hint.
    assert_eq!(cases[5]["tool"], "bash");
    assert_eq!(cases[5]["marker"], "f.marker");
    assert_eq!(cases[5]["calls"].as_array().unwrap().len(), 1);
    assert_eq!(cases[5]["calls"][0]["seen"]["offered"], false);
    // The repeated edit: a Read the hook ran for, then the refused Edit,
    // and the file's bytes unchanged, which is no effect.
    let edit = &cases[6];
    assert_eq!(edit["tool"], "Edit");
    assert_eq!(edit["marker"], "g.txt");
    assert_eq!(edit["calls"].as_array().unwrap().len(), 2);
    assert_eq!(edit["calls"][0]["tool"], "Read");
    assert_eq!(edit["calls"][0]["hookRan"], true);
    assert_eq!(edit["calls"][1]["tool"], "Edit");
    assert_eq!(
        edit["calls"][1]["seen"]["result"]["notes"],
        serde_json::json!(["file_refusal"])
    );
    assert_eq!(edit["fileUnchanged"], true);
    assert_eq!(edit["hookRanFor"], serde_json::json!(["toolu_0"]));
    assert!(cases[..6].iter().all(|c| c.get("fileUnchanged").is_none()));
    let mut names: Vec<String> = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected = vec!["pre-hook.json".to_string()];
    for case in [
        "unknown-tool",
        "invalid-input",
        "validation-blocked",
        "forged-error",
        "schema-invalid",
        "case-hint",
        "repeated-edit",
    ] {
        expected.push(format!("{case}.hook.log"));
        expected.push(format!("{case}.jsonl"));
    }
    expected.sort();
    assert_eq!(names, expected);
}

/// `--pre-hook` takes no value and is not given with another measurement.
#[test]
fn pre_hook_with_another_measurement_is_a_usage_error() {
    let bin = fake_hold();
    let parent = tempfile::tempdir().unwrap();
    let out = parent.path().join("pre-hook");
    for args in [
        &["--pre-hook", "--hook-failure"][..],
        &["--hook-hold", "1", "--pre-hook"],
        &["--pre-hook", "--pre-hook"],
    ] {
        let o = hold(bin.path(), &out, args, &[]);
        assert_eq!(o.status.code(), Some(3), "{args:?}");
        assert!(!out.exists(), "{args:?}");
    }
}

/// Spec 004 section 5, 2026-12-31: a signal that ends `provider capture` ends
/// the provider it runs, in a scenario and in a hook measurement.
#[test]
fn a_signal_to_provider_capture_ends_its_provider() {
    for (measure, mark) in [
        (&[][..], "sleep 3145"),
        (&["--hook-hold", "60"][..], "sleep 3146"),
    ] {
        let bin = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let script = bin.path().join("claude");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '{VERSION} (Claude Code)'; exit 0; fi\n/bin/{mark}\n"
        );
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let run = Command::new(binary())
            .args(["provider", "capture"])
            .arg(out.path().join("captures"))
            .args(measure)
            .arg("--json")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
            .env("HOME", bin.path())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        interrupt::assert_ends_what_it_holds(run, mark, "TERM", 15);
    }
}
