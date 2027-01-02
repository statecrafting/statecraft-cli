//! Spec 082 sections 3.2 to 3.4 through the built binary: `run --judges`
//! recording the work order's member, `review run` deciding which judge
//! sessions are owed, refusing every state section 3.3 refuses, launching
//! each owed slot as a session restricted to reading and recording its
//! verdict, and the reading confinement a judge session is given.
//!
//! The provider is one script. Launched with the built-in tool set flag, as
//! a judge session is, it reads its prompt and sources `judge.sh`, which each
//! test writes; otherwise it is the builder, which counts its launches in the
//! workspace and replays a recorded stream. Some verdicts are appended to the
//! record directly, as a judge session's would be, to show which of them
//! settle a slot. The producer is the stub `review_decision.rs` uses.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/interrupt.rs"]
mod interrupt;

use serde_json::{Value, json};
use statecraft_review::verdict::{
    Finding, Independence, Party, Reason, Severity, Verdict, Word, finding_id,
};
use statecraft_run::record::{Chain, Kind};
use statecraft_run::review::{self, VERDICT_SUBJECT, VerdictRecord};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RUN: &str = "107-x";

fn git(at: &Path, args: &[&str]) {
    let out = hermetic_git::command()
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

const PRODUCER: &str = concat!(
    r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","status":"approved","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}' ;;
  'verify '*' --plan --json') if [ -f "$here/suite" ]; then printf '{"exitCode":0,"ok":true,"report":{"commands":["%s"],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' "$(/bin/cat "$here/suite")" $2; else printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2; fi ;;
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

/// The builder's provider: counts its launches in the one directory it may
/// write, which also leaves the candidate a change, and replays
/// a recorded stream under the permission mode the settings document grants.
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
case " $* " in
  *" --add-dir "*) echo launched-with-a-granted-directory ;;
  *) echo launched ;;
