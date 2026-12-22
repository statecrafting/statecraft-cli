//! Ordered eligibility filters and deterministic placement.
use super::*;

/// The part of an attempt needed for placement.
#[derive(Debug, Clone)]
pub struct Request {
    /// Adapter's provider.
    pub provider: Provider,
    /// Optional operator label pin.
    pub pin: Option<String>,
    /// A cost limit requires API-key accounting, except for the legacy default.
    pub has_budget_cost: bool,
}

/// One account's first exclusion reason.
#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    /// Operator handle, visible only locally.
    pub label: String,
    /// First failed eligibility filter.
    pub reason: String,
}

/// Refusal naming every filtered account, or a store failure.
#[derive(Debug, thiserror::Error)]
pub enum NoHeadroom {
    /// No eligible account.
    #[error("no-account-headroom: {}", ineligible(.0))]
    NoAccountHeadroom(Vec<Skipped>),
    /// A pin names no account.
    #[error("no-such-account")]
    NoSuchAccount,
    /// The store could not be read safely.
    #[error(transparent)]
    Store(#[from] Error),
}

/// Each account's reason, or, for a home with no account at all, the command
/// that stores one (spec 042's refusal, which spec 168 section 3.7 keeps).
fn ineligible(skipped: &[Skipped]) -> String {
    if skipped.is_empty() {
        return crate::provider_token::TokenError::Absent.to_string();
    }
    let reasons: Vec<_> = skipped
        .iter()
        .map(|s| format!("{} {}", s.label, s.reason))
        .collect();
    format!("no account is eligible ({})", reasons.join(", "))
}

/// Immutable placement metadata for the attempt's intent and accounting.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// Operator handle.
    pub label: String,
    /// Random reference.
    pub reference: String,
    /// Accounting class.
    pub credential_type: CredentialType,
    /// Declared window seconds, or null.
    pub window: Option<u64>,
    /// Policy in effect.
    pub rule: Rule,
    /// `pinned`, `preferred`, or `overflow`.
    pub reason: String,
    /// Eligibility exclusions, kept out of the intent projection.
    #[serde(skip)]
    pub skipped: Vec<Skipped>,
    /// Window alignment retained for accounting, not intent serialization.
    #[serde(skip)]
    pub window_start: Option<String>,
}

impl Placement {
    pub(super) fn window_bounds(&self, at: i128) -> Result<Option<(i128, i128)>, Error> {
        time::window(
            &Account {
                label: self.label.clone(),
                reference: self.reference.clone(),
                provider: Provider::Anthropic,
                credential_type: self.credential_type,
                backend: Backend::File,
                window: self.window,
                allowance_tokens: None,
                window_start: self.window_start.clone(),
            },
            at,
        )
    }
}

fn preferred(rule: Rule, kind: CredentialType) -> bool {
    kind == CredentialType::NotRecorded
        || kind
            == match rule {
                Rule::SubscriptionOnly | Rule::SubscriptionFirst => CredentialType::Subscription,
                Rule::ApiFirst | Rule::ApiOnly => CredentialType::ApiKey,
            }
}

/// Place without reading credentials, executing helpers, or changing state.
pub fn place(home: &Path, request: Request, now: &str) -> Result<Placement, NoHeadroom> {
    time::parse(now)?;
    let accounts = accounts(home)?;
    if request
        .pin
        .as_ref()
        .is_some_and(|pin| !accounts.iter().any(|a| &a.label == pin))
    {
        return Err(NoHeadroom::NoSuchAccount);
    }
    let rule = rule(home)?;
    let lines = accounting::lines(home)?;
    let mut skipped = Vec::new();
    let mut eligible = Vec::new();
    for account in accounts {
        let legacy = account.credential_type == CredentialType::NotRecorded;
        let reason = if account.provider != request.provider {
            Some("provider-mismatch")
        } else if request
            .pin
            .as_ref()
            .is_some_and(|pin| pin != &account.label)
        {
            Some("not-pinned")
        } else if !legacy
            && matches!(
                (rule, account.credential_type),
                (Rule::SubscriptionOnly, CredentialType::ApiKey)
                    | (Rule::ApiOnly, CredentialType::Subscription)
            )
        {
            Some("rule")
        } else if !legacy
            && request.has_budget_cost
            && account.credential_type != CredentialType::ApiKey
        {
            Some("budget-cost")
        } else if parked(home, &account, now)?.is_some() {
            Some("parked")
        } else if account.provider == Provider::Openai {
            Some("not-placeable")
        } else if account.credential_type == CredentialType::ApiKey {
            Some(CREDENTIAL_ROUTE_UNMEASURED)
        } else {
            None
        };
        if let Some(reason) = reason {
            skipped.push(Skipped {
                label: account.label,
                reason: reason.into(),
            });
            continue;
        }
        let numeric = match headroom(home, &account, now)? {
            Headroom::Tokens(n) => Some(n),
            _ => None,
        };
        let recent = lines
            .iter()
            .filter(|l| l.reference == account.reference)
            .map(|l| time::parse(&l.at))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .max();
        eligible.push((
            !preferred(rule, account.credential_type),
            std::cmp::Reverse(numeric),
            recent,
            account.label.clone(),
            account,
        ));
    }
    eligible.sort_by(|a, b| (&a.0, &a.1, &a.2, &a.3).cmp(&(&b.0, &b.1, &b.2, &b.3)));
    let Some((overflow, _, _, _, account)) = eligible.into_iter().next() else {
        return Err(NoHeadroom::NoAccountHeadroom(skipped));
    };
    Ok(Placement {
        label: account.label,
        reference: account.reference,
        credential_type: account.credential_type,
        window: account.window,
        window_start: account.window_start,
        rule,
        skipped,
        reason: if request.pin.is_some() {
            "pinned"
        } else if overflow {
            "overflow"
        } else {
            "preferred"
        }
        .into(),
    })
}
