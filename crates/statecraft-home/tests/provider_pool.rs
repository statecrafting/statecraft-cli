//! Spec 168 part A: account custody, placement, ledger, windows and disclosure.
use statecraft_home::{Layout, provider_account::*, provider_token};
use statecraft_run::usage::{ModelTotals, Usage, catalog};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
const NOW: &str = "2026-12-19T00:00:00Z";
const LATER: &str = "2026-12-19T00:01:00Z";
const TOKEN: &str = "fixture-secret-168-never-disclosed";

fn spec(label: &str, kind: CredentialType) -> AccountSpec {
    AccountSpec {
        label: label.into(),
        provider: Provider::Anthropic,
        credential_type: kind,
        window: None,
        allowance_tokens: None,
    }
}
fn add_account(home: &Path, label: &str, kind: CredentialType) -> Account {
    add(
        home,
        spec(label, kind),
        Credential::file(TOKEN.as_bytes()).unwrap(),
        NOW,
    )
    .unwrap()
}
fn request() -> Request {
    Request {
        provider: Provider::Anthropic,
        pin: None,
        has_budget_cost: false,
    }
}
fn usage() -> Usage {
    let models = BTreeMap::from([(
        "claude-opus-4-1-20250805".into(),
        ModelTotals {
            requests: 2,
            input_tokens: Some(20),
            output_tokens: Some(10),
            ..ModelTotals::default()
        },
    )]);
    Usage {
        source: "gateway".into(),
        dialect: "anthropic-messages".into(),
        cost: Some(catalog().cost("anthropic", &models)),
        models,
        incomplete_requests: 0,
        unreadable_requests: 0,
        refused_requests: 0,
        rejected_requests: BTreeMap::from([("4xx".into(), 1)]),
        uncounted_requests: BTreeMap::new(),
        rate_limited_requests: 1,
    }
}
fn metadata_scan(path: &Path) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            metadata_scan(&path);
        } else if path.file_name().unwrap() != "credential" {
            assert!(!std::fs::read_to_string(path).unwrap().contains(TOKEN));
        }
    }
}

