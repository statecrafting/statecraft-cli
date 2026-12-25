//! The contract an attempt is bound to, through the built binary: bound by
//! `run`, compared by `accept`.
//!
//! Spec 003 section 3.1.3 and spec 005 section 3.18. The producer is a stub
//! that answers `registry closure` from files this test writes, in the shapes
//! the unreleased spec-spine `3b67b63d` was measured answering on 2026-09-22:
//! a digest and members on success, exit 1 naming an unresolved member, exit
//! 2 for a stale ledger. A second stub answers `registry closure --help` with
//! the pinned 0.20.0's usage code, 3, as that version was measured doing. No
//! stub claims a producer release carries anything.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn git(at: &Path, args: &[&str]) {
    let out = hermetic_git::command()
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

fn executable(path: &Path, script: &str) {
    statecraft_adapter::fixture::install_script(path, script, 0o755).unwrap();
}

struct Fixture {
    target: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
    operator_home: tempfile::TempDir,
}

const EXPANSION: &str = concat!(
    r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","status":"approved","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"},{"id":"R-2","kind":"requirement","text":"u","anchor":"a","withdrawn":true}]}]}' ;;
  'verify '*' --plan --json') if [ -f "$here/suite-plan" ]; then /bin/cat "$here/suite-plan"; exit 0; fi; printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
