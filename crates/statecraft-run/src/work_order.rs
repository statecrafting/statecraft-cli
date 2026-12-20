//! The work order a run is dispatched under (spec 080 section 3.1).
//!
//! `run` accepts six choices and records them, with their defaults when not
//! given, as `detail.workOrder` in the attempt's intent, beside
//! `detail.contract` and under the same rule: written once, before any
//! effect, and never rewritten (R-1). The order also names the host and
//! carries one digest over the six members.
//!
//! A retry is a new attempt under the run's order: [`for_attempt`] copies the
//! order the run's first intent recorded, adds to its review list, may raise
//! its judge count (spec 082 section 3.2), and refuses a choice that would
//! change any other member. Nothing here reads
//! anything but the chain it is handed.

use crate::record::{Chain, Kind};
use serde::{Deserialize, Serialize};
use statecraft_environment::digest::digest_bytes;
use std::collections::BTreeMap;

/// The intent member the order is written under.
pub const INTENT_KEY: &str = "workOrder";

/// The budget when `--budget` is not given, in seconds (section 3.7).
pub const DEFAULT_BUDGET_SECONDS: u64 = 900;
/// The longest budget, in seconds.
pub const MAX_BUDGET_SECONDS: u64 = 86_400;
/// The question expiry when `--question-expiry` is not given (section 3.6).
pub const DEFAULT_QUESTION_EXPIRY_SECONDS: u64 = 1800;
/// The longest question expiry, in seconds.
pub const MAX_QUESTION_EXPIRY_SECONDS: u64 = 86_400;
/// The one check name this spec defines: spec 005's `accept` (section 3.8).
pub const ACCEPTANCE: &str = "acceptance";
/// Every check name an approved spec defines: this spec's, and the two judge
/// checks spec 082 section 3.2 builds in.
pub const DEFINED_CHECKS: [&str; 3] = [
    ACCEPTANCE,
    statecraft_review::check::SPEC_CONFORMANCE,
    statecraft_review::check::COVERAGE,
];
/// The judge count when `--judges` is not given (spec 082 section 3.2).
pub const DEFAULT_JUDGES: u8 = 1;
/// The most judge sessions one check gets.
pub const MAX_JUDGES: u8 = 3;
/// The operator when `--operator` is not given: the record asserts nobody.
pub const NOT_RECORDED: &str = "not-recorded";
/// The closed reason of every refusal this module decides.
pub const REFUSED: &str = "work-order-refused";
/// The member `--session-metadata` is recorded as (spec 097 section 3.7).
pub const SESSION_METADATA: &str = statecraft_trace::metadata::MEMBER;
/// The largest token limit (spec 095 section 3.4).
pub const MAX_BUDGET_TOKENS: u64 = 1_000_000_000;
/// The largest cost limit, in micro-USD: ten thousand US dollars.
pub const MAX_BUDGET_COST_MICRO_USD: u64 = 10_000_000_000;
/// The member a token limit is recorded as.
pub const BUDGET_TOKENS: &str = "budgetTokens";
/// The member a cost limit is refused under; it is recorded as
/// `budgetCostMicroUsd`.
pub const BUDGET_COST: &str = "budgetCost";
/// The member the catalog a cost limit is priced by is recorded as.
pub const PRICE_CATALOG: &str = "priceCatalog";

/// What the admission gate does with a governed call once the startup
/// decision is `admitted` (section 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// A call is admitted unless section 3.3 names it.
    Worktree,
    /// Every call that can change something is a question.
    Ask,
}

impl Mode {
    /// The word a mode is given and recorded as.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Mode::Worktree => "worktree",
            Mode::Ask => "ask",
        }
    }

    /// The mode a word names, if it names one.
    #[must_use]
    pub fn parse(word: &str) -> Option<Mode> {
        [Mode::Worktree, Mode::Ask]
            .into_iter()
            .find(|m| m.word() == word)
    }
}

