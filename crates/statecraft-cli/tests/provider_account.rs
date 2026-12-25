//! Spec 168 part A's account and pool verbs, through the binary.
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
const SECRET: &str = "fixture-provider-account-secret-168";

fn run(home: &Path, args: &[&str], input: &str, code: i32) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("STATECRAFT_HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if !input.is_empty() {
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    for bytes in [&output.stdout, &output.stderr] {
        assert!(
            !String::from_utf8_lossy(bytes).contains(SECRET),
            "credential leaked"
        );
    }
    output
}

#[test]
fn each_verb_happy_path_in_text_and_json() {
    for json in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let invoke = |args: &[&str], input: &str, code| {
            let mut args = args.to_vec();
            if json {
                args.push("--json");
            }
            let out = run(home.path(), &args, input, code);
            if json {
                let _: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            }
            out
        };
        invoke(
            &[
                "provider",
                "account",
                "add",
                "subscription-a",
                "--provider",
                "anthropic",
                "--type",
                "subscription",
                "--window",
                "1m",
                "--allowance-tokens",
                "100",
            ],
            SECRET,
            0,
        );
        let listed = invoke(&["provider", "account", "list"], "", 0);
        assert!(String::from_utf8_lossy(&listed.stdout).contains("subscription-a"));
        for rule in [
            "subscription-only",
            "subscription-first",
            "api-first",
            "api-only",
        ] {
            invoke(&["provider", "pool", "rule", rule], "", 0);
        }
        invoke(
            &[
                "provider",
                "account",
                "set",
                "subscription-a",
                "--type",
                "api-key",
            ],
            "",
            0,
        );
        invoke(&["provider", "account", "remove", "subscription-a"], "", 0);
        let listed = invoke(&["provider", "account", "list"], "", 0);
        assert!(!String::from_utf8_lossy(&listed.stdout).contains("subscription-a"));
    }
}

#[test]
fn refusals_and_usage_errors_never_print_credentials() {
    let home = tempfile::tempdir().unwrap();
    for label in ["Bad", "bad/label", "default", "-leading", "--"] {
        run(
            home.path(),
            &[
                "provider",
                "account",
                "add",
                label,
                "--provider",
                "anthropic",
                "--type",
                "subscription",
                "--json",
            ],
            SECRET,
            2,
        );
    }
    let add = [
        "provider",
        "account",
        "add",
        "duplicate",
        "--provider",
        "anthropic",
        "--type",
        "subscription",
        "--json",
    ];
    run(home.path(), &add, SECRET, 0);
    run(home.path(), &add, SECRET, 2);
    run(
        home.path(),
        &[
            "provider",
            "account",
            "add",
            "windowed-key",
            "--provider",
            "anthropic",
            "--type",
            "api-key",
            "--window",
            "1m",
            "--json",
        ],
        SECRET,
        2,
    );
    run(
        home.path(),
        &[
            "provider",
            "account",
            "add",
            "unknown-provider",
            "--provider",
            "other",
            "--type",
            "subscription",
            "--json",
        ],
        SECRET,
        2,
    );
    run(
        home.path(),
        &[
            "provider",
            "account",
            "set",
            "missing",
            "--type",
            "subscription",
            "--json",
        ],
        "",
        2,
    );
    run(
        home.path(),
        &[
            "provider",
            "account",
            "set",
            "duplicate",
            "--type",
            "unknown",
            "--json",
        ],
        "",
        2,
    );
    run(
        home.path(),
        &["provider", "account", "remove", "missing", "--json"],
        "",
        2,
    );
    run(
        home.path(),
        &["provider", "pool", "rule", "unknown", "--json"],
        "",
        2,
    );
    run(
        home.path(),
        &["provider", "account", "list", "extra", "--json"],
        "",
        3,
    );
    run(
        home.path(),
        &["provider", "account", "add", "missing-options", "--json"],
        SECRET,
        3,
    );
}

#[test]
fn typing_default_blocks_token_set_even_after_token_clear() {
    let home = tempfile::tempdir().unwrap();
    run(
        home.path(),
        &["provider", "token", "set", "--json"],
        SECRET,
        0,
    );
    run(
        home.path(),
        &[
            "provider",
            "account",
            "set",
            "default",
            "--type",
            "subscription",
            "--json",
        ],
        "",
        0,
    );
    run(
        home.path(),
        &["provider", "token", "set", "--json"],
        SECRET,
        2,
    );
    run(
        home.path(),
        &["provider", "token", "clear", "--json"],
        "",
        0,
    );
    run(
        home.path(),
        &["provider", "token", "set", "--json"],
        SECRET,
        2,
    );
}

