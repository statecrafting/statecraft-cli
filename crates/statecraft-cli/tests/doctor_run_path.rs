//! Spec 094 section 3.5: `doctor`'s run-path section, through the built
//! binary.
//!
//! R-4: the selected adapter's executable as the constructed `PATH` resolves
//! it, its reported version and whether a qualification record names it,
//! whether the operator's token is in the store, whether the product home is
//! writable, whether a loopback port binds, and the boundary self-test; each
//! `present`, `absent`, `refused` or `unknown`, and any fact other than
//! `present` exits 1. The token's value is never read, so never printed.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/fake_provider.rs"]
mod fake_provider;

#[path = "support/interrupt.rs"]
mod interrupt;

#[path = "support/run_path_fixture.rs"]
mod run_path_fixture;

use run_path_fixture::{Fixture, code, json, snapshot, text};
use std::collections::BTreeMap;

/// The run-path facts by name, with the exit and the human rendering.
fn doctor(f: &Fixture, path: Option<&str>) -> (i32, BTreeMap<String, (String, String)>, String) {
    let root = f.root();
    let default_path = format!("{}:/usr/bin:/bin", f.bin().display());
    let path = path.unwrap_or(&default_path);
    let human = f.cli_on(&["doctor", &root], path);
    let out = f.cli_on(&["doctor", &root, "--json"], path);
    for o in [&human, &out] {
        assert!(
            !text(o).contains(provider_token::FIXTURE_TOKEN),
            "{}",
            text(o)
        );
    }
    assert_eq!(code(&human), code(&out));
    let v = json(&out);
    let facts = v["report"]["runPath"]["facts"]
        .as_array()
        .unwrap_or_else(|| panic!("{v:#}"))
        .iter()
        .map(|f| {
            (
                f["fact"].as_str().unwrap().to_string(),
                (
                    f["state"].as_str().unwrap().to_string(),
                    f["detail"].as_str().unwrap().to_string(),
                ),
            )
        })
        .collect();
    (code(&out), facts, text(&human))
}

fn state(facts: &BTreeMap<String, (String, String)>, name: &str) -> String {
    facts
        .get(name)
        .unwrap_or_else(|| panic!("{name} not in {facts:?}"))
        .0
        .clone()
}

#[test]
fn every_fact_is_named_and_a_clean_host_has_them_all_present() {
    let f = Fixture::new();
    f.qualify();
    let home = snapshot(&f.home());
    let (exit, facts, human) = doctor(&f, None);
    assert_eq!(
        facts.keys().cloned().collect::<Vec<_>>().len(),
        statecraft_environment::doctor::RUN_PATH_FACTS.len()
    );
    for name in statecraft_environment::doctor::RUN_PATH_FACTS {
        assert_eq!(state(&facts, name), "present", "{name}: {facts:?}");
    }
    assert_eq!(
        facts["adapterExecutable"].1,
        f.bin().join("claude").display().to_string()
    );
    assert_eq!(facts["adapterVersion"].1, "2.1.267");
    assert!(human.contains("run-path  loopbackBind present"), "{human}");
    if cfg!(target_os = "macos") {
        assert_eq!(exit, 0, "{human}");
    }
    // The bind, the home probe and the self-test leave no file behind. The
    // confined version observation `doctor` already made creates the three
    // directories its admission names, empty, and nothing else.
    let after = snapshot(&f.home());
    let added: Vec<_> = after
        .iter()
        .filter(|(k, _)| !home.contains_key(*k))
        .collect();
    assert!(
        added.iter().all(|(k, v)| *v == "dir"
            && ["boundary", "exchange", "records"]
                .iter()
                .any(|d| k.as_path() == std::path::Path::new(d))),
        "doctor left {added:?} in the home"
    );
}

#[test]
fn an_unqualified_version_and_an_absent_token_are_findings() {
    let f = Fixture::new();
    // `cli_on` stores the fixture token again, so this reads with a binary
    // invocation that does not.
    std::fs::remove_file(f.home().join("credentials").join("claude-code-token")).unwrap();
    let (exit, facts, human) = doctor_without_token(&f);
    assert_eq!(exit, 1, "{human}");
    assert_eq!(state(&facts, "qualification"), "absent", "{facts:?}");
    assert_eq!(state(&facts, "providerToken"), "absent", "{facts:?}");
    assert_eq!(state(&facts, "adapterVersion"), "present", "{facts:?}");
    assert!(
        human.contains("finding   run-path providerToken absent"),
        "{human}"
    );
}

/// `doctor`, with a home the fixture token is not stored into again.
fn doctor_without_token(f: &Fixture) -> (i32, BTreeMap<String, (String, String)>, String) {
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", f.home())
            .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
            .env("HOME", f.dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
            .env("USER", "fixture-operator")
            .output()
            .unwrap()
    };
    let root = f.root();
    let human = run(&["doctor", &root]);
    let v = json(&run(&["doctor", &root, "--json"]));
    let facts = v["report"]["runPath"]["facts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["fact"].as_str().unwrap().to_string(),
                (
                    f["state"].as_str().unwrap().to_string(),
                    f["detail"].as_str().unwrap().to_string(),
                ),
            )
        })
        .collect();
    (code(&human), facts, text(&human))
}

#[test]
fn no_executable_is_absent_and_what_depends_on_it_is_unknown_never_present() {
    let f = Fixture::new();
    f.qualify();
    let empty = tempfile::tempdir().unwrap();
    statecraft_adapter::fixture::install_script(
        &empty.path().join("spec-spine"),
        std::fs::read_to_string(f.bin().join("spec-spine")).unwrap(),
        0o755,
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", empty.path().display());
    let (exit, facts, human) = doctor(&f, Some(&path));
    assert_eq!(exit, 1, "{human}");
    assert_eq!(state(&facts, "adapterExecutable"), "absent", "{facts:?}");
    assert_eq!(state(&facts, "adapterVersion"), "unknown", "{facts:?}");
    assert_eq!(state(&facts, "qualification"), "unknown", "{facts:?}");
    // The self-test does not depend on the executable.
    assert_eq!(state(&facts, "boundarySelfTest"), "present", "{facts:?}");
}

/// Spec 004 section 5, 2026-12-31: the version query's deadline is kept by
/// `doctor` alone, so a signal that ends `doctor` ends the query with it.
#[test]
fn a_signal_to_doctor_ends_its_version_query() {
    let f = Fixture::new();
    let mark = "sleep 3148";
    std::fs::write(f.bin().join("claude"), format!("#!/bin/sh\n/bin/{mark}\n")).unwrap();
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["doctor", &f.root(), "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", f.home())
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("USER", "fixture-operator")
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    interrupt::assert_ends_what_it_holds(run, mark, "INT", 2);
}