/// The return a revise attempt answers (spec 131 section 3.7): recorded as
/// `detail.workOrder.revise`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revise {
    /// The return's id.
    #[serde(rename = "return")]
    pub return_id: String,
    /// The return's record hash.
    pub record_hash: String,
}

/// The work order, as an intent records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkOrder {
    /// The ratified adapter the attempt runs.
    pub adapter: String,
    /// Spec 168: the optional account pin, included in the digest only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_account: Option<String>,
    /// The authority mode.
    pub mode: Mode,
    /// The budget, in seconds.
    pub budget_seconds: u64,
    /// How long a question waits for its answer, in seconds.
    pub question_expiry_seconds: u64,
    /// The checks review will look at; only ever added to.
    pub review: Vec<String>,
    /// Who dispatched, or [`NOT_RECORDED`].
    pub operator: String,
    /// How many judge sessions each judge check gets (spec 082 section 3.2).
    /// An order recorded before that spec has none, and asked for one.
    #[serde(default = "default_judges")]
    pub judges: u8,
    /// The operator's `--session-metadata` pairs (spec 097 section 3.7),
    /// copied to every span of the run. Empty, and then absent on write, for
    /// a run given none, which is every run before that spec.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub session_metadata: BTreeMap<String, String>,
    /// The digest of the committed question policy the attempt's desk
    /// consults (spec 100 section 3.1), as read at the run's base; absent,
    /// and then absent on write, for a project that declares none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question_policy: Option<String>,
    /// Spec 095 section 3.4: the token limit, every class of every model.
    /// Absent, and then omitted from the digest, when none was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_tokens: Option<u64>,
    /// Spec 095 section 3.4: the cost limit, in micro-USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_cost_micro_usd: Option<u64>,
    /// The identity of the price catalog the cost limit is counted with,
    /// present exactly when `budgetCostMicroUsd` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_catalog: Option<String>,
    /// Spec 131 section 3.7: the return this attempt revises a draft for.
    /// Absent, and then omitted from the digest, for every other order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revise: Option<Revise>,
    /// The host's name as the product home reports it.
    pub host: String,
    /// One digest over the seven members above `host`, `sessionMetadata`
    /// when it holds a pair, and `questionPolicy` when it is present.
    pub digest: String,
}

fn default_judges() -> u8 {
    DEFAULT_JUDGES
}

/// What `run` was told; each absent choice takes its default, or on a retry
/// the run's recorded value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// `--adapter <name>`.
    pub adapter: Option<String>,
    /// `--account <label>` (spec 168 section 3.3).
    pub account: Option<String>,
    /// `--mode <worktree|ask>`.
    pub mode: Option<Mode>,
    /// `--budget <duration>`, in seconds.
    pub budget_seconds: Option<u64>,
    /// `--question-expiry <duration>`, in seconds.
    pub question_expiry_seconds: Option<u64>,
    /// Each `--check <name>`, in the order given.
    pub checks: Vec<String>,
    /// `--operator <name>`.
    pub operator: Option<String>,
    /// `--judges <n>`.
    pub judges: Option<u8>,
    /// Each `--session-metadata <key>=<value>`, already read by
    /// `statecraft_trace::metadata::parse`; empty when none was given.
    pub session_metadata: BTreeMap<String, String>,
    /// `--budget-tokens <n>` (spec 095 section 3.4).
    pub budget_tokens: Option<u64>,
    /// `--budget-cost <usd>`, already read by [`parse_usd`], in micro-USD.
    pub budget_cost_micro_usd: Option<u64>,
    /// `--revise <return-id>`, resolved to the return and its record hash by
    /// the caller (spec 131 section 3.7).
    pub revise: Option<Revise>,
    /// The check names the project declares at the base (spec 082 section
    /// 3.2), which `--check` may name beside the defined ones. Filled by the
    /// caller from the committed declaration, never from what `run` was told.
    pub declared: Vec<String>,
}

/// Why no work order was written. Nothing was recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("the work order's `{member}` is refused: {detail}")]
pub struct Refusal {
    /// The member of the order the refusal is about.
    pub member: &'static str,
    /// Why.
    pub detail: String,
}

