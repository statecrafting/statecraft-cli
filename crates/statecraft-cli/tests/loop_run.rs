//! Spec 083 sections 3.3 to 3.15 through the built binary: `loop run` admits
//! or refuses an invocation, takes the base, picks the ready spec and drives
//! it through the verbs' own entry points to a recorded end, stops in a
//! named state, and resumes from the record.
//!
//! Nothing reaches a provider or the network. The builder and the judges are
//! one script, as in `review_run.rs`: launched with the built-in tool set
//! flag it is a judge and sources `judge.sh`; otherwise it replays a recorded
//! stream. `origin` is a local bare repository, reached by the operator's
//! `git` through a wrapper that answers `remote get-url origin` with a GitHub
//! URL. `gh` is the shared scripted one (`support/delivery_gh.rs`), which
//! records each call; reading a merged pull request from it also moves
//! `origin`'s `main` to the delivered commit, as a merge queue that
//! fast-forwards would, and tells the producer stub that the spec is no
//! longer ready, as spec 085's completion mark would. The same script
//! answers what `land status`, `land arm` and `land wait` read, from one
//! state of the pull request, so the land stage runs end to end.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

#[path = "support/otlp.rs"]
mod otlp;

#[path = "support/interrupt.rs"]
mod interrupt;

use serde_json::{Value, json};
use statecraft_run::loop_record;
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use std::path::Path;
use std::process::{Command, Output};

const RUN: &str = "107-x";

const PRODUCER: &str = concat!(
    r#"#!/bin/sh
here="$(dirname "$0")"
status="$(/bin/cat "$here/status" 2>/dev/null || echo approved)"
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json')
    if [ -f "$here/merged" ] && [ ! -f "$here/keep-ready" ]; then echo '{"ready":[],"blocked":[]}'
    else printf '{"ready":[{"id":"107-x","status":"%s","title":"with obligations"}],"blocked":[]}\n' "$status"; fi ;;
  'registry list --json') printf '{"items":[{"id":"107-x","status":"%s","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}\n' "$status" ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":["%s"],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' "$(/bin/cat "$here/suite")" $2 ;;
"#,
    include_str!("support/scope_arm.sh"),
    r#"  'delta --base '*' --head '*' --json')
    changes="$(git diff --name-only "$3" "$5" | /usr/bin/sed 's/.*/{"path":"&","change":"modified","classes":["implementation"]}/' | /usr/bin/paste -sd, -)"
    printf '{"exitCode":0,"ok":true,"report":{"schemaVersion":"0.1.0","tool":{"name":"spec-spine","version":"0.22.0"},"classifiedUnder":"base","base":"%s","mergeBase":"%s","head":"%s","changes":[%s],"counts":{},"priorPolicy":{"required":false,"classes":[]}},"schemaVersion":"0.6.0","verb":"delta"}' "$3" "$3" "$5" "$changes" ;;
  'registry closure --help') exit 0 ;;
  'registry closure --request - --json') /bin/cat > /dev/null; /bin/cat "$here/closure-answer" ;;
  *) exit 3 ;;
esac
"#
);

const PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
here="$(dirname "$0")"
case " $* " in
  *" --tools "*) prompt="$(/bin/cat)"; . "$here/judge.sh"; exit 0 ;;
esac
settings=""
while [ "$#" -gt 0 ]; do
  case "$1" in --settings) settings="$2"; shift ;; esac
  shift
done
/bin/cat > /dev/null
echo launched >> launches.txt
printf work > session-work.txt
if [ -f "$here/hold" ]; then
  printf '%s' "$$" > provider.partial && /bin/mv provider.partial provider.pid
  while :; do /bin/sleep 0.1; done
