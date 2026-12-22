//! Supervisor-owned provider accounts and deterministic placement (spec 168).
//!
//! The caller supplies every accounting time. Credentials are resolved only
//! through `resolve`; reports contain metadata, never helper arguments.

use serde::{Deserialize, Serialize};
use statecraft_secret::SecretString;
use std::path::Path;

mod accounting;
mod placement;
mod storage;
mod time;
pub use accounting::{
    Line, Utilisation, headroom, ledger_append, line_for, park, parked, utilisation,
};
pub use placement::{NoHeadroom, Placement, Request, Skipped, place};

/// Anthropic API-key forwarding remains unmeasured: spec 168 section 3.2 rule 3.
pub const CREDENTIAL_ROUTE_UNMEASURED: &str = "credential-route-unmeasured";

/// Provider authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Anthropic Messages.
    Anthropic,
    /// Stored only until a gateway route exists.
    Openai,
}

/// Accounting class; only the legacy default may be untyped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CredentialType {
    /// Subscription utilisation, without a token price.
    Subscription,
    /// Catalog-priced usage.
    ApiKey,
    /// Spec 101's existing single token.
    NotRecorded,
}

/// Credential custody backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// An owner-only credential file.
    File,
    /// An owner-only helper document.
    Helper,
}

/// Operator placement policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// No metered accounts eligible.
    #[default]
    SubscriptionOnly,
    /// Prefer subscriptions.
    SubscriptionFirst,
    /// Prefer metered accounts.
    ApiFirst,
    /// Only metered accounts eligible.
    ApiOnly,
}

/// Input metadata for `add`.
#[derive(Debug, Clone)]
pub struct AccountSpec {
    /// Validated operator handle.
    pub label: String,
    /// Provider authority.
    pub provider: Provider,
    /// Explicit accounting class.
    pub credential_type: CredentialType,
    /// Declared window in seconds.
    pub window: Option<u64>,
    /// Declared tokens per window.
    pub allowance_tokens: Option<u64>,
}

/// Provisioning input. Debug formatting never exposes bytes or arguments.
pub enum Credential {
    /// The standard-input bytes, held as a secret string.
    File(SecretString),
    /// The configured helper, never executed by add.
    Helper {
        /// Program and arguments.
        argv: Vec<String>,
        /// Timeout seconds; defaults to spec 101's timeout.
        timeout: Option<u64>,
        /// Cache seconds; defaults to zero.
        cache: Option<u64>,
    },
}

/// The most bytes [`Credential::file`] accepts. A reader takes one byte more,
/// so input over the bound is refused rather than silently cut to it.
pub const MAX_CREDENTIAL_INPUT: usize = 64 * 1024;

impl Credential {
    /// Move standard-input text into the secret holder before provisioning.
    ///
    /// # Errors
    ///
    /// Refuses input over [`MAX_CREDENTIAL_INPUT`] or not UTF-8.
    pub fn file(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_CREDENTIAL_INPUT {
            return Err(Error::Refused("credential-too-large"));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Error::Refused("credential-not-utf8"))?;
        Ok(Self::File(SecretString::from(text)))
    }
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential([redacted])")
    }
}

/// The account document; no credential-derived value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Account {
    /// Local operator handle.
    pub label: String,
    /// Independent random reference, or `default`.
    pub reference: String,
    /// Provider authority.
    pub provider: Provider,
    /// Accounting class.
    pub credential_type: CredentialType,
    /// Custody backend.
    pub backend: Backend,
    /// Window length in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u64>,
    /// Declared tokens per window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowance_tokens: Option<u64>,
    /// Add time and window alignment; absent for a legacy default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_start: Option<String>,
}

/// Account store failure; no error includes credential bytes or helper argv.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A refused operation.
    #[error("{0}")]
    Refused(&'static str),
    /// An I/O failure, classified without quoting stored data.
    #[error("provider account store: {0}")]
    Io(String),
    /// Existing credential backend refusal.
    #[error(transparent)]
    Token(#[from] crate::provider_token::TokenError),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.kind().to_string())
    }
}

/// Validate the operator's handle before constructing any path.
pub fn validate_label(label: &str) -> Result<(), Error> {
    if label.is_empty()
        || label.len() > 32
        || !label
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        || label.starts_with('-')
    {
        return Err(Error::Refused("invalid-account-label"));
    }
    Ok(())
}

fn validate_spec(spec: &AccountSpec) -> Result<(), Error> {
    validate_label(&spec.label)?;
    if spec.credential_type == CredentialType::NotRecorded {
        return Err(Error::Refused("credential-type-required"));
    }
    if spec.window.is_some_and(|w| !(60..=31 * 86400).contains(&w)) {
        return Err(Error::Refused("invalid-account-window"));
    }
    if spec.credential_type != CredentialType::Subscription && spec.window.is_some() {
        return Err(Error::Refused("window-only-for-subscription"));
    }
    if spec.allowance_tokens.is_some() && spec.window.is_none() {
        return Err(Error::Refused("allowance-requires-window"));
    }
    Ok(())
}