impl Refusal {
    /// The closed refusal word.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        REFUSED
    }
}

fn refuse(member: &'static str, detail: String) -> Refusal {
    Refusal { member, detail }
}

/// Read a `<duration>`: a whole number of seconds, or a whole number with
/// `s`, `m` or `h` (section 5: the text leaves the grammar open).
///
/// # Errors
///
/// What was given, when it is not one of those or overflows.
pub fn parse_duration(text: &str) -> Result<u64, String> {
    let (digits, scale) = match text.as_bytes().last() {
        Some(b's') => (&text[..text.len() - 1], 1),
        Some(b'm') => (&text[..text.len() - 1], 60),
        Some(b'h') => (&text[..text.len() - 1], 3600),
        _ => (text, 1),
    };
    let bad = || {
        format!(
            "`{text}` is not a duration: a whole number of seconds, or one with `s`, `m` or `h`"
        )
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale))
        .ok_or_else(bad)
}

/// Read a `--budget-cost` amount: US dollars as a decimal with at most six
/// places, returned in micro-USD (spec 095 section 3.4). The range is the
/// work order's to judge.
///
/// # Errors
///
/// What was given, when it is not such a decimal or overflows.
pub fn parse_usd(text: &str) -> Result<u64, String> {
    let bad = || format!("`{text}` is not an amount: US dollars with at most six decimal places");
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 6
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || (text.contains('.') && fraction.is_empty())
    {
        return Err(bad());
    }
    let whole: u64 = whole.parse().map_err(|_| bad())?;
    let fraction: u64 = format!("{fraction:0<6}").parse().map_err(|_| bad())?;
    whole
        .checked_mul(1_000_000)
        .and_then(|w| w.checked_add(fraction))
        .ok_or_else(bad)
}

/// The digest over the six members of section 3.1's table and spec 082's
/// `judges`, as canonical JSON with sorted keys. The host is not among them.
#[must_use]
pub fn digest_of(order: &WorkOrder) -> String {
    // A sorted map of the six members, so the bytes digested do not depend
    // on how `serde_json` happens to order an object's keys.
    let mut members: std::collections::BTreeMap<&str, serde_json::Value> = [
        ("adapter", serde_json::json!(order.adapter)),
        ("budgetSeconds", serde_json::json!(order.budget_seconds)),
        ("judges", serde_json::json!(order.judges)),
        ("mode", serde_json::json!(order.mode)),
        ("operator", serde_json::json!(order.operator)),
        (
            "questionExpirySeconds",
            serde_json::json!(order.question_expiry_seconds),
        ),
        ("review", serde_json::json!(order.review)),
    ]
    .into_iter()
    .collect();
    // Spec 097 section 5, 2026-12-05: only when it holds a pair, so every
    // order without metadata keeps the digest it had.
    if !order.session_metadata.is_empty() {
        members.insert(
            crate::work_order::SESSION_METADATA,
            serde_json::json!(order.session_metadata),
        );
    }
    // Spec 100 section 3.1: only when a policy is declared, so every order
    // without one keeps the digest it had.
    if let Some(policy) = &order.question_policy {
        members.insert("questionPolicy", serde_json::json!(policy));
    }
    // Spec 095 section 3.4: an absent limit is omitted, so an order that
    // sets neither keeps the digest it had.
    if let Some(tokens) = order.budget_tokens {
        members.insert(BUDGET_TOKENS, serde_json::json!(tokens));
    }
    if let Some(cost) = order.budget_cost_micro_usd {
        members.insert("budgetCostMicroUsd", serde_json::json!(cost));
    }
    if let Some(catalog) = &order.price_catalog {
        members.insert(PRICE_CATALOG, serde_json::json!(catalog));
    }
    // Spec 131 section 3.7: only a revise order carries the member.
    if let Some(revise) = &order.revise {
        members.insert("revise", serde_json::json!(revise));
    }
    if let Some(account) = &order.provider_account {
        members.insert("providerAccount", serde_json::json!(account));
    }
    let canonical = serde_json::to_vec(&members).unwrap_or_default();
    digest_bytes(&canonical)
}

