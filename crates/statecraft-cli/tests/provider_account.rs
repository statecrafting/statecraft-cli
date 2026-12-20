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
