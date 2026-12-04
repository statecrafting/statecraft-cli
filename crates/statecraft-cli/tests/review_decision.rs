//! Spec 082 through the built binary: the acceptance record `accept` appends,
//! and `review show`, `review decide`, `review land` and `review hold` over
//! it.
//!
//! No provider is launched for a judge here: a verdict is appended to the
//! record as `review run` appends one, and the verbs under test read it. The
//! producer is the stub `contract_binding.rs` uses, and the builder's session
//! is a script that replays a recorded stream.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

use serde_json::{Value, json};
use statecraft_review::verdict::{
    Finding, Independence, Party, Severity, Verdict, Word, finding_id,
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
/bin/cat > /dev/null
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

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
    operator_home: tempfile::TempDir,
}

impl Fixture {
    /// A registered, armed repository whose base commits a check suite and,
    /// when `review` is given, a declaration carrying that `review` member.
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
            std::fs::write(t.join(".statecraft/environment.json"), declaration(&review)).unwrap();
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
    fn accepted(review: Option<Value>) -> Self {
        let f = Self::new(review);
        f.run();
        let (code, answer) = f.accept("true");
        assert_eq!(code, 0, "{answer}");
        f
    }

    /// `accept`, with the suite the producer's plan names at that moment.
    fn accept(&self, suite: &str) -> (i32, Value) {
        std::fs::write(self.bin.path().join("suite"), suite).unwrap();
        self.json(&["accept", &self.root(), RUN])
    }

    fn run(&self) {
        let (code, answer) = self.json(&["run", &self.root(), RUN]);
        assert_eq!(code, 0, "{answer}");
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

    fn verb(&self, verb: &[&str], rest: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = verb.to_vec();
        args.extend([root.as_str(), RUN]);
        args.extend(rest);
        self.json(&args)
    }

    fn show(&self) -> (i32, Value) {
        self.verb(&["review", "show"], &[])
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn records(&self) -> usize {
        self.chain().records().len()
    }

    /// Append a verdict as `review run` records one, bound to the candidate
    /// and the acceptance in force.
    fn verdict(&self, check: &str, verdict: Verdict) {
        let mut chain = self.chain();
        let binding = review::fold(&chain, RUN).binding(1);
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
        review::append(&mut chain, RUN, 1, VERDICT_SUBJECT, "verdict", &record, "t").unwrap();
    }
}

fn declaration(review: &Value) -> String {
    json!({"version": 2, "pins": {"product": "0.0.0", "spec_spine": "unpinned", "adapters": {}},
           "project": {"review": review}})
    .to_string()
}

fn policy() -> Value {
    json!({"decision": {"mode": "policy", "requires": ["spec-conformance"]}})
}

fn no_findings() -> Verdict {
    Verdict {
        verdict: Word::NoFindings,
        reason: None,
        findings: Vec::new(),
        truncated: false,
    }
}

fn two_findings() -> Verdict {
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

fn unmet(decision: &Value) -> Vec<&str> {
    decision["decision"]["unmet"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["condition"].as_str().unwrap())
        .collect()
}

/// Section 3.5: `accept` appends what it formed, and a refused `accept`
/// appends nothing.
#[test]
fn accept_appends_the_acceptance_it_forms_and_a_refused_accept_appends_nothing() {
    let f = Fixture::new(None);
    f.run();
    // Before `accept`, the attempt reads `not-recorded` and the next step is
    // to accept it.
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["acceptance"], "not-recorded");
    assert_eq!(shown["next"], "accept");

    let before = f.records();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.records(), before + 1);
    assert_eq!(answer["acceptanceRecord"]["id"], "acceptance-000001");
    let fold = review::fold(&f.chain(), RUN);
    let record = fold.acceptance(1).unwrap();
    assert_eq!(record.detail.word, "accepted");
    assert_eq!(record.digest, answer["acceptanceRecord"]["digest"]);
    assert_eq!(
        record.detail.candidate.as_deref(),
        answer["receipt"]["candidate"].as_str()
    );
    assert_eq!(record.detail.base, answer["receipt"]["base"]);
    assert_eq!(
        record.detail.policy_digest.as_deref(),
        answer["receipt"]["policy_digest"].as_str()
    );
    assert!(record.detail.receipt_digest.is_some());
    assert!(record.detail.tree.is_some());
    assert!(record.detail.authority_paths.is_empty());
    assert_eq!(record.detail.contract["word"], "current");

    // A failing suite is a finding (exit 1) and is recorded as what it is.
    let (code, answer) = f.accept("false");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    assert_eq!(fold.acceptance(1).unwrap().id, "acceptance-000002");
    assert_eq!(fold.acceptance(1).unwrap().detail.word, "failed");
    assert_eq!(f.show().1["next"], "operator");

    // A refused `accept` (exit 2) appends nothing.
    // Spec 084 section 3.7: the candidate is named by its own reference.
    let reference = f
        .target
        .path()
        .join(".git/refs/statecraft/candidates/107-x/1");
    std::fs::remove_file(&reference).unwrap();
    std::os::unix::fs::symlink(f.target.path().join("source.txt"), &reference).unwrap();
    let before = f.records();
    assert_eq!(f.accept("true").0, 2);
    assert_eq!(f.records(), before);
}

/// R-5: without a committed policy no candidate is decided `land` except by
/// a named operator.
#[test]
fn with_no_policy_only_an_operator_lands() {
    let f = Fixture::accepted(None);
    let (code, shown) = f.show();
    assert_eq!(code, 1);
    assert_eq!(shown["next"], "judge", "{shown}");
    assert_eq!(shown["reviewList"][1]["name"], "spec-conformance");
    assert_eq!(shown["reviewList"][1]["defaulted"], true);
    assert_eq!(shown["reviewList"][1]["state"], "missing");

    let before = f.records();
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "operator-required");
    assert_eq!(f.records(), before, "nothing is recorded");

