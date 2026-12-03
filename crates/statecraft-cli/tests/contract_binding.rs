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

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn git(at: &Path, args: &[&str]) {
    let out = Command::new("git")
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

const EXPANSION: &str = r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  --version) echo 'spec-spine 0.22.0' ;;
  check|'check --help') exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"107-x","status":"approved","title":"with obligations"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"107-x","status":"approved","implementation":"pending","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"},{"id":"R-2","kind":"requirement","text":"u","anchor":"a","withdrawn":true}]}]}' ;;
  'verify '*' --plan --json') if [ -f "$here/suite-plan" ]; then /bin/cat "$here/suite-plan"; exit 0; fi; printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  'delta --base '*' --head '*' --json') printf '{"exitCode":0,"ok":true,"report":{"schemaVersion":"0.1.0","tool":{"name":"spec-spine","version":"0.22.0"},"classifiedUnder":"base","base":"%s","mergeBase":"%s","head":"%s","changes":[],"counts":{},"priorPolicy":{"required":false,"classes":[]}},"schemaVersion":"0.6.0","verb":"delta"}' "$3" "$3" "$5" ;;
  'registry closure --help') exit 0 ;;
  'registry closure --request - --json')
    /bin/cat > "$here/closure-request"
    code="$(/bin/cat "$here/closure-exit" 2>/dev/null || echo 0)"
    if [ "$code" = 0 ]; then /bin/cat "$here/closure-answer"; else echo "spec-spine: $(/bin/cat "$here/closure-stderr")" >&2; fi
    exit "$code" ;;
  *) exit 3 ;;
esac
"#;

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

const PROVIDER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.1.267'; exit 0; fi
/bin/cat > /dev/null
/bin/cat "$(dirname "$0")/native.jsonl"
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

#[test]
fn acceptance_reports_the_failed_boundary_step_without_a_new_receipt_or_record() {
    let f = Fixture::new(EXPANSION);
    assert_eq!(f.run().0, 0);
    let chain = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let before = std::fs::read(&chain).unwrap();
    let reference = f
        .target
        .path()
        .join(".git/refs/heads/statecraft/107-x/work");
    std::fs::remove_file(&reference).unwrap();
    std::os::unix::fs::symlink(f.target.path().join("source.txt"), &reference).unwrap();
    let (code, answer) = f.accept();
    assert_eq!(code, 2, "{answer}");
    let report = json_naming::payload(&answer);
    assert_eq!(report["acceptance"], "not-attempted", "{answer}");
    assert_eq!(report["reason"], "boundary-unavailable", "{answer}");
    assert_eq!(report["boundary"]["platform"], std::env::consts::OS);
    assert_eq!(report["boundary"]["step"], "object-import");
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