esac >> launches.txt
printf work > session-work.txt
mode="$(/usr/bin/sed -n 's/.*"defaultMode": *"\([^"]*\)".*/\1/p' "$settings" 2>/dev/null | /usr/bin/sed -n '1p')"
case "$mode" in *[!A-Za-z]*) mode="" ;; esac
if [ -n "$mode" ]; then
  /usr/bin/sed "s/\"permissionMode\":\"[^\"]*\"/\"permissionMode\":\"$mode\"/" "$here/native.jsonl"
else
  /bin/cat "$here/native.jsonl"
fi
"#;

/// The spec's text at the base: what a judge is given as `spec.md`.
const SPEC: &str = "# 107: with obligations\n\nR-1: the session leaves one file.\n";

/// The judge's provider session: its init event, given `tools`, then one
/// assistant message carrying `text`, then a completed result.
fn judge_stream(tools: &[&str], text: &str) -> String {
    let session = "judge-session-1";
    [
        json!({"type": "system", "subtype": "init", "session_id": session,
               "claude_code_version": "2.1.267",
               "model": "judge-model", "tools": tools}),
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

/// A judge session the provider denied a read: `judge_stream`'s events, its
/// result carrying one `permission_denials` entry, as 2.1.337 reported a
/// `Read` of an input outside the session's directories (spec 103 section 5).
fn denied_stream(text: &str) -> String {
    judge_stream(&READING, text).replace(
        "\"permission_denials\":[]",
        &format!(
            "\"permission_denials\":[{}]",
            json!({"tool_name": "Read", "tool_use_id": "toolu_1",
                   "tool_input": {"file_path": "/elsewhere/frame.md"}})
        ),
    )
}

/// A judge's final message ending in the fenced block of section 3.4.
fn answer(block: &Value) -> String {
    format!("I read the candidate.\n\n```json\n{block}\n```\n")
}

const READING: [&str; 3] = ["Glob", "Grep", "Read"];

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
    operator_home: tempfile::TempDir,
}

impl Fixture {
    /// A registered, armed repository whose base commits, when `review` is
    /// given, a declaration carrying that `review` member.
    fn new(review: Option<Value>) -> Self {
        let f = Self {
            target: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
            bin: tempfile::tempdir().unwrap(),
            operator_home: tempfile::tempdir().unwrap(),
        };
        std::fs::write(f.operator_home.path().join(".claude.json"), "{}").unwrap();
        let t = f.target.path();
        git(t, &["init", "--quiet"]);
        git(t, &["config", "user.name", "fixture"]);
        git(t, &["config", "user.email", "fixture@example.com"]);
        std::fs::write(t.join("source.txt"), "base").unwrap();
        std::fs::write(t.join("Makefile"), "all:\n\ttrue\n").unwrap();
        std::fs::create_dir_all(t.join("specs").join(RUN)).unwrap();
        std::fs::write(t.join("specs").join(RUN).join("spec.md"), SPEC).unwrap();
        if let Some(review) = review {
            std::fs::create_dir_all(t.join(".statecraft")).unwrap();
            let declaration = json!({"version": 2,
                "pins": {"product": "0.0.0", "spec_spine": "unpinned", "adapters": {}},
                "project": {"review": review}});
            std::fs::write(
                t.join(".statecraft/environment.json"),
                declaration.to_string(),
            )
            .unwrap();
        }
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", "fixture base"]);
        let script = |name: &str, body: &str| {
            statecraft_adapter::fixture::install_script(&f.bin.path().join(name), body, 0o755)
                .unwrap();
        };
        script("spec-spine", PRODUCER);
        script("claude", PROVIDER);
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl"),
            f.bin.path().join("native.jsonl"),
        )
        .unwrap();
        std::fs::write(
            f.bin.path().join("closure-answer"),
            json!({"digest": "d1", "schemaVersion": "0.6.0", "members": [
                {"kind": "spec", "spec": RUN, "contentHash": "h"},
                {"kind": "obligation", "spec": RUN, "id": "R-1", "obligationKind": "requirement",
                 "text": "t", "anchor": "a", "sectionDigest": "s1"}]})
            .to_string(),
        )
        .unwrap();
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

    /// A fixture whose attempt ran under `flags` and was accepted.
    fn accepted(review: Option<Value>, flags: &[&str]) -> Self {
        let f = Self::new(review);
        let (code, answer) = f.run(flags);
        assert_eq!(code, 0, "{answer}");
        f.accept();
        f
    }

    /// `accept`, with a suite the producer's plan names from now on.
    fn accept(&self) {
        std::fs::write(self.bin.path().join("suite"), "true").unwrap();
        let (code, answer) = self.json(&["accept", &self.root(), RUN]);
        assert_eq!(code, 0, "{answer}");
    }

    fn run(&self, flags: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = vec!["run", root.as_str(), RUN];
        args.extend(flags);
        self.json(&args)
    }

    fn root(&self) -> String {
        self.target.path().display().to_string()
    }

    fn workspace(&self) -> PathBuf {
        self.target
            .path()
            .join(".statecraft/state/workspaces")
            .join(RUN)
    }

    fn launches(&self) -> usize {
        std::fs::read_to_string(self.workspace().join("launches.txt"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn cli(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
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

    /// [`Self::command`], started, with its output kept.
    fn started(&self, args: &[&str]) -> std::process::Child {
        self.command(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// The verb with `--json`: its exit code and its payload.
    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.cli(&args);
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), json_naming::payload(&v).clone())
    }

    /// `review run` on the run, with `flags`.
    fn review_run(&self, flags: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = vec!["review", "run", root.as_str(), RUN];
        args.extend(flags);
        self.json(&args)
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn records(&self) -> usize {
        self.chain().records().len()
    }

    /// Have a judge session run `body`, with `stream` at `$here/judge.jsonl`.
    fn judge(&self, stream: &str, body: &str) {
        std::fs::write(self.bin.path().join("judge.jsonl"), stream).unwrap();
        std::fs::write(self.bin.path().join("judge.sh"), body).unwrap();
    }

    /// A judge that replays `stream` and does nothing else.
    fn judge_replays(&self, stream: &str) {
        self.judge(stream, "/bin/cat \"$here/judge.jsonl\"\n");
    }

    /// The verdict records of the run, oldest first.
    fn verdicts(&self) -> Vec<review::Recorded<VerdictRecord>> {
        review::fold(&self.chain(), RUN).verdicts
    }

    /// The `judge-session` entries, by kind, in record order.
    fn judge_entries(&self) -> Vec<(statecraft_run::Kind, Value)> {
        self.chain()
            .entries()
            .into_iter()
            .filter(|e| e.subject == review::JUDGE_INTENT_SUBJECT)
            .map(|e| (e.kind, e.detail))
            .collect()
    }

    /// Append a verdict as a judge session's would be: for `slot` of
    /// `check`, bound to the acceptance in force and to `candidate`, or to
    /// the candidate in force when none is named.
    fn verdict(&self, check: &str, slot: u8, verdict: Verdict, candidate: Option<&str>) {
        let mut chain = self.chain();
        let binding = review::fold(&chain, RUN).binding(1);
        let party = |session: &str| Party {
            adapter: "claude-code".into(),
            model: Some("fixture-model".into()),
            session: Some(session.into()),
        };
        let record = VerdictRecord {
            check: check.into(),
            slot,
            verdict,
            review_judge: party("judge-session"),
            builder: party("builder-session"),
            independence: Some(Independence::SeparateSession),
            cost: None,
            inputs: Default::default(),
            candidate: candidate.map_or_else(|| binding.candidate.unwrap(), str::to_string),
            acceptance: binding.acceptance.unwrap(),
        };
        review::append(&mut chain, RUN, 1, VERDICT_SUBJECT, "verdict", &record, "t").unwrap();
    }
}

fn no_findings() -> Verdict {
    Verdict {
        verdict: Word::NoFindings,
        reason: None,
        findings: Vec::new(),
        truncated: false,
    }
}

fn a_finding() -> Verdict {
    let summary = "the bound is off by one";
    Verdict {
        verdict: Word::Findings,
        reason: None,
        findings: vec![Finding {
            id: finding_id("a.rs", Some(3), summary),
            path: "a.rs".into(),
            line: Some(3),
            severity: Severity::Medium,
            summary: summary.into(),
        }],
        truncated: false,
    }
}

/// Assert a refusal that appended nothing and launched nothing.
fn refused_quietly(f: &Fixture, flags: &[&str], reason: &str) -> Value {
    let (records, launches) = (f.records(), f.launches());
    let (code, answer) = f.review_run(flags);
    assert_eq!(code, 2, "{flags:?}: {answer}");
    assert_eq!(answer["reason"], reason, "{flags:?}: {answer}");
    assert_eq!(f.records(), records, "{flags:?}: a refusal appended");
    assert_eq!(f.launches(), launches, "{flags:?}: a refusal launched");
    answer
}

/// Section 3.2: `--judges` is a member of the work order, covered by its
/// digest; a count outside 1 to 3 is refused and one that is not a number
/// is usage, and neither records anything.
#[test]
fn run_records_the_judge_count_in_the_work_order() {
    let f = Fixture::new(None);
    let root = f.root();
    for (flags, code) in [
        (&["--judges", "4"][..], 2),
        (&["--judges", "0"], 2),
        (&["--judges", "two"], 3),
    ] {
        let out = f.cli(&[&["run", root.as_str(), RUN][..], flags, &["--json"]].concat());
        assert_eq!(out.status.code(), Some(code), "{flags:?}");
    }
    assert_eq!(f.launches(), 0);
    let (code, answer) = f.run(&["--judges", "2", "--check", "spec-conformance"]);
    assert_eq!(code, 0, "{answer}");
    let order = statecraft_run::work_order::recorded(&f.chain(), RUN).unwrap();
    let order = &order[0].1;
    assert_eq!(order.judges, 2);
    assert_eq!(order.review, ["acceptance", "spec-conformance"]);
    assert_eq!(order.digest, statecraft_run::work_order::digest_of(order));
    let asked = review::asked(&f.chain(), RUN);
    assert_eq!(asked.judges, 2);
}

/// Section 3.13: an attempt never accepted is refused `not-accepted`, and a
/// workspace that changed after `accept` is refused `candidate-moved`; no
/// session starts for either.
#[test]
fn review_run_refuses_a_candidate_not_accepted_or_moved() {
    let f = Fixture::new(None);
    let (code, answer) = f.run(&[]);
    assert_eq!(code, 0, "{answer}");
    refused_quietly(&f, &[], "not-accepted");
    f.accept();
    std::fs::write(f.workspace().join("source.txt"), "changed after accept").unwrap();
    refused_quietly(&f, &[], "candidate-moved");
}

/// Sections 3.3 to 3.5: an owed slot is launched as a session restricted to
/// reading, given the six inputs in its exchange directory, and its verdict
/// is recorded bound to the candidate and the acceptance in force, with the
/// judge's and the builder's facts and the independence they establish.
/// With no judge check asked for, the check is `spec-conformance`,
/// defaulted. The session is bracketed by a `judge-session` intent and
/// outcome, and a `findings` verdict exits 1.
#[test]
fn a_judge_session_returns_a_verdict_bound_to_the_candidate() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "findings", "findings": [{"path": "session-work.txt",
        "line": 1, "severity": "critical", "summary": "the file is not what R-1 asks"}]});
    f.judge(
        &judge_stream(&READING, &answer(&block)),
        // The judge reads its inputs where the prompt says they are, and
        // answers only when the diff names the builder's file.
        "dir=\"${prompt#Read }\"; dir=\"${dir%%/frame.md*}\"\n\
         if /usr/bin/grep -q session-work.txt \"$dir/candidate.diff\" \
            && /usr/bin/grep -q 'R-1' \"$dir/spec.md\"; then /bin/cat \"$here/judge.jsonl\"; fi\n",
    );
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out} {:?}", f.judge_entries());
    assert_eq!(out["sessions"], 1, "{out}");
    assert_eq!(out["defaulted"], true);
    assert_eq!(
        out["slots"][0]["verdict"],
        "findings",
        "{out} {:?}",
        f.judge_entries()
    );
    let verdicts = f.verdicts();
    let [v] = verdicts.as_slice() else {
        panic!("{verdicts:?}")
    };
    let binding = review::fold(&f.chain(), RUN).binding(1);
    assert_eq!(out["recorded"][0], v.id.as_str());
    assert_eq!(v.detail.check, "spec-conformance");
    assert_eq!(v.detail.slot, 1);
    assert_eq!(v.detail.verdict.verdict, Word::Findings);
    assert_eq!(v.detail.verdict.findings[0].severity, Severity::High);
    assert_eq!(Some(&v.detail.candidate), binding.candidate.as_ref());
    assert_eq!(Some(&v.detail.acceptance), binding.acceptance.as_ref());
    assert_eq!(
        v.detail.review_judge.session.as_deref(),
        Some("judge-session-1")
    );
    assert_eq!(v.detail.review_judge.model.as_deref(), Some("judge-model"));
    assert_eq!(
        v.detail.builder.session.as_deref(),
        Some("11111111-1111-1111-1111-111111111111")
    );
    assert_eq!(v.detail.independence, Some(Independence::SeparateModel));
    assert_eq!(v.detail.cost, Some(json!({"usd": 0.01})));
    // Spec 216 section 3.3: the builder's attempt recorded its own session
    // before its outcome, as the outcome states it and with nothing more.
    let entries = f.chain().entries();
    let own: Vec<usize> = (0..entries.len())
        .filter(|i| entries[*i].subject == "attempt-session")
        .collect();
    let [own] = own[..] else { panic!("{own:?}") };
    let outcome = entries
        .iter()
        .position(|e| e.kind == Kind::Outcome && e.subject == "attempt")
        .unwrap();
    assert!(own < outcome);
    assert_eq!(entries[own].kind, Kind::Evidence);
    assert_eq!(
        entries[own].detail,
        entries[outcome].detail["providerSession"]
    );
    let members = entries[own].detail.as_object().unwrap();
    assert!(members.keys().eq(["adapter", "model", "session"]));
    let names: Vec<&str> = v.detail.inputs.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "acceptance.json",
            "candidate.diff",
            "contract.json",
            "frame.md",
            "instructions.md",
            "spec.md"
        ]
    );
    // `review show` names the verdict's inputs within spec 006's naming rule
    // (`json` holds every answer to it): a file name is a value, not a key.
    let root = f.root();
    let (_, shown) = f.json(&["review", "show", &root, RUN]);
    let listed = &shown["verdicts"][0]["inputs"];
    assert_eq!(listed.as_array().map(Vec::len), Some(6), "{shown}");
    assert_eq!(listed[5]["name"], "spec.md");
    assert_eq!(
        listed[5]["digest"].as_str(),
        v.detail.inputs.get("spec.md").map(String::as_str)
    );
    let entries = f.judge_entries();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(entries[0].0, statecraft_run::Kind::Intent);
    assert_eq!(entries[0].1["check"], "spec-conformance");
    assert_eq!(entries[0].1["budgetSeconds"], 900);
    assert_eq!(entries[1].0, statecraft_run::Kind::Outcome);
    assert_eq!(entries[1].1["verdict"], v.id.as_str());
    assert_eq!(entries[1].1["applied"], json!(READING));
    assert_eq!(f.launches(), 1, "only the builder counted a launch");
    // The slot is settled: a verdict is not re-rolled.
    let (code, out) = f.review_run(&[]);
    assert_eq!((code, &out["sessions"]), (1, &json!(0)), "{out}");
}

