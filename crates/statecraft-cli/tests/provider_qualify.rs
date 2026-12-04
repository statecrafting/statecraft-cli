//! Spec 091 through the binary: `provider qualify` appends one record after a
//! qualifiable comparison, and writes nothing in any refusal.

#[path = "support/json_naming.rs"]
mod json_naming;

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NEXT: &str = "2.1.308";
const SCENARIOS: [&str; 5] = [
    "api-error",
    "denied",
    "max-turns",
    "success",
    "tool-removed",
];

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_statecraft-cli"))
}

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../statecraft-adapter-claude-code/testdata/stream")
}

/// Every golden relabelled to `NEXT`; `diverge` drops the denials.
fn captures(diverge: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut entries = Vec::new();
    for scenario in SCENARIOS {
        let text = fs::read_to_string(corpus().join(format!("{scenario}.jsonl"))).unwrap();
        let mut out = String::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let mut v: Value = serde_json::from_str(line).unwrap();
            if v.get("claude_code_version").is_some() {
                v["claude_code_version"] = json!(NEXT);
            }
            if diverge && scenario == "denied" && v.get("permission_denials").is_some() {
                v["permission_denials"] = json!([]);
            }
            out.push_str(&format!("{v}\n"));
        }
        let file = format!("{scenario}.jsonl");
        fs::write(dir.path().join(&file), out).unwrap();
        entries.push(json!({
            "scenario": scenario,
            "providerVersion": NEXT,
            "platform": "darwin",
            "invocation": "synthetic, from the committed golden",
            "captured": "2026-11-01",
            "file": file,
        }));
    }
    fs::write(
        dir.path().join("captures.json"),
        json!({ "captures": entries }).to_string(),
    )
    .unwrap();
    dir
}

fn run(home: &Path, dir: &Path, env: &[(&str, &str)]) -> (Output, Value) {
    let mut cmd = Command::new(binary());
    cmd.args(["provider", "qualify"])
        .arg(dir)
        .arg("--corpus")
        .arg(corpus())
        .arg("--json")
        .env("STATECRAFT_HOME", home)
        .env_remove("STATECRAFT_RUN_ID")
        .env_remove("STATECRAFT_ATTEMPT");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    (out, v)
}

/// The answer's value: the report, or a refusal's details.
fn body(v: &Value) -> &Value {
    if v["report"].is_null() {
        &v["error"]["details"]
    } else {
        &v["report"]
    }
}

fn records(home: &Path) -> Vec<Value> {
    serde_json::from_str(&fs::read_to_string(home.join("qualifications.json")).unwrap()).unwrap()
}

#[test]
fn a_qualifiable_comparison_appends_one_record() {
    let home = tempfile::tempdir().unwrap();
    let existing = json!([{
        "adapter": {
            "adapter": "claude-code",
            "binary_version": "0.0.0",
            "suite_version": "008.3.9",
            "date": "2026-09-17T00:00:00Z"
        },
        "provider_version": "2.1.267"
    }]);
    fs::write(
        home.path().join("qualifications.json"),
        existing.to_string(),
    )
    .unwrap();
    let dir = captures(false);
    let (out, v) = run(home.path(), dir.path(), &[]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["verb"], "provider.qualify", "{v}");
    assert_eq!(body(&v)["result"], "qualified");
    assert_eq!(body(&v)["providerVersion"], NEXT);
    assert_eq!(body(&v)["adapter"], "claude-code");
    assert_eq!(body(&v)["suiteVersion"], "025.3.5");
    assert_eq!(body(&v)["comparison"]["qualifiable"], true);
    let all = records(home.path());
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], existing[0]);
    assert_eq!(all[1]["provider_version"], NEXT);
    assert_eq!(all[1]["adapter"]["suite_version"], "025.3.5");
}

#[test]
fn an_identical_pair_is_already_qualified() {
    let home = tempfile::tempdir().unwrap();
    let dir = captures(false);
    let (out, _) = run(home.path(), dir.path(), &[]);
    assert_eq!(out.status.code(), Some(0));
    let before = fs::read(home.path().join("qualifications.json")).unwrap();
    let (out, v) = run(home.path(), dir.path(), &[]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(body(&v)["result"], "already-qualified");
    assert_eq!(
        fs::read(home.path().join("qualifications.json")).unwrap(),
        before
    );
}

#[test]
fn a_blocking_scenario_writes_nothing() {
    let parent = tempfile::tempdir().unwrap();
    let home = parent.path().join("home");
    let dir = captures(true);
    let (out, v) = run(&home, dir.path(), &[]);
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(body(&v)["result"], "not-qualifiable");
    assert_eq!(body(&v)["blocking"], json!(["denied"]));
    assert!(!home.exists());
}

#[test]
fn inside_a_run_attempt_it_refuses() {
    let home = tempfile::tempdir().unwrap();
    let dir = captures(false);
    for key in ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"] {
        let (out, v) = run(home.path(), dir.path(), &[(key, "1")]);
        assert_eq!(out.status.code(), Some(2), "{v}");
        assert_eq!(body(&v)["result"], "inside-run-attempt");
        assert!(!home.path().join("qualifications.json").exists());
    }
}

#[test]
fn a_held_lock_refuses() {
    let home = tempfile::tempdir().unwrap();
    let dir = captures(false);
    let lock = fs::File::create(home.path().join("qualifications.lock")).unwrap();
    lock.try_lock().unwrap();
    let (out, v) = run(home.path(), dir.path(), &[]);
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(body(&v)["result"], "qualifications-busy");
    assert!(!home.path().join("qualifications.json").exists());
    drop(lock);
}

#[test]
fn a_malformed_file_is_not_rewritten() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("qualifications.json");
    fs::write(&file, "{\"records\": []}").unwrap();
    let dir = captures(false);
    let (out, v) = run(home.path(), dir.path(), &[]);
    assert_eq!(out.status.code(), Some(4), "{v}");
    assert_eq!(body(&v)["result"], "qualifications-unreadable");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"records\": []}");
}
