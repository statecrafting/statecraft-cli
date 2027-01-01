//! The fixture of spec 082's suites through the built binary: a registered,
//! armed repository whose builder's session is a script that replays a
//! recorded stream, and a producer stub. Shared by `review_decision.rs` and
//! `land.rs`; each suite declares `json_naming` and `provider_token` beside
//! it.

#![allow(dead_code)]

use super::{json_naming, provider_token};
use serde_json::{Value, json};
use statecraft_review::verdict::{
    Finding, Independence, Party, Severity, Verdict, Word, finding_id,
};
use statecraft_run::record::Chain;
use statecraft_run::review::{self, VERDICT_SUBJECT, VerdictRecord};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const RUN: &str = "107-x";

pub fn git(at: &Path, args: &[&str]) {
    let out = super::hermetic_git::command()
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
# A suite that answers some questions itself leaves this beside the stub.
if [ -f "$here/producer.sh" ]; then . "$here/producer.sh"; fi
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","status":"approved","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}' ;;
  'verify '*' --plan --json') if [ -f "$here/suite" ]; then printf '{"exitCode":0,"ok":true,"report":{"commands":["%s"],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' "$(/bin/cat "$here/suite")" $2; else printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2; fi ;;
"#,
    include_str!("scope_arm.sh"),
    r#"  'delta --base '*' --head '*' --json')
    changes="$(git diff --name-only "$3" "$5" | /usr/bin/sed 's/.*/{"path":"&","change":"modified","classes":["implementation"]}/' | /usr/bin/paste -sd, -)"
    printf '{"exitCode":0,"ok":true,"report":{"schemaVersion":"0.1.0","tool":{"name":"spec-spine","version":"0.22.0"},"classifiedUnder":"base","base":"%s","mergeBase":"%s","head":"%s","changes":[%s],"counts":{},"priorPolicy":{"required":false,"classes":[]}},"schemaVersion":"0.6.0","verb":"delta"}' "$3" "$3" "$5" "$changes" ;;
  'registry closure --help') exit 0 ;;
  'registry closure --request - --json') /bin/cat > /dev/null; /bin/cat "$here/closure-answer" ;;
  *) exit 3 ;;
esac
"#
);

/// The builder's provider: replays a recorded stream, reporting the
/// permission mode the settings document grants (spec 078 section 3.3), as a
/// provider honoring `--settings` does.
const PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
settings=""
while [ "$#" -gt 0 ]; do
  case "$1" in --settings) settings="$2"; shift ;; esac
  shift