"#,
    include_str!("support/scope_arm.sh"),
    r#"  'delta --base '*' --head '*' --json')
    # A spec file is classed as `spec-class` beside the stub says (spec 085
    # section 3.1's table), the derived directory `derived`, the rest
    # `implementation`.
    changes="$(git diff --name-only "$3" "$5" | while read -r p; do
      c=implementation
      case "$p" in
        (specs/*/spec.md) c="$(/bin/cat "$here/spec-class" 2>/dev/null || echo implementation)" ;;
        (.statecraft/derived/*) c=derived ;;
      esac
      printf '{"path":"%s","change":"modified","classes":["%s"]}\n' "$p" "$c"
    done | /usr/bin/paste -sd, -)"
    printf '{"exitCode":0,"ok":true,"report":{"schemaVersion":"0.1.0","tool":{"name":"spec-spine","version":"0.22.0"},"classifiedUnder":"base","base":"%s","mergeBase":"%s","head":"%s","changes":[%s],"counts":{},"priorPolicy":{"required":false,"classes":[]}},"schemaVersion":"0.6.0","verb":"delta"}' "$3" "$3" "$5" "$changes" ;;
  'registry closure --help') exit 0 ;;
  'registry closure --request - --json')
    /bin/cat > "$here/closure-request"
    code="$(/bin/cat "$here/closure-exit" 2>/dev/null || echo 0)"
    if [ "$code" = 0 ]; then /bin/cat "$here/closure-answer"; else echo "spec-spine: $(/bin/cat "$here/closure-stderr")" >&2; fi
    exit "$code" ;;
  *) exit 3 ;;
esac
"#
);

const RELEASED: &str = r#"#!/bin/sh
case "$*" in
  --version) echo 'spec-spine 0.20.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending"}]}' ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  'registry closure --help') echo "error: unrecognized subcommand 'closure'" >&2; exit 3 ;;
  *) exit 3 ;;
esac
"#;

/// The provider does a session's work before it answers: the script a test
/// wrote beside it, or one new file. Spec 084 makes an attempt that changed
/// nothing an empty candidate, which `accept` does not judge.
const PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
/bin/cat > /dev/null
here="$(dirname "$0")"
if [ -f "$here/session.sh" ]; then . "$here/session.sh" > /dev/null 2>&1
else printf work > session-work.txt
fi
/bin/cat "$here/native.jsonl"
"#;

fn answer(digest: &str, r1_text: &str, r2_withdrawn: bool) -> String {
    serde_json::json!({
        "digest": digest,
        "members": [
            {"kind": "spec", "spec": "107-x", "contentHash": format!("hash-of-{digest}")},
            {"kind": "obligation", "spec": "107-x", "id": "R-1", "obligationKind": "requirement",
             "text": r1_text, "anchor": "a", "sectionDigest": "s1"},
            {"kind": "obligation", "spec": "107-x", "id": "R-2", "obligationKind": "requirement",
             "text": "u", "anchor": "a", "sectionDigest": "s1", "withdrawn": r2_withdrawn}
        ],
        "schemaVersion": "0.6.0"
    })
    .to_string()
}

impl Fixture {
    fn new(producer: &str) -> Self {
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
        git(t, &["add", "source.txt"]);
        git(t, &["commit", "--quiet", "-m", "fixture base"]);
        executable(&f.bin.path().join("spec-spine"), producer);
        executable(&f.bin.path().join("claude"), PROVIDER);
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl"),
            f.bin.path().join("native.jsonl"),
        )
        .unwrap();
        // Bound as the stub's list declares: R-2 already withdrawn.
        f.closure(&answer("d1", "t", true), 0, "");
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

    fn root(&self) -> String {
        self.target.path().display().to_string()
    }

    fn bin(&self) -> PathBuf {
        self.bin.path().to_path_buf()
    }

    fn closure(&self, answer: &str, exit: i32, stderr: &str) {
        std::fs::write(self.bin().join("closure-answer"), answer).unwrap();
        std::fs::write(self.bin().join("closure-exit"), exit.to_string()).unwrap();
        std::fs::write(self.bin().join("closure-stderr"), stderr).unwrap();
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
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin().display()))
            .env("USER", "fixture-operator")
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> (i32, serde_json::Value) {
        let out = self.cli(args);
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), v)
    }

    fn run(&self) -> (i32, serde_json::Value) {
        self.json(&["run", &self.root(), "107-x", "--json"])
    }

    fn accept(&self) -> (i32, serde_json::Value) {
        self.json(&["accept", &self.root(), "107-x", "--json"])
    }
}

/// `run` asks for the spec and every obligation it declares, withdrawn ones
/// included, and records the producer's answer verbatim in the intent and in
/// its answer.
#[test]
fn run_binds_the_spec_and_every_declared_obligation_before_any_effect() {
    let f = Fixture::new(EXPANSION);
    let (code, v) = f.run();
    assert_eq!(code, 0, "{v}");
    let contract = &json_naming::payload(&v)["contract"];
    assert_eq!(contract["state"], "bound", "{v}");
    assert_eq!(contract["digest"], "d1");
    assert_eq!(contract["producer"], "0.22.0");
    assert_eq!(contract["members"].as_array().unwrap().len(), 3);
    let request: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.bin().join("closure-request")).unwrap()).unwrap();
    assert_eq!(
        request,
        serde_json::json!({"specs": ["107-x"], "obligations": ["107-x#R-1", "107-x#R-2"]})
    );
    assert!(
        v["summary"]
            .as_str()
            .unwrap()
            .contains("contract  bound d1: 3 member(s)")
    );
}

/// The same answer at `accept` is `current`, and the acceptance is judged as
/// it would have been, with the comparison beside it. This bare fixture
/// declares no authority-set path, so the acceptance is its usual
/// `policy-digest-uncomputable`; what matters is that the contract did not
/// decide it.
#[test]
fn an_unchanged_contract_is_current_and_changes_nothing_about_the_acceptance() {
    let f = Fixture::new(EXPANSION);
    assert_eq!(f.run().0, 0);
    let (_, v) = f.accept();
    assert_eq!(
        json_naming::payload(&v)["contract"]["word"],
        "current",
        "{v}"
    );
    assert_eq!(json_naming::payload(&v)["contract"]["boundDigest"], "d1");
    assert_eq!(
        json_naming::payload(&v)["reason"]["reason"],
        "policy-digest-uncomputable",
        "{v}"
    );
}

/// An obligation's text moved: no acceptance, `contract-moved`, naming the
/// member with both identities. The run record keeps what it was bound to.
#[test]
fn a_changed_obligation_is_no_acceptance_naming_it() {
    let f = Fixture::new(EXPANSION);
    assert_eq!(f.run().0, 0);
    f.closure(&answer("d2", "t, amended", true), 0, "");
    let (code, v) = f.accept();
    assert_eq!(code, 1, "{v}");
    assert_eq!(json_naming::payload(&v)["acceptance"], "none");
    assert_eq!(
        json_naming::payload(&v)["reason"]["reason"],
        "contract-moved"
    );
    let c = &json_naming::payload(&v)["contract"];
    assert_eq!(c["word"], "changed");
    assert_eq!(c["boundDigest"], "d1");
    assert_eq!(c["nowDigest"], "d2");
    let members: Vec<&str> = c["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["member"].as_str().unwrap())
        .collect();
    assert!(members.contains(&"obligation:107-x#R-1"), "{members:?}");
    // Never rewritten: a second `run` shows attempt 1 still bound to d1.
    let summary = v["summary"].as_str().unwrap();
    assert!(
        summary.contains("changed   obligation:107-x#R-1"),
        "{summary}"
    );
}

/// An obligation withdrawn since binding: `withdrawn`, and no acceptance.
#[test]
fn an_obligation_withdrawn_since_binding_is_no_acceptance() {
    let f = Fixture::new(EXPANSION);
    // R-2 was already withdrawn when bound, so only R-1 is newly withdrawn.
    assert_eq!(f.run().0, 0);
    let mut now: serde_json::Value = serde_json::from_str(&answer("d3", "t", true)).unwrap();
    now["members"][1]["withdrawn"] = serde_json::json!(true);
    f.closure(&now.to_string(), 0, "");
    let (code, v) = f.accept();
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        json_naming::payload(&v)["reason"]["reason"],
        "contract-moved"
    );
    assert_eq!(json_naming::payload(&v)["contract"]["word"], "withdrawn");
    assert_eq!(
        json_naming::payload(&v)["contract"]["withdrawn"],
        serde_json::json!(["obligation:107-x#R-1"])
    );
}

/// A member that no longer resolves is `missing`; a stale ledger is refused
/// before anything is judged.
#[test]
fn a_missing_member_is_no_acceptance_and_a_stale_ledger_is_refused() {
    let f = Fixture::new(EXPANSION);
    assert_eq!(f.run().0, 0);
    f.closure("", 1, "not found: obligation '107-x#R-1'");
    let (code, v) = f.accept();
    assert_eq!(code, 1, "{v}");
    assert_eq!(json_naming::payload(&v)["contract"]["word"], "missing");
    assert!(
        json_naming::payload(&v)["contract"]["reason"]
            .as_str()
            .unwrap()
            .contains("107-x#R-1")
    );
    f.closure("", 2, "registry is stale");
    let (code, v) = f.accept();
    assert_eq!(code, 2, "{v}");
    assert_eq!(json_naming::payload(&v)["word"], "stale");
}

/// The pinned producer has no closure verb: `run` records `unsupported`,
/// naming the version that answered and asserting nothing about a release,
/// and `accept` reads the contract as `not-recorded` and proceeds.
#[test]
fn a_producer_without_closures_binds_unsupported_and_accept_reads_not_recorded() {
    let f = Fixture::new(RELEASED);
    let (code, v) = f.run();
    assert_eq!(code, 0, "{v}");
    let contract = &json_naming::payload(&v)["contract"];
    assert_eq!(contract["state"], "unsupported", "{v}");
    let detail = contract["detail"].as_str().unwrap();
    assert!(detail.contains("spec-spine 0.20.0 was asked"), "{detail}");
    assert!(!detail.contains("release"), "{detail}");
    let (_, v) = f.accept();
    assert_eq!(
        json_naming::payload(&v)["contract"]["word"],
        "not-recorded",
        "{v}"
    );
    assert_eq!(
        json_naming::payload(&v)["reason"]["reason"],
        "policy-digest-uncomputable",
        "{v}"
    );
}

/// The real accept path executes candidate code under a suite boundary. Suite
/// writes remain legal, but checkout, home, Git and shared caches stay protected.
#[test]
fn acceptance_confines_candidate_code_and_keeps_suite_artifacts_out_of_the_candidate() {
    let f = Fixture::new(EXPANSION);
    std::fs::write(f.target.path().join("Makefile"), "all:\n\ttrue\n").unwrap();
    std::fs::write(f.home.path().join("protected-suite"), "authority").unwrap();
    git(f.target.path(), &["add", "Makefile"]);
    git(
        f.target.path(),
        &["commit", "--quiet", "-m", "fixture policy"],
    );
    assert_eq!(f.run().0, 0);
    let suite = format!(
        "test -d \"$CARGO_HOME\" && test -z \"$(ls -A \"$CARGO_HOME\")\" && printf cache > \"$CARGO_HOME/artifact\" && printf generated > suite-artifact && chmod 755 suite-artifact && ! cat '{}' && ! sh -c \"printf changed > '{}/source.txt'\" && ! git update-ref refs/heads/statecraft/107-x/work HEAD",
        f.home.path().join("protected-suite").display(),
        f.target.path().display()
    );
    std::fs::write(
        f.bin().join("suite-plan"),
        serde_json::json!({
            "exitCode":0, "ok":true, "report":{"commands":[suite], "skipped":[], "specId":"107-x"},
            "schemaVersion":"0.6.0", "verb":"verify"
        })
        .to_string(),
    )
    .unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    let receipt = &json_naming::payload(&answer)["receipt"];
    assert!(receipt["confinement"]["digest"].is_string(), "{answer}");
    assert_eq!(
        std::fs::read_to_string(f.target.path().join("source.txt")).unwrap(),
        "base"
    );
    assert_eq!(
        std::fs::read_to_string(f.home.path().join("protected-suite")).unwrap(),
        "authority"
    );
    let workspace = f.target.path().join(".statecraft/state/workspaces/107-x");
    assert_eq!(
        std::fs::read_to_string(workspace.join("suite-artifact")).unwrap(),
        "generated"
    );
}

/// A recorded candidate is not imported (spec 084 section 3.7), so the step
/// that fails here is the suite's plan, which the producer cannot give.
#[test]
fn acceptance_reports_the_failed_boundary_step_without_a_new_receipt_or_record() {
    let f = Fixture::new(EXPANSION);
    std::fs::write(f.target.path().join("Makefile"), "all:\n\ttrue\n").unwrap();
    git(f.target.path(), &["add", "Makefile"]);
    git(
        f.target.path(),
        &["commit", "--quiet", "-m", "fixture policy"],
    );
    assert_eq!(f.run().0, 0);
    let chain = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let before = std::fs::read(&chain).unwrap();
    std::fs::write(f.bin().join("suite-plan"), "not a plan").unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 2, "{answer}");
    let report = json_naming::payload(&answer);
    assert_eq!(report["acceptance"], "not-attempted", "{answer}");
    assert_eq!(report["reason"], "boundary-unavailable", "{answer}");
    assert_eq!(report["boundary"]["platform"], std::env::consts::OS);
    assert_eq!(report["boundary"]["step"], "suite-plan");
    assert!(report.get("receipt").is_none());
    assert_eq!(std::fs::read(chain).unwrap(), before);
}

/// Spec 005 section 3.19 rule 2: cleanliness is judged against the private
/// branch's commit with ignore rules read from the trusted base. A file the
/// base ignores is not dirty; a file the base does not ignore stays dirty even
/// when the workspace adds an ignore rule naming it, and that rule's own file
/// is dirty too.
#[test]
fn cleanliness_reads_ignore_rules_from_the_trusted_base_and_never_from_the_workspace() {
    let f = Fixture::new(EXPANSION);
    std::fs::write(f.target.path().join("Makefile"), "all:\n\ttrue\n").unwrap();
    std::fs::write(f.target.path().join(".gitignore"), "ignored.log\n").unwrap();
    git(f.target.path(), &["add", "Makefile", ".gitignore"]);
    git(
        f.target.path(),
        &["commit", "--quiet", "-m", "fixture policy"],
    );
    assert_eq!(f.run().0, 0);
    let workspace = f.target.path().join(".statecraft/state/workspaces/107-x");
    std::fs::write(workspace.join("ignored.log"), "base-ignored").unwrap();
    std::fs::write(workspace.join("dirty.txt"), "uncommitted").unwrap();
    std::fs::create_dir_all(workspace.join("sub")).unwrap();
    std::fs::write(workspace.join("sub/.gitignore"), "/../dirty.txt\n*\n").unwrap();
    std::fs::write(workspace.join("sub/hidden.txt"), "uncommitted").unwrap();
    std::fs::write(
        f.bin().join("suite-plan"),
        serde_json::json!({
            "exitCode":0, "ok":true, "report":{"commands":["true"], "skipped":[], "specId":"107-x"},
            "schemaVersion":"0.6.0", "verb":"verify"
        })
        .to_string(),
    )
    .unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    let text = answer.to_string();
    assert!(text.contains("work-tree-dirty"), "{answer}");
    for dirty in ["dirty.txt", "sub/.gitignore", "sub/hidden.txt"] {
        assert!(text.contains(dirty), "{dirty}: {answer}");
    }
    assert!(!text.contains("ignored.log"), "{answer}");
    assert!(json_naming::payload(&answer).get("receipt").is_none());
}

/// A fixture for spec 081: a base that commits `rules` as its root
/// `.gitignore`, with a suite that passes, and a run whose candidate is the
/// base's commit. Returns the attempt's workspace.
fn candidate_identity_fixture(f: &Fixture, rules: &str, tracked: &[(&str, &str)]) -> PathBuf {
    let t = f.target.path();
    std::fs::write(t.join("Makefile"), "all:\n\ttrue\n").unwrap();
    std::fs::write(t.join(".gitignore"), rules).unwrap();
    git(t, &["add", "Makefile", ".gitignore"]);
    for (path, text) in tracked {
        std::fs::create_dir_all(t.join(path).parent().unwrap()).unwrap();
        std::fs::write(t.join(path), text).unwrap();
        git(t, &["add", "--force", path]);
    }
    git(t, &["commit", "--quiet", "-m", "fixture policy"]);
    assert_eq!(f.run().0, 0);
    std::fs::write(
        f.bin().join("suite-plan"),
        serde_json::json!({
            "exitCode":0, "ok":true, "report":{"commands":["true"], "skipped":[], "specId":"107-x"},
            "schemaVersion":"0.6.0", "verb":"verify"
        })
        .to_string(),
    )
    .unwrap();
    t.join(".statecraft/state/workspaces/107-x")
}

/// Spec 081 sections 3.3 and 3.5, and the defect it removes: a directory the
/// base ignores holds more than the whole byte bound, a pipe and a link, and
/// the candidate is identified, accepted, and the answer counts what was
/// left out. The receipt says nothing of it.
#[test]
fn candidate_identity_a_base_ignored_directory_over_the_byte_bound_is_accepted_and_counted() {
    let f = Fixture::new(EXPANSION);
    let workspace = candidate_identity_fixture(&f, "target/\n*.log\n", &[]);
    std::fs::create_dir_all(workspace.join("target/debug")).unwrap();
    let big = 2 * 1024 * 1024 * 1024_u64;
    std::fs::File::create(workspace.join("target/debug/big"))
        .unwrap()
        .set_len(big)
        .unwrap();
    std::fs::write(workspace.join("target/small"), "12345").unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(workspace.join("target/pipe"))
            .status()
            .unwrap()
            .success()
    );
    // An ignored link: one entry, and what it points to is not measured.
    std::os::unix::fs::symlink(f.home.path(), workspace.join("followed.log")).unwrap();

    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(payload["acceptance"], "accepted", "{answer}");
    assert_eq!(
        payload["candidateExclusions"],
        serde_json::json!({"entries": 4, "bytes": big + 5, "complete": true}),
        "{answer}"
    );
    assert!(
        !payload["receipt"].to_string().contains("xclusions"),
        "{answer}"
    );
    let text = String::from_utf8(f.cli(&["accept", &f.root(), "107-x"]).stdout).unwrap();
    assert!(
        text.contains(&format!(
            "excluded as ignored at the base: 4 entries, {} byte(s), measurement complete",
            big + 5
        )),
        "{text}"
    );
}

/// Spec 081 section 3.2 and I-1: only the base's committed rules exclude. A
/// rule the candidate added, the target's `info/exclude` and the operator's
/// own exclude file ignore nothing, so each path they name is read and dirty.
#[test]
fn candidate_identity_only_the_bases_committed_rules_exclude() {
    let f = Fixture::new(EXPANSION);
    std::fs::create_dir_all(f.operator_home.path().join(".config/git")).unwrap();
    std::fs::write(
        f.operator_home.path().join(".config/git/ignore"),
        "user-only.txt\n",
    )
    .unwrap();
    std::fs::create_dir_all(f.target.path().join(".git/info")).unwrap();
    std::fs::write(f.target.path().join(".git/info/exclude"), "info-only.txt\n").unwrap();
    let workspace = candidate_identity_fixture(&f, "ignored.log\n", &[]);
    std::fs::write(workspace.join("ignored.log"), "base-ignored").unwrap();
    std::fs::write(workspace.join("user-only.txt"), "x").unwrap();
    std::fs::write(workspace.join("info-only.txt"), "x").unwrap();
    // The candidate edits the base's ignore file and adds a nested one.
    std::fs::write(workspace.join(".gitignore"), "ignored.log\nsneak.txt\n").unwrap();
    std::fs::write(workspace.join("sneak.txt"), "x").unwrap();
    std::fs::create_dir_all(workspace.join("added")).unwrap();
    std::fs::write(workspace.join("added/.gitignore"), "*\n").unwrap();
    std::fs::write(workspace.join("added/hidden.txt"), "x").unwrap();

    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    let payload = json_naming::payload(&answer);
    let dirty: Vec<&str> = payload["reason"]["dirty_paths"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|path| path.as_str().unwrap())
        .collect();
    assert_eq!(
        dirty,
        [
            ".gitignore",
            "added/.gitignore",
            "added/hidden.txt",
            "info-only.txt",
            "sneak.txt",
            "user-only.txt"
        ],
        "{answer}"
    );
    assert_eq!(
        payload["candidateExclusions"],
        serde_json::json!({"entries": 1, "bytes": 12, "complete": true}),
        "{answer}"
    );
    assert!(payload.get("receipt").is_none(), "{answer}");
}

/// Spec 081 sections 3.1 and 3.4: tracked wins, so a tracked file under a
/// directory the base ignores is compared and its untracked neighbor is
/// excluded; and a link is never a directory to a rule, so a link named for
/// a directory-only rule is in the candidate.
#[test]
fn candidate_identity_a_tracked_path_under_an_ignored_directory_is_read() {
    let f = Fixture::new(EXPANSION);
    let workspace = candidate_identity_fixture(
        &f,
        "kept/\nout/\n",
        &[("kept/tracked.txt", "base"), ("kept/same.txt", "same")],
    );
    std::fs::write(workspace.join("kept/tracked.txt"), "changed").unwrap();
    std::fs::write(workspace.join("kept/neighbor.txt"), "1234567").unwrap();
    std::os::unix::fs::symlink("kept", workspace.join("out")).unwrap();

    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(
        payload["reason"]["dirty_paths"],
        serde_json::json!(["kept/tracked.txt", "out"]),
        "{answer}"
    );
    assert_eq!(
        payload["candidateExclusions"],
        serde_json::json!({"entries": 1, "bytes": 7, "complete": true}),
        "{answer}"
    );
}

/// Spec 081 section 3.6: the bounds on what is read are unchanged. A file
/// over its bound that the base does not ignore is still no acceptance, the
/// detail names the bound, and no exclusion figure is reported.
#[test]
fn candidate_identity_an_oversized_path_the_base_does_not_ignore_refuses_naming_the_bound() {
    let f = Fixture::new(EXPANSION);
    let workspace = candidate_identity_fixture(&f, "target/\n", &[]);
    std::fs::File::create(workspace.join("stray.bin"))
        .unwrap()
        .set_len(64 * 1024 * 1024 + 1)
        .unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 2, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(payload["acceptance"], "none", "{answer}");
    assert_eq!(
        payload["reason"]["reason"], "candidate-unidentified",
        "{answer}"
    );
    let detail = payload["reason"]["detail"].as_str().unwrap();
    assert!(detail.contains("file byte bound of 64 MiB"), "{answer}");
    assert!(detail.contains("stray.bin"), "{answer}");
    assert!(payload.get("candidateExclusions").is_none(), "{answer}");
}

// ------------------------------------------------------------- spec 084

fn git_out(at: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A base that tracks `kept.txt`, `gone.txt` and `tool.sh` and ignores
/// `target/`, a suite that passes, and a session that runs `session`.
/// Returns the run's answer.
fn candidate_commit_fixture(f: &Fixture, session: &str) -> (i32, serde_json::Value) {
    let t = f.target.path();
    std::fs::write(t.join("Makefile"), "all:\n\ttrue\n").unwrap();
    std::fs::write(t.join(".gitignore"), "target/\n").unwrap();
    for name in ["kept.txt", "gone.txt", "tool.sh"] {
        std::fs::write(t.join(name), "base").unwrap();
    }
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "fixture policy"]);
    std::fs::write(f.bin().join("session.sh"), session).unwrap();
    let ran = f.run();
    std::fs::write(
        f.bin().join("suite-plan"),
        serde_json::json!({
            "exitCode":0, "ok":true, "report":{"commands":["true"], "skipped":[], "specId":"107-x"},
            "schemaVersion":"0.6.0", "verb":"verify"
        })
        .to_string(),
    )
    .unwrap();
    ran
}

/// The `candidate` member of the run's latest attempt, as `run show` gives it.
fn recorded_candidate(f: &Fixture) -> serde_json::Value {
    let (code, shown) = f.json(&["run", "show", &f.root(), "107-x", "--json"]);
    assert_eq!(code, 0, "{shown}");
    let candidates = json_naming::payload(&shown)["candidates"]
        .as_array()
        .unwrap_or_else(|| panic!("{shown}"))
        .clone();
    candidates.last().unwrap()["candidate"].clone()
}

/// Spec 084, the 2026-12-02 case: a session that edits, deletes, adds and
/// builds, and commits nothing, leaves a candidate. One commit on the base
/// holds the first three and not the build output; the private branch has
/// not moved; and `accept` judges that commit and accepts it.
#[test]
fn candidate_commit_uncommitted_work_becomes_one_commit_that_accept_accepts() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(
        &f,
        "printf changed > kept.txt; rm gone.txt; chmod 755 tool.sh; mkdir -p new target/debug; \
         printf new > new/added.txt; printf junk > target/debug/out; \
         printf 'new/\\n' >> .gitignore",
    );
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let base = git_out(t, &["rev-parse", "HEAD"]);
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    assert_eq!(candidate["parent"], base.as_str());
    assert_eq!(candidate["reference"], "refs/statecraft/candidates/107-x/1");
    assert_eq!(
        candidate["exclusions"],
        serde_json::json!({"entries": 1, "bytes": 4, "complete": true})
    );
    let commit = candidate["commit"].as_str().unwrap();
    assert_eq!(
        git_out(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        commit
    );
    assert_eq!(
        git_out(t, &["rev-list", "--parents", "-1", commit]),
        format!("{commit} {base}")
    );
    // A rule the session added hides nothing: `new/` is in the tree, and so
    // is the edited ignore file. What the base ignores is not.
    assert_eq!(
        git_out(t, &["diff", "--name-status", &base, commit]),
        "M\t.gitignore\nD\tgone.txt\nM\tkept.txt\nA\tnew/added.txt\nM\ttool.sh"
    );
    assert!(git_out(t, &["ls-tree", commit, "tool.sh"]).starts_with("100755 "));
    assert_eq!(
        git_out(
            t,
            &["log", "-1", "--format=%an <%ae>|%cn <%ce>|%s|%G?", commit]
        ),
        "statecraft <candidate@statecraft.invalid>|statecraft <candidate@statecraft.invalid>|\
         statecraft candidate 107-x attempt 1|N"
    );
    // Section 3.4: the session's branch is where it was.
    assert_eq!(
        git_out(t, &["rev-parse", "refs/heads/statecraft/107-x/work"]),
        base
    );

    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(payload["acceptance"], "accepted", "{answer}");
    assert_eq!(payload["candidate"]["commit"], commit, "{answer}");
    assert!(payload["receipt"].to_string().contains(commit), "{answer}");
    assert_eq!(
        payload["candidateExclusions"],
        serde_json::json!({"entries": 1, "bytes": 4, "complete": true})
    );
}

/// Section 3.8 and I-2: a session that commits half its work itself, under
/// its own name, and force-adds a path the base ignores, gets the same shape
/// of candidate: one commit on the base holding the whole work tree and
/// nothing the base ignores. And it cannot write the candidate's reference.
#[test]
fn candidate_commit_a_sessions_own_commit_is_not_the_candidate_and_adds_nothing_to_it() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(
        &f,
        "printf changed > kept.txt; mkdir -p target; printf junk > target/forced; \
         git add kept.txt; git add --force target/forced; \
         git -c user.name=session -c user.email=session@example.com commit --quiet -m mine; \
         git rev-parse HEAD > target/session-head; \
         printf later > later.txt; \
         git update-ref refs/statecraft/candidates/107-x/1 HEAD && printf moved > target/wrote-reference; \
         mkdir -p \"$GIT_COMMON_DIR/refs/statecraft/candidates/107-x\" && printf made > target/made-directory; \
         true",
    );
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let workspace = t.join(".statecraft/state/workspaces/107-x");
    let base = git_out(t, &["rev-parse", "HEAD"]);
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    let commit = candidate["commit"].as_str().unwrap();
    assert_eq!(
        git_out(t, &["rev-list", "--parents", "-1", commit]),
        format!("{commit} {base}")
    );
    assert_eq!(
        git_out(t, &["diff", "--name-status", &base, commit]),
        "M\tkept.txt\nA\tlater.txt"
    );
    // The confinement refused both writes to the candidate's reference.
    assert!(!workspace.join("target/wrote-reference").exists());
    assert!(!workspace.join("target/made-directory").exists());
    // Where the session could commit, its commit is on its own branch and
    // is not the candidate.
    if let Ok(head) = std::fs::read_to_string(workspace.join("target/session-head")) {
        let head = head.trim();
        if head != base {
            assert_ne!(head, commit);
            assert_eq!(
                git_out(t, &["rev-parse", "refs/heads/statecraft/107-x/work"]),
                head
            );
        }
    }
    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    assert_eq!(json_naming::payload(&answer)["acceptance"], "accepted");
}

/// Section 3.5: a completed attempt that changed nothing has an empty
/// candidate: no commit, no reference, and nothing for `accept` to judge.
#[test]
fn candidate_commit_an_unchanged_workspace_is_empty_and_accept_answers_no_candidate() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "mkdir -p target; printf junk > target/out");
    assert_eq!(code, 0, "{run}");
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "empty", "{candidate}");
    assert!(candidate.get("commit").is_none(), "{candidate}");
    assert!(candidate.get("reference").is_none(), "{candidate}");
    assert!(
        !f.target
            .path()
            .join(".git/refs/statecraft/candidates/107-x/1")
            .exists()
    );
    let chain = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let before = std::fs::read(&chain).unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(payload["acceptance"], "not-attempted", "{answer}");
    assert_eq!(payload["reason"], "no-candidate", "{answer}");
    assert_eq!(payload["candidate"]["state"], "empty", "{answer}");
    assert!(payload.get("receipt").is_none(), "{answer}");
    // Spec 082 section 3.5: an answer of exit 1 is recorded, so the chain
    // gains the acceptance record the answer names and nothing before it
    // moves.
    let after = std::fs::read(chain).unwrap();
    assert!(after.starts_with(&before) && after.len() > before.len());
    assert!(payload["acceptanceRecord"]["id"].is_string(), "{answer}");
    let text = String::from_utf8(f.cli(&["run", "show", &f.root(), "107-x"]).stdout).unwrap();
    assert!(text.contains("attempt 1 candidate empty"), "{text}");
}

/// Section 3.2: an entry of a kind no tree holds, where the base does not
/// ignore it, ends the build `unreadable`, naming the path.
#[test]
fn candidate_commit_a_pipe_in_the_work_tree_is_unreadable_naming_the_path() {
    let f = Fixture::new(EXPANSION);
    let (code, run) =
        candidate_commit_fixture(&f, "printf changed > kept.txt; mkdir sub; mkfifo sub/queue");
    assert_eq!(code, 0, "{run}");
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "unreadable", "{candidate}");
    let detail = candidate["detail"].as_str().unwrap();
    assert!(detail.contains("sub/queue"), "{detail}");
    assert!(detail.contains("pipe"), "{detail}");
    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    assert_eq!(json_naming::payload(&answer)["reason"], "no-candidate");
}

/// What a build that ended `unreadable` on `path` left: the state, a detail
/// naming the path and `why`, no commit and no reference, and an `accept`
/// that answers `no-candidate` rather than `candidate-unidentified`.
fn candidate_commit_assert_unreadable(f: &Fixture, path: &str, why: &str) {
    let candidate = recorded_candidate(f);
    assert_eq!(candidate["state"], "unreadable", "{candidate}");
    let detail = candidate["detail"].as_str().unwrap();
    assert!(detail.contains(path), "{detail}");
    assert!(detail.contains(why), "{detail}");
    assert!(candidate.get("commit").is_none(), "{candidate}");
    assert!(
        !f.target
            .path()
            .join(".git/refs/statecraft/candidates/107-x/1")
            .exists()
    );
    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(payload["acceptance"], "not-attempted", "{answer}");
    assert_eq!(payload["reason"], "no-candidate", "{answer}");
}

/// Section 3.5: `accept` judges a candidate from an export of its commit,
/// and the export refuses a symbolic link whose text leaves the tree. The
/// build refuses it first, so no candidate is recorded `committed` that
/// `accept` could only call `candidate-unidentified`.
#[test]
fn candidate_commit_a_link_that_leaves_the_tree_is_unreadable_naming_the_path() {
    for (session, path) in [
        (
            "printf changed > kept.txt; mkdir -p .venv/bin; \
             ln -s /usr/bin/python3 .venv/bin/python",
            ".venv/bin/python",
        ),
        (
            "printf changed > kept.txt; mkdir docs; ln -s ../../x docs/shared",
            "docs/shared",
        ),
    ] {
        let f = Fixture::new(EXPANSION);
        let (code, run) = candidate_commit_fixture(&f, session);
        assert_eq!(code, 0, "{run}");
        candidate_commit_assert_unreadable(&f, path, "leaves the tree");
    }
}

/// A symbolic link that stays inside the tree is still a tree entry (section
/// 3.2): it is committed as its link text, unfollowed, and `accept` judges
/// the commit that holds it.
#[test]
fn candidate_commit_a_link_inside_the_tree_is_committed_and_accepted() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(
        &f,
        "printf changed > kept.txt; ln -s kept.txt alias; mkdir docs; \
         ln -s ../kept.txt docs/up",
    );
    assert_eq!(code, 0, "{run}");
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    let commit = candidate["commit"].as_str().unwrap();
    let listed = git_out(f.target.path(), &["ls-tree", "-r", commit]);
    for link in ["alias", "docs/up"] {
        assert!(
            listed
                .lines()
                .any(|l| l.starts_with("120000 blob ") && l.ends_with(&format!("\t{link}"))),
            "{listed}"
        );
    }
    assert_eq!(
        git_out(
            f.target.path(),
            &["cat-file", "blob", &format!("{commit}:docs/up")]
        ),
        "../kept.txt"
    );
    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    assert_eq!(json_naming::payload(&answer)["acceptance"], "accepted");
}

/// Section 3.2: a `.git` entry below the root is refused in any case. Git's
/// integrity check and a checkout on a case-insensitive filesystem reject a
/// tree that holds `.GIT`, and so does the export `accept` reads.
#[test]
fn candidate_commit_a_git_entry_in_another_case_is_unreadable_naming_the_path() {
    for name in [".GIT", ".Git"] {
        let f = Fixture::new(EXPANSION);
        let (code, run) = candidate_commit_fixture(
            &f,
            &format!(
                "printf changed > kept.txt; mkdir -p sub/{name}; printf x > sub/{name}/config"
            ),
        );
        assert_eq!(code, 0, "{run}");
        candidate_commit_assert_unreadable(&f, &format!("sub/{name}/config"), ".git");
    }
}

/// Section 3.5: a name that is not UTF-8 is one the export cannot write, so
/// the build ends `unreadable` on it.
#[test]
fn candidate_commit_a_name_that_is_not_utf8_is_unreadable_naming_the_path() {
    use std::os::unix::ffi::OsStrExt;
    // Not every filesystem creates such a name: APFS refuses it (EILSEQ).
    // Where this one refuses, there is nothing a session could leave and
    // nothing to test here; the rule itself is tested without a filesystem
    // by `the_build_refuses_what_the_export_refuses_and_names_the_path`.
    let probe = tempfile::tempdir().unwrap();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    if std::fs::write(probe.path().join(name), "x").is_err() {
        eprintln!("skipped: this filesystem does not create a name that is not UTF-8");
        return;
    }
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(
        &f,
        "printf changed > kept.txt; mkdir sub; printf x > \"sub/$(printf 'caf\\351.txt')\"",
    );
    assert_eq!(code, 0, "{run}");
    candidate_commit_assert_unreadable(&f, "sub/caf", "not UTF-8");
}

/// Section 3.7: the commit judged is the recorded one. A workspace changed
/// after the build is dirty against it, and a reference that holds another
/// commit identifies no candidate.
#[test]
fn candidate_commit_a_change_after_the_build_is_dirty_and_a_moved_reference_is_unidentified() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "printf changed > kept.txt");
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let workspace = t.join(".statecraft/state/workspaces/107-x");
    std::fs::write(workspace.join("kept.txt"), "changed again").unwrap();
    std::fs::write(workspace.join("after.txt"), "late").unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 1, "{answer}");
    assert_eq!(
        json_naming::payload(&answer)["reason"]["dirty_paths"],
        serde_json::json!(["after.txt", "kept.txt"]),
        "{answer}"
    );
    assert!(json_naming::payload(&answer).get("receipt").is_none());

    std::fs::write(workspace.join("kept.txt"), "changed").unwrap();
    std::fs::remove_file(workspace.join("after.txt")).unwrap();
    let base = git_out(t, &["rev-parse", "HEAD"]);
    git(
        t,
        &["update-ref", "refs/statecraft/candidates/107-x/1", &base],
    );
    let (code, answer) = f.accept();
    assert_eq!(code, 2, "{answer}");
    let payload = json_naming::payload(&answer);
    assert_eq!(
        payload["reason"]["reason"], "candidate-unidentified",
        "{answer}"
    );
    assert!(
        payload["reason"]["detail"]
            .as_str()
            .unwrap()
            .contains("refs/statecraft/candidates/107-x/1"),
        "{answer}"
    );
}

/// Section 3.4: each attempt has its own reference. A second attempt in the
/// run's workspace builds one commit on the same base holding the whole
/// change, and the first attempt's candidate stays what its record says.
#[test]
fn candidate_commit_a_later_attempt_has_its_own_reference_and_the_earlier_one_stays() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "printf changed > kept.txt");
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let base = git_out(t, &["rev-parse", "HEAD"]);
    let first = recorded_candidate(&f)["commit"]
        .as_str()
        .unwrap()
        .to_string();

    std::fs::write(f.bin().join("session.sh"), "printf more > more.txt").unwrap();
    std::fs::remove_file(f.bin().join("suite-plan")).unwrap();
    let (code, run) = f.run();
    assert_eq!(code, 0, "{run}");
    let second = recorded_candidate(&f);
    assert_eq!(second["state"], "committed", "{second}");
    assert_eq!(second["reference"], "refs/statecraft/candidates/107-x/2");
    let commit = second["commit"].as_str().unwrap();
    assert_ne!(commit, first);
    assert_eq!(
        git_out(t, &["rev-list", "--parents", "-1", commit]),
        format!("{commit} {base}")
    );
    assert_eq!(
        git_out(t, &["diff", "--name-status", &base, commit]),
        "M\tkept.txt\nA\tmore.txt"
    );
    assert_eq!(
        git_out(t, &["rev-parse", "refs/statecraft/candidates/107-x/1"]),
        first
    );
}

/// Section 3.1 rule 1: a process a completed session left running, holding
/// none of its pipes, is ended before the build reads the workspace: spec
/// 004's supervisor ends the group after a normal exit. It never writes into
/// the workspace afterwards, the candidate holds only what the session left,
/// and `accept` finds the work tree clean. (A descendant that still holds a
/// pipe is waited for, under the deadline, so it too has ended first.)
#[test]
fn candidate_commit_a_process_the_session_left_running_is_ended_before_the_build() {
    let f = Fixture::new(EXPANSION);
    let started = std::time::Instant::now();
    let (code, run) = candidate_commit_fixture(
        &f,
        "printf changed > kept.txt; \
         /bin/sh -c '/bin/sleep 3 && printf late > late.txt' < /dev/null > /dev/null 2>&1 &",
    );
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let base = git_out(t, &["rev-parse", "HEAD"]);
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    let commit = candidate["commit"].as_str().unwrap();
    assert_eq!(
        git_out(t, &["diff", "--name-status", &base, commit]),
        "M\tkept.txt"
    );
    // Past the moment the descendant would have written, had it survived.
    std::thread::sleep(std::time::Duration::from_secs(5).saturating_sub(started.elapsed()));
    let workspace = t.join(".statecraft/state/workspaces/107-x");
    assert!(!workspace.join("late.txt").exists());
    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    assert_eq!(json_naming::payload(&answer)["acceptance"], "accepted");
}

// ------------------------------------------------------------- spec 093

/// The base advances, as a fast-forward of the checkout does, and the next
/// attempt's session runs `session`. Returns the new base and the run's
/// answer, with the suite plan back in place for `accept`.
fn workspace_follows_base_next(f: &Fixture, session: &str) -> (String, i32, serde_json::Value) {
    let t = f.target.path();
    std::fs::write(t.join("next.txt"), "next").unwrap();
    git(t, &["add", "next.txt"]);
    git(t, &["commit", "--quiet", "-m", "the base advances"]);
    let base = git_out(t, &["rev-parse", "HEAD"]);
    std::fs::write(f.bin().join("session.sh"), session).unwrap();
    let plan = std::fs::read(f.bin().join("suite-plan")).unwrap();
    std::fs::remove_file(f.bin().join("suite-plan")).unwrap();
    let (code, run) = f.run();
    std::fs::write(f.bin().join("suite-plan"), plan).unwrap();
    (base, code, run)
}

/// The defect of 2026-12-04, with an empty first attempt standing for one
/// that left no candidate: after the base advanced, the next attempt runs in
/// a workspace re-prepared at the new base, which its session sees, its
/// candidate is committed on that base with the earlier attempt's leftovers
/// gone, and `accept` accepts it.
#[test]
fn workspace_follows_base_an_advanced_base_with_no_candidate_is_re_prepared_and_accepted() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "printf junk > left.txt; rm left.txt; true");
    assert_eq!(code, 0, "{run}");
    assert_eq!(recorded_candidate(&f)["state"], "empty");
    let workspace = f.target.path().join(".statecraft/state/workspaces/107-x");
    std::fs::create_dir_all(workspace.join("target")).unwrap();
    std::fs::write(workspace.join("target/stale"), "stale").unwrap();

    let (base, code, run) = workspace_follows_base_next(
        &f,
        "printf changed > kept.txt; /bin/cat next.txt > seen.txt",
    );
    assert_eq!(code, 0, "{run}");
    assert_eq!(run["report"]["outcome"], "completed", "{run}");
    assert_eq!(run["report"]["baseMoved"], false, "{run}");
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    assert_eq!(candidate["parent"], base.as_str());
    let commit = candidate["commit"].as_str().unwrap();
    let t = f.target.path();
    assert_eq!(
        git_out(t, &["diff", "--name-status", &base, commit]),
        "M\tkept.txt\nA\tseen.txt"
    );
    assert_eq!(git_out(t, &["show", &format!("{commit}:seen.txt")]), "next");
    assert!(!workspace.join("target/stale").exists());

    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    assert_eq!(json_naming::payload(&answer)["acceptance"], "accepted");
}

/// Run 091's second state: the workspace and its branch were removed by
/// hand. The next attempt prepares it afresh at the advanced base and
/// records that, so its candidate is not `base-differs` and is accepted.
#[test]
fn workspace_follows_base_a_hand_removed_workspace_is_prepared_afresh_and_accepted() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "true");
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    git(
        t,
        &[
            "worktree",
            "remove",
            "--force",
            ".statecraft/state/workspaces/107-x",
        ],
    );
    git(t, &["branch", "-D", "statecraft/107-x/work"]);

    let (base, code, run) = workspace_follows_base_next(&f, "printf changed > kept.txt");
    assert_eq!(code, 0, "{run}");
    let candidate = recorded_candidate(&f);
    assert_eq!(candidate["state"], "committed", "{candidate}");
    assert_eq!(candidate["parent"], base.as_str());
    let (code, answer) = f.accept();
    assert_eq!(code, 0, "{answer}");
    assert_eq!(json_naming::payload(&answer)["acceptance"], "accepted");
}

/// Section 3.5: a run whose first attempt committed a candidate is never
/// re-based. After the base advances, `run` is refused, exit 2, naming both
/// bases, before any session: no attempt is appended and the workspace
/// keeps the candidate's tree.
#[test]
fn workspace_follows_base_a_run_with_a_candidate_is_refused_before_the_session_naming_both_bases() {
    let f = Fixture::new(EXPANSION);
    let (code, run) = candidate_commit_fixture(&f, "printf changed > kept.txt");
    assert_eq!(code, 0, "{run}");
    let t = f.target.path();
    let prepared = git_out(t, &["rev-parse", "HEAD"]);
    let chain = statecraft_run::record::chain_path(f.home.path(), t);
    let before = std::fs::read(&chain).unwrap();

    let (base, code, run) = workspace_follows_base_next(&f, "printf more > more.txt");
    assert_eq!(code, 2, "{run}");
    let text = run.to_string();
    assert!(text.contains("base-differs"), "{text}");
    assert!(text.contains(&prepared) && text.contains(&base), "{text}");
    assert_eq!(std::fs::read(&chain).unwrap(), before);
    let workspace = t.join(".statecraft/state/workspaces/107-x");
    assert_eq!(
        std::fs::read_to_string(workspace.join("kept.txt")).unwrap(),
        "changed"
    );
    assert!(!workspace.join("more.txt").exists());
}

// ------------------------------------------------------------- spec 085

/// A base that tracks the spec and declares `completion`, a suite that
/// passes, a delta that classes the spec file `class`, and a session that
/// runs `session`. Returns `accept`'s payload.
fn lifecycle_edit(completion: &str, class: &str, session: &str) -> serde_json::Value {
    let f = Fixture::new(EXPANSION);
    let t = f.target.path();
    std::fs::create_dir_all(t.join("specs/107-x")).unwrap();
    std::fs::write(
        t.join("specs/107-x/spec.md"),
        "---\nid: \"107-x\"\nstatus: approved\nimplementation: pending\n---\n\n## 5. Resolved decisions\n",
    )
    .unwrap();
    std::fs::create_dir_all(t.join(".statecraft")).unwrap();
    std::fs::write(
        t.join(".statecraft/environment.json"),
        serde_json::json!({"version": 2, "pins": {"product": "0.0.0", "spec_spine": "unpinned",
            "adapters": {}}, "project": {"review": {"completion": completion},
            // Spec 128: regenerated shards are held unless the base declares them.
            "landing": {"default_branch": "main", "generated": [
                {"paths": [".statecraft/derived/**"], "regenerate": ["true"]}]}}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(f.bin().join("spec-class"), class).unwrap();
    // A declaration makes the session's settings managed, and the provider
    // reports the permission mode they grant, as one honoring `--settings`
    // does.
    executable(&f.bin().join("claude"), MANAGED_PROVIDER);
    let (code, ran) = candidate_commit_fixture(&f, session);
    assert_eq!(code, 0, "{ran}");
    let (_, answer) = f.accept();
    json_naming::payload(&answer).clone()
}

const MANAGED_PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
settings=""
while [ "$#" -gt 0 ]; do
  case "$1" in --settings) settings="$2"; shift ;; esac
  shift
done
/bin/cat > /dev/null
here="$(dirname "$0")"
. "$here/session.sh" > /dev/null 2>&1
mode="$(/usr/bin/sed -n 's/.*"defaultMode": *"\([^"]*\)".*/\1/p' "$settings" 2>/dev/null | /usr/bin/sed -n '1p')"
case "$mode" in *[!A-Za-z]*) mode="" ;; esac
if [ -n "$mode" ]; then
  /usr/bin/sed "s/\"permissionMode\":\"[^\"]*\"/\"permissionMode\":\"$mode\"/" "$here/native.jsonl"