/// Section 3.3: judge sessions run one after another, slot by slot, each
/// bracketed before the next starts; every slot `no-findings` exits 0.
#[test]
fn two_judges_run_in_order_and_every_no_findings_exits_zero() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "no-findings", "findings": []});
    f.judge_replays(&judge_stream(&READING, &answer(&block)));
    let (code, out) = f.review_run(&["--judges", "2", "--check", "coverage"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out["sessions"], 2, "{out}");
    assert_eq!(out["checks"], json!(["coverage"]));
    let order: Vec<(String, u8)> = f
        .verdicts()
        .iter()
        .map(|v| (v.detail.check.clone(), v.detail.slot))
        .collect();
    assert_eq!(
        order,
        [("coverage".to_string(), 1), ("coverage".to_string(), 2)]
    );
    let entries = f.judge_entries();
    let kinds: Vec<_> = entries.iter().map(|e| e.0).collect();
    use statecraft_run::Kind::{Intent, Outcome};
    assert_eq!(kinds, [Intent, Outcome, Intent, Outcome]);
    assert_eq!(
        (&entries[0].1["slot"], &entries[2].1["slot"]),
        (&json!(1), &json!(2))
    );
    let asked = review::asked(&f.chain(), RUN);
    assert!(asked.review.contains(&"coverage".to_string()), "{asked:?}");
    assert_eq!(asked.judges, 2);
}