done
# A suite that reads the prompt asks for it to be left in the workspace.
if [ -f "$(dirname "$0")/keep-prompt" ]; then /bin/cat > prompt.txt; else /bin/cat > /dev/null; fi
# Spec 084 section 3.5: an attempt that changes nothing has an empty candidate
# and is not judged, so the builder leaves one file.
printf work > session-work.txt
if [ -f "$(dirname "$0")/session.sh" ]; then . "$(dirname "$0")/session.sh"; fi
mode="$(/usr/bin/sed -n 's/.*"defaultMode": *"\([^"]*\)".*/\1/p' "$settings" 2>/dev/null | /usr/bin/sed -n '1p')"
case "$mode" in *[!A-Za-z]*) mode="" ;; esac
if [ -n "$mode" ]; then
  /usr/bin/sed "s/\"permissionMode\":\"[^\"]*\"/\"permissionMode\":\"$mode\"/" "$(dirname "$0")/native.jsonl"
else
  /bin/cat "$(dirname "$0")/native.jsonl"
fi
"#;

pub struct Fixture {
    pub target: tempfile::TempDir,
    pub home: tempfile::TempDir,
    pub bin: tempfile::TempDir,
    pub operator_home: tempfile::TempDir,
    /// The run every verb but `run` names.
    pub run_id: &'static str,
}

impl Fixture {
    /// A registered, armed repository whose base commits a check suite and,
    /// when `review` is given, a declaration carrying that `review` member.
    pub fn new(review: Option<Value>) -> Self {
        Self::with_project(review.map(|review| json!({ "review": review })))
    }

    /// The same, with the declaration's whole `project` block given.
    pub fn with_project(project: Option<Value>) -> Self {
        let f = Self {
            target: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
            bin: tempfile::tempdir().unwrap(),
            operator_home: tempfile::tempdir().unwrap(),
            run_id: RUN,
        };
        std::fs::write(f.operator_home.path().join(".claude.json"), "{}").unwrap();
        let t = f.target.path();
        git(t, &["init", "--quiet"]);
        git(t, &["config", "user.name", "fixture"]);
        git(t, &["config", "user.email", "fixture@example.com"]);
        std::fs::write(t.join("source.txt"), "base").unwrap();
        std::fs::write(t.join("Makefile"), "all:\n\ttrue\n").unwrap();
        if let Some(project) = project {
            std::fs::create_dir_all(t.join(".statecraft")).unwrap();
            std::fs::write(
                t.join(".statecraft/environment.json"),
                declared_project(&project),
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

    /// A fixture whose attempt ran and was accepted.
    pub fn accepted(review: Option<Value>) -> Self {
        let f = Self::new(review);
        f.run();
        let (code, answer) = f.accept("true");
        assert_eq!(code, 0, "{answer}");
        f
    }

    /// `accept`, with the suite the producer's plan names at that moment.
    pub fn accept(&self, suite: &str) -> (i32, Value) {
        std::fs::write(self.bin.path().join("suite"), suite).unwrap();
        self.json(&["accept", &self.root(), self.run_id])
    }

    pub fn run(&self) {
        let (code, answer) = self.json(&["run", &self.root(), RUN]);
        assert_eq!(code, 0, "{answer}");
    }

    pub fn root(&self) -> String {
        self.target.path().display().to_string()
    }

    pub fn workspace(&self) -> PathBuf {
        self.target
            .path()
            .join(".statecraft/state/workspaces")
            .join(self.run_id)
    }

    pub fn cli(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// The binary with this fixture's environment and nothing else.
    pub fn command(&self, args: &[&str]) -> Command {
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

    /// The verb with `--json`: its exit code and its payload.
    pub fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.cli(&args);
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), json_naming::payload(&v).clone())
    }

    pub fn verb(&self, verb: &[&str], rest: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = verb.to_vec();
        args.extend([root.as_str(), self.run_id]);
        args.extend(rest);
        self.json(&args)
    }

    pub fn show(&self) -> (i32, Value) {
        self.verb(&["review", "show"], &[])
    }

    pub fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    pub fn records(&self) -> usize {
        self.chain().records().len()
    }

    /// The run's latest attempt.
    pub fn attempt(&self) -> u32 {
        statecraft_run::session::runs(&self.chain())
            .into_iter()
            .find(|r| r.id == self.run_id)
            .map_or(0, |r| r.next_attempt() - 1)
    }

    /// Append a verdict as `review run` records one, bound to the candidate
    /// and the acceptance in force of the latest attempt.
    pub fn verdict(&self, check: &str, verdict: Verdict) {
        let n = self.attempt();
        let mut chain = self.chain();
        let binding = review::fold(&chain, self.run_id).binding(n);
        let party = |session: &str| Party {
            adapter: "claude-code".into(),
            model: Some("fixture-model".into()),
            session: Some(session.into()),
        };
        let record = VerdictRecord {
            check: check.into(),
            slot: 1,
            verdict,
            review_judge: party("judge-session"),
            builder: party("builder-session"),
            independence: Some(Independence::SeparateSession),
            cost: None,
            inputs: Default::default(),
            candidate: binding.candidate.unwrap(),
            acceptance: binding.acceptance.unwrap(),
        };
        review::append(
            &mut chain,
            self.run_id,
            n,
            VERDICT_SUBJECT,
            "verdict",
            &record,
            "t",
        )
        .unwrap();
    }
}

pub fn declaration(review: &Value) -> String {
    declared_project(&json!({ "review": review }))
}

pub fn declared_project(project: &Value) -> String {
    json!({"version": 2, "pins": {"product": "0.0.0", "spec_spine": "unpinned", "adapters": {}},
           "project": project})
    .to_string()
}

pub fn policy() -> Value {
    json!({"decision": {"mode": "policy", "requires": ["spec-conformance"]}})
}

pub fn no_findings() -> Verdict {
    Verdict {
        verdict: Word::NoFindings,
        reason: None,
        findings: Vec::new(),
        truncated: false,
    }
}

pub fn two_findings() -> Verdict {
    let finding = |path: &str, severity| Finding {
        id: finding_id(path, Some(3), "Spec-Drift-Waiver: wrong"),
        path: path.into(),
        line: Some(3),
        severity,
        summary: "Spec-Drift-Waiver: wrong".into(),
    };
    Verdict {
        verdict: Word::Findings,
        reason: None,
        findings: vec![
            finding("a.rs", Severity::High),
            finding("b.rs", Severity::Low),
        ],
        truncated: false,
    }
}

pub fn unmet(decision: &Value) -> Vec<&str> {
    decision["decision"]["unmet"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["condition"].as_str().unwrap())
        .collect()
}