    // An operator may land with no judge run at all; the check that did not
    // return is named.
    let (code, landed) = f.verb(&["review", "land"], &["bart", "read", "the", "diff"]);
    assert_eq!(code, 0, "{landed}");
    let decision = &landed["decision"];
    assert_eq!(decision["id"], "decision-000001");
    assert_eq!(decision["value"], "land");
    assert_eq!(decision["by"], json!({"kind": "operator", "name": "bart"}));
    assert_eq!(decision["reason"], "read the diff");
    assert_eq!(decision["notReturned"], json!(["spec-conformance"]));
    let (code, shown) = f.show();
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["next"], "deliver");
    assert_eq!(shown["decision"]["id"], "decision-000001");

    // A candidate reference that names another commit after the decision:
    // the acceptance is stale, nothing is in force, and the account says so
    // instead of `deliver`. Nothing supervised can move that reference (spec
    // 084 section 3.4); the test moves it as the operator's own Git could.
    git(
        f.target.path(),
        &["update-ref", "refs/statecraft/candidates/107-x/1", "HEAD"],
    );
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["acceptance"]["stale"], true);
    assert_eq!(shown["decision"], Value::Null);
    assert_eq!(shown["next"], "accept");

    // Mode `operator` with every slot returned still needs a person.
    let g = Fixture::accepted(None);
    g.verdict("spec-conformance", no_findings());
    assert_eq!(g.show().1["next"], "operator");
}