#[test]
fn helper_add_is_lazy_and_its_arguments_are_never_rendered() {
    let home = tempfile::tempdir().unwrap();
    let helpers = tempfile::tempdir().unwrap();
    let program = helpers.path().join("print-credential");
    let marker = helpers.path().join("ran");
    statecraft_adapter::fixture::install_script(
        &program,
        format!(
            "#!/bin/sh\ntouch '{}'\nprintf '%s' '{SECRET}'\n",
            marker.display()
        ),
        0o700,
    )
    .unwrap();
    let out = run(
        home.path(),
        &[
            "provider",
            "account",
            "add",
            "helper-a",
            "--provider",
            "anthropic",
            "--type",
            "subscription",
            "--json",
            "--helper",
            "--timeout",
            "2s",
            "--cache",
            "1m",
            "--",
            program.to_str().unwrap(),
            "vault-item-never-rendered",
        ],
        "",
        0,
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains("vault-item-never-rendered"));
    let out = run(
        home.path(),
        &["provider", "account", "list", "--json"],
        "",
        0,
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains(program.to_str().unwrap()));
    assert!(!marker.exists());
    run(
        home.path(),
        &["provider", "account", "remove", "helper-a", "--json"],
        "",
        0,
    );
    run(
        home.path(),
        &[
            "provider",
            "account",
            "add",
            "helper-b",
            "--provider",
            "anthropic",
            "--type",
            "subscription",
            "--helper",
            "--",
            "relative-program",
        ],
        "",
        2,
    );
}

#[path = "support/account_launch.rs"]
mod account_launch;
use account_launch::{Fixture, provider};
use serde_json::Value;

const SUB_SECRET: &str = "fixture-subscription-secret-168";
const OTHER_SECRET: &str = "fixture-other-subscription-secret-168";
const API_SECRET: &str = "fixture-api-secret-168";

fn add(f: &Fixture, label: &str, kind: &str, secret: &str) {
    let mut args = vec![
        "provider",
        "account",
        "add",
        label,
        "--provider",
        "anthropic",
        "--type",
        kind,
    ];
    if kind == "subscription" {
        args.extend(["--window", "1h", "--allowance-tokens", "10000"]);
    }
    run(&f.home(), &args, secret, 0);
}

fn outcome(f: &Fixture, id: &str) -> Value {
    f.entries()
        .into_iter()
        .find(|e| e.run_id == id && e.subject == statecraft_run::session::OUTCOME_SUBJECT)
        .unwrap()
        .detail
}

fn intent(f: &Fixture, id: &str) -> Value {
    f.entries()
        .into_iter()
        .find(|e| e.run_id == id && e.subject == statecraft_run::session::INTENT_SUBJECT)
        .unwrap()
        .detail
}

