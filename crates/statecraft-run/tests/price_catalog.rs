//! Spec 095 R-2 and section 3.3: the price catalog compiled into the binary,
//! its identity, and the cost it derives from recorded tokens.

use statecraft_run::usage::{
    self, ANTHROPIC_MESSAGES, CATALOG_BYTES, Catalog, ModelTotals, OPENAI_RESPONSES, PRICE_UNIT,
};
use std::collections::BTreeMap;

fn totals(input: u64, output: u64, creation: u64, read: u64) -> ModelTotals {
    ModelTotals {
        requests: 1,
        input_tokens: Some(input),
        output_tokens: Some(output),
        cache_creation_input_tokens: Some(creation),
        cache_read_input_tokens: Some(read),
    }
}

#[test]
fn the_compiled_catalog_decodes_and_states_its_version_date_unit_and_sources() {
    let catalog = usage::catalog();
    assert!(!catalog.version.is_empty());
    assert_eq!(catalog.read_on.len(), 10, "{}", catalog.read_on);
    assert_eq!(catalog.unit, PRICE_UNIT);
    let anthropic = &catalog.providers["anthropic"];
    assert!(!anthropic.source.is_empty());
    assert!(!anthropic.models.is_empty());
    for (model, price) in &anthropic.models {
        assert!(price.input > 0 && price.output > 0, "{model}");
        assert!(price.cache_read > 0 && price.cache_creation > 0, "{model}");
    }
}

#[test]
fn the_identity_is_the_version_and_the_sha256_of_the_committed_bytes() {
    let identity = usage::identity();
    let (version, digest) = identity.split_once(':').unwrap();
    assert_eq!(version, usage::catalog().version);
    assert_eq!(
        digest,
        statecraft_environment::digest::digest_bytes(CATALOG_BYTES)
    );
    assert_eq!(digest.len(), 64);
    // A different byte is a different catalog, with the same version.
    let mut other = CATALOG_BYTES.to_vec();
    other.push(b'\n');
    let reparsed = Catalog::parse(&other).unwrap();
    assert_ne!(reparsed.identity, identity);
    assert!(reparsed.identity.starts_with(version));
}

#[test]
fn cost_is_tokens_times_price_per_million_rounded_up_per_model() {
    let catalog = Catalog::parse(
        br#"{"version":"t1","readOn":"2026-12-06","unit":"micro-USD per million tokens",
            "providers":{"anthropic":{"dialect":"anthropic-messages","source":"fixture","models":{
              "m-a":{"input":3000000,"output":15000000,"cacheCreation":6000000,"cacheRead":300000},
              "m-b":{"input":1,"output":1,"cacheCreation":1,"cacheRead":1}}}}}"#,
    )
    .unwrap();
    let mut models = BTreeMap::new();
    // 1000 x 3 + 200 x 15 + 100 x 6 + 5000 x 0.3 = 3000 + 3000 + 600 + 1500.
    models.insert("m-a".to_string(), totals(1000, 200, 100, 5000));
    // Four tokens at one micro-USD per million: rounded up to one.
    models.insert("m-b".to_string(), totals(1, 1, 1, 1));
    let cost = catalog.cost("anthropic", &models);
    assert_eq!(cost.micro_usd, 8100 + 1);
    assert!(cost.unpriced.is_empty());
    assert_eq!(cost.catalog, catalog.identity);
}

#[test]
fn a_model_the_catalog_does_not_name_exactly_is_unpriced_and_adds_nothing() {
    let catalog = usage::catalog();
    let priced = catalog.providers["anthropic"]
        .models
        .keys()
        .next()
        .unwrap()
        .clone();
    let mut models = BTreeMap::new();
    // No prefix, suffix, family or case variant is ever substituted.
    for near in [
        format!("{priced}-20990101"),
        priced.to_uppercase(),
        format!("x-{priced}"),
        "claude".to_string(),
    ] {
        models.insert(near, totals(1_000_000, 1_000_000, 0, 0));
    }
    let cost = catalog.cost("anthropic", &models);
    assert_eq!(cost.micro_usd, 0);
    assert_eq!(cost.unpriced.len(), 4);
    // Under a provider the catalog does not carry, everything is unpriced.
    let mut one = BTreeMap::new();
    one.insert(priced.clone(), totals(1, 0, 0, 0));
    assert_eq!(catalog.cost("other", &one).unpriced, vec![priced]);
}

#[test]
fn absent_token_classes_add_nothing_and_stay_absent() {
    let mut sum = ModelTotals::default();
    sum.add(&ModelTotals {
        requests: 1,
        input_tokens: Some(5),
        ..ModelTotals::default()
    });
    sum.add(&ModelTotals {
        requests: 1,
        output_tokens: Some(7),
        ..ModelTotals::default()
    });
    assert_eq!(sum.requests, 2);
    assert_eq!(sum.input_tokens, Some(5));
    assert_eq!(sum.output_tokens, Some(7));
    assert_eq!(sum.cache_read_input_tokens, None);
    assert_eq!(sum.tokens(), 12);
    let wire = serde_json::to_value(&sum).unwrap();
    assert!(wire.get("cacheReadInputTokens").is_none(), "{wire}");
}

#[test]
fn only_the_messages_dialect_is_priced() {
    assert_eq!(usage::provider_of(ANTHROPIC_MESSAGES), Some("anthropic"));
    assert_eq!(usage::provider_of(OPENAI_RESPONSES), None);
}

#[test]
fn a_catalog_in_another_unit_or_with_unknown_members_is_refused() {
    let base = String::from_utf8(CATALOG_BYTES.to_vec()).unwrap();
    let other_unit = base.replace(PRICE_UNIT, "USD per token");
    assert!(Catalog::parse(other_unit.as_bytes()).is_err());
    let extra = base.replacen("\"version\"", "\"discount\": 1, \"version\"", 1);
    assert!(Catalog::parse(extra.as_bytes()).is_err());
}