fi
mode="$(/usr/bin/sed -n 's/.*"defaultMode": *"\([^"]*\)".*/\1/p' "$settings" 2>/dev/null | /usr/bin/sed -n '1p')"
case "$mode" in *[!A-Za-z]*) mode="" ;; esac
if [ -n "$mode" ]; then
  /usr/bin/sed "s/\"permissionMode\":\"[^\"]*\"/\"permissionMode\":\"$mode\"/" "$here/native.jsonl"
else
  /bin/cat "$here/native.jsonl"
fi
"#;

/// A judge answers `no-findings`; with `findings-once` there, it answers
/// `findings` for a candidate the builder has made once. A judge reads and
/// writes nothing else, so the count is the candidate's own.
const JUDGE: &str = r#"
attempts="$(/usr/bin/wc -l < launches.txt 2>/dev/null | /usr/bin/tr -d ' ')"
if [ -f "$here/findings-once" ] && [ "${attempts:-0}" -le 1 ]; then
  /bin/cat "$here/judge-findings.jsonl"
else
  /bin/cat "$here/judge.jsonl"
fi
"#;

const SPEC: &str = "# 107: with obligations\n\nR-1: the session leaves one file.\n";

fn git(at: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn judge_stream(block: &Value) -> String {
    let session = "judge-session-1";
    let text = format!("I read the candidate.\n\n```json\n{block}\n```\n");
    [
        json!({"type": "system", "subtype": "init", "session_id": session,
               "claude_code_version": "2.1.267",
               "model": "judge-model", "tools": ["Glob", "Grep", "Read"]}),
        json!({"type": "assistant", "session_id": session,
               "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}}),
        json!({"type": "result", "subtype": "success", "is_error": false, "num_turns": 1,
               "permission_denials": [], "session_id": session, "total_cost_usd": 0.01,
               "terminal_reason": "completed", "stop_reason": "end_turn"}),
    ]
    .iter()
    .map(|e| format!("{e}\n"))
    .collect()
}

fn loop_member() -> Value {
    json!({"max_runs": 5, "wait_seconds": 60, "work_order": {}})
}

fn policy() -> Value {
    json!({"decision": {"mode": "policy", "requires": ["spec-conformance"]}})
}

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
    operator_home: tempfile::TempDir,
}

impl Fixture {
    /// A registered, armed repository on `main`, pushed to a bare `origin`,
    /// whose base commits `project` as its declaration's project block.
    fn with_project(project: Value) -> Self {
        let f = Self {
            target: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
            bin: tempfile::tempdir().unwrap(),
            operator_home: tempfile::tempdir().unwrap(),
        };
        std::fs::write(f.operator_home.path().join(".claude.json"), "{}").unwrap();
        let t = f.target.path();
        git(t, &["init", "--quiet", "-b", "main"]);
        git(t, &["config", "user.name", "fixture"]);
        git(t, &["config", "user.email", "fixture@example.com"]);
        git(t, &["config", "commit.gpgsign", "false"]);
        std::fs::write(t.join("source.txt"), "base").unwrap();
        std::fs::write(t.join("Makefile"), "all:\n\ttrue\n").unwrap();
        std::fs::create_dir_all(t.join("specs").join(RUN)).unwrap();
        std::fs::write(t.join("specs").join(RUN).join("spec.md"), SPEC).unwrap();
        f.declare(&project);
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", "fixture base"]);
        let b = f.bin.path();
        git(b, &["init", "--quiet", "--bare", "origin.git"]);
        let origin = b.join("origin.git");
        git(t, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(t, &["push", "--quiet", "origin", "HEAD:refs/heads/main"]);
        let script = |name: &str, body: &str| {
            statecraft_adapter::fixture::install_script(&b.join(name), body, 0o755).unwrap();
        };
        script("spec-spine", PRODUCER);
        script("claude", PROVIDER);
        delivery_gh::install(b);
        let real = Command::new("which").arg("git").output().unwrap();
        let real = String::from_utf8(real.stdout).unwrap();
        script(
            "git",
            &format!(
                "#!/bin/sh\nhere=\"$(dirname \"$0\")\"\ncase \"$*\" in\n  'remote get-url origin') echo git@github.com:o/r.git; exit 0 ;;\n  push*) printf 'git %s\\n' \"$*\" >> \"$here/calls\"\n         if [ -f \"$here/push-failure\" ]; then echo 'fatal: unreachable' >&2; exit 128; fi ;;\nesac\nexec '{}' \"$@\"\n",
                real.trim()
            ),
        );
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl"),
            b.join("native.jsonl"),
        )
        .unwrap();
        std::fs::write(
            b.join("closure-answer"),
            json!({"digest": "d1", "schemaVersion": "0.6.0", "members": [
                {"kind": "spec", "spec": RUN, "contentHash": "h"},
                {"kind": "obligation", "spec": RUN, "id": "R-1", "obligationKind": "requirement",
                 "text": "t", "anchor": "a", "sectionDigest": "s1"}]})
            .to_string(),
        )
        .unwrap();
        std::fs::write(b.join("suite"), "true").unwrap();
        std::fs::write(b.join("judge.sh"), JUDGE).unwrap();
        std::fs::write(
            b.join("judge.jsonl"),
            judge_stream(&json!({"verdict": "no-findings", "findings": []})),
        )
        .unwrap();
        std::fs::write(
            b.join("judge-findings.jsonl"),
            judge_stream(
                &json!({"verdict": "findings", "findings": [{"path": "session-work.txt",
                "line": 1, "severity": "critical", "summary": "the file is not what R-1 asks"}]}),
            ),
        )
        .unwrap();
        f.pull_request(json!({"state": "closed", "merged": true, "merge_commit_sha": "abc123"}));
        let root = f.root();
        assert!(
            f.cli(&["project", "register", &root])
                .status
                .code()
                .unwrap()
                <= 1
        );
        assert_eq!(f.cli(&["project", "arm", &root]).status.code(), Some(0));
        f
    }

    /// The fixture every pass uses: a policy that decides, a landing default
    /// branch and a committed `loop` member.
    fn new() -> Self {
        Self::with_project(json!({
            "commands": ["true", "false"],
            "landing": {"default_branch": "main"},
            "review": policy(),
            "loop": loop_member(),
        }))
    }

    /// [`Fixture::new`], with the landing policy `land status` reads, so the
    /// land stage reads the delivered pull request's action.
    fn landing() -> Self {
        Self::with_project(json!({
            "commands": ["true", "false"],
            "landing": {"default_branch": "main",
                        "stack": {"depth": 1, "depth_by_spec": {}, "max_stacked": 1}},
            "review": policy(),
            "loop": loop_member(),
        }))
    }

    fn declare(&self, project: &Value) {
        let t = self.target.path();
        std::fs::create_dir_all(t.join(".statecraft")).unwrap();
        std::fs::write(
            t.join(".statecraft/environment.json"),
            json!({"version": 2,
                   "pins": {"product": "0.0.0", "spec_spine": "unpinned", "adapters": {}},
                   "project": project})
            .to_string(),
        )
        .unwrap();
    }

    fn pull_request(&self, value: Value) {
        std::fs::write(self.bin.path().join("pr-7.json"), value.to_string()).unwrap();
    }

    fn root(&self) -> String {
        self.target.path().display().to_string()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"));
        command
            .args(args)
            .env_clear()
            .env(
                "STATECRAFT_HOME",
                provider_token::with_token(self.home.path()),
            )
            .env("HOME", self.operator_home.path())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.bin.path().display()),
            )
            .env("USER", "fixture-operator");
        command
    }

    fn cli(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn json_of(out: &Output) -> Value {
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        json_naming::payload(&v).clone()
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.cli(&args);
        (out.status.code().unwrap(), Self::json_of(&out))
    }

    /// `loop run <root> bart`, with `extra`.
    fn loop_run(&self, extra: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = vec!["loop", "run", root.as_str(), "bart"];
        args.extend(extra);
        self.json(&args)
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn records(&self) -> usize {
        self.chain().records().len()
    }

    /// The step words the loop records hold, in chain order.
    fn steps(&self) -> Vec<String> {
        loop_record::fold(&self.chain())
            .steps
            .iter()
            .map(|s| s.intent.step.clone())
            .collect()
    }

    /// The argument vector of the last step named `step`.
    fn argv(&self, step: &str) -> Vec<String> {
        loop_record::fold(&self.chain())
            .steps
            .iter()
            .rev()
            .find(|s| s.intent.step == step)
            .map(|s| s.intent.argv.clone())
            .unwrap_or_default()
    }

    /// The commit the run's delivery pushed.
    fn delivered_head(&self) -> String {
        git(
            &self.bin.path().join("origin.git"),
            &["rev-parse", "refs/heads/statecraft/107-x/1"],
        )
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.bin.path().join("calls")).unwrap_or_default()
    }

    /// `review show`'s `next`, its answer held to the naming rule.
    fn next(&self) -> Value {
        let root = self.root();
        self.json(&["review", "show", &root, RUN]).1["next"].clone()
    }
}

fn stop(answer: &Value) -> (&str, Option<&str>) {
    (
        answer["stop"]["word"].as_str().unwrap(),
        answer["stop"]["reason"].as_str(),
    )
}

// ------------------------------------------------------------- admission

/// Section 3.3, each refusal in order: exit 2 and nothing appended.
#[test]
fn admission_refuses_inside_a_run_attempt_unarmed_and_halted_appending_nothing() {
    let f = Fixture::new();
    let root = f.root();
    for key in ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"] {
        let out = f
            .command(&["loop", "run", &root, "bart", "--json"])
            .env(key, "")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let answer = Fixture::json_of(&out);
        assert_eq!(stop(&answer), ("refused", Some("inside-run-attempt")));
    }
    assert_eq!(
        f.cli(&["halt", &root, "--scope", "dispatch", "ops", "pause"])
            .status
            .code(),
        Some(0)
    );
    let before = f.records();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("halted", Some("dispatch"))),
        "{answer}"
    );
    let detail = answer["stop"]["detail"].as_str().unwrap();
    assert!(
        detail.contains("ops") && detail.contains("pause"),
        "{detail}"
    );
    assert_eq!(f.records(), before);
    assert_eq!(
        f.cli(&["resume", &root, "ops", "go"]).status.code(),
        Some(0)
    );

    assert_eq!(f.cli(&["project", "disarm", &root]).status.code(), Some(0));
    let before = f.records();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (2, ("not-armed", None)), "{answer}");
    assert_eq!(f.records(), before);
    assert!(f.calls().is_empty(), "nothing reached the remote");
}

/// Sections 3.2 and 3.15: no member, or one without `work_order`, refuses
/// `not-configured` naming it; `--max-runs` may lower the bound and never
/// raise it.
#[test]
fn admission_refuses_a_missing_or_partial_loop_member_and_a_raised_bound() {
    let f = Fixture::with_project(json!({"landing": {"default_branch": "main"}}));
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("not-configured", Some("loop"))),
        "{answer}"
    );

    let g = Fixture::with_project(json!({"loop": {"max_runs": 5, "wait_seconds": 60}}));
    let (code, answer) = g.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("not-configured", Some("loop.work_order"))),
        "{answer}"
    );

    let h = Fixture::new();
    let (code, answer) = h.loop_run(&["--max-runs", "9"]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("loop.max_runs"))),
        "{answer}"
    );
    assert!(
        answer["stop"]["detail"]
            .as_str()
            .unwrap()
            .contains("project-requirement")
    );
    for f in [&f, &g, &h] {
        assert!(loop_record::fold(&f.chain()).steps.is_empty());
    }
}

/// Spec 116 section 3.2: a committed question policy whose judge names an
/// adapter no question judge of this build runs through refuses the loop at
/// admission, under the reason `run` would give, before the base is taken:
/// nothing is appended and nothing reaches the remote.
#[test]
fn admission_refuses_a_question_policy_naming_a_codex_judge() {
    let f = Fixture::with_project(json!({
        "commands": ["true", "false"],
        "landing": {"default_branch": "main"},
        "review": policy(),
        "loop": loop_member(),
        "questions": {
            "rules": [{"tool": "write", "path": "**/Cargo.toml", "answer": "judge"}],
            "judge": {"adapter": "codex"}
        },
    }));
    let before = f.records();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("question-judge-unavailable"))),
        "{answer}"
    );
    let detail = answer["stop"]["detail"].as_str().unwrap();
    assert!(
        detail.contains("judge.adapter") && detail.contains("codex"),
        "{detail}"
    );
    assert_eq!(f.records(), before);
    assert!(f.calls().is_empty(), "nothing reached the remote");
}