/// R-5 and section 3.13: a policy holds before any judge ran, naming what is
/// missing, and lands only on the full condition.
#[test]
fn a_policy_holds_naming_what_failed_and_lands_only_on_the_full_condition() {
    let f = Fixture::accepted(Some(policy()));
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(held["decision"]["value"], "hold");
    assert_eq!(unmet(&held), ["verdict-missing"]);
    assert_eq!(held["decision"]["by"]["kind"], "policy");
    assert_eq!(held["decision"]["policy"]["mode"]["layer"], "project");
    assert_eq!(held["decision"]["policy"]["blocking"]["layer"], "defaulted");
    // A hold for a missing verdict has nothing a builder can act on, and a
    // slot is still owed.
    let (code, shown) = f.show();
    assert_eq!(code, 1);
    assert_eq!(shown["next"], "operator", "{shown}");

    f.verdict("spec-conformance", no_findings());
    let (code, landed) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 0, "{landed}");
    assert_eq!(landed["decision"]["value"], "land");
    assert_eq!(landed["decision"]["considered"][0]["counted"], true);
    assert_eq!(landed["decision"]["unmet"], json!([]));
    let (code, shown) = f.show();
    assert_eq!(
        (code, shown["next"].as_str()),
        (0, Some("deliver")),
        "{shown}"
    );
    assert_eq!(shown["verdicts"][0]["standing"], "counted");
    assert!(shown["verdicts"][0].get("reviewJudge").is_some());
}

/// Section 3.13: a file in the workspace changes after `accept`.
#[test]
fn a_candidate_that_moved_after_accept_is_refused_by_every_deciding_verb() {
    let f = Fixture::accepted(Some(policy()));
    f.verdict("spec-conformance", no_findings());
    std::fs::write(f.workspace().join("source.txt"), "changed after accept").unwrap();
    let before = f.records();
    for (verb, rest) in [
        (["review", "decide"], &[][..]),
        (["review", "land"], &["bart", "looks fine"][..]),
    ] {
        let (code, refused) = f.verb(&verb, rest);
        assert_eq!(code, 2, "{refused}");
        assert_eq!(refused["reason"], "candidate-moved", "{refused}");
    }
    assert_eq!(f.records(), before);
    // A hold requires only that the attempt exists.
    assert_eq!(f.verb(&["review", "hold"], &["bart", "it moved"]).0, 0);
}

#[test]
fn an_operator_cannot_land_what_acceptance_did_not_accept() {
    let f = Fixture::new(None);
    f.run();
    let (code, refused) = f.verb(&["review", "land"], &["bart", "trust me"]);
    assert_eq!(code, 2);
    assert_eq!(refused["reason"], "not-accepted", "{refused}");
    assert_eq!(f.accept("false").0, 1);
    let (code, refused) = f.verb(&["review", "land"], &["bart", "trust me"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-accepted"))
    );

    // The refusals of an operator's verbs, each exit 2 and nothing recorded.
    let before = f.records();
    let (code, refused) = f.verb(&["review", "hold"], &["bart"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "operator-and-reason-required");
    let (code, refused) = f.verb(&["review", "hold"], &["bart", "no", "--finding", "nope"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("unknown-finding"))
    );
    let root = f.root();
    let code = |args: &[&str]| f.cli(args).status.code();
    assert_eq!(
        code(&["review", "show", &root, "no-such-run", "--json"]),
        Some(2)
    );
    assert_eq!(
        code(&["review", "hold", &root, "no-such-run", "bart", "no"]),
        Some(2)
    );
    assert_eq!(f.records(), before);
    // A missing operand is usage.
    assert_eq!(f.cli(&["review", "land", &root]).status.code(), Some(3));
    assert_eq!(f.cli(&["review", "show", &root]).status.code(), Some(3));
}

/// Section 3.13: an operator lands over two findings, and both are `waived`
/// under the operator's name. Section 3.6: the policy does not replace an
/// operator's decision.
#[test]
fn findings_hold_a_policy_and_an_operator_lands_over_them() {
    let f = Fixture::accepted(Some(policy()));
    f.verdict("spec-conformance", two_findings());
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(unmet(&held), ["verdict-missing", "findings"]);
    let findings = held["decision"]["findings"].as_array().unwrap();
    assert!(findings.iter().all(|f| f["disposition"] == "carried"));
    let (_, shown) = f.show();
    assert_eq!(shown["next"], "rework", "{shown}");
    assert_eq!(shown["attempts"], json!({"count": 1, "bound": 3}));

    // An operator's hold may carry one finding and waive the other.
    let low = findings[1]["id"].as_str().unwrap();
    let (code, held) = f.verb(
        &["review", "hold"],
        &["bart", "only this", "--finding", low],
    );
    assert_eq!(code, 0, "{held}");
    assert_eq!(held["decision"]["findings"][0]["disposition"], "waived");
    assert_eq!(held["decision"]["findings"][1]["disposition"], "carried");
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("operator-decided"))
    );

    // An operator may replace any decision.
    let (code, landed) = f.verb(&["review", "land"], &["bart", "both are wrong"]);
    assert_eq!(code, 0, "{landed}");
    let findings = landed["decision"]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().all(|f| f["disposition"] == "waived"));
    assert_eq!(landed["decision"]["by"]["name"], "bart");
    assert_eq!(f.show().1["next"], "deliver");
}

