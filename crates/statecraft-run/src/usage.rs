//! Provider usage as the supervisor observed it, and the price catalog that
//! derives a cost from it (spec 095 sections 3.1 and 3.3).
//!
//! Tokens are the fact and cost is derived from them (R-2). The catalog is one
//! JSON document committed beside this crate and compiled into the binary, so
//! a build has exactly one catalog, named by its version and the sha256 of its
//! bytes. A model whose exact name the catalog does not carry is `unpriced`
//! and adds nothing: no prefix, family or nearest model is ever substituted.

use serde::{Deserialize, Serialize};
use statecraft_environment::digest::digest_bytes;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The catalog's bytes, exactly as committed.
pub const CATALOG_BYTES: &[u8] = include_bytes!("../prices/catalog.json");

/// The usage dialect of the Anthropic Messages API (section 3.1).
pub const ANTHROPIC_MESSAGES: &str = "anthropic-messages";
/// The usage dialect named for the OpenAI Responses API, which no route
/// declares yet and whose fields are not specified (section 3.5).
pub const OPENAI_RESPONSES: &str = "openai-responses";

/// The `source` the gateway's observation is recorded under.
pub const GATEWAY_SOURCE: &str = "gateway";

/// The catalog provider a usage dialect is priced under, if any: the one
/// whose entry names that dialect. Data, not a name compared in code.
#[must_use]
pub fn provider_of(dialect: &str) -> Option<&'static str> {
    catalog()
        .providers
        .iter()
        .find(|(_, prices)| prices.dialect == dialect)
        .map(|(provider, _)| provider.as_str())
}

/// One model's price, in micro-USD per million tokens of each class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Price {
    /// Uncached input.
    pub input: u64,
    /// Output.
    pub output: u64,
    /// Cache creation.
    pub cache_creation: u64,
    /// Cache read.
    pub cache_read: u64,
}

/// One provider's prices and where they were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderPrices {
    /// The usage dialect this provider's responses report in.
    pub dialect: String,
    /// Where every price below was read.
    pub source: String,
    /// The price of each model, by its exact name.
    pub models: BTreeMap<String, Price>,
}

/// The price catalog (section 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Catalog {
    /// The catalog's version.
    pub version: String,
    /// The date its prices were read.
    pub read_on: String,
    /// The unit every price is in.
    pub unit: String,
    /// Prices by provider.
    pub providers: BTreeMap<String, ProviderPrices>,
    /// `<version>:<sha256 of the bytes read>`, set by [`Catalog::parse`].
    #[serde(skip)]
    pub identity: String,
}

/// The unit every catalog price is stated in.
pub const PRICE_UNIT: &str = "micro-USD per million tokens";

impl Catalog {
    /// Read a catalog document.
    ///
    /// # Errors
    ///
    /// Why the bytes are not a catalog: they do not decode, or state another
    /// unit, or an empty version.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut catalog: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if catalog.unit != PRICE_UNIT {
            return Err(format!(
                "the catalog's unit is `{}`, not `{PRICE_UNIT}`",
                catalog.unit
            ));
        }
        if catalog.version.is_empty() || catalog.version.contains(':') {
            return Err("the catalog's version is empty or holds a colon".to_string());
        }
        catalog.identity = format!("{}:{}", catalog.version, digest_bytes(bytes));
        Ok(catalog)
    }

    /// The price of exactly `model` under `provider`; never a near match.
    #[must_use]
    pub fn price(&self, provider: &str, model: &str) -> Option<&Price> {
        self.providers.get(provider)?.models.get(model)
    }

    /// The cost of `models` under `provider` (section 3.3): per model the sum
    /// of each class's tokens times its price, divided by a million and
    /// rounded up, in integer micro-USD. A model the catalog does not name
    /// is listed under `unpriced` and adds nothing.
    #[must_use]
    pub fn cost(&self, provider: &str, models: &BTreeMap<String, ModelTotals>) -> Cost {
        let mut micro_usd: u64 = 0;
        let mut unpriced = Vec::new();
        for (model, totals) in models {
            match self.price(provider, model) {
                Some(price) => micro_usd = micro_usd.saturating_add(model_cost(price, totals)),
                None => unpriced.push(model.clone()),
            }
        }
        Cost {
            catalog: self.identity.clone(),
            micro_usd,
            unpriced,
        }
    }
}

/// One model's cost in micro-USD, rounded up (section 3.3).
#[must_use]
pub fn model_cost(price: &Price, totals: &ModelTotals) -> u64 {
    let product = |tokens: Option<u64>, per_million: u64| {
        u128::from(tokens.unwrap_or(0)) * u128::from(per_million)
    };
    let sum = product(totals.input_tokens, price.input)
        + product(totals.output_tokens, price.output)
        + product(totals.cache_creation_input_tokens, price.cache_creation)
        + product(totals.cache_read_input_tokens, price.cache_read);
    u64::try_from(sum.div_ceil(1_000_000)).unwrap_or(u64::MAX)
}

/// The catalog this binary was built with.
///
/// # Panics
///
/// Never in a build whose tests passed: `price_catalog` decodes the
/// committed bytes.
#[must_use]
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        Catalog::parse(CATALOG_BYTES).unwrap_or_else(|why| panic!("the compiled catalog: {why}"))
    })
}