/// Section 3.3: a second invocation while one holds the loop lock, and a
/// live attempt, each refuse.
#[test]
fn admission_refuses_while_the_loop_lock_is_held_and_while_an_attempt_is_live() {
    let f = Fixture::new();
    let held = statecraft_run::lock::try_acquire_loop(f.home.path(), f.target.path()).unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("loop-held"))),
        "{answer}"
    );
    drop(held);

    // An attempt with an intent and no outcome: what a driver killed while
    // it launched leaves (section 3.10 rule 2).
    let mut chain = f.chain();
    let base = git(f.target.path(), &["rev-parse", "HEAD"]);
    chain
        .append(
            "fixture-intent",
            "2026-12-04T00:00:00Z",
            &Entry {
                kind: Kind::Intent,
                run_id: RUN.into(),
                attempt: 1,
                subject: statecraft_run::session::INTENT_SUBJECT.into(),
                idempotency_key: None,
                detail: json!({"baseCommit": base}),
                effect_id: Identity::Absent,
            },
        )
        .unwrap();
    let before = f.records();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("live-attempt"))),
        "{answer}"
    );
    assert!(answer["stop"]["detail"].as_str().unwrap().contains(RUN));
    assert_eq!(f.records(), before);
}

// ------------------------------------------------------------- iteration

/// V-1: one invocation takes the ready spec through every step to a merged
/// and recorded pull request with no human act, fast-forwards the base to
/// the merge, and takes the next, which is none.
#[test]
fn iteration_takes_a_ready_spec_to_a_merged_and_recorded_pull_request() {
    let f = Fixture::new();
    let base = git(f.target.path(), &["rev-parse", "HEAD"]);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(
        f.steps(),
        [
            "base",
            "run",
            "accept",
            "judge",
            "decide",
            "deliver",
            "land-record",
            "base"
        ]
    );
    let iterations = answer["iterations"].as_array().unwrap();
    assert_eq!(iterations.len(), 1, "{answer}");
    let it = &iterations[0];
    assert_eq!(it["ended"]["word"], "done");
    assert_eq!(it["spec"], RUN);
    assert_eq!(it["origin"], "started");
    assert_eq!(it["operator"], "bart");
    assert_eq!(it["pullRequest"], 7);
    assert_eq!(it["mergeCommit"], "abc123");
    assert_eq!(it["humanActs"], json!([]), "{it}");
    assert!(it["workOrderDigest"].is_string());
    assert_eq!(answer["configuration"]["workOrder"]["mode"], "defaulted");
    assert_eq!(answer["configuration"]["maxRuns"]["value"], 5);
    // The base moved to the merge, by a fast-forward of the clean default
    // branch, and only then was the ready set read again.
    let head = git(f.target.path(), &["rev-parse", "HEAD"]);
    assert_ne!(head, base);
    assert_eq!(git(f.target.path(), &["rev-parse", "HEAD^"]), base);
    assert_eq!(
        git(f.target.path(), &["symbolic-ref", "HEAD"]),
        "refs/heads/main"
    );
    let calls = f.calls();
    assert_eq!(calls.matches("-X POST").count(), 1, "{calls}");
    assert!(
        !calls.contains("pr merge") && !calls.contains("--force"),
        "{calls}"
    );
    // Every step is closed with its exit code.
    let fold = loop_record::fold(&f.chain());
    assert!(fold.open_steps().is_empty());
    // `loop show` reads it back.
    let root = f.root();
    let (code, shown) = f.json(&["loop", "show", &root]);
    assert_eq!(code, 0);
    assert_eq!(shown["invocations"][0]["operator"], "bart");

    // A second invocation finds nothing ready and starts nothing.
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(f.calls().matches("-X POST").count(), 1);
}

/// Section 3.5: a policy hold with a finding is `rework`, and the driver
/// invokes `run --rework`; the reworked attempt is judged, decided and
/// delivered.
#[test]
fn iteration_reworks_a_held_run_and_delivers_the_reworked_attempt() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("findings-once"), "").unwrap();
    let (code, answer) = f.loop_run(&["--max-runs", "1"]);
    assert_eq!((code, stop(&answer)), (0, ("bound", None)), "{answer}");
    assert_eq!(
        f.steps(),
        [
            "base",
            "run",
            "accept",
            "judge",
            "decide",
            "rework",
            "accept",
            "judge",
            "decide",
            "deliver",
            "land-record"
        ]
    );
    assert_eq!(answer["iterations"][0]["ended"]["word"], "done");
    assert!(f.calls().contains("statecraft/107-x/2"), "{}", f.calls());
}

/// Spec 087 section 3.8: `land record` appends the failed outer result of
/// the delivered head, `next` leaves the land stage for `decide` and then
/// `rework`, and the reworked attempt is redelivered to the same pull
/// request, which merges. Under `redelivery.mode` `operator` the same
/// result is a person's.
#[test]
fn iteration_reworks_a_failed_delivery_onto_the_same_pull_request() {
    let mut review = policy();
    review["redelivery"] = json!({"mode": "policy"});
    let f = Fixture::with_project(json!({
        "commands": ["true", "false"],
        "landing": {"default_branch": "main"},
        "review": review,
        "loop": loop_member(),
    }));
    let failing = |f: &Fixture| {
        let bin = f.bin.path();
        delivery_gh::open(bin, false);
        delivery_gh::review(
            bin,
            "findings",
            json!([{"path": "session-work.txt", "line": 1, "severity": "high",
                    "summary": "the file is not what R-1 asks"}]),
        );
    };
    failing(&f);
    delivery_gh::after_body_edit(f.bin.path(), &delivery_gh::merged());
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(
        f.steps(),
        [
            "base",
            "run",
            "accept",
            "judge",
            "decide",
            "deliver",
            "land-record",
            "decide",
            "rework",
            "accept",
            "judge",
            "decide",
            "deliver",
            "land-record",
            "base"
        ]
    );
    assert_eq!(answer["iterations"][0]["ended"]["word"], "done", "{answer}");
    assert_eq!(answer["iterations"][0]["pullRequest"], 7);
    let calls = f.calls();
    assert_eq!(calls.matches("-X POST").count(), 1, "{calls}");
    assert_eq!(calls.matches("-X PATCH").count(), 1, "{calls}");
    assert!(!calls.contains("statecraft/107-x/2"), "{calls}");
    assert_eq!(f.next(), "done");

    // No `redelivery` member: the driver stops for a person, with the reason.
    let g = Fixture::new();
    failing(&g);
    let (code, answer) = g.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("delivery-failed"))),
        "{answer}"
    );
    assert_eq!(g.steps().last().map(String::as_str), Some("land-record"));
    assert!(!g.calls().contains("-X PATCH"));
}

// ------------------------------------------------------------------ stops

/// Section 3.15: a ready set holding only a `draft` the policy excludes is
/// `idle`, exit 0, and no run is started.
#[test]
fn stop_idle_when_only_an_excluded_draft_is_ready() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("status"), "draft").unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(f.steps(), ["base"]);
    assert!(answer["iterations"].as_array().unwrap().is_empty());
}

/// Section 3.15: a failed suite is `not-accepted`, and a later invocation
/// does not run `accept` again; mode `operator` is never decided by the
/// driver.
#[test]
fn stop_operator_required_on_a_failed_suite_and_under_mode_operator() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("not-accepted"))),
        "{answer}"
    );
    assert_eq!(answer["stop"]["spec"], RUN);
    let (code, again) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&again)),
        (1, ("operator-required", Some("not-accepted")))
    );
    assert_eq!(f.steps().iter().filter(|s| *s == "accept").count(), 1);
    assert_eq!(f.steps().iter().filter(|s| *s == "run").count(), 1);

    let g = Fixture::with_project(json!({
        "commands": ["true", "false"],
        "landing": {"default_branch": "main"},
        "review": {"decision": {"mode": "operator"}},
        "loop": loop_member(),
    }));
    let (code, answer) = g.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("mode-operator"))),
        "{answer}"
    );
    assert!(!g.steps().contains(&"decide".to_string()));
}

