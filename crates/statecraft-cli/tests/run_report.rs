//! Spec 164 through the binary, including whole-tree read-only evidence.
#![cfg(unix)]

#[path = "../../statecraft-run/tests/support/outcome_report_fixture.rs"]
mod fixture;
#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::Fixture;
use serde_json::Value;
use statecraft_run::record::chain_path;
use std::path::{Path, PathBuf};

fn answer(f: &Fixture, args: &[&str]) -> (i32, Value) {
    let out = f.command(args).arg("--json").output().unwrap();
    let envelope: Value = json_naming::from_output(&out.stdout).unwrap();
    (
        out.status.code().unwrap(),
        envelope
            .get("report")
            .or_else(|| envelope["error"].get("details"))
            .cloned()
            .unwrap_or(Value::Null),
    )
}

fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    fn walk(path: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.push((path.clone(), None));
                walk(&path, out);
            } else {
                out.push((path.clone(), Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort();
    out
}

fn landed(f: &Fixture, kind: &str) {
    let mut chain = f.chain();
    fixture::attempt(&mut chain, "landed", 1, Some(kind), 1_234_567);
    fixture::acceptance(&mut chain, "landed", 1, "accepted");
    fixture::end(&mut chain, "landed", 1, "merged");
}

#[test]
fn run_report_json_matches_fixture_and_writes_nothing_including_torn_tail() {
    let f = Fixture::new(None);
    landed(&f, "api-key");
    let path = chain_path(f.home.path(), f.target.path());
    for torn in [false, true] {
        if torn {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap()
                .write_all(b"{\"partial\":")
                .unwrap();
        }
        // Constructing the command prepares the fixture's token before the snapshot.
        let mut command = f.command(&["run", "report", &f.root(), "--json"]);
        let before = (
            tree(f.home.path()),
            tree(f.target.path()),
            std::fs::read(&path).unwrap(),
        );
        let out = command.output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let envelope: Value = json_naming::from_output(&out.stdout).unwrap();
        let v = json_naming::payload(&envelope);
        assert_eq!(v["chains"][0]["tornTail"], torn);
        assert_eq!(v["chains"][0]["repository"], f.root());
        assert_eq!(
            v["report"]["total"]["standings"][0],
            serde_json::json!({"word": "landed", "count": 1})
        );
        assert_eq!(
            v["report"]["total"]["costPerLandedChange"]["byCatalog"][0]["microUsd"],
            1_234_567
        );
        let (chain, _) =
            statecraft_run::record::Chain::read(f.home.path(), f.target.path()).unwrap();
        let facts = statecraft_run::outcome_report::facts(&chain, &Default::default());
        let expected = statecraft_run::outcome_report::report(&[(f.root(), facts)], false);
        assert_eq!(
            v["report"]["total"],
            serde_json::to_value(expected.total).unwrap()
        );
        assert_eq!(
            before,
            (
                tree(f.home.path()),
                tree(f.target.path()),
                std::fs::read(&path).unwrap()
            )
        );
    }
}

#[test]
fn run_report_usage_and_unregistered_exits() {
    let f = Fixture::new(None);
    let absent = tempfile::tempdir().unwrap();
    assert_eq!(
        answer(&f, &["run", "report", absent.path().to_str().unwrap()]).0,
        2
    );
    for rest in [
        vec![],
        vec!["--all-projects", &f.root()],
        vec![&f.root(), "--since", "yesterday"],
        vec![&f.root(), "--until"],
        vec![&f.root(), "--unknown"],
        vec![&f.root(), "extra"],
        vec![&f.root(), "--since", "--loop"],
    ] {
        let mut args = vec!["run", "report"];
        args.extend(rest);
        assert_eq!(answer(&f, &args).0, 3, "{args:?}");
    }
}

#[test]
fn run_report_all_projects_partial_and_total_failure() {
    let f = Fixture::new(None);
    let other = Fixture::new(None);
    landed(&f, "api-key");
    assert!(
        f.cli(&["project", "register", &other.root()])
            .status
            .code()
            .unwrap()
            <= 1
    );
    let bad_path = chain_path(f.home.path(), other.target.path());
    let _ = statecraft_run::record::Chain::open(f.home.path(), other.target.path()).unwrap();
    std::fs::write(&bad_path, b"garbage\n").unwrap();
    let (code, v) = answer(&f, &["run", "report", "--all-projects"]);
    assert_eq!(code, 1, "{v}");
    let registry = statecraft_environment::registry::Registry::read(f.home.path()).unwrap();
    let rows = v["chains"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (row, registration) in rows.iter().zip(registry.all()) {
        assert_eq!(row["repository"], registration.root.display().to_string());
        if registration.root == f.target.path() {
            assert_eq!(row["state"], "read");
        } else {
            assert_eq!(row["state"], "unreadable");
            assert!(row["reason"].as_str().is_some_and(|s| !s.is_empty()));
        }
    }
    assert_eq!(v["report"]["total"]["runs"], 1);
    std::fs::write(chain_path(f.home.path(), f.target.path()), b"garbage\n").unwrap();
    let (code, v) = answer(&f, &["run", "report", "--all-projects"]);
    assert_eq!(code, 4, "{v}");
    assert_eq!(v["report"]["total"]["runs"], 0);
    assert_eq!(answer(&f, &["run", "report", &f.root()]).0, 4);
}

#[test]
fn run_report_subscription_human_has_no_price() {
    let f = Fixture::new(None);
    landed(&f, "subscription");
    let out = f.cli(&["run", "report", &f.root()]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains('$') && !text.contains("USD"), "{text}");
    assert!(text.contains("no metered account recorded"), "{text}");
}

#[test]
fn run_report_window_loop_and_empty_register() {
    let f = Fixture::new(None);
    landed(&f, "api-key");
    fixture::loop_record(&mut f.chain(), "landed", "loop-1");
    let (code, v) = answer(
        &f,
        &[
            "run",
            "report",
            &f.root(),
            "--loop",
            "--since",
            "2026-12-19",
            "--until",
            "2026-12-19",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(v["byLoop"], true);
    assert_eq!(v["window"]["since"], "2026-12-19");
    assert_eq!(v["report"]["groups"][0]["loop"], "loop-1");
    assert_eq!(
        answer(&f, &["run", "report", &f.root(), "--until", "2026-12-18"]).1["report"]["total"]["runs"],
        0
    );
    let empty = tempfile::tempdir().unwrap();
    let out = f
        .command(&["run", "report", "--all-projects", "--json"])
        .env("STATECRAFT_HOME", empty.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let envelope: Value = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(
        json_naming::payload(&envelope)["chains"],
        serde_json::json!([])
    );
    assert!(tree(empty.path()).is_empty());
}

#[test]
fn run_report_human_measures_and_lower_bound() {
    let f = Fixture::new(None);
    let mut chain = f.chain();
    fixture::intent(&mut chain, "landed", 1, Some("api-key"), false, fixture::AT);
    let mut usage = fixture::usage("v1:digest", 1_234_567);
    usage["incompleteRequests"] = serde_json::json!(1);
    fixture::outcome(
        &mut chain,
        "landed",
        1,
        Some(usage),
        "witness-not-requested",
    );
    fixture::acceptance(&mut chain, "landed", 1, "accepted");
    fixture::verdict(&mut chain, "landed", 1);
    fixture::end(&mut chain, "landed", 1, "merged");
    let out = f.cli(&["run", "report", &f.root()]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    for expected in [
        "1 chains read, 0 unreadable",
        "landed: 1 runs",
        "[v1:digest]: USD 1.234567 (lower bound)",
        "acceptance: 1/1 (100.00%)",
        "not-accepted-yet: 0",
        "rework: 0/1",
        "judge-usage-not-recorded: 1",
        "provider-claimed USD 0.250000: reported apart, not in any total",
    ] {
        assert!(text.contains(expected), "missing {expected}: {text}");
    }
}

#[test]
fn run_report_absent_chain_stays_absent() {
    let f = Fixture::new(None);
    let path = chain_path(f.home.path(), f.target.path());
    assert!(!path.exists());
    let mut command = f.command(&["run", "report", &f.root(), "--json"]);
    let before = (tree(f.home.path()), tree(f.target.path()));
    let out = command.output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let envelope = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(
        json_naming::payload(&envelope)["report"]["total"]["runs"],
        0
    );
    assert_eq!(before, (tree(f.home.path()), tree(f.target.path())));
    assert!(!path.exists());
}