/// Spec 089 section 3.3 as section 3.4 reads it: a session whose init event
/// shows a tool outside the reading class is stopped, and its slot reads
/// `no-verdict`, `session-failed`, whatever it would have answered.
#[test]
fn a_judge_given_more_than_the_reading_class_is_no_verdict() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "no-findings", "findings": []});
    f.judge_replays(&judge_stream(&["Read", "Bash"], &answer(&block)));
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out}");
    let v = &f.verdicts()[0].detail.verdict;
    assert_eq!(
        (v.verdict, v.reason),
        (Word::NoVerdict, Some(Reason::SessionFailed))
    );
    let outcome = &f.judge_entries()[1].1;
    assert!(
        outcome["failure"]
            .as_str()
            .unwrap()
            .contains("tool-set-exceeded"),
        "{outcome}"
    );
    assert_eq!(outcome["applied"], json!(["Read", "Bash"]));
}

/// Section 3.4: a session that fails before it reports anything, one the
/// deadline ends, and one whose message carries no block are each
/// `no-verdict` with their own reason, and each counts as one of the slot's
/// sessions.
#[test]
fn a_failed_late_or_unparseable_judge_is_no_verdict() {
    let f = Fixture::accepted(None, &[]);
    f.judge("", "exit 1\n");
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out}");
    f.judge(
        &judge_stream(&READING, "")
            .lines()
            .next()
            .map(|init| format!("{init}\n"))
            .unwrap(),
        "/bin/cat \"$here/judge.jsonl\"\n/bin/sleep 30\n",
    );
    let started = std::time::Instant::now();
    let (code, out) = f.review_run(&["--budget", "2s"]);
    assert_eq!(code, 1, "{out}");
    assert!(started.elapsed() < std::time::Duration::from_secs(25));
    f.judge_replays(&judge_stream(
        &READING,
        "No findings: the change does what R-1 asks.",
    ));
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out}");
    let reasons: Vec<_> = f
        .verdicts()
        .iter()
        .map(|v| (v.detail.verdict.verdict, v.detail.verdict.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            (Word::NoVerdict, Some(Reason::SessionFailed)),
            (Word::NoVerdict, Some(Reason::Deadline)),
            (Word::NoVerdict, Some(Reason::Malformed)),
        ]
    );
    refused_quietly(&f, &[], "judge-attempts-exhausted");
}