/// Spec 106 section 3.1, as spec 083 section 3.15 requires: a run whose
/// attempt did not complete stops `operator-required`,
/// `attempt-not-completed`, and `accept` is never invoked for it; a later
/// invocation stops the same way and starts nothing.
#[test]
fn attempt_not_completed_stops_the_loop_before_accept() {
    let f = Fixture::new();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream/denied.jsonl"),
        f.bin.path().join("native.jsonl"),
    )
    .unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("attempt-not-completed"))),
        "{answer}"
    );
    assert_eq!(answer["stop"]["run"], RUN);
    let runs = statecraft_run::session::runs(&f.chain());
    let run = runs.iter().find(|r| r.id == RUN).unwrap();
    let outcome = run.attempts.last().unwrap().outcome;
    assert!(
        outcome.is_some_and(|o| o != statecraft_run::attempt::Outcome::Completed),
        "{outcome:?}"
    );
    assert_eq!(f.steps(), ["base", "run"]);
    let root = f.root();
    let (_, shown) = f.json(&["review", "show", &root, RUN]);
    assert_eq!(shown["next"], "operator", "{shown}");
    assert_eq!(shown["nextReason"], "attempt-not-completed", "{shown}");
    assert_eq!(shown["acceptance"], "not-recorded", "{shown}");
    // Spec 214 section 3.2: nothing of its work is removed either.
    let left = (f.target.path().join(".statecraft/state/workspaces"))
        .join(RUN)
        .join("left.txt");
    std::fs::write(&left, "left").unwrap();

    let (code, again) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&again)),
        (1, ("operator-required", Some("attempt-not-completed"))),
        "{again}"
    );
    assert_eq!(f.steps(), ["base", "run", "base"]);
    assert!(left.is_file());
}

/// Spec 004 section 5, 2026-12-30: a signal that ends `loop run` during a
/// `run` step ends the step's provider first. The attempt is recorded
/// `interrupted`, the step has its outcome, and the loop stops as it does for
/// any attempt that did not complete: nothing further is started.
#[test]
fn a_signal_during_a_run_step_ends_its_provider_and_stops_the_loop() {
    for signal in ["INT", "TERM", "HUP"] {
        let f = Fixture::new();
        std::fs::write(f.bin.path().join("hold"), "").unwrap();
        let root = f.root();
        let run = f
            .command(&["loop", "run", &root, "bart", "--json"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let file = f
            .target
            .path()
            .join(".statecraft/state/workspaces")
            .join(RUN)
            .join("provider.pid");
        let started = std::time::Instant::now();
        let group: u32 = loop {
            if let Ok(pid) = std::fs::read_to_string(&file) {
                break pid.parse().unwrap();
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(90),
                "the provider never started"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        interrupt::send(run.id(), signal);
        interrupt::try_send(run.id(), signal);
        let out = interrupt::ended(run, group);
        let lives = interrupt::group_lives(group);
        interrupt::end_group(group);
        assert!(!lives, "SIG{signal} left the provider running");
        let answer = Fixture::json_of(&out);
        assert_eq!(
            (out.status.code(), stop(&answer)),
            (
                Some(1),
                ("operator-required", Some("attempt-not-completed"))
            ),
            "SIG{signal}: {answer}"
        );
        let runs = statecraft_run::session::runs(&f.chain());
        let run = runs.iter().find(|r| r.id == RUN).unwrap();
        assert_eq!(
            run.attempts.last().unwrap().outcome,
            Some(statecraft_run::attempt::Outcome::Interrupted)
        );
        assert_eq!(f.steps(), ["base", "run"]);
    }
}

/// Spec 004 section 5, 2026-12-31: during a `judge` step no attempt is held,
/// so the signal ends `loop run` itself, and the judge with it.
#[test]
fn a_signal_during_a_judge_step_ends_the_judge() {
    let f = Fixture::new();
    let mark = "sleep 3147";
    std::fs::write(f.bin.path().join("judge.sh"), format!("/bin/{mark}\n")).unwrap();
    let run = f
        .command(&["loop", "run", &f.root(), "bart", "--json"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    interrupt::assert_ends_what_it_holds(run, mark, "INT", 2);
}

impl Fixture {
    /// Replay a recorded stream from the adapter's test data.
    fn stream(&self, name: &str) {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../statecraft-adapter-claude-code/testdata/stream")
                .join(name),
            self.bin.path().join("native.jsonl"),
        )
        .unwrap();
    }

    /// Record a question on attempt 1 and expire it for `why`, as the
    /// supervisor's desk does (spec 080 sections 3.4 and 3.6).
    fn expired_question(&self, why: &str) -> String {
        use statecraft_run::question;
        let mut chain = self.chain();
        let call = question::HeldCall {
            call: format!("call-{why}"),
            call_digest: "sha256:00".into(),
            tool_name: "Bash".into(),
            tool_use_id: "toolu_1".into(),
            input_digest: "sha256:01".into(),
            input: "{}".into(),
            input_truncated: false,
        };
        let ts = "2026-12-05T00:00:00Z";
        let question::Raise::Question(id) =
            question::raise(&mut chain, RUN, 1, &call, 0, 60, ts).unwrap()
        else {
            panic!("a second open question")
        };
        assert!(question::expire(&mut chain, &id, why, ts).unwrap());
        id
    }
}

/// Spec 109 section 3.2: an attempt stopped by a question whose expiry passed
/// stops the loop with `question-expired` and the question in the detail; an
/// interrupted attempt with no such question, or with one expired because its
/// attempt ended, gives none. `loop show` prints the detail.
#[test]
fn stop_detail_names_the_question_whose_expiry_passed() {
    let f = Fixture::new();
    f.stream("api-error.jsonl");
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("attempt-not-completed"))),
        "{answer}"
    );
    let runs = statecraft_run::session::runs(&f.chain());
    let outcome = runs.iter().find(|r| r.id == RUN).unwrap().attempts[0].outcome;
    assert_eq!(outcome, Some(statecraft_run::attempt::Outcome::Interrupted));
    assert_eq!(answer["stop"]["detail"], Value::Null, "{answer}");

    f.expired_question(statecraft_run::question::ATTEMPT_ENDED);
    let (_, answer) = f.loop_run(&[]);
    assert_eq!(answer["stop"]["detail"], Value::Null, "{answer}");

    let id = f.expired_question(statecraft_run::question::EXPIRY_PASSED);
    let (code, answer) = f.loop_run(&[]);
    let detail = format!("question-expired: {id}");
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("attempt-not-completed"))),
        "{answer}"
    );
    assert_eq!(answer["stop"]["detail"], detail.as_str(), "{answer}");
    let ending = &answer["iterations"][0]["ended"];
    assert_eq!(ending["detail"], detail.as_str(), "{answer}");
    let root = f.root();
    let text = f.cli(&["loop", "show", &root]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains(&format!(
            "ended operator-required, attempt-not-completed, {detail}"
        )),
        "{text}"
    );
}

/// Spec 109 section 3.3: a `not-accepted` stop names the acceptance in
/// force's word and its reason word, as `review show` reports them.
#[test]
fn stop_detail_names_the_acceptance_word_and_reason_on_not_accepted() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("not-accepted"))),
        "{answer}"
    );
    let root = f.root();
    let (_, shown) = f.json(&["review", "show", &root, RUN]);
    let acceptance = &shown["acceptance"];
    let word = acceptance["word"].as_str().unwrap();
    assert_eq!(word, "failed", "{shown}");
    let expected = match acceptance["reason"].as_str() {
        Some(why) => format!("{word}: {why}"),
        None => word.to_string(),
    };
    assert_eq!(answer["stop"]["detail"], expected.as_str(), "{answer}");
}

/// Spec 109 section 3.4: the `run` step's outcome names the last record
/// about the run it started, and its own run stays the intent's.
#[test]
fn run_step_last_record_names_the_run_the_step_started() {
    let f = Fixture::new();
    f.stream("denied.jsonl");
    let (code, _) = f.loop_run(&[]);
    assert_eq!(code, 1);
    let chain = f.chain();
    let fold = loop_record::fold(&chain);
    let run = fold.steps.iter().find(|s| s.intent.step == "run").unwrap();
    assert_eq!(run.intent.run, "none");
    let last = run.outcome.as_ref().unwrap().last_record.clone();
    assert!(last.is_some(), "{run:?}");
    assert_eq!(last, loop_record::last_record(&chain, RUN));
}

/// Spec 106 section 3.2: every step intent of an invocation, the base step
/// included, names the operator `loop run` was invoked with.
#[test]
fn step_operator_names_the_invoking_operator_on_every_step() {
    let f = Fixture::new();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    let fold = loop_record::fold(&f.chain());
    assert!(fold.steps.len() > 2);
    for step in &fold.steps {
        assert_eq!(step.intent.operator.as_deref(), Some("bart"), "{step:?}");
    }
}