/// Add an account without replacing an existing label or executing a helper.
pub fn add(
    home: &Path,
    spec: AccountSpec,
    credential: Credential,
    now: &str,
) -> Result<Account, Error> {
    validate_spec(&spec)?;
    time::parse(now)?;
    if spec.label == "default" {
        return Err(Error::Refused("reserved-account-label"));
    }
    storage::add(home, spec, credential, now)
}

/// Typed accounts plus spec 101's untyped default, when configured.
pub fn accounts(home: &Path) -> Result<Vec<Account>, Error> {
    storage::accounts(home)
}

/// Change an account's accounting type, without reading its credential.
/// Typing the legacy default records its existing backend and reference.
pub fn set_type(home: &Path, label: &str, kind: CredentialType) -> Result<(), Error> {
    validate_label(label)?;
    if kind == CredentialType::NotRecorded {
        return Err(Error::Refused("credential-type-required"));
    }
    let mut account = accounts(home)?
        .into_iter()
        .find(|a| a.label == label)
        .ok_or(Error::Refused("no-such-account"))?;
    account.credential_type = kind;
    if kind == CredentialType::ApiKey {
        account.window = None;
        account.allowance_tokens = None;
    }
    storage::save_account(home, &account)
}

/// Remove an account and its credential; historical ledger lines remain.
pub fn remove(home: &Path, label: &str) -> Result<(), Error> {
    storage::remove(home, label)
}

/// Resolve only this account, or exactly spec 101's resolver for default.
pub fn resolve(home: &Path, account: &Account) -> Result<SecretString, Error> {
    storage::resolve(home, account)
}

/// Persist the operator's placement policy.
pub fn set_rule(home: &Path, rule: Rule) -> Result<(), Error> {
    storage::root(home, true)?;
    storage::write(
        &crate::Layout::new(home)
            .provider_accounts_dir()
            .join("pool.json"),
        &Pool { rule },
        false,
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pool {
    rule: Rule,
}

/// Read the placement policy; absence means subscription-only.
pub fn rule(home: &Path) -> Result<Rule, Error> {
    storage::root(home, false)?;
    Ok(storage::read::<Pool>(
        &crate::Layout::new(home)
            .provider_accounts_dir()
            .join("pool.json"),
    )?
    .map_or(Rule::default(), |p| p.rule))
}

/// Operator headroom: numeric, parked, or unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Headroom {
    /// Declared allowance minus observed utilisation, floored at zero.
    Tokens(u64),
    /// Parked through this instant.
    Parked {
        /// RFC 3339 park end.
        until: String,
    },
    /// `not-recorded`.
    Unknown(String),
}

/// Local listing, without credential bytes, arguments, or lengths.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    /// Public account metadata.
    #[serde(flatten)]
    pub account: Account,
    /// Park end, if currently parked.
    pub parked_until: Option<String>,
    /// Remaining declared allowance or an explicit unknown.
    pub headroom: Headroom,
    /// Recorded API-key spend; never reported for a subscription.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_micro_usd: Option<u64>,
}

/// List metadata and computed headroom at the supplied time.
pub fn list(home: &Path, now: &str) -> Result<Vec<Listed>, Error> {
    time::parse(now)?;
    accounts(home)?
        .into_iter()
        .map(|account| {
            Ok(Listed {
                parked_until: parked(home, &account, now)?,
                headroom: headroom(home, &account, now)?,
                cost_micro_usd: utilisation(home, &account, now)?.cost_micro_usd,
                account,
            })
        })
        .collect()
}

/// Cell-visible headroom, never a numeric allowance or credential type.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum DisclosedHeadroom {
    /// `available` or `not-recorded`.
    Word(&'static str),
    /// A park with its end.
    Parked {
        /// RFC 3339 park end.
        parked: ParkEnd,
    },
}

/// The end of a park, disclosed without local metadata.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParkEnd {
    /// RFC 3339 instant.
    pub until: String,
}

/// The entire account disclosure a cell may receive.
#[derive(Debug, Serialize)]
pub struct Disclosure {
    /// Independent random reference.
    pub reference: String,
    /// Provider authority.
    pub provider: Provider,
    /// Availability word or park end.
    pub headroom: DisclosedHeadroom,
}

/// Disclose only references, providers and availability, never labels.
pub fn disclosure(home: &Path, now: &str) -> Result<Vec<Disclosure>, Error> {
    list(home, now)?
        .into_iter()
        .map(|a| {
            Ok(Disclosure {
                reference: a.account.reference,
                provider: a.account.provider,
                headroom: match a.headroom {
                    Headroom::Tokens(_) => DisclosedHeadroom::Word("available"),
                    Headroom::Parked { until } => DisclosedHeadroom::Parked {
                        parked: ParkEnd { until },
                    },
                    Headroom::Unknown(_) => DisclosedHeadroom::Word("not-recorded"),
                },
            })
        })
        .collect()
}