fn ledger(f: &Fixture) -> Vec<Value> {
    std::fs::read_to_string(f.home().join("credentials/accounts/ledger.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn success(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

fn private(f: &Fixture, outputs: &[&Output], requests: &[String], labels: &[&str]) {
    let records = serde_json::to_string(&f.entries()).unwrap();
    let ledger = serde_json::to_string(&ledger(f)).unwrap();
    let now = statecraft_environment::time::rfc3339_utc(
        statecraft_environment::time::Clock::now_unix(&statecraft_environment::time::SystemClock),
    );
    let disclosure = serde_json::to_string(
        &statecraft_home::provider_account::disclosure(&f.home(), &now).unwrap(),
    )
    .unwrap();
    for secret in [
        SUB_SECRET,
        OTHER_SECRET,
        API_SECRET,
        "fixture-provider-token-0042",
    ] {
        assert!(!records.contains(secret));
        assert!(!ledger.contains(secret));
        assert!(!disclosure.contains(secret));
        for out in outputs {
            assert!(!String::from_utf8_lossy(&out.stdout).contains(secret));
            assert!(!String::from_utf8_lossy(&out.stderr).contains(secret));
        }
        for request in requests {
            let (head, body) = request.split_once("\r\n\r\n").unwrap();
            assert!(!body.contains(secret));
            for line in head
                .lines()
                .filter(|l| !l.to_ascii_lowercase().starts_with("authorization:"))
            {
                assert!(!line.contains(secret));
            }
        }
    }
    for label in labels {
        assert!(!ledger.contains(label), "{ledger}");
        assert!(!disclosure.contains(label), "{disclosure}");
        for request in requests {
            assert!(!request.contains(label), "{request}");
        }
    }
}

fn request(receiver: &std::sync::mpsc::Receiver<String>, secret: &str) -> String {
    let request = receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert!(
        request
            .lines()
            .any(|l| l.eq_ignore_ascii_case(&format!("authorization: Bearer {secret}"))),
        "{request}"
    );
    request
}

#[test]
fn launch_subscription_preferred_and_api_only_refused_before_intent() {
    let f = Fixture::new();
    f.pool();
    add(&f, "subscription-a", "subscription", SUB_SECRET);
    add(&f, "api-a", "api-key", API_SECRET);
    f.requests(1);
    run(&f.home(), &["provider", "pool", "rule", "api-only"], "", 0);
    let before = f.entries().len();
    let refused = f.cli(&["run", &f.root(), "replay", "--json"]);
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    let answer = String::from_utf8_lossy(&refused.stdout);
    for word in [
        "no-account-headroom",
        "api-a",
        "credential-route-unmeasured",
        "subscription-a",
    ] {
        assert!(answer.contains(word), "{answer}");
    }
    assert_eq!(f.entries().len(), before);
    assert!(!f.home().join("credentials/accounts/ledger.jsonl").exists());
    run(
        &f.home(),
        &["provider", "pool", "rule", "subscription-first"],
        "",
        0,
    );
    let (address, received) = provider(vec![200]);
    let out = f.launch("replay", &[], address);
    success(&out);
    let request = request(&received, SUB_SECRET);
    let intent = intent(&f, "replay");
    assert_eq!(intent["providerAccount"]["reason"], "preferred");
    assert_eq!(intent["providerAccount"]["credentialType"], "subscription");
    assert_eq!(intent["providerAccount"]["label"], "subscription-a");
    assert_eq!(intent["providerAccount"]["rule"], "subscription-first");
    assert_eq!(intent["providerAccount"]["window"], 3600);
    let outcome = outcome(&f, "replay");
    assert!(outcome["usage"].get("cost").is_none(), "{outcome}");
    assert_eq!(
        outcome["usage"]["models"]["claude-opus-5-5"]["inputTokens"],
        60
    );
    let lines = ledger(&f);
    assert_eq!(lines.len(), 1);
    assert!(lines[0]["windowStart"].is_string());
    assert!(lines[0].get("cost").is_none());
    assert_eq!(
        lines[0]["reference"],
        intent["providerAccount"]["reference"]
    );
    private(
        &f,
        &[&out, &refused],
        &[request],
        &["subscription-a", "api-a"],
    );
}

/// Spec 178 R-1: neither export of an attempt placed on a named account, by
/// its pin and by its placement, holds the account's label.
#[test]
fn exports_of_a_labelled_attempt_hold_no_label() {
    const LABEL: &str = "subscription-a";
    let f = Fixture::new();
    f.pool();
    add(&f, LABEL, "subscription", SUB_SECRET);
    f.requests(1);
    let (address, received) = provider(vec![200]);
    success(&f.launch("replay", &["--account", LABEL], address));
    request(&received, SUB_SECRET);
    let intent = intent(&f, "replay");
    assert_eq!(intent["providerAccount"]["label"], LABEL);
    assert_eq!(intent["workOrder"]["providerAccount"], LABEL);
    // What `accept` would record, for the attestation to have a subject.
    let base = intent["baseCommit"].as_str().unwrap();
    let mut chain = statecraft_run::record::Chain::open(&f.home(), &f.project())
        .unwrap()
        .0;
    statecraft_run::review::append(
        &mut chain,
        "replay",
        1,
        "acceptance",
        "acceptance",
        &serde_json::json!({
            "word": "failed", "candidate": base, "tree": base, "base": base,
            "policyDigest": null, "receiptDigest": null,
        }),
        "2026-12-25T00:00:00Z",
    )
    .unwrap();
    drop(chain);
    let out = tempfile::tempdir().unwrap();
    for kind in ["--trajectory", "--attestation"] {
        let file = out.path().join(kind);
        success(&f.cli(&[
            "run",
            "export",
            kind,
            &f.root(),
            "replay",
            "--attempt",
            "1",
            "--out",
            file.to_str().unwrap(),
            "--include-unaccepted",
        ]));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("workOrderDigest"), "{kind}: {text}");
        assert!(!text.contains(LABEL), "{kind}: {text}");
    }
}

#[test]
fn launch_with_an_unreadable_credential_refuses_before_intent() {
    let f = Fixture::new();
    f.pool();
    add(&f, "subscription-a", "subscription", SUB_SECRET);
    std::fs::remove_file(
        f.home()
            .join("credentials/accounts/subscription-a/credential"),
    )
    .unwrap();
    let before = f.entries().len();
    let refused = f.cli(&["run", &f.root(), "replay", "--json"]);
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    let answer: Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(
        answer["error"]["details"]["reason"], "provider-account-unavailable",
        "{answer}"
    );
    assert_eq!(f.entries().len(), before);
}

#[test]
fn an_account_credential_over_the_input_bound_is_refused_and_not_stored() {
    let home = tempfile::tempdir().unwrap();
    let add = [
        "provider",
        "account",
        "add",
        "oversized",
        "--provider",
        "anthropic",
        "--type",
        "subscription",
        "--json",
    ];
    let refused = run(home.path(), &add, &"a".repeat(64 * 1024 + 1), 2);
    let answer = String::from_utf8_lossy(&refused.stdout);
    assert!(answer.contains("credential-too-large"), "{answer}");
    let listed = run(home.path(), &["provider", "account", "list"], "", 0);
    assert!(!String::from_utf8_lossy(&listed.stdout).contains("oversized"));
}

#[test]
fn launch_pin_and_provider_429_park_only_after_outcome_then_place_other() {
    let f = Fixture::new();
    f.pool();
    add(&f, "subscription-a", "subscription", SUB_SECRET);
    add(&f, "subscription-b", "subscription", OTHER_SECRET);
    let before = f.entries().len();
    let missing = f.cli(&["run", &f.root(), "replay", "--account", "missing", "--json"]);
    assert_eq!(missing.status.code(), Some(2), "{missing:?}");
    assert!(String::from_utf8_lossy(&missing.stdout).contains("no-such-account"));
    assert_eq!(f.entries().len(), before);
    f.requests(2);
    let (address, received) = provider(vec![429, 200]);
    let first = f.launch("replay", &["--account", "subscription-a"], address);
    success(&first);
    let requests = vec![
        request(&received, SUB_SECRET),
        request(&received, SUB_SECRET),
    ];
    assert_eq!(intent(&f, "replay")["providerAccount"]["reason"], "pinned");
    assert_eq!(outcome(&f, "replay")["usage"]["rateLimitedRequests"], 1);
    assert_eq!(ledger(&f)[0]["rateLimitedRequests"], 1);
    assert!(
        f.home()
            .join("credentials/accounts/subscription-a/park.json")
            .exists()
    );
    f.requests(1);
    let (address, received) = provider(vec![200]);
    let second = f.launch("next", &[], address);
    success(&second);
    let mut requests = requests;
    requests.push(request(&received, OTHER_SECRET));
    assert_eq!(
        intent(&f, "next")["providerAccount"]["label"],
        "subscription-b"
    );
    assert_eq!(ledger(&f).len(), 2);
    private(
        &f,
        &[&first, &second, &missing],
        &requests,
        &["subscription-a", "subscription-b"],
    );
}

#[test]
fn launch_single_token_keeps_usage_shape_and_adds_default_placement() {
    let mut usages = Vec::new();
    for _ in 0..2 {
        let f = Fixture::new();
        f.requests(1);
        let (address, received) = provider(vec![200]);
        let out = f.launch("replay", &[], address);
        success(&out);
        let request = request(&received, "fixture-provider-token-0042");
        let intent = intent(&f, "replay");
        assert_eq!(
            intent["providerAccount"],
            serde_json::json!({
                "label": "default", "reference": "default", "credentialType": "not-recorded",
                "window": null, "rule": "subscription-only", "reason": "preferred"
            })
        );
        let usage = outcome(&f, "replay")["usage"].clone();
        assert!(usage["cost"].is_object(), "{usage}");
        assert!(usage.get("rateLimitedRequests").is_none());
        usages.push(serde_json::to_vec(&usage).unwrap());
        assert_eq!(ledger(&f).len(), 1);
        private(&f, &[&out], &[request], &[]);
    }
    assert_eq!(usages[0], usages[1]);
}

#[test]
fn launch_accounting_failures_warn_without_changing_the_outcome() {
    let f = Fixture::new();
    f.pool();
    add(&f, "subscription-a", "subscription", SUB_SECRET);
    f.requests(1);
    let accounts = f.home().join("credentials/accounts");
    let (address, received) = account_launch::provider_with(vec![429], move || {
        std::fs::create_dir(accounts.join("ledger.jsonl")).unwrap();
        std::fs::create_dir(accounts.join("subscription-a/park.json")).unwrap();
    });
    let out = f.launch("replay", &[], address);
    success(&out);
    request(&received, SUB_SECRET);
    let answer = String::from_utf8_lossy(&out.stdout);
    assert!(answer.contains("provider account ledger"), "{answer}");
    assert!(answer.contains("provider account park"), "{answer}");
    let outcome = outcome(&f, "replay");
    assert_eq!(outcome["usage"]["rateLimitedRequests"], 1);
    assert!(!outcome.to_string().contains("providerAccountWarnings"));
    assert!(!outcome.to_string().contains(SUB_SECRET));
}