/// Section 3.15: closed unmerged is recorded and stops `closed`; merged with
/// the spec still offered stops `still-ready`, with no second run.
#[test]
fn stop_operator_required_closed_and_still_ready() {
    let f = Fixture::new();
    f.pull_request(json!({"state": "closed", "merged": false}));
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("closed"))),
        "{answer}"
    );
    assert_eq!(f.next(), "closed");

    let g = Fixture::new();
    std::fs::write(g.bin.path().join("keep-ready"), "").unwrap();
    let (code, answer) = g.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("still-ready"))),
        "{answer}"
    );
    assert_eq!(answer["iterations"][0]["ended"]["word"], "done");
    assert_eq!(g.steps().iter().filter(|s| *s == "run").count(), 1);
}

/// Section 3.6: a pull request still open is read by `land status`, whose
/// refusal stops the loop `refused`, exit 1 after steps, carrying the verb.
#[test]
fn stop_refused_when_land_status_refuses_in_the_land_stage() {
    let f = Fixture::new();
    delivery_gh::open(f.bin.path(), false);
    delivery_gh::review_running(f.bin.path());
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["stop"]["word"], "refused");
    assert!(
        answer["stop"]["reason"]
            .as_str()
            .unwrap()
            .starts_with("land status"),
        "{answer}"
    );
    assert_eq!(f.next(), "land");
    assert_eq!(
        f.steps().iter().rev().take(2).collect::<Vec<_>>(),
        ["land-status", "land-record"]
    );
}

/// Section 3.7 rule 1: a fetch that fails stops `failed`, exit 4, and no run
/// is started.
#[test]
fn stop_failed_when_the_fetch_fails_and_no_run_starts() {
    let f = Fixture::new();
    std::fs::remove_dir_all(f.bin.path().join("origin.git")).unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (4, ("failed", Some("fetch-failed"))),
        "{answer}"
    );
    assert_eq!(f.steps(), ["base"]);
    assert!(
        statecraft_run::session::runs(&f.chain())
            .iter()
            .all(|r| r.attempts.is_empty())
    );
}

// ------------------------------------------------------------- land stage

/// The steps every land-stage test takes before the stage.
const DELIVERED: [&str; 6] = ["base", "run", "accept", "judge", "decide", "deliver"];

/// The last `land wait` waited for `event`, for what was left of
/// `wait_seconds` (60 here) when it began.
fn assert_wait(f: &Fixture, event: &str) {
    let wait = f.argv("land-wait");
    assert_eq!(
        wait[..6],
        ["land", "wait", "7", "--until", event, "--timeout"]
    );
    let seconds: u64 = wait[6].trim_end_matches('s').parse().unwrap();
    assert!((1..=60).contains(&seconds), "{wait:?}");
}

fn after_delivery(f: &Fixture) -> Vec<String> {
    f.steps().split_off(DELIVERED.len())
}

/// Section 3.6: a pull request whose hosted review is `no-findings` and
/// which nothing armed is `arm`; the driver arms it at the delivered head,
/// reads `land record` again, and records the merge.
#[test]
fn iteration_arms_the_delivered_head_and_records_the_merge() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::after_arming(bin, &delivery_gh::merged());
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(&f.steps()[..DELIVERED.len()], DELIVERED);
    assert_eq!(
        after_delivery(&f),
        [
            "land-record",
            "land-status",
            "land-arm",
            "land-record",
            "base"
        ]
    );
    let head = f.delivered_head();
    assert_eq!(f.argv("land-arm"), ["land", "arm", "7", "--head", &head]);
    let calls = f.calls();
    assert!(
        calls.contains(&format!(
            "gh pr merge 7 --repo o/r --auto --match-head-commit {head} --squash"
        )),
        "{calls}"
    );
    assert_eq!(calls.matches("pr merge").count(), 1, "{calls}");
    let it = &answer["iterations"][0];
    assert_eq!(it["ended"]["word"], "done");
    assert_eq!(it["mergeCommit"], "abc123");
    assert_eq!(it["humanActs"], json!([]), "{it}");
    assert_eq!(f.next(), "done");
}

/// Spec 097 V-1, and sections 3.3, 3.6 and 3.7: `loop run` resolves one
/// trace context and hands it to the run it starts, passes its session
/// metadata to that run, and after its answer sends the loop, run, attempt,
/// judge and land spans under one trace id, nested as section 3.3 says, each
/// carrying the record hash it was projected from; projecting the chain again
/// yields the same span ids; the attempt child and each judge child observed
/// TRACEPARENT naming its own span; no exported byte is the prompt or a
/// token.
#[test]
fn v1_a_loop_iteration_exports_one_trace_the_children_observed() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::after_arming(bin, &delivery_gh::merged());
    // The attempt's own candidate carries the environment it received, so
    // the delivered branch shows it.
    statecraft_adapter::fixture::install_script(
        &bin.join("claude"),
        PROVIDER.replace(
            "printf work > session-work.txt",
            "printf work > session-work.txt\n/usr/bin/env > attempt-env",
        ),
        0o755,
    )
    .unwrap();
    // A judge's writes are confined to nothing this test reads, so the judge
    // reports the TRACEPARENT it received as its model, which its verdict
    // record keeps.
    std::fs::write(
        bin.join("judge.sh"),
        "/usr/bin/sed \"s/judge-model/${TRACEPARENT:-none}/\" \"$here/judge.jsonl\"\n",
    )
    .unwrap();
    let (url, bodies) = otlp::receiver(200);
    otlp::configure(f.home.path(), &url);
    let (code, answer) = f.loop_run(&["--session-metadata", "team=infra"]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    let argv = f.argv("run");
    assert_eq!(
        argv[argv.len() - 4..],
        ["--session-metadata", "team=infra", "--operator", "bart"],
        "{argv:?}"
    );
    let body = bodies
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the loop's spans were sent");
    let spans = otlp::spans(&body);
    let named = |name: &str| {
        spans
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("no {name} span in {spans:?}"))
    };
    let (iteration, run, attempt, land) =
        (named("loop"), named("run"), named("attempt"), named("land"));
    let trace = iteration["traceId"].as_str().unwrap();
    assert_eq!(trace.len(), 32);
    assert!(spans.iter().all(|s| s["traceId"] == trace), "{spans:?}");
    assert!(iteration.get("parentSpanId").is_none(), "{iteration}");
    assert_eq!(run["parentSpanId"], iteration["spanId"]);
    assert_eq!(attempt["parentSpanId"], run["spanId"]);
    assert_eq!(land["parentSpanId"], run["spanId"]);
    let judges: Vec<&Value> = spans.iter().filter(|s| s["name"] == "judge").collect();
    assert!(!judges.is_empty(), "{spans:?}");
    for judge in &judges {
        assert_eq!(judge["parentSpanId"], run["spanId"]);
        assert_eq!(judge["kind"], 3, "a judge session is a client span");
        assert_eq!(judge["status"]["code"], 1, "{judge}");
        let traceparent = format!("00-{trace}-{}-01", judge["spanId"].as_str().unwrap());
        assert_eq!(
            otlp::attribute(judge, "gen_ai.request.model"),
            Some(traceparent.as_str()),
            "the judge child's TRACEPARENT names its own span"
        );
    }
    for span in [run, attempt] {
        assert_eq!(
            otlp::attribute(span, "statecraft.session.metadata.team"),
            Some("infra"),
            "{span}"
        );
    }
    let chain = f.chain();
    let recorded = chain
        .records()
        .iter()
        .find_map(|r| r.payload["detail"].get("traceContext").cloned())
        .expect("the run's first intent records the loop's context");
    assert_eq!(recorded["traceId"], trace);
    assert_eq!(recorded["source"], "loop");

    // Each span names the records it was projected from, and projecting the
    // same records again yields the same span ids.
    let hashes: Vec<&str> = chain
        .records()
        .iter()
        .map(|r| r.record_hash.as_str())
        .collect();
    for span in &spans {
        for end in ["statecraft.record.open", "statecraft.record.close"] {
            let hash = otlp::attribute(span, end).unwrap_or_default();
            assert!(hashes.contains(&hash), "{end} of {span}");
        }
    }
    let again = statecraft_trace::projection::project(
        &chain
            .records()
            .iter()
            .map(|r| statecraft_trace::projection::Record {
                record_hash: &r.record_hash,
                timestamp: &r.timestamp,
                payload: &r.payload,
            })
            .collect::<Vec<_>>(),
    );
    for span in &spans {
        assert!(
            again.iter().any(|a| a.span_id == span["spanId"]
                && a.name == span["name"]
                && a.trace_id == span["traceId"]),
            "{span} was not projected again"
        );
    }

    // The attempt child observed the attempt span.
    let env = git(
        &bin.join("origin.git"),
        &["show", "refs/heads/statecraft/107-x/1:attempt-env"],
    );
    let traceparent = format!(
        "TRACEPARENT=00-{trace}-{}-01",
        attempt["spanId"].as_str().unwrap()
    );
    assert!(env.lines().any(|l| l == traceparent), "{env}");

    // No exported byte is the prompt, the operator's token or a per-attempt
    // token or nonce the child received.
    let sent = String::from_utf8_lossy(&body);
    let prompt = statecraft_cli::attempt::run_prompt(RUN);
    assert!(!sent.contains(prompt.trim()), "the prompt was exported");
    assert!(!sent.contains(provider_token::FIXTURE_TOKEN));
    let mut tokens = 0;
    for line in env.lines() {
        let (name, value) = line.split_once('=').unwrap_or((line, ""));
        if (name.contains("TOKEN") || name.contains("NONCE")) && value.len() >= 8 {
            tokens += 1;
            assert!(!sent.contains(value), "{name} was exported");
        }
    }
    assert!(tokens > 0, "the child received no token to look for: {env}");
}