#[test]
fn round_trip_modes_random_reference_and_no_secret_in_metadata() {
    let home = tempfile::tempdir().unwrap();
    let first = add_account(home.path(), "roundtrip-a", CredentialType::Subscription);
    let second = add_account(home.path(), "roundtrip-b", CredentialType::Subscription);
    assert_eq!(first.reference.len(), 32);
    assert!(
        first
            .reference
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_ne!(first.reference, second.reference);
    assert_eq!(resolve(home.path(), &first).unwrap().expose(), TOKEN);
    let path = Layout::new(home.path()).provider_account_dir(&first.label);
    for directory in [
        home.path().join("credentials"),
        Layout::new(home.path()).provider_accounts_dir(),
        path.clone(),
    ] {
        assert_eq!(
            std::fs::metadata(directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    for file in ["account.json", "credential"] {
        assert_eq!(
            std::fs::metadata(path.join(file))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    set_type(home.path(), &first.label, CredentialType::ApiKey).unwrap();
    let listed = list(home.path(), NOW).unwrap();
    assert_eq!(listed[0].account.credential_type, CredentialType::ApiKey);
    assert!(!serde_json::to_string(&listed).unwrap().contains(TOKEN));
    let disclosure = serde_json::to_string(&disclosure(home.path(), NOW).unwrap()).unwrap();
    for forbidden in [
        TOKEN,
        "roundtrip-a",
        "roundtrip-b",
        "credentialType",
        "window",
        "label",
        "allowance",
    ] {
        assert!(!disclosure.contains(forbidden));
    }
    metadata_scan(&Layout::new(home.path()).provider_accounts_dir());
    remove(home.path(), "roundtrip-a").unwrap();
    assert_eq!(accounts(home.path()).unwrap().len(), 1);
    assert!(remove(home.path(), "roundtrip-a").is_err());
}

#[test]
fn labels_and_account_constraints_fail_before_writing() {
    let home = tempfile::tempdir().unwrap();
    for bad in [
        "",
        "-a",
        "A",
        "a_b",
        "a/b",
        "../escape",
        "a@b",
        "default",
        "abcdefghijklmnopqrstuvwxyz0123456",
    ] {
        assert!(
            add(
                home.path(),
                spec(bad, CredentialType::Subscription),
                Credential::file(TOKEN.as_bytes()).unwrap(),
                NOW
            )
            .is_err(),
            "{bad}"
        );
    }
    for valid in ["a", "0", "a-", "abcdefghijklmnopqrstuvwxyz012345"] {
        validate_label(valid).unwrap();
    }
    let mut bad = spec("bad", CredentialType::ApiKey);
    bad.window = Some(60);
    assert!(
        add(
            home.path(),
            bad,
            Credential::file(TOKEN.as_bytes()).unwrap(),
            NOW
        )
        .is_err()
    );
    let mut bad = spec("bad", CredentialType::Subscription);
    bad.allowance_tokens = Some(50);
    assert!(
        add(
            home.path(),
            bad.clone(),
            Credential::file(TOKEN.as_bytes()).unwrap(),
            NOW
        )
        .is_err()
    );
    for window in [0, 59, 31 * 86400 + 1] {
        bad.window = Some(window);
        assert!(
            add(
                home.path(),
                bad.clone(),
                Credential::file(TOKEN.as_bytes()).unwrap(),
                NOW
            )
            .is_err()
        );
    }
    add_account(home.path(), "duplicate", CredentialType::Subscription);
    assert!(
        add(
            home.path(),
            spec("duplicate", CredentialType::Subscription),
            Credential::file(TOKEN.as_bytes()).unwrap(),
            NOW
        )
        .is_err()
    );
}

#[test]
fn all_rules_pins_budget_and_first_exclusion_reason() {
    let home = tempfile::tempdir().unwrap();
    add_account(home.path(), "subscription", CredentialType::Subscription);
    add_account(home.path(), "metered", CredentialType::ApiKey);
    for rule in [
        Rule::SubscriptionOnly,
        Rule::SubscriptionFirst,
        Rule::ApiFirst,
        Rule::ApiOnly,
    ] {
        set_rule(home.path(), rule).unwrap();
        let placed = place(home.path(), request(), NOW);
        if rule == Rule::ApiOnly {
            let NoHeadroom::NoAccountHeadroom(skipped) = placed.unwrap_err() else {
                panic!()
            };
            assert!(
                skipped
                    .iter()
                    .any(|s| s.label == "metered" && s.reason == CREDENTIAL_ROUTE_UNMEASURED)
            );
        } else {
            let placed = placed.unwrap();
            assert_eq!(placed.label, "subscription");
            assert_eq!(
                placed.reason,
                if rule == Rule::ApiFirst {
                    "overflow"
                } else {
                    "preferred"
                }
            );
            assert_eq!(
                placed.skipped[0].reason,
                if rule == Rule::SubscriptionOnly {
                    "rule"
                } else {
                    CREDENTIAL_ROUTE_UNMEASURED
                }
            );
        }
    }
    set_rule(home.path(), Rule::SubscriptionFirst).unwrap();
    let mut pinned = request();
    pinned.pin = Some("subscription".into());
    assert_eq!(place(home.path(), pinned, NOW).unwrap().reason, "pinned");
    let mut missing = request();
    missing.pin = Some("missing".into());
    assert!(matches!(
        place(home.path(), missing, NOW),
        Err(NoHeadroom::NoSuchAccount)
    ));
    let mut budget = request();
    budget.has_budget_cost = true;
    let refused = place(home.path(), budget, NOW).unwrap_err().to_string();
    assert!(refused.contains("no-account-headroom") && refused.contains("budget-cost"));
    park(home.path(), "metered", NOW).unwrap();
    let mut pinned = request();
    pinned.pin = Some("metered".into());
    let refused = place(home.path(), pinned, NOW).unwrap_err().to_string();
    assert!(refused.contains("parked") && refused.contains("not-pinned"));
}

#[test]
fn numeric_headroom_then_recency_then_label() {
    let home = tempfile::tempdir().unwrap();
    add_account(home.path(), "a-unknown", CredentialType::Subscription);
    for (label, allowance) in [("b-low", 10), ("c-high", 100), ("d-high", 100)] {
        let mut metadata = spec(label, CredentialType::Subscription);
        metadata.window = Some(60);
        metadata.allowance_tokens = Some(allowance);
        add(
            home.path(),
            metadata,
            Credential::file(TOKEN.as_bytes()).unwrap(),
            NOW,
        )
        .unwrap();
    }
    let placed = place(home.path(), request(), NOW).unwrap();
    assert_eq!(placed.label, "c-high");
    let mut line = line_for(&placed, &usage(), NOW).unwrap();
    line.tokens.clear();
    ledger_append(home.path(), &line).unwrap();
    assert_eq!(place(home.path(), request(), NOW).unwrap().label, "d-high");
    // Older lines are still the recency tie-break even after their window expires.
    assert_eq!(
        place(home.path(), request(), LATER).unwrap().label,
        "d-high"
    );
    let account = accounts(home.path())
        .unwrap()
        .into_iter()
        .find(|a| a.label == "b-low")
        .unwrap();
    line.reference = account.reference.clone();
    line.tokens = usage().models;
    ledger_append(home.path(), &line).unwrap();
    assert_eq!(
        headroom(home.path(), &account, NOW).unwrap(),
        Headroom::Tokens(0)
    );
    assert_eq!(
        headroom(home.path(), &account, LATER).unwrap(),
        Headroom::Tokens(10)
    );
}

#[test]
fn window_utilisation_accounting_and_ledger_privacy() {
    let home = tempfile::tempdir().unwrap();
    let mut metadata = spec("local-label-only", CredentialType::Subscription);
    metadata.window = Some(60);
    metadata.allowance_tokens = Some(100);
    let account = add(
        home.path(),
        metadata,
        Credential::file(TOKEN.as_bytes()).unwrap(),
        NOW,
    )
    .unwrap();
    let placed = place(home.path(), request(), NOW).unwrap();
    let subscription = line_for(&placed, &usage(), NOW).unwrap();
    assert_eq!(subscription.requests, 3);
    assert_eq!(subscription.rate_limited_requests, 1);
    assert!(subscription.cost.is_none());
    assert_eq!(subscription.window_start.as_deref(), Some(NOW));
    let mut api = placed.clone();
    api.credential_type = CredentialType::ApiKey;
    assert_eq!(line_for(&api, &usage(), NOW).unwrap().cost, usage().cost);
    assert!(
        line_for(&api, &usage(), NOW)
            .unwrap()
            .window_start
            .is_none()
    );
    let mut legacy = placed.clone();
    legacy.credential_type = CredentialType::NotRecorded;
    legacy.reference = "default".into();
    assert!(line_for(&legacy, &usage(), NOW).unwrap().cost.is_none());
    ledger_append(home.path(), &subscription).unwrap();
    let mut next = line_for(&placed, &usage(), LATER).unwrap();
    next.requests = 7;
    ledger_append(home.path(), &next).unwrap();
    let current = utilisation(home.path(), &account, NOW).unwrap();
    assert_eq!((current.tokens, current.requests), (30, 3));
    let next = utilisation(home.path(), &account, LATER).unwrap();
    assert_eq!((next.tokens, next.requests), (30, 7));
    let ledger = Layout::new(home.path())
        .provider_accounts_dir()
        .join("ledger.jsonl");
    assert_eq!(
        std::fs::metadata(&ledger).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let text = std::fs::read_to_string(ledger).unwrap();
    for forbidden in [TOKEN, "local-label-only", "\"cost\""] {
        assert!(!text.contains(forbidden));
    }
    metadata_scan(&Layout::new(home.path()).provider_accounts_dir());
    let key = add_account(home.path(), "priced-key", CredentialType::ApiKey);
    api.reference = key.reference;
    ledger_append(home.path(), &line_for(&api, &usage(), NOW).unwrap()).unwrap();
    let listed = serde_json::to_value(list(home.path(), NOW).unwrap()).unwrap();
    let rows = listed.as_array().unwrap();
    assert!(
        rows.iter()
            .find(|r| r["label"] == "local-label-only")
            .unwrap()
            .get("costMicroUsd")
            .is_none()
    );
    assert_eq!(
        rows.iter().find(|r| r["label"] == "priced-key").unwrap()["costMicroUsd"],
        usage().cost.unwrap().micro_usd
    );
}

#[test]
fn parks_expire_at_aligned_window_or_fifteen_minutes() {
    let home = tempfile::tempdir().unwrap();
    let mut metadata = spec("windowed", CredentialType::Subscription);
    metadata.window = Some(60);
    let account = add(
        home.path(),
        metadata,
        Credential::file(TOKEN.as_bytes()).unwrap(),
        "2026-12-19T00:00:10Z",
    )
    .unwrap();
    park(home.path(), &account.reference, "2026-12-19T00:00:30Z").unwrap();
    assert_eq!(
        parked(home.path(), &account, LATER).unwrap().as_deref(),
        Some("2026-12-19T00:01:10Z")
    );
    assert!(
        place(home.path(), request(), LATER)
            .unwrap_err()
            .to_string()
            .contains("parked")
    );
    assert_eq!(
        place(home.path(), request(), "2026-12-19T00:01:10Z")
            .unwrap()
            .label,
        account.label
    );
    let plain = add_account(home.path(), "plain", CredentialType::Subscription);
    park(home.path(), "plain", NOW).unwrap();
    assert_eq!(
        parked(home.path(), &plain, LATER).unwrap().as_deref(),
        Some("2026-12-19T00:15:00Z")
    );
    assert!(
        parked(home.path(), &plain, "2026-12-19T00:15:00Z")
            .unwrap()
            .is_none()
    );
}

#[test]
fn legacy_default_bypasses_rules_budget_and_parks_until_typed() {
    let home = tempfile::tempdir().unwrap();
    provider_token::set(home.path(), TOKEN.as_bytes()).unwrap();
    for rule in [
        Rule::SubscriptionOnly,
        Rule::SubscriptionFirst,
        Rule::ApiFirst,
        Rule::ApiOnly,
    ] {
        set_rule(home.path(), rule).unwrap();
        park(home.path(), "default", NOW).unwrap();
        let mut request = request();
        request.has_budget_cost = true;
        let placed = place(home.path(), request, NOW).unwrap();
        assert_eq!(placed.label, "default");
        assert_eq!(placed.reference, "default");
        assert_eq!(placed.reason, "preferred");
        assert_eq!(placed.credential_type, CredentialType::NotRecorded);
    }
    assert!(
        !Layout::new(home.path())
            .provider_account_dir("default")
            .join("park.json")
            .exists()
    );
    set_type(home.path(), "default", CredentialType::Subscription).unwrap();
    let typed = accounts(home.path()).unwrap().remove(0);
    assert_eq!(resolve(home.path(), &typed).unwrap().expose(), TOKEN);
    park(home.path(), "default", NOW).unwrap();
    assert!(parked(home.path(), &typed, NOW).unwrap().is_some());
    provider_token::clear(home.path()).unwrap();
    assert!(provider_token::set(home.path(), TOKEN.as_bytes()).is_err());
}

#[test]
fn helpers_have_independent_caches_and_never_run_during_listing() {
    let home = tempfile::tempdir().unwrap();
    let scripts = tempfile::tempdir().unwrap();
    let program = scripts.path().join("credential-helper");
    let marker = scripts.path().join("ran");
    statecraft_adapter::fixture::install_script(
        &program,
        format!(
            "#!/bin/sh\necho run >> '{}'\nprintf '%s' '{TOKEN}'\n",
            marker.display()
        ),
        0o700,
    )
    .unwrap();
    for label in ["helper-a", "helper-b"] {
        add(
            home.path(),
            spec(label, CredentialType::Subscription),
            Credential::Helper {
                argv: vec![program.to_str().unwrap().into()],
                timeout: Some(2),
                cache: Some(60),
            },
            NOW,
        )
        .unwrap();
    }
    let listed = list(home.path(), NOW).unwrap();
    assert!(!marker.exists());
    let text = serde_json::to_string(&listed).unwrap();
    assert!(
        !text.contains(program.to_str().unwrap())
            && !text.contains("argv")
            && !text.contains(TOKEN)
    );
    for account in accounts(home.path()).unwrap() {
        assert_eq!(resolve(home.path(), &account).unwrap().expose(), TOKEN);
        assert_eq!(resolve(home.path(), &account).unwrap().expose(), TOKEN);
    }
    assert_eq!(std::fs::read_to_string(marker).unwrap().lines().count(), 2);
    metadata_scan(&Layout::new(home.path()).provider_accounts_dir());
}

#[test]
fn openai_documents_are_stored_but_never_placed() {
    let home = tempfile::tempdir().unwrap();
    let mut metadata = spec("codex-doc", CredentialType::Subscription);
    metadata.provider = Provider::Openai;
    let bytes = b"{ \"token\": \"fixture-openai\" }";
    let account = add(home.path(), metadata, Credential::file(bytes).unwrap(), NOW).unwrap();
    assert_eq!(
        resolve(home.path(), &account).unwrap().expose().as_bytes(),
        bytes
    );
    let mut request = request();
    request.provider = Provider::Openai;
    assert!(
        place(home.path(), request, NOW)
            .unwrap_err()
            .to_string()
            .contains("not-placeable")
    );
}

#[test]
fn symlinked_store_documents_and_credentials_are_never_followed() {
    let home = tempfile::tempdir().unwrap();
    let account = add_account(home.path(), "safe", CredentialType::Subscription);
    let dir = Layout::new(home.path()).provider_account_dir("safe");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret"), TOKEN).unwrap();
    std::fs::remove_file(dir.join("credential")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), dir.join("credential")).unwrap();
    assert!(resolve(home.path(), &account).is_err());
    std::os::unix::fs::symlink(outside.path().join("secret"), dir.join("park.json")).unwrap();
    assert!(park(home.path(), "safe", NOW).is_err());
    std::fs::remove_file(dir.join("park.json")).unwrap();
    let root = Layout::new(home.path()).provider_accounts_dir();
    std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
    assert!(accounts(home.path()).is_err());
    assert_eq!(
        std::fs::read_to_string(outside.path().join("secret")).unwrap(),
        TOKEN
    );
}

#[test]
fn window_times_validate_calendar_and_normalize_offsets() {
    let home = tempfile::tempdir().unwrap();
    for at in [
        "2026-02-29T00:00:00Z",
        "2026-12-19T+1:00:00Z",
        "2026-12-19T00:00:00+0:00",
        "2026-12-19T00:00:00.Z",
    ] {
        assert!(
            add(
                home.path(),
                spec("invalid-time", CredentialType::Subscription),
                Credential::file(TOKEN.as_bytes()).unwrap(),
                at
            )
            .is_err()
        );
    }
    let mut metadata = spec("offset-window", CredentialType::Subscription);
    metadata.window = Some(60);
    let account = add(
        home.path(),
        metadata,
        Credential::file(TOKEN.as_bytes()).unwrap(),
        "2026-12-18T17:00:10.5-07:00",
    )
    .unwrap();
    park(home.path(), &account.reference, "2026-12-19T00:01:10.499Z").unwrap();
    assert_eq!(
        parked(home.path(), &account, "2026-12-19T00:01:10.499Z")
            .unwrap()
            .as_deref(),
        Some("2026-12-19T00:01:10.500000000Z")
    );
    assert!(
        parked(home.path(), &account, "2026-12-19T00:01:10.5Z")
            .unwrap()
            .is_none()
    );
}