fn validate_account(label: Option<&str>) -> Result<(), Refusal> {
    if let Some(label) = label
        && (label.is_empty()
            || label.len() > 32
            || label.starts_with('-')
            || !label
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'))
    {
        return Err(refuse("providerAccount", "invalid-account-label".into()));
    }
    Ok(())
}

fn bounded(member: &'static str, seconds: u64, max: u64) -> Result<u64, Refusal> {
    if seconds == 0 || seconds > max {
        return Err(refuse(
            member,
            format!("{seconds} seconds is outside 1 to {max}"),
        ));
    }
    Ok(seconds)
}

/// The judge count: what `--judges` gave, never below what the run already
/// asks for (spec 082 section 3.2: raised, never lowered).
fn judges(given: Option<u8>, recorded: u8) -> Result<u8, Refusal> {
    match given {
        Some(n) if n == 0 || n > MAX_JUDGES => Err(refuse(
            "judges",
            format!("{n} judges is outside 1 to {MAX_JUDGES}"),
        )),
        Some(n) => Ok(n.max(recorded)),
        None => Ok(recorded),
    }
}

/// The pairs, as `statecraft_trace::metadata::parse` would accept them.
fn session_metadata(given: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, Refusal> {
    if !statecraft_trace::metadata::is_valid(given) {
        return Err(refuse(
            SESSION_METADATA,
            "a key is not 1 to 64 characters of [a-z0-9_.-], a value is not 1 to 256 bytes \
             without a control character, or there are more than 16 pairs"
                .to_string(),
        ));
    }
    Ok(given.clone())
}

/// A work order's two limits and the catalog a cost limit is counted with.
struct Limits {
    tokens: Option<u64>,
    cost_micro_usd: Option<u64>,
    catalog: Option<String>,
}

/// The two limits as given, each inside its range (spec 095 section 3.4),
/// and the catalog a cost limit is counted with.
fn limits(choices: &Choices) -> Result<Limits, Refusal> {
    if let Some(n) = choices.budget_tokens
        && !(1..=MAX_BUDGET_TOKENS).contains(&n)
    {
        return Err(refuse(
            BUDGET_TOKENS,
            format!("{n} tokens is outside 1 to {MAX_BUDGET_TOKENS}"),
        ));
    }
    if let Some(micro) = choices.budget_cost_micro_usd
        && !(1..=MAX_BUDGET_COST_MICRO_USD).contains(&micro)
    {
        return Err(refuse(
            BUDGET_COST,
            format!("{} US dollars is outside 0.000001 to 10000", usd(micro)),
        ));
    }
    let catalog = choices
        .budget_cost_micro_usd
        .map(|_| crate::usage::identity().to_string());
    Ok(Limits {
        tokens: choices.budget_tokens,
        cost_micro_usd: choices.budget_cost_micro_usd,
        catalog,
    })
}

/// Micro-USD written as dollars with six places.
#[must_use]
pub fn usd(micro: u64) -> String {
    format!("{}.{:06}", micro / 1_000_000, micro % 1_000_000)
}

fn add_checks(
    review: &mut Vec<String>,
    checks: &[String],
    declared: &[String],
) -> Result<(), Refusal> {
    for check in checks {
        if !DEFINED_CHECKS.contains(&check.as_str()) && !declared.contains(check) {
            return Err(refuse(
                "review",
                format!(
                    "no approved spec defines the check `{check}` and the project declares no \
                     check of that name; the defined checks are: {}",
                    DEFINED_CHECKS.join(", ")
                ),
            ));
        }
        if !review.contains(check) {
            review.push(check.clone());
        }
    }
    Ok(())
}

/// The order for a run's first attempt: each choice, or its default.
///
/// `ratified` is the ratified adapter set, in its own order; with no
/// `--adapter` the order names its single member.
///
/// # Errors
///
/// [`Refusal`], naming the member: an adapter outside the ratified set, a
/// budget or expiry of zero or past its maximum, a check no approved spec
/// defines, a judge count outside 1 to [`MAX_JUDGES`], or an empty operator.
pub fn resolve(choices: &Choices, ratified: &[String], host: &str) -> Result<WorkOrder, Refusal> {
    let adapter = match &choices.adapter {
        Some(name) if ratified.contains(name) => name.clone(),
        Some(name) => {
            return Err(refuse(
                "adapter",
                format!(
                    "`{name}` is not a ratified adapter; the ratified set is: {}",
                    ratified.join(", ")
                ),
            ));
        }
        None => match ratified {
            [only] => only.clone(),
            _ => {
                return Err(refuse(
                    "adapter",
                    format!(
                        "the ratified set has {} adapters, so `--adapter` must name one",
                        ratified.len()
                    ),
                ));
            }
        },
    };
    let operator = choices
        .operator
        .clone()
        .unwrap_or_else(|| NOT_RECORDED.to_string());
    if operator.trim().is_empty() {
        return Err(refuse("operator", "an operator is a name".to_string()));
    }
    // Section 3.8: every run owes `acceptance`, so `--check` adds to it.
    let mut review = vec![ACCEPTANCE.to_string()];
    add_checks(&mut review, &choices.checks, &choices.declared)?;
    let limits = limits(choices)?;
    validate_account(choices.account.as_deref())?;
    let mut order = WorkOrder {
        provider_account: choices.account.clone(),
        adapter,
        mode: choices.mode.unwrap_or(Mode::Worktree),
        budget_seconds: bounded(
            "budgetSeconds",
            choices.budget_seconds.unwrap_or(DEFAULT_BUDGET_SECONDS),
            MAX_BUDGET_SECONDS,
        )?,
        question_expiry_seconds: bounded(
            "questionExpirySeconds",
            choices
                .question_expiry_seconds
                .unwrap_or(DEFAULT_QUESTION_EXPIRY_SECONDS),
            MAX_QUESTION_EXPIRY_SECONDS,
        )?,
        review,
        operator,
        judges: judges(choices.judges, DEFAULT_JUDGES)?,
        session_metadata: session_metadata(&choices.session_metadata)?,
        question_policy: None,
        budget_tokens: limits.tokens,
        budget_cost_micro_usd: limits.cost_micro_usd,
        price_catalog: limits.catalog,
        revise: choices.revise.clone(),
        host: host.to_string(),
        digest: String::new(),
    };
    order.digest = digest_of(&order);
    Ok(order)
}

/// Read an order back from an intent's `detail`. `None` where the intent
/// carries none, which is every intent written before spec 080.
pub fn from_detail(detail: &serde_json::Value) -> Option<Result<WorkOrder, String>> {
    detail
        .get(INTENT_KEY)
        .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
}

/// Every work order `run_id`'s attempt intents record, oldest first, each
/// with its attempt number. An intent whose order does not decode is an
/// error naming the attempt: an order is never guessed.
///
/// # Errors
///
/// The attempt and why its order does not read.
pub fn recorded(chain: &Chain, run_id: &str) -> Result<Vec<(u32, WorkOrder)>, String> {
    let mut out: Vec<(u32, WorkOrder)> = Vec::new();
    for entry in chain.entries() {
        if entry.kind != Kind::Intent
            || entry.subject != crate::session::INTENT_SUBJECT
            || entry.run_id != run_id
            || out.iter().any(|(n, _)| *n == entry.attempt)
        {
            continue;
        }
        match from_detail(&entry.detail) {
            None => {}
            Some(Ok(order)) => out.push((entry.attempt, order)),
            Some(Err(e)) => {
                return Err(format!(
                    "the work order of run {run_id} attempt {} does not read: {e}",
                    entry.attempt
                ));
            }
        }
    }
    Ok(out)
}

/// A run's review list: every name any of its attempts' orders records, in
/// first-seen order. Only ever added to (R-1).
#[must_use]
pub fn review_of(orders: &[(u32, WorkOrder)]) -> Vec<String> {
    let mut review: Vec<String> = Vec::new();
    for (_, order) in orders {
        for name in &order.review {
            if !review.contains(name) {
                review.push(name.clone());
            }
        }
    }
    review
}

fn unchanged<T: PartialEq + std::fmt::Debug>(
    member: &'static str,
    given: Option<&T>,
    recorded: &T,
) -> Result<(), Refusal> {
    match given {
        Some(given) if given != recorded => Err(refuse(
            member,
            format!(
                "the run was dispatched with {recorded:?} and a retry changes no member but \
                 `review`; {given:?} is a new run"
            ),
        )),
        _ => Ok(()),
    }
}

/// The order for the next attempt of `run_id`.
///
/// A run with no recorded order (its first attempt, or a run begun before
/// spec 080) gets [`resolve`]. A retry copies the order the run's first
/// recorded one states, with the run's review list and any check given
/// added to it, and the highest judge count any of its orders or
/// `--judges` asks for; a choice that names another adapter, mode, budget,
/// expiry or operator is refused, naming the member.
///
/// # Errors
///
/// [`Refusal`]; nothing is recorded. An order that does not read refuses
/// under the member `workOrder`.
pub fn for_attempt(
    chain: &Chain,
    run_id: &str,
    choices: &Choices,
    ratified: &[String],
    host: &str,
) -> Result<WorkOrder, Refusal> {
    let orders = recorded(chain, run_id).map_err(|e| refuse(INTENT_KEY, e))?;
    let Some((_, first)) = orders.first() else {
        return resolve(choices, ratified, host);
    };
    validate_account(choices.account.as_deref())?;
    unchanged(
        "providerAccount",
        choices.account.clone().map(Some).as_ref(),
        &first.provider_account,
    )?;
    unchanged("adapter", choices.adapter.as_ref(), &first.adapter)?;
    unchanged("mode", choices.mode.as_ref(), &first.mode)?;
    unchanged(
        "budgetSeconds",
        choices.budget_seconds.as_ref(),
        &first.budget_seconds,
    )?;
    unchanged(
        "questionExpirySeconds",
        choices.question_expiry_seconds.as_ref(),
        &first.question_expiry_seconds,
    )?;
    unchanged("operator", choices.operator.as_ref(), &first.operator)?;
    // Section 3.7: a retry copies the pairs as it copies the order.
    let given = (!choices.session_metadata.is_empty()).then_some(&choices.session_metadata);
    unchanged(SESSION_METADATA, given, &first.session_metadata)?;
    // Spec 095 section 3.4: a retry that states another limit is refused
    // naming it, as for the other members.
    unchanged(
        BUDGET_TOKENS,
        choices.budget_tokens.map(Some).as_ref(),
        &first.budget_tokens,
    )?;
    unchanged(
        BUDGET_COST,
        choices.budget_cost_micro_usd.map(Some).as_ref(),
        &first.budget_cost_micro_usd,
    )?;
    // Section 5, 2026-12-06: a cost limit is counted with the catalog the
    // run recorded, and a build that carries another cannot count it.
    if first.budget_cost_micro_usd.is_some()
        && first.price_catalog.as_deref() != Some(crate::usage::identity())
    {
        return Err(refuse(
            PRICE_CATALOG,
            format!(
                "the run's cost limit is counted with the price catalog {}, and this build \
                 carries {}; a retry would price the limit differently",
                first.price_catalog.as_deref().unwrap_or("none"),
                crate::usage::identity()
            ),
        ));
    }
    let mut order = first.clone();
    // Spec 131: whether this attempt revises a draft is this attempt's.
    order.revise = choices.revise.clone();
    order.review = review_of(&orders);
    add_checks(&mut order.review, &choices.checks, &choices.declared)?;
    let recorded = orders.iter().map(|(_, o)| o.judges).max();
    order.judges = judges(choices.judges, recorded.unwrap_or(DEFAULT_JUDGES))?;
    order.digest = digest_of(&order);
    Ok(order)
}

impl WorkOrder {
    /// The order with the digest of the question policy its attempt's desk
    /// consults (spec 100 section 3.1), its own digest recomputed. The
    /// policy is read at the attempt's base, so a retry names the policy it
    /// runs under and not its first attempt's.
    #[must_use]
    pub fn with_question_policy(mut self, digest: Option<String>) -> Self {
        self.question_policy = digest;
        self.digest = digest_of(&self);
        self
    }

    /// One line an operator reads.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "adapter {}, mode {}, budget {}s, question expiry {}s, review [{}], judges {}, \
             operator {}, host {}, digest {}",
            self.adapter,
            self.mode.word(),
            self.budget_seconds,
            self.question_expiry_seconds,
            self.review.join(", "),
            self.judges,
            self.operator,
            self.host,
            self.digest
        ) + &self.describe_metadata()
            + &self.describe_limits()
    }

    fn describe_limits(&self) -> String {
        let mut out = String::new();
        if let Some(tokens) = self.budget_tokens {
            out.push_str(&format!(", token limit {tokens}"));
        }
        if let Some(micro) = self.budget_cost_micro_usd {
            out.push_str(&format!(
                ", cost limit {} USD under catalog {}",
                usd(micro),
                self.price_catalog.as_deref().unwrap_or("none")
            ));
        }
        out
    }

    fn describe_metadata(&self) -> String {
        if self.session_metadata.is_empty() {
            return String::new();
        }
        let pairs: Vec<String> = self
            .session_metadata
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        format!(", session metadata [{}]", pairs.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_is_seconds_or_a_number_with_a_unit() {
        assert_eq!(parse_duration("900"), Ok(900));
        assert_eq!(parse_duration("45s"), Ok(45));
        assert_eq!(parse_duration("15m"), Ok(900));
        assert_eq!(parse_duration("2h"), Ok(7200));
        for bad in ["", "m", "1.5h", "-3", "10 m", "1d", "99999999999999999999h"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_digest_is_over_the_seven_members_in_sorted_key_order() {
        let order = resolve(&Choices::default(), &["claude-code".to_string()], "h").unwrap();
        let canonical = "{\"adapter\":\"claude-code\",\"budgetSeconds\":900,\"judges\":1,\
                         \"mode\":\"worktree\",\"operator\":\"not-recorded\",\"questionExpirySeconds\":1800,\
                         \"review\":[\"acceptance\"]}";
        assert_eq!(order.digest, digest_bytes(canonical.as_bytes()));
    }

    /// Spec 100 section 3.1: the work order records the question policy's
    /// digest, and an order without one keeps the digest it had.
    #[test]
    fn question_policy_digest_is_recorded_and_covered_only_when_present() {
        let order = resolve(&Choices::default(), &["claude-code".to_string()], "h").unwrap();
        let unchanged = order.clone().with_question_policy(None);
        assert_eq!(unchanged.digest, order.digest);
        let with = order.clone().with_question_policy(Some("p".repeat(64)));
        assert_ne!(with.digest, order.digest);
        assert_eq!(with.digest, digest_of(&with));
        let value = serde_json::to_value(&with).unwrap();
        assert_eq!(value["questionPolicy"], "p".repeat(64));
        assert!(
            serde_json::to_value(&order)
                .unwrap()
                .get("questionPolicy")
                .is_none()
        );
        let read: WorkOrder = serde_json::from_value(value).unwrap();
        assert_eq!(read, with);
    }

    #[test]
    fn the_digest_covers_the_six_members_and_not_the_host() {
        let ratified = ["claude-code".to_string()];
        let a = resolve(&Choices::default(), &ratified, "one").unwrap();
        let b = resolve(&Choices::default(), &ratified, "two").unwrap();
        assert_eq!(a.digest, b.digest);
        let c = resolve(
            &Choices {
                budget_seconds: Some(901),
                ..Choices::default()
            },
            &ratified,
            "one",
        )
        .unwrap();
        assert_ne!(a.digest, c.digest);
    }
}