/// Spec 097 V-1 and I-1: a receiver that refuses every request leaves the
/// loop's exit code, stop word and records as they are, and the refusal is
/// one line on standard error.
#[test]
fn v1_a_refusing_receiver_leaves_the_loop_unchanged() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::after_arming(bin, &delivery_gh::merged());
    let (url, _bodies) = otlp::receiver(503);
    otlp::configure(f.home.path(), &url);
    let root = f.root();
    let out = f.cli(&["loop", "run", &root, "bart", "--json"]);
    let answer = Fixture::json_of(&out);
    assert_eq!(
        (out.status.code(), stop(&answer)),
        (Some(0), ("idle", None)),
        "{answer}"
    );
    assert_eq!(answer["iterations"][0]["ended"]["word"], "done");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("span export"))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].contains("refused (HTTP 503)"), "{stderr}");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("span export"));
    for record in f.chain().records() {
        let text = record.payload.to_string();
        assert!(!text.contains("span export") && !text.contains("HTTP 503"));
    }
}

/// Spec 097 section 3.7: a malformed pair is usage, before admission, and
/// appends nothing.
#[test]
fn loop_run_refuses_a_malformed_session_metadata_pair() {
    let f = Fixture::new();
    let before = f.records();
    let out = f.cli(&[
        "loop",
        "run",
        &f.root(),
        "bart",
        "--session-metadata",
        "Team",
    ]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("session metadata"));
    assert_eq!(f.records(), before);
}

/// Section 3.6: an armed pull request is `merging`; the driver waits until
/// it lands, then `land record` records the merge. Nothing is armed again.
#[test]
fn iteration_waits_on_a_merging_pull_request_until_it_lands() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, true);
    delivery_gh::review(bin, "no-findings", json!([]));
    // It merges while `land status` reads it, so `land wait` sees it landed.
    delivery_gh::after_listing(bin, &delivery_gh::merged());
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(
        after_delivery(&f),
        [
            "land-record",
            "land-status",
            "land-wait",
            "land-record",
            "base"
        ]
    );
    assert_wait(&f, "landed");
    assert!(!f.calls().contains("pr merge"), "{}", f.calls());
    assert_eq!(answer["iterations"][0]["ended"]["word"], "done");
}

/// Sections 3.6 rule 5 and 3.15: a pull request still in flight when
/// `wait_seconds` is spent stops `waiting`, exit 1, with the last action
/// read; the next invocation re-enters at `land record`. This test waits
/// one real minute, `land wait`'s own interval.
#[test]
fn stop_waiting_when_the_wait_is_spent_and_the_next_invocation_resumes_at_land_record() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review_running(bin);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("waiting", Some("running"))),
        "{answer}"
    );
    assert_eq!(
        after_delivery(&f),
        [
            "land-record",
            "land-status",
            "land-wait",
            "land-record",
            "land-status"
        ]
    );
    assert_wait(&f, "changed");
    assert_eq!(f.next(), "land");
    // The stop closes the iteration it happened in.
    assert_eq!(answer["iterations"][0]["ended"]["word"], "waiting");

    delivery_gh::pull_request(bin, &delivery_gh::merged());
    let before = f.steps().len();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(f.steps()[before..], ["base", "land-record", "base"]);
    let it = &answer["iterations"][0];
    assert_eq!(
        (&it["origin"], &it["ended"]["word"]),
        (&json!("continued"), &json!("done"))
    );
    assert_eq!(f.steps().iter().filter(|s| *s == "run").count(), 1);
}

/// Spec 104: a pull request whose hosted review has not started (no
/// statecraft-ci run at the delivered head, committed within the start
/// window) is not `unreviewed`: `land record` appends nothing, `land status`
/// reads it `running`, and the driver waits until `wait_seconds` is spent,
/// then stops `waiting`. A review that never starts is bounded: once the
/// window is spent, the next invocation's `land record` records `unreviewed`
/// and the driver stops for a person. This test waits one real minute, as
/// the `waiting` test above does.
#[test]
fn review_not_started_waits_and_a_review_that_never_starts_ends_unreviewed() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::committed_seconds_ago(bin, 0);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("waiting", Some("running"))),
        "{answer}"
    );
    assert_eq!(
        after_delivery(&f),
        [
            "land-record",
            "land-status",
            "land-wait",
            "land-record",
            "land-status"
        ]
    );
    assert_wait(&f, "changed");
    assert_eq!(f.next(), "land");
    assert!(
        statecraft_run::review::fold(&f.chain(), RUN)
            .results
            .is_empty()
    );

    delivery_gh::committed_seconds_ago(bin, 601);
    let before = f.steps().len();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("delivery-unreviewed"))),
        "{answer}"
    );
    assert_eq!(f.steps()[before..], ["base", "land-record"]);
    assert_eq!(f.next(), "operator");
}

/// Section 3.6 and spec 087 section 3.8: a run waiting on the owner's
/// review-exception is `approve`, a stop for the owner; nothing is approved.
#[test]
fn stop_operator_required_review_exception_when_the_owner_approval_waits() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::exception_waiting(bin);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("operator-required", Some("review-exception"))),
        "{answer}"
    );
    assert_eq!(after_delivery(&f), ["land-record", "land-status"]);
    let calls = f.calls();
    assert!(!calls.contains("pr merge"), "{calls}");
    assert_eq!(calls.matches("-X POST").count(), 1, "{calls}");
    assert_eq!(f.next(), "land");
}

/// Sections 3.6 and 3.12, as spec 087 section 3.8 leaves them: a required
/// check that failed before the hosted review ended is `fix`, and an armed
/// pull request stacked on another is `hazard`; each stops
/// `delivery-failed` with the detail `land status` gave, and nothing is
/// reworked, pushed or armed.
#[test]
fn stop_delivery_failed_on_a_failed_check_and_on_a_hazard() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review_running(bin);
    delivery_gh::checks(bin, &[("ci-gate", "FAILURE")]);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("delivery-failed", Some("fix"))),
        "{answer}"
    );
    let detail = answer["stop"]["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("ci-gate"), "{answer}");
    assert_eq!(after_delivery(&f), ["land-record", "land-status"]);
    assert_eq!(f.next(), "land");

    let g = Fixture::landing();
    let bin = g.bin.path();
    delivery_gh::open(bin, true);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::listed(
        bin,
        &[
            delivery_gh::node_value(&json!({"baseRefName": "p8"})),
            delivery_gh::node_value(&json!({"number": 8, "title": "108-y: below",
                "headRefName": "p8", "autoMergeRequest": null})),
        ],
    );
    let (code, answer) = g.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("delivery-failed", Some("hazard"))),
        "{answer}"
    );
    assert_eq!(after_delivery(&g), ["land-record", "land-status"]);
    for f in [&f, &g] {
        let calls = f.calls();
        assert!(!calls.contains("pr merge"), "{calls}");
        assert_eq!(calls.matches("-X POST").count(), 1, "{calls}");
        assert!(!calls.contains("-X PATCH"), "{calls}");
        assert!(!f.steps().contains(&"rework".to_string()));
    }
}