/// Section 3.3, first row: a judge session's working directory is the
/// workspace, and it cannot create or change a file there; the candidate
/// has not moved after it, so its verdict counts.
#[test]
fn a_judge_session_cannot_write_the_workspace() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "no-findings", "findings": []});
    f.judge(
        &judge_stream(&READING, &answer(&block)),
        // It answers only from the workspace, after both writes were tried.
        "(printf planted > judge-wrote.txt) 2>/dev/null\n\
         (printf changed >> source.txt) 2>/dev/null\n\
         if [ -f session-work.txt ]; then /bin/cat \"$here/judge.jsonl\"; fi\n",
    );
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(!f.workspace().join("judge-wrote.txt").exists());
    assert_eq!(
        std::fs::read_to_string(f.workspace().join("source.txt")).unwrap(),
        "base"
    );
    let (code, out) = f.review_run(&[]);
    assert_eq!((code, &out["sessions"]), (0, &json!(0)), "{out}");
}

/// Sections 3.3 and 3.5: a slot is settled only by a `findings` or
/// `no-findings` verdict bound to the candidate and acceptance in force. A
/// verdict bound to another candidate settles nothing, so only that slot is
/// run; a refused judge's `no-verdict` and a malformed one leave a slot
/// owed, and a slot that has had three sessions is exhausted.
#[test]
fn only_a_reading_bound_to_the_candidate_in_force_settles_a_slot() {
    let f = Fixture::accepted(None, &["--judges", "2"]);
    f.verdict("spec-conformance", 1, no_findings(), None);
    f.verdict(
        "spec-conformance",
        2,
        no_findings(),
        Some("0000000000000000000000000000000000000000"),
    );
    f.verdict(
        "spec-conformance",
        2,
        Verdict::none(Reason::JudgeRefused),
        None,
    );
    f.verdict(
        "spec-conformance",
        2,
        Verdict::none(Reason::Malformed),
        None,
    );
    f.judge("", "exit 1\n");
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(out["sessions"], 1);
    let last = f.verdicts().pop().unwrap();
    assert_eq!(last.detail.slot, 2);
    let answer = refused_quietly(&f, &[], "judge-attempts-exhausted");
    assert!(
        answer["detail"].as_str().unwrap().contains("slot 2"),
        "{answer}"
    );
}

