//! Spec 147 sections 3.2 and 3.3: a provider that does not start inside the
//! boundary, as `doctor`'s `adapterVersion`, as `run`'s refusal before an
//! attempt is spent, and as a check `run --dry-run` leaves to `doctor`.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/fake_provider.rs"]
mod fake_provider;

#[path = "support/run_path_fixture.rs"]
mod run_path_fixture;

use run_path_fixture::{Fixture, RUN, code, json, text};
use serde_json::Value;
use statecraft_run::record::{Chain, Kind};

/// Replace the fixture's provider with `script`.
fn provider(f: &Fixture, script: &str) {
    statecraft_adapter::fixture::install_script(&f.bin().join("claude"), script, 0o755).unwrap();
}

/// A provider whose version query runs `line`, and which starts no session.
fn answering(f: &Fixture, line: &str) {
    provider(
        f,
        &format!("#!/bin/sh\nif [ \"$1\" = --version ]; then {line}; fi\nexit 9\n"),
    );
}

/// `doctor`'s `adapterVersion`: its state and its detail.
fn adapter_version(f: &Fixture, path: &str) -> (String, String) {
    let v = json(&f.cli_on(&["doctor", &f.root(), "--json"], path));
    let fact = v["report"]["runPath"]["facts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|fact| fact["fact"] == "adapterVersion")
        .unwrap()
        .clone();
    let word = |member: &str| fact[member].as_str().unwrap().to_string();
    (word("state"), word("detail"))
}

fn default_path(f: &Fixture) -> String {
    format!("{}:/usr/bin:/bin", f.bin().display())
}

/// `run` on `path`: exit 2, `provider-not-executable`, `said` in its detail,
/// and no attempt on the chain. The preparation's records stay.
fn run_refuses(f: &Fixture, path: &str, said: &str) {
    let out = f.cli_on(&["run", &f.root(), RUN, "--json"], path);
    let v = json(&out);
    assert_eq!(code(&out), 2, "{v:#}");
    let details = json_naming::payload(&v);
    assert_eq!(details["reason"], "provider-not-executable", "{v:#}");
    let detail = details["detail"].as_str().unwrap();
    assert!(detail.contains(said), "{detail}");
    let (chain, _) = Chain::open(&f.home(), &f.project()).unwrap();
    assert!(
        statecraft_run::session::runs(&chain)
            .iter()
            .all(|run| run.attempts.is_empty()),
        "an attempt was spent"
    );
    assert!(
        chain
            .entries()
            .iter()
            .any(|e| e.run_id == RUN && e.kind == Kind::Outcome && e.attempt == 0),
        "the preparation's record is gone"
    );
}

#[test]
fn adapter_version_is_refused_when_the_query_fails_and_run_spends_no_attempt() {
    let f = Fixture::new();
    answering(
        &f,
        "echo >&2; echo 'cannot start: no licence' >&2; echo second >&2; exit 71",
    );
    let path = default_path(&f);
    let (state, detail) = adapter_version(&f, &path);
    assert_eq!(state, "refused", "{detail}");
    assert!(
        detail.ends_with("exited 71: cannot start: no licence"),
        "{detail}"
    );
    run_refuses(&f, &path, "exited 71: cannot start: no licence");
    // The refusal is the same on the next run: nothing was left live.
    run_refuses(&f, &path, "exited 71");
}

#[test]
fn adapter_version_names_the_signal_and_quotes_no_control_character() {
    let f = Fixture::new();
    let path = default_path(&f);
    answering(&f, "kill -9 $$");
    let (state, detail) = adapter_version(&f, &path);
    assert_eq!(state, "refused", "{detail}");
    assert!(detail.ends_with("was ended by signal 9"), "{detail}");
    answering(&f, "printf 'a\\033[31mb\\n' >&2; exit 3");
    let (_, detail) = adapter_version(&f, &path);
    assert!(detail.ends_with("exited 3: a[31mb"), "{detail:?}");
}

#[test]
fn adapter_version_that_names_none_is_absent_and_does_not_refuse_here() {
    let f = Fixture::new();
    answering(&f, "echo unversioned; exit 0");
    let path = default_path(&f);
    assert_eq!(adapter_version(&f, &path).0, "absent");
    let out = f.cli_on(&["run", &f.root(), RUN, "--json"], &path);
    let v = json(&out);
    assert_ne!(
        json_naming::payload(&v)["reason"],
        "provider-not-executable",
        "{v:#}"
    );
}

/// The case the spec was written for: the provider is reached through a link
/// in the product home, which the boundary keeps unreadable.
#[cfg(target_os = "macos")]
#[test]
fn adapter_version_is_refused_for_a_provider_inside_the_product_home() {
    let f = Fixture::new();
    let held = f.home().join("tools");
    std::fs::create_dir_all(&held).unwrap();
    std::fs::rename(f.bin().join("claude"), held.join("claude")).unwrap();
    std::os::unix::fs::symlink(held.join("claude"), f.bin().join("claude")).unwrap();
    let path = default_path(&f);
    let (state, detail) = adapter_version(&f, &path);
    assert_eq!(state, "refused", "{detail}");
    assert!(detail.contains("Operation not permitted"), "{detail}");
    run_refuses(&f, &path, "Operation not permitted");
}

#[test]
fn adapter_version_is_left_to_doctor_by_a_dry_run() {
    let f = Fixture::new();
    answering(&f, "exit 71");
    let out = f.cli(&["run", &f.root(), RUN, "--dry-run", "--json"]);
    let v: Value = json(&out);
    let step = json_naming::payload(&v)["steps"]
        .as_array()
        .unwrap_or_else(|| panic!("{}", text(&out)))
        .iter()
        .find(|step| step["step"] == "providerVersion")
        .unwrap()
        .clone();
    assert_eq!(step["verdict"], "deferred-to-launch", "{step}");
    assert!(step.to_string().contains("`doctor` runs it"), "{step}");
}