/// Section 3.6: `update`, `retarget`, `stacked` and `draft` are states a
/// person or the default branch made; each stops `land-<action>`.
#[test]
fn stop_operator_required_land_action_for_each_state_a_person_moves() {
    for (fields, reason) in [
        (json!({"mergeStateStatus": "BEHIND"}), "land-update"),
        (json!({"baseRefName": "gone"}), "land-retarget"),
        (json!({"isDraft": true}), "land-draft"),
        (json!({"baseRefName": "p8"}), "land-stacked"),
    ] {
        let f = Fixture::landing();
        let bin = f.bin.path();
        delivery_gh::open(bin, false);
        delivery_gh::review(bin, "no-findings", json!([]));
        let mut nodes = vec![delivery_gh::node_value(&fields)];
        if reason == "land-stacked" {
            nodes.push(delivery_gh::node_value(&json!({"number": 8,
                "title": "108-y: below", "headRefName": "p8"})));
        }
        delivery_gh::listed(bin, &nodes);
        let (code, answer) = f.loop_run(&[]);
        assert_eq!(
            (code, stop(&answer)),
            (1, ("operator-required", Some(reason))),
            "{answer}"
        );
        assert_eq!(after_delivery(&f), ["land-record", "land-status"]);
        assert!(!f.calls().contains("pr merge"));
    }
}

/// Sections 3.3 and 3.15: a halt of `dispatch` raised while the loop runs,
/// here while `land status` reads, stops it `halted` before the next step,
/// exit 1 after steps; the pull request is not armed.
#[test]
fn stop_halted_when_a_halt_is_raised_mid_loop() {
    let f = Fixture::landing();
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review(bin, "no-findings", json!([]));
    delivery_gh::on_read(
        bin,
        "open",
        &format!(
            "exec '{}' halt '{}' --scope dispatch ops 'pause the loop'\n",
            env!("CARGO_BIN_EXE_statecraft-cli"),
            f.root()
        ),
    );
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (1, ("halted", Some("dispatch"))),
        "{answer}"
    );
    let detail = answer["stop"]["detail"].as_str().unwrap_or_default();
    assert!(
        detail.contains("ops") && detail.contains("pause the loop"),
        "{answer}"
    );
    assert_eq!(after_delivery(&f), ["land-record", "land-status"]);
    assert!(!f.calls().contains("pr merge"));
    assert_eq!(f.next(), "land");
    // The halt holds for the next invocation, which appends nothing.
    let before = f.records();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (2, ("halted", Some("dispatch"))));
    assert_eq!(f.records(), before);
}

// ------------------------------------------------------------------- base

/// Section 3.7 rule 3: each condition refuses with the checkout untouched,
/// and a clean default branch is fast-forwarded and nothing else.
#[test]
fn base_refuses_each_condition_and_fast_forwards_a_clean_default_branch() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("status"), "draft").unwrap();
    let t = f.target.path();
    let base = git(t, &["rev-parse", "HEAD"]);
    git(t, &["checkout", "--quiet", "-b", "feature"]);
    git(t, &["commit", "--quiet", "--allow-empty", "-m", "ahead"]);
    let ahead = git(t, &["rev-parse", "HEAD"]);
    git(t, &["push", "--quiet", "origin", "feature:main"]);

    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("checkout-not-on-default-branch"))),
        "{answer}"
    );
    assert_eq!(git(t, &["rev-parse", "refs/heads/main"]), base);

    git(t, &["checkout", "--quiet", "main"]);
    std::fs::write(t.join("source.txt"), "edited").unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("checkout-dirty"))),
        "{answer}"
    );
    assert_eq!(
        std::fs::read_to_string(t.join("source.txt")).unwrap(),
        "edited"
    );
    git(t, &["checkout", "--quiet", "--", "source.txt"]);

    git(
        t,
        &["commit", "--quiet", "--allow-empty", "-m", "local only"],
    );
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("refused", Some("base-diverged"))),
        "{answer}"
    );
    git(t, &["reset", "--quiet", "--hard", &base]);

    // Clean, on `main`, behind: fast-forwarded, and the loop goes on.
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(git(t, &["rev-parse", "HEAD"]), ahead);
    let fold = loop_record::fold(&f.chain());
    let last = fold.steps.last().unwrap().outcome.clone().unwrap();
    let moved = last.base.unwrap();
    assert_eq!(
        (moved.before.as_str(), moved.after.as_str()),
        (base.as_str(), ahead.as_str())
    );
}

/// Section 3.7: the declaration is read at the commit the base step leaves,
/// so a fetched head whose `loop` member is gone stops `not-configured`.
#[test]
fn base_stops_not_configured_when_the_fetched_declaration_drops_the_member() {
    let f = Fixture::new();
    let t = f.target.path();
    let base = git(t, &["rev-parse", "HEAD"]);
    f.declare(&json!({"landing": {"default_branch": "main"}, "review": policy()}));
    git(t, &["commit", "--quiet", "-am", "drop the loop member"]);
    git(t, &["push", "--quiet", "origin", "HEAD:main"]);
    git(t, &["reset", "--quiet", "--hard", &base]);
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(
        (code, stop(&answer)),
        (2, ("not-configured", Some("loop"))),
        "{answer}"
    );
    assert_eq!(f.steps(), ["base"]);
}

// ----------------------------------------------------------------- resume