/// Section 3.13: accepting the same bytes again stops the earlier
/// `no-findings` counting, and the finding still holds a policy decision.
#[test]
fn accepting_again_supersedes_a_pass_and_a_finding_still_holds() {
    let review =
        json!({"decision": {"mode": "policy", "requires": ["spec-conformance", "coverage"]}});
    let f = Fixture::accepted(Some(review));
    f.verdict("spec-conformance", no_findings());
    f.verdict("coverage", two_findings());
    assert_eq!(f.accept("true").0, 0);
    let (_, shown) = f.show();
    assert_eq!(shown["verdicts"][0]["standing"], "superseded", "{shown}");
    assert_eq!(shown["verdicts"][1]["standing"], "holds");
    assert_eq!(
        shown["decision"],
        Value::Null,
        "a new acceptance leaves the run undecided"
    );
    assert_eq!(shown["next"], "judge");
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert!(unmet(&held).contains(&"findings"), "{held}");
    assert!(unmet(&held).contains(&"verdict-missing"), "{held}");
}

/// Section 3.13: a candidate that edits `.statecraft/environment.json` is
/// held by the policy, `authority-change`, whatever the verdicts; and an
/// operator cannot land what acceptance did not accept.
#[test]
fn a_candidate_that_edits_the_declaration_is_held_authority_change() {
    let f = Fixture::new(Some(policy()));
    let weaker =
        json!({"decision": {"mode": "policy", "requires": ["coverage"], "blocking": "high"}});
    // The session weakens the policy that judges it. The candidate is what
    // the workspace holds when the attempt completes (spec 084 section 3.1),
    // so the edit is made by the session and not after it.
    std::fs::write(f.bin.path().join("weaker.json"), declaration(&weaker)).unwrap();
    std::fs::write(
        f.bin.path().join("session.sh"),
        "/bin/cat \"$(dirname \"$0\")/weaker.json\" > .statecraft/environment.json\n",
    )
    .unwrap();
    f.run();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    let record = &fold.acceptance(1).unwrap().detail;
    assert_eq!(record.word, "failed");
    assert_eq!(record.authority_paths, [".statecraft/environment.json"]);

    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(held["decision"]["value"], "hold");
    assert!(unmet(&held).contains(&"authority-change"), "{held}");
    // The policy evaluated is the base's, not the candidate's.
    assert_eq!(
        held["decision"]["policy"]["requires"]["value"],
        json!(["spec-conformance"])
    );
    let (code, refused) = f.verb(&["review", "land"], &["bart", "I read it"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-accepted"))
    );
}

#[test]
fn a_malformed_policy_at_the_base_refuses_the_decision_naming_the_entry() {
    let f = Fixture::accepted(Some(json!({"decision": {"mode": "policy"}})));
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "malformed-policy");
    assert!(refused["detail"].as_str().unwrap().contains("requires"));
    let (_, shown) = f.show();
    assert!(shown["policy"]["malformed"].is_string(), "{shown}");
}
