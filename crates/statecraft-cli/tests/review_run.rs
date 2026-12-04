//! Spec 082 sections 3.2 and 3.3 through the built binary: `run --judges`
//! recording the work order's member, `review run` deciding which judge
//! sessions are owed and refusing every state section 3.3 refuses, and the
//! reading confinement a judge session is given.
//!
//! No provider is launched for a judge. The only ratified adapter does not
//! declare which of its tools write or execute, so every owed slot is
//! refused `capability-undeclared` before any session; the tests count the
//! provider's launches to show it. Verdicts are appended to the record as a
//! judge session's would be, to show which of them settle a slot. The
//! producer is the stub `review_decision.rs` uses, and the builder's session
//! is a script that replays a recorded stream.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

use serde_json::{Value, json};
use statecraft_review::verdict::{
    Finding, Independence, Party, Reason, Severity, Verdict, Word, finding_id,
};
use statecraft_run::record::Chain;
use statecraft_run::review::{self, VERDICT_SUBJECT, VerdictRecord};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RUN: &str = "107-x";

fn git(at: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

const PRODUCER: &str = r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","status":"approved","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}' ;;
  'verify '*' --plan --json') if [ -f "$here/suite" ]; then printf '{"exitCode":0,"ok":true,"report":{"commands":["%s"],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' "$(/bin/cat "$here/suite")" $2; else printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2; fi ;;
  'delta --base '*' --head '*' --json')
    changes="$(git diff --name-only "$3" "$5" | /usr/bin/sed 's/.*/{"path":"&","change":"modified","classes":["implementation"]}/' | /usr/bin/paste -sd, -)"
    printf '{"exitCode":0,"ok":true,"report":{"schemaVersion":"0.1.0","tool":{"name":"spec-spine","version":"0.22.0"},"classifiedUnder":"base","base":"%s","mergeBase":"%s","head":"%s","changes":[%s],"counts":{},"priorPolicy":{"required":false,"classes":[]}},"schemaVersion":"0.6.0","verb":"delta"}' "$3" "$3" "$5" "$changes" ;;
  'registry closure --help') exit 0 ;;
  'registry closure --request - --json') /bin/cat > /dev/null; /bin/cat "$here/closure-answer" ;;
  *) exit 3 ;;
esac
"#;

/// The builder's provider: counts its launches in the one directory it may
/// write, which also leaves the candidate a change, and replays
/// a recorded stream under the permission mode the settings document grants.
const PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
here="$(dirname "$0")"
settings=""
while [ "$#" -gt 0 ]; do
  case "$1" in --settings) settings="$2"; shift ;; esac
  shift
done
/bin/cat > /dev/null
echo launched >> launches.txt
printf work > session-work.txt
mode="$(/usr/bin/sed -n 's/.*"defaultMode": *"\([^"]*\)".*/\1/p' "$settings" 2>/dev/null | /usr/bin/sed -n '1p')"
case "$mode" in *[!A-Za-z]*) mode="" ;; esac
if [ -n "$mode" ]; then
  /usr/bin/sed "s/\"permissionMode\":\"[^\"]*\"/\"permissionMode\":\"$mode\"/" "$here/native.jsonl"
else
  /bin/cat "$here/native.jsonl"
fi
"#;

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
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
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
            .env("USER", "fixture-operator")
            .output()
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

/// Section 3.3: an owed slot needs a request that allows only reading
/// tools, and the ratified adapter does not declare which of its tools
/// write or execute, so the verb refuses before any session and records
/// nothing. With no judge check asked for, the owed check is
/// `spec-conformance`, defaulted.
#[test]
fn an_owed_slot_is_refused_capability_undeclared_before_any_session() {
    let f = Fixture::accepted(None, &[]);
    let answer = refused_quietly(&f, &[], "capability-undeclared");
    assert_eq!(answer["adapter"], "claude-code");
    assert_eq!(
        answer["owed"],
        json!([{"check": "spec-conformance", "slot": 1, "sessions": 0}])
    );
    assert_eq!(f.launches(), 1, "only the builder was launched");
}

/// Sections 3.3 and 3.5: a slot is settled only by a `findings` or
/// `no-findings` verdict bound to the candidate and acceptance in force. A
/// refused judge's `no-verdict`, a malformed one and a verdict bound to
/// another candidate settle nothing, and a slot that has had three sessions
/// is exhausted.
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
    let answer = refused_quietly(&f, &[], "capability-undeclared");
    assert_eq!(
        answer["owed"],
        json!([{"check": "spec-conformance", "slot": 2, "sessions": 0}])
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
    let answer = refused_quietly(&f, &[], "capability-undeclared");
    assert_eq!(answer["owed"][0]["sessions"], 2);
    f.verdict("spec-conformance", 2, Verdict::none(Reason::Deadline), None);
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
    let answer = refused_quietly(&f, &["--judges", "2"], "capability-undeclared");
    assert_eq!(answer["owed"][0]["slot"], 2);
    f.verdict("spec-conformance", 2, a_finding(), None);
    let (code, answer) = f.review_run(&["--judges", "2"]);
    assert_eq!(code, 1, "{answer}");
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
    let (code, answer) = f.review_run(&["--budget", "1h", "--check", "coverage"]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "capability-undeclared");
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