else
  /bin/cat "$here/native.jsonl"
fi
"#;

const FLIP: &str = "/usr/bin/sed 's/^implementation: pending$/implementation: complete/' \
    specs/107-x/spec.md > flipped && /bin/mv flipped specs/107-x/spec.md";

/// Spec 085 section 3.1: a candidate that marks its own spec complete
/// changes the lifecycle, the policy member, and is not accepted on its own
/// suite whichever completion policy the base commits.
#[test]
fn lifecycle_edit_a_candidate_that_marks_its_spec_complete_is_an_authority_change() {
    for completion in ["owner", "delivery"] {
        let payload = lifecycle_edit(completion, "lifecycle", FLIP);
        assert_ne!(payload["acceptance"], "accepted", "{completion}: {payload}");
        assert_eq!(
            payload["reason"]["reason"], "authority-change",
            "{completion}: {payload}"
        );
        assert_eq!(payload["receipt"], serde_json::Value::Null, "{payload}");
    }
}

/// A dated section 5 entry and regenerated shards, with no front-matter
/// edit, touch no member, and the candidate is accepted.
#[test]
fn lifecycle_edit_a_section_5_entry_and_regenerated_shards_are_accepted() {
    let payload = lifecycle_edit(
        "delivery",
        "requirement",
        "printf '\\n**2026-12-04: a choice.** Recorded.\\n' >> specs/107-x/spec.md; \
         mkdir -p .statecraft/derived; printf '{}' > .statecraft/derived/registry.json",
    );
    assert_eq!(payload["acceptance"], "accepted", "{payload}");
}

/// Section 3.2: the declaration is a member of the authority set, so a
/// candidate that sets its own completion policy is not accepted.
#[test]
fn lifecycle_edit_a_candidate_that_sets_the_completion_member_is_an_authority_change() {
    let payload = lifecycle_edit(
        "owner",
        "requirement",
        "/usr/bin/sed 's/\"owner\"/\"delivery\"/' .statecraft/environment.json > declared && \
         /bin/mv declared .statecraft/environment.json",
    );
    assert_ne!(payload["acceptance"], "accepted", "{payload}");
    assert_eq!(payload["reason"]["reason"], "authority-change", "{payload}");
}