/// The catalog's identity: `<version>:<sha256 of its bytes>`.
#[must_use]
pub fn identity() -> &'static str {
    &catalog().identity
}

/// What one model's responses reported, summed over the attempt. A class no
/// response reported is absent, never zero (spec 095 I-1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelTotals {
    /// Requests whose responses named this model.
    pub requests: u64,
    /// Uncached input tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    /// Output tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// Cache-creation input tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_tokens: Option<u64>,
    /// Cache-read input tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_tokens: Option<u64>,
}

impl ModelTotals {
    /// Every token class, summed: what a token limit counts (section 3.4).
    #[must_use]
    pub fn tokens(&self) -> u64 {
        [
            self.input_tokens,
            self.output_tokens,
            self.cache_creation_input_tokens,
            self.cache_read_input_tokens,
        ]
        .into_iter()
        .flatten()
        .fold(0u64, u64::saturating_add)
    }

    /// Add one request's reported classes; a class it did not report leaves
    /// the total as it was.
    pub fn add(&mut self, other: &ModelTotals) {
        fn plus(total: &mut Option<u64>, more: Option<u64>) {
            if let Some(more) = more {
                *total = Some(total.unwrap_or(0).saturating_add(more));
            }
        }
        self.requests = self.requests.saturating_add(other.requests);
        plus(&mut self.input_tokens, other.input_tokens);
        plus(&mut self.output_tokens, other.output_tokens);
        plus(
            &mut self.cache_creation_input_tokens,
            other.cache_creation_input_tokens,
        );
        plus(
            &mut self.cache_read_input_tokens,
            other.cache_read_input_tokens,
        );
    }
}

/// A derived cost, named by the catalog that priced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cost {
    /// The catalog identity.
    pub catalog: String,
    /// The cost of every priced model, in micro-USD.
    pub micro_usd: u64,
    /// The models the catalog does not name, which add nothing.
    pub unpriced: Vec<String>,
}

/// An attempt's usage as the gateway observed it: the outcome's `usage`
/// (section 3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Usage {
    /// Who observed it: [`GATEWAY_SOURCE`].
    pub source: String,
    /// The usage dialect the responses were read in.
    pub dialect: String,
    /// Per model.
    pub models: BTreeMap<String, ModelTotals>,
    /// Requests whose usage was cut short: the totals are a lower bound.
    pub incomplete_requests: u64,
    /// Requests whose model was never seen, or whose body could not be read.
    pub unreadable_requests: u64,
    /// Requests the gateway answered `429` once a limit was spent.
    pub refused_requests: u64,
    /// Usage-bearing requests the provider answered with a status outside
    /// `2xx`, by status class (section 5, 2026-12-06).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rejected_requests: BTreeMap<String, u64>,
    /// Requests the gateway answered `403` unforwarded because a limit is set
    /// and it cannot count them, by `"<method> <path shape>"` (spec 114
    /// section 3.1). Absent when none was.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uncounted_requests: BTreeMap<String, u64>,
    /// Provider 429 responses to usage-bearing requests.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rate_limited_requests: u64,
    /// The cost derived from the tokens above, absent for subscriptions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

impl Usage {
    /// Every token of every model.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        self.models
            .values()
            .map(ModelTotals::tokens)
            .fold(0u64, u64::saturating_add)
    }
}

/// The value recorded where no gateway observed the attempt: a witnessed
/// attempt, or an adapter with no gateway route (section 3.5).
pub const UNKNOWN: &str = "unknown";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_rounds_up_per_model() {
        let price = Price {
            input: 3,
            output: 0,
            cache_creation: 0,
            cache_read: 0,
        };
        let totals = ModelTotals {
            requests: 1,
            input_tokens: Some(1),
            ..ModelTotals::default()
        };
        assert_eq!(model_cost(&price, &totals), 1);
        assert_eq!(model_cost(&price, &ModelTotals::default()), 0);
    }
}

#[cfg(test)]
mod account_usage_tests {
    use super::*;
    const OLD: &str = r#"{"source":"gateway","dialect":"anthropic-messages","models":{},"incompleteRequests":0,"unreadableRequests":0,"refusedRequests":0,"cost":{"catalog":"fixture:catalog","microUsd":0,"unpriced":[]}}"#;

    #[test]
    fn existing_and_subscription_records_round_trip_exactly() {
        let rejected = OLD.replace("\"cost\":", "\"rejectedRequests\":{\"4xx\":2},\"cost\":");
        let subscription = OLD.replace(
            ",\"cost\":{\"catalog\":\"fixture:catalog\",\"microUsd\":0,\"unpriced\":[]}",
            "",
        );
        for text in [OLD, rejected.as_str(), subscription.as_str()] {
            let usage: Usage = serde_json::from_str(text).unwrap();
            assert_eq!(serde_json::to_string(&usage).unwrap(), text);
        }
        let zero = OLD.replace("\"cost\":", "\"rateLimitedRequests\":0,\"cost\":");
        let mut usage: Usage = serde_json::from_str(&zero).unwrap();
        assert_eq!(serde_json::to_string(&usage).unwrap(), OLD);
        usage.rate_limited_requests = 2;
        let value = serde_json::to_value(usage).unwrap();
        assert_eq!(value["rateLimitedRequests"], 2);
    }
}