/// Section 3.11: with every slot settled the verb starts nothing; it exits 0
/// when every slot holds `no-findings` and 1 when any holds `findings`. A
/// verdict is not re-rolled, and `--judges` raises the count.
#[test]
fn settled_slots_answer_from_the_record_and_judges_raises_the_count() {
    let f = Fixture::accepted(None, &[]);
    f.verdict("spec-conformance", 1, no_findings(), None);
    let (code, answer) = f.review_run(&[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["sessions"], 0);
    assert_eq!(answer["defaulted"], true);
    assert_eq!(answer["slots"][0]["verdict"], "no-findings");
    assert_eq!(answer["budgetSeconds"], 900);
    f.verdict("spec-conformance", 2, a_finding(), None);
    let (code, answer) = f.review_run(&["--judges", "2"]);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["sessions"], 0);
    assert_eq!(answer["slots"][1]["verdict"], "findings");
    assert_eq!(f.launches(), 1);
}

/// Section 3.2: `--check` names a built-in or a declared check, whose
/// instructions the base must hold; the operands' bounds refuse; a value
/// that cannot be read is usage.
#[test]
fn review_run_refuses_operands_outside_its_rules() {
    let declared = json!({"checks": {"security": {"instructions": "docs/security.md"}}});
    let f = Fixture::accepted(Some(declared), &[]);
    f.verdict("spec-conformance", 1, no_findings(), None);
    refused_quietly(&f, &["--check", "style"], "unknown-check");
    let answer = refused_quietly(&f, &["--check", "security"], "malformed-policy");
    assert!(
        answer["detail"]
            .as_str()
            .unwrap()
            .contains("project.review.checks.security"),
        "{answer}"
    );
    let answer = refused_quietly(&f, &["--judges", "4"], "out-of-bounds");
    assert_eq!(answer["member"], "judges");
    let answer = refused_quietly(&f, &["--budget", "3601"], "out-of-bounds");
    assert_eq!(answer["member"], "budgetSeconds");
    refused_quietly(&f, &["--adapter", "codex"], "adapter-not-ratified");
    let root = f.root();
    for flags in [
        &["--budget", "soon"][..],
        &["--judges", "x"],
        &["--check"],
        &["--force"],
    ] {
        let out = f.cli(
            &[
                &["review", "run", root.as_str(), RUN][..],
                flags,
                &["--json"],
            ]
            .concat(),
        );
        assert_eq!(out.status.code(), Some(3), "{flags:?}");
    }
    let out = f.cli(&["review", "run", &root, "no-such-run", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(f.cli(&["project", "disarm", &root]).status.code(), Some(0));
    assert_eq!(
        f.cli(&["review", "run", &root, RUN, "--json"])
            .status
            .code(),
        Some(2)
    );
}

/// Section 3.3 and spec 004 section 3.18 rule 3 as spec 082 amends it: a
/// judge session's confinement lists the workspace as readable and not
/// writable. A process inside it reads a workspace file, cannot create or
/// change one, and writes only its own temporary directory.
#[test]
fn the_reading_confinement_reads_the_workspace_and_cannot_write_it() {
    use statecraft_home::confinement::{Roots, admit_reading};
    let fixture = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(fixture.path()).unwrap();
    let home = root.join("home");
    let records = home.join("records/k.startup");
    let exchange = home.join("exchange/k/runs/r/1");
    let target = root.join("target");
    let workspace = target.join(".statecraft/state/workspaces/r");
    for d in [&records, &exchange, &workspace] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(workspace.join("candidate.txt"), "the candidate\n").unwrap();
    let roots = |git_writes: Vec<PathBuf>| Roots {
        home: &home,
        target: &target,
        workspace: &workspace,
        exchange: &exchange,
        records: &records,
        gate: None,
        questions: None,
        git_writes,
        provider: false,
        authenticated: false,
        credential: None,
        witness: false,
    };
    let executable = Path::new(env!("CARGO_BIN_EXE_statecraft-cli"));
    assert!(
        admit_reading(
            roots(vec![root.join("objects")]),
            executable,
            "/usr/bin:/bin"
        )
        .is_err()
    );
    let admitted = admit_reading(roots(Vec::new()), executable, "/usr/bin:/bin").unwrap();
    let policy = &admitted.boundary.record().policy;
    assert!(
        policy
            .writable
            .iter()
            .all(|g| !g.path.starts_with(&workspace)),
        "{policy:?}"
    );
    let scratch = &admitted.variables["TMPDIR"];
    // Each write is tried in a subshell: a redirection that fails on the
    // special builtin `:` ends a POSIX shell (dash, Linux's /bin/sh), so a
    // refused write would otherwise end the script before the next probe.
    let script = format!(
        "IFS= read -r line < candidate.txt && echo \"read: $line\"; \
         if (: > candidate.txt); then echo changed; fi; \
         if (: > planted.txt); then echo planted; fi; \
         if (: > '{scratch}/own.txt'); then echo scratch; fi"
    );
    let out = statecraft_adapter::supervisor::capture_confined(
        Path::new("/bin/sh"),
        &["-c", &script],
        &workspace,
        &admitted.variables,
        b"",
        std::time::Duration::from_secs(10),
        &admitted.boundary,
    )
    .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let observed = format!(
        "stdout: {stdout:?}; stderr: {:?}; code: {:?}; signal: {:?}; timed out: {}",
        String::from_utf8_lossy(&out.stderr),
        out.code,
        out.signal,
        out.timed_out
    );
    assert!(stdout.contains("read: the candidate"), "{observed}");
    assert!(
        !stdout.contains("changed") && !stdout.contains("planted"),
        "{observed}"
    );
    assert!(stdout.contains("scratch"), "{observed}");
    assert_eq!(
        std::fs::read_to_string(workspace.join("candidate.txt")).unwrap(),
        "the candidate\n"
    );
    assert!(!workspace.join("planted.txt").exists());
}

/// Spec 103 sections 3.1, 3.3 and 3.4: the provider stands in for 2.1.337's
/// permission check. It answers only when the launch adds exactly one
/// directory, the one the prompt names, holding the inputs, and otherwise
/// reports a denied read. The verdict is the judge's, the outcome names the
/// directory granted, and the builder's launch in the same run carried none.
#[test]
fn judge_grant_reads_the_inputs_and_is_recorded() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "no-findings", "findings": []});
    std::fs::write(
        f.bin.path().join("denied.jsonl"),
        denied_stream(&answer(&block)),
    )
    .unwrap();
    f.judge(
        &judge_stream(&READING, &answer(&block)),
        "dir=\"${prompt#Read }\"; dir=\"${dir%%/frame.md*}\"\n\
         n=0; granted=\"\"; previous=\"\"\n\
         for arg in \"$@\"; do\n\
           if [ \"$previous\" = --add-dir ]; then n=$((n + 1)); granted=\"$arg\"; fi\n\
           previous=\"$arg\"\n\
         done\n\
         if [ \"$n\" = 1 ] && [ \"$granted\" = \"$dir\" ] && [ -f \"$granted/frame.md\" ]; then\n\
           /bin/cat \"$here/judge.jsonl\"\n\
         else /bin/cat \"$here/denied.jsonl\"; fi\n",
    );
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 0, "{out} {:?}", f.judge_entries());
    let v = &f.verdicts()[0].detail.verdict;
    assert_eq!((v.verdict, v.reason), (Word::NoFindings, None), "{v:?}");
    let outcome = &f.judge_entries()[1].1;
    let granted = PathBuf::from(outcome["grantedDirectory"].as_str().unwrap());
    assert!(granted.join("frame.md").is_file(), "{outcome}");
    assert_eq!(
        granted.parent().and_then(Path::file_name),
        Some(std::ffi::OsStr::new("judges")),
        "{outcome}"
    );
    assert!(
        granted
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("spec-conformance.1."),
        "{outcome}"
    );
    assert_eq!(
        std::fs::read_to_string(f.workspace().join("launches.txt")).unwrap(),
        "launched\n",
        "the builder's launch carried no additional directory"
    );
}