/// Section 3.10: an invocation killed with a step open is closed
/// `abandoned` by the next, which continues from `next` and repeats no step
/// whose effect the record shows; what a person did by hand meanwhile is in
/// `humanActs`.
#[test]
fn resume_closes_an_abandoned_step_and_continues_from_next() {
    let f = Fixture::new();
    let root = f.root();
    // A person ran and accepted by hand.
    assert_eq!(f.json(&["run", &root, RUN]).0, 0);
    assert_eq!(f.json(&["accept", &root, RUN]).0, 0);
    // A killed invocation left its judge step open.
    let version = loop_record::run_version(&f.chain(), RUN);
    let mut chain = f.chain();
    let open = loop_record::append_step_intent(
        &mut chain,
        "2026-12-04T00:00:00Z",
        &loop_record::StepIntent {
            invocation: "loop-killed".into(),
            iteration: 1,
            spec: RUN.into(),
            run: RUN.into(),
            step: "judge".into(),
            selected_by: "judge".into(),
            run_version: version,
            argv: vec!["review".into(), "run".into(), root.clone(), RUN.into()],
            operator: Some("bart".into()),
        },
    )
    .unwrap();
    drop(chain);

    let (code, answer) = f.loop_run(&["--max-runs", "1"]);
    assert_eq!((code, stop(&answer)), (0, ("bound", None)), "{answer}");
    let fold = loop_record::fold(&f.chain());
    let abandoned = fold.steps.iter().find(|s| s.id == open).unwrap();
    assert!(abandoned.outcome.as_ref().unwrap().abandoned);
    assert_eq!(abandoned.outcome.as_ref().unwrap().exit, None);
    assert_eq!(
        f.steps(),
        ["judge", "base", "judge", "decide", "deliver", "land-record"]
    );
    let it = &answer["iterations"][0];
    assert_eq!(it["origin"], "continued");
    let kinds: Vec<&str> = it["humanActs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["kind"].as_str().unwrap())
        .collect();
    assert!(
        !kinds.is_empty() && kinds.iter().all(|k| *k == "outside-loop"),
        "{it}"
    );
}

/// Section 3.15: killed during `land open`'s push, the next invocation
/// invokes `land open` again, which resumes; one pull request.
#[test]
fn resume_after_a_failed_push_delivers_once() {
    let f = Fixture::new();
    std::fs::write(f.bin.path().join("push-failure"), "").unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!(code, 4, "{answer}");
    assert_eq!(answer["stop"]["word"], "failed");
    assert_eq!(f.next(), "deliver");
    std::fs::remove_file(f.bin.path().join("push-failure")).unwrap();
    let (code, answer) = f.loop_run(&[]);
    assert_eq!((code, stop(&answer)), (0, ("idle", None)), "{answer}");
    assert_eq!(f.calls().matches("-X POST").count(), 1);
    let runs = f.steps().iter().filter(|s| *s == "run").count();
    assert_eq!(runs, 1, "no second run");
}

/// Spec 125 section 3.7: `land status <path>` from anywhere is `land status`
/// in that directory, and a path that is no directory is usage.
#[test]
fn land_status_of_a_named_repository_is_its_own() {
    let f = Fixture::landing();
    let elsewhere = tempfile::tempdir().unwrap();
    let status = |at: &Path, args: &[&str]| {
        let mut words = vec!["land", "status"];
        words.extend(args);
        words.push("--json");
        let out = f.command(&words).current_dir(at).output().unwrap();
        (out.status.code(), out.stdout)
    };
    let own = status(f.target.path(), &[]);
    let text = String::from_utf8_lossy(&own.1);
    assert_eq!(own.0, Some(0), "{text}");
    assert!(text.contains("\"defaultBranch\""), "{text}");
    let root = f.root();
    assert_eq!(status(elsewhere.path(), &[&root]), own);
    assert_ne!(status(elsewhere.path(), &[]).0, own.0);
    let file = f.target.path().join("source.txt");
    assert_eq!(
        status(elsewhere.path(), &[file.to_str().unwrap()]).0,
        Some(3)
    );
    assert_eq!(status(elsewhere.path(), &[&root, &root]).0, Some(3));
}

/// Spec 004 section 3.18: every later step of a loop starts its self-test from
/// the program that runs, also when an update replaced its file at that step.
/// On Linux the replacement answers wrongly, so it was never started; macOS
/// starts by the path, so there it is a build that works.
#[test]
fn a_loop_whose_program_is_replaced_at_any_step_goes_on() {
    for step in ["accept", "judge", "decide"] {
        let f = Fixture::new();
        let dir = tempfile::tempdir().unwrap();
        let (program, next) = (dir.path().join("statecraft-cli"), dir.path().join("next"));
        let built = env!("CARGO_BIN_EXE_statecraft-cli");
        statecraft_adapter::fixture::install_copy(built.as_ref(), &program).unwrap();
        if cfg!(target_os = "linux") {
            let wrong = "#!/bin/sh\necho '{\"homeReadDenied\":false}'\n";
            statecraft_adapter::fixture::install_script(&next, wrong, 0o755).unwrap();
        } else {
            statecraft_adapter::fixture::install_copy(built.as_ref(), &next).unwrap();
        }
        let root = f.root();
        let asked = f.command(&["loop", "run", &root, "bart", "--json"]);
        let mut command = Command::new(&program);
        command.args(asked.get_args()).env_clear();
        command.envs(asked.get_envs().filter_map(|(k, v)| Some((k, v?))));
        let mut child = command
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let chain = statecraft_run::record::chain_path(f.home.path(), f.target.path());
        let begun = format!("\"step\":\"{step}\"");
        let mut replaced = false;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            let record = std::fs::read_to_string(&chain).unwrap_or_default();
            if !replaced && record.contains(&begun) {
                std::fs::rename(&next, &program).unwrap();
                replaced = true;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert!(replaced, "{step}");
        assert_eq!(status.code(), Some(0), "{step}: {:?}", f.steps());
        assert!(f.steps().iter().any(|s| s == "deliver"), "{step}");
    }
}

// --------------------------------------------- a delegated run (spec 154)

/// The delegation [`under_a_delegation`] records.
fn delegation() -> String {
    "56".repeat(32)
}

/// The record says that the run is under a delegation. `land open` refuses
/// such a run, so it was delivered first. The fold takes a second intent of an
/// attempt for no second attempt.
fn under_a_delegation(f: &Fixture) {
    let mut chain = f.chain();
    let entry = Entry {
        kind: Kind::Intent,
        run_id: RUN.into(),
        attempt: 1,
        subject: statecraft_run::session::INTENT_SUBJECT.into(),
        idempotency_key: None,
        detail: json!({"spec": RUN, "delegation": {"id": delegation()}}),
        effect_id: Identity::Absent,
    };
    let id = format!("fixture/{}", chain.records().len());
    chain.append(&id, "2027-01-01T00:00:00Z", &entry).unwrap();
}

/// Delivered, and stopped while the owner's approval waits. The review has not
/// ended, so no result of it is recorded.
fn delivered(f: &Fixture) {
    let bin = f.bin.path();
    delivery_gh::open(bin, false);
    delivery_gh::review_running(bin);
    delivery_gh::exception_waiting(bin);
    let (code, answer) = f.loop_run(&[]);
    let expected = (1, ("operator-required", Some("review-exception")));
    assert_eq!((code, stop(&answer)), expected, "{answer}");
    for name in ["waiting.json", "pending.json"] {
        std::fs::remove_file(bin.join(name)).unwrap();
    }
    delivery_gh::review_ended(bin);
}

/// Spec 154 section 3.12 item 4: the same pull request that a chainless run's
/// loop arms is left to a person. So is that of a run whose delegation is
/// revoked: it is carried before a spec to build is looked for (spec 217
/// section 3.2).
#[test]
fn delegated_loop_arms_no_delegated_pull_request() {
    for (is_delegated, revoked) in [(false, false), (true, false), (true, true)] {
        let f = Fixture::landing();
        delivered(&f);
        if is_delegated {
            under_a_delegation(&f);
        }
        if revoked {
            let kept = f.home.path().join("executions");
            std::fs::create_dir_all(&kept).unwrap();
            let line = json!({"cell": "https://cell.example", "delegation": delegation(),
                              "of": null, "word": "delegation-revoked"});
            std::fs::write(kept.join("ended.jsonl"), format!("{line}\n")).unwrap();
        }
        delivery_gh::review(f.bin.path(), "no-findings", json!([]));
        delivery_gh::after_arming(f.bin.path(), &delivery_gh::merged());
        let (code, answer) = f.loop_run(&[]);
        let expected = if is_delegated {
            (1, ("operator-required", Some("land-arm-delegated")))
        } else {
            (0, ("idle", None))
        };
        assert_eq!((code, stop(&answer)), expected, "{answer}");
        assert_eq!(f.calls().contains("pr merge"), !is_delegated);
    }
}

/// Spec 154 R-12: a delivered run of another kind is carried to its end, and
/// no attempt of it is started.
#[test]
fn delegated_loop_reworks_no_run_of_another_kind() {
    let mut review = policy();
    review["redelivery"] = json!({"mode": "policy"});
    let f = Fixture::with_project(json!({
        "commands": ["true", "false"],
        "landing": {"default_branch": "main",
                    "stack": {"depth": 1, "depth_by_spec": {}, "max_stacked": 1}},
        "review": review,
        "loop": loop_member(),
    }));
    delivered(&f);
    under_a_delegation(&f);
    delivery_gh::review(
        f.bin.path(),
        "findings",
        json!([{"path": "session-work.txt", "line": 1, "severity": "high",
                "summary": "the file is not what R-1 asks"}]),
    );
    let (code, answer) = f.loop_run(&[]);
    let expected = (1, ("operator-required", Some("other-run-open")));
    assert_eq!((code, stop(&answer)), expected, "{answer}");
    assert_eq!(answer["stop"]["detail"], RUN);
    assert_eq!(f.steps().last().map(String::as_str), Some("rework"));
    let runs = statecraft_run::session::runs(&f.chain());
    let run = runs.iter().find(|r| r.id == RUN).unwrap();
    assert_eq!(run.attempts.len(), 1);
}

/// Spec 083 section 3.4 rule 4 holds for a delegated run too: neither a
/// chainless loop nor one under the same delegation builds again what merged or
/// was closed.
#[test]
fn delegated_loop_rule_builds_no_ended_spec_again() {
    for (end, word) in [
        (delivery_gh::merged(), "still-ready"),
        (json!({"state": "closed", "merged": false}), "closed"),
    ] {
        let f = Fixture::landing();
        std::fs::write(f.bin.path().join("keep-ready"), "").unwrap();
        f.pull_request(end);
        let (_, answer) = f.loop_run(&[]);
        assert_eq!(stop(&answer), ("operator-required", Some(word)), "{answer}");
        under_a_delegation(&f);
        let own = "56".repeat(32);
        for more in [&[][..], &["--delegation", own.as_str()]] {
            let (_, answer) = f.loop_run(more);
            assert_eq!(stop(&answer), ("operator-required", Some(word)), "{answer}");
        }
        assert_eq!(f.steps().iter().filter(|s| *s == "run").count(), 1);
    }
}