/// Spec 103 I-2, spec 082 section 3.4: a judge session the provider still
/// denies a read is `no-verdict`, `judge-refused`, whatever its message
/// says; the outcome names the directory the launch granted all the same.
#[test]
fn judge_grant_denied_read_is_still_judge_refused() {
    let f = Fixture::accepted(None, &[]);
    let block = json!({"verdict": "no-findings", "findings": []});
    f.judge_replays(&denied_stream(&answer(&block)));
    let (code, out) = f.review_run(&[]);
    assert_eq!(code, 1, "{out}");
    let v = &f.verdicts()[0].detail.verdict;
    assert_eq!(
        (v.verdict, v.reason),
        (Word::NoVerdict, Some(Reason::JudgeRefused)),
        "{v:?}"
    );
    let outcome = &f.judge_entries()[1].1;
    assert!(outcome["grantedDirectory"].is_string(), "{outcome}");
}

/// Spec 004 section 5, 2026-12-31: a signal that ends `review run` ends the
/// judge's process group with it. No verdict is recorded, as when the verb
/// was ended before.
#[test]
fn a_signal_to_review_run_ends_its_judge() {
    for (signal, number, mark) in [
        ("INT", 2, "sleep 3141"),
        ("TERM", 15, "sleep 3142"),
        ("HUP", 1, "sleep 3143"),
    ] {
        let f = Fixture::accepted(None, &["--judges", "1", "--check", "spec-conformance"]);
        f.judge("", &format!("/bin/{mark}\n"));
        let run = f.started(&["review", "run", &f.root(), RUN, "--json"]);
        interrupt::assert_ends_what_it_holds(run, mark, signal, number);
        assert!(f.verdicts().is_empty(), "SIG{signal} left a verdict");
    }
}

/// The same for the acceptance suite `accept` runs.
#[test]
fn a_signal_to_accept_ends_its_suite() {
    let f = Fixture::new(None);
    let (code, answer) = f.run(&[]);
    assert_eq!(code, 0, "{answer}");
    let mark = "sleep 3144";
    std::fs::write(f.bin.path().join("suite"), format!("/bin/{mark}")).unwrap();
    let run = f.started(&["accept", &f.root(), RUN, "--json"]);
    interrupt::assert_ends_what_it_holds(run, mark, "TERM", 15);
}
