//! Cost and outcome per landed change (spec 164): a read-only fold of the
//! run record into cost per landed change, acceptance rate, rework rate and
//! the tokens spent on runs that never landed.
//!
//! Two steps, both pure. [`facts`] reads one chain into what each run and
//! attempt recorded: the outcome's `usage`, `specId` and `providerSession`
//! (specs 095 and 082), the intent's rework member (spec 082 section 3.8)
//! and `providerAccount` (spec 168), the review fold's acceptance, decision,
//! delivery and outer-result records (specs 082 and 087), and the loop
//! records that name each iteration's run (spec 083). [`report`] groups those
//! facts and computes the measures of section 3.2.
//!
//! Nothing here writes, and nothing estimates: a value the records do not
//! hold is counted under its own word in `notRecorded` (R-2). A cost is only
//! ever the one recorded with an attempt's usage, named by the catalog that
//! priced it, and costs under two catalogs are never added (section 3.2).

use crate::record::{Chain, Kind};
use crate::review::{self, Effect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use statecraft_review::decision::Value as Decided;
use std::collections::{BTreeMap, BTreeSet};

/// The word for a value no record holds.
pub const NOT_RECORDED: &str = "not-recorded";

/// The intent member spec 168 records the placed provider account under.
pub const ACCOUNT_KEY: &str = "providerAccount";

/// How a run stands (section 3.2, items 1 and 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    /// Its latest pull-request end is `merged`, as `land record` read it.
    Landed,
    /// Its latest pull-request end is `closed`.
    Closed,
    /// Decided `land` or delivered, and no end read yet.
    Open,
    /// An attempt's decision in force is `hold`, and nothing later went
    /// forward.
    Held,
    /// Its latest attempt is accepted and has no decision in force.
    Undecided,
    /// Its latest attempt has no acceptance reading `accepted`.
    NotAccepted,
}

impl Standing {
    /// The word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Standing::Landed => "landed",
            Standing::Closed => "closed",
            Standing::Open => "open",
            Standing::Held => "held",
            Standing::Undecided => "undecided",
            Standing::NotAccepted => "not-accepted",
        }
    }
}

/// A provider account's credential type (section 3.3), as spec 168 records
/// it on an attempt's intent. Never derived from a token or a backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CredentialType {
    /// A metered API key: its line is priced cost.
    ApiKey,
    /// A subscription sign-in: its line is utilisation, never a cost.
    Subscription,
    /// No record states it.
    NotRecorded,
}

/// The account an attempt was charged to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// The operator's label, or `not-recorded`.
    pub label: String,
    /// Its credential type.
    pub credential_type: CredentialType,
}

impl Account {
    fn not_recorded() -> Self {
        Self {
            label: NOT_RECORDED.to_string(),
            credential_type: CredentialType::NotRecorded,
        }
    }

    fn read(intent: Option<&Value>) -> Self {
        let Some(account) = intent.filter(|v| v.is_object()) else {
            return Self::not_recorded();
        };
        let credential_type = match account.get("credentialType").and_then(Value::as_str) {
            Some("api-key") => CredentialType::ApiKey,
            Some("subscription") => CredentialType::Subscription,
            _ => CredentialType::NotRecorded,
        };
        Self {
            label: account
                .get("label")
                .and_then(Value::as_str)
                .filter(|l| !l.is_empty())
                .unwrap_or(NOT_RECORDED)
                .to_string(),
            credential_type,
        }
    }
}

/// An attempt's usage as recorded, read leniently: spec 168 adds members to
/// it, and a subscription's records no `cost`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedUsage {
    /// The usage dialect.
    pub dialect: String,
    /// Tokens per model.
    #[serde(default)]
    pub models: BTreeMap<String, crate::usage::ModelTotals>,
    /// Requests whose usage was cut short.
    #[serde(default)]
    pub incomplete_requests: u64,
    /// Requests whose usage could not be read.
    #[serde(default)]
    pub unreadable_requests: u64,
    /// The cost spec 095 derived, where one was recorded.
    #[serde(default)]
    pub cost: Option<RecordedCost>,
}

/// The `cost` member of a recorded usage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedCost {
    /// `<version>:<digest>`.
    pub catalog: String,
    /// The cost in micro-USD.
    pub micro_usd: u64,
}

/// What an attempt's record says of its usage (section 3.5, gap 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageState {
    /// The gateway's observation.
    Gateway(RecordedUsage),
    /// `unknown` on a witnessed attempt.
    UnknownWitnessed,
    /// `unknown` on an attempt no gateway carried (a Codex attempt).
    Unknown,
    /// The outcome has no `usage` member: it predates spec 095, or the
    /// member does not read.
    Absent,
    /// No outcome: reconciliation resolved the attempt.
    Reconciled,
    /// No outcome and no reconciliation: live, or never concluded.
    NoOutcome,
}

impl UsageState {
    /// The word a non-gateway state is counted under.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            UsageState::Gateway(_) => "gateway",
            UsageState::UnknownWitnessed => "usage-unknown-witnessed",
            UsageState::Unknown => "usage-unknown",
            UsageState::Absent => "usage-not-recorded",
            UsageState::Reconciled => "usage-reconciled",
            UsageState::NoOutcome => "no-outcome",
        }
    }

    fn gateway(&self) -> Option<&RecordedUsage> {
        match self {
            UsageState::Gateway(u) => Some(u),
            _ => None,
        }
    }
}

/// What one attempt recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptFacts {
    /// Its number.
    pub number: u32,
    /// The outcome's `specId`, or `not-recorded`.
    pub spec: String,
    /// `providerSession.adapter`, or `not-recorded`.
    pub adapter: String,
    /// The catalog provider of the usage's dialect, or `not-recorded`.
    pub provider: String,
    /// The account its intent names.
    pub account: Account,
    /// Its usage.
    pub usage: UsageState,
    /// Whether it has an outcome.
    pub concluded: bool,
    /// Its acceptance in force: `Some(true)` reads `accepted`, `None` is no
    /// acceptance record.
    pub accepted: Option<bool>,
    /// Redeliveries of this attempt (spec 087 section 3.5).
    pub redeliveries: u64,
    /// Its `delivery-result` words (spec 087 section 3.2).
    pub delivery_results: Vec<String>,
    /// Each verdict's provider-claimed cost in micro-USD, `None` where the
    /// verdict claims none (section 3.5, gap 2).
    pub claimed: Vec<Option<u64>>,
}

/// What one run recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFacts {
    /// The run id.
    pub id: String,
    /// Its first record's timestamp.
    pub first_at: String,
    /// How it stands.
    pub standing: Standing,
    /// Whether any attempt's intent carries `rework`.
    pub reworked: bool,
    /// The loop invocation that named it, or `None`.
    pub invocation: Option<String>,
    /// Its attempts.
    pub attempts: Vec<AttemptFacts>,
}

/// A chain's facts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChainFacts {
    /// Every run with at least one attempt, oldest first.
    pub runs: Vec<RunFacts>,
    /// Loop records in the chain, whose own cost is not recorded (gap 3).
    pub loops: u64,
}

/// The bounds on a run's first record's date, `YYYY-MM-DD`, both inclusive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    /// The earliest date.
    pub since: Option<String>,
    /// The latest date.
    pub until: Option<String>,
}

impl Window {
    /// Whether a run first recorded at `at` falls inside.
    #[must_use]
    pub fn holds(&self, at: &str) -> bool {
        let day = at.get(..10).unwrap_or(at);
        self.since.as_deref().is_none_or(|s| day >= s)
            && self.until.as_deref().is_none_or(|u| day <= u)
    }
}

/// Whether `word` is a date `YYYY-MM-DD`.
#[must_use]
pub fn is_date(word: &str) -> bool {
    let b = word.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn standing(fold: &review::Fold, last: u32) -> Standing {
    let end = fold
        .deliveries
        .iter()
        .rfind(|d| d.detail.effect == Effect::End)
        .map(|d| d.detail.state.as_str());
    match end {
        Some("merged") => return Standing::Landed,
        Some("closed") => return Standing::Closed,
        _ => {}
    }
    if fold.delivered().is_some()
        || fold
            .decision(last)
            .is_some_and(|d| d.detail.value == Decided::Land)
    {
        return Standing::Open;
    }
    let attempts: BTreeSet<u32> = fold.decisions.iter().map(|d| d.attempt).collect();
    if attempts.into_iter().any(|n| {
        fold.decision(n)
            .is_some_and(|d| d.detail.value == Decided::Hold)
    }) {
        return Standing::Held;
    }
    if fold.acceptance(last).is_some_and(|a| a.detail.accepted()) {
        Standing::Undecided
    } else {
        Standing::NotAccepted
    }
}

fn usage_of(outcome: &Value) -> UsageState {
    match outcome.get("usage") {
        None | Some(Value::Null) => UsageState::Absent,
        Some(Value::String(word)) if word == crate::usage::UNKNOWN => {
            let posture = outcome.get("witnessPosture").and_then(Value::as_str);
            match posture {
                None | Some("witness-not-requested" | "not-recorded") => UsageState::Unknown,
                Some(_) => UsageState::UnknownWitnessed,
            }
        }
        Some(usage) => serde_json::from_value::<RecordedUsage>(usage.clone())
            .map_or(UsageState::Absent, UsageState::Gateway),
    }
}

fn word_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut v = value;
    for key in path {
        v = v.get(key)?;
    }
    v.as_str().filter(|s| !s.is_empty())
}

/// Read one chain into the facts of every run inside `window`.
#[must_use]
pub fn facts(chain: &Chain, window: &Window) -> ChainFacts {
    let mut first_at: BTreeMap<String, String> = BTreeMap::new();
    let mut outcomes: BTreeMap<(String, u32), Value> = BTreeMap::new();
    let mut intents: BTreeMap<(String, u32), Value> = BTreeMap::new();
    for (position, entry) in chain.positioned_entries() {
        first_at
            .entry(entry.run_id.clone())
            .or_insert_with(|| chain.records()[position].timestamp.clone());
        let key = (entry.run_id.clone(), entry.attempt);
        match entry.kind {
            Kind::Outcome if entry.subject == crate::session::OUTCOME_SUBJECT => {
                outcomes.entry(key).or_insert(entry.detail);
            }
            Kind::Intent if entry.subject == crate::session::INTENT_SUBJECT => {
                intents.entry(key).or_insert(entry.detail);
            }
            _ => {}
        }
    }
    let loops = crate::loop_record::fold(chain);
    let mut invocation: BTreeMap<String, String> = BTreeMap::new();
    for step in &loops.steps {
        invocation
            .entry(step.intent.run.clone())
            .or_insert_with(|| step.intent.invocation.clone());
    }
    for (_, record) in &loops.loops {
        invocation
            .entry(record.run.clone())
            .or_insert_with(|| record.invocation.clone());
    }

    let mut out = ChainFacts {
        runs: Vec::new(),
        loops: loops.loops.len() as u64,
    };
    for run in crate::session::runs(chain) {
        let Some(last) = run.attempts.last().map(|a| a.number) else {
            continue;
        };
        let at = first_at.get(&run.id).cloned().unwrap_or_default();
        if !window.holds(&at) {
            continue;
        }
        let fold = review::fold(chain, &run.id);
        let mut reworked = false;
        let mut attempts = Vec::new();
        for attempt in &run.attempts {
            let n = attempt.number;
            let key = (run.id.clone(), n);
            let intent = intents.get(&key);
            reworked |= intent
                .and_then(|i| i.get(crate::rework::INTENT_KEY))
                .is_some_and(|r| !r.is_null());
            let outcome = outcomes.get(&key).filter(|o| o.is_object());
            let usage = match outcome {
                Some(o) => usage_of(o),
                None if attempt.reconciliation.is_some() => UsageState::Reconciled,
                None => UsageState::NoOutcome,
            };
            let provider = usage
                .gateway()
                .and_then(|u| crate::usage::provider_of(&u.dialect))
                .unwrap_or(NOT_RECORDED)
                .to_string();
            let field = |path: &[&str]| {
                outcome
                    .and_then(|o| word_at(o, path))
                    .unwrap_or(NOT_RECORDED)
                    .to_string()
            };
            attempts.push(AttemptFacts {
                number: n,
                spec: field(&["specId"]),
                adapter: field(&["providerSession", "adapter"]),
                provider,
                account: Account::read(intent.and_then(|i| i.get(ACCOUNT_KEY))),
                usage,
                concluded: outcome.is_some(),
                accepted: fold.acceptance(n).map(|a| a.detail.accepted()),
                redeliveries: fold
                    .deliveries
                    .iter()
                    .filter(|d| {
                        d.attempt == n
                            && d.detail.effect == Effect::PullRequest
                            && d.detail.state == "done"
                            && d.detail
                                .facts
                                .get("redelivery")
                                .is_some_and(|r| !r.is_null())
                    })
                    .count() as u64,
                delivery_results: fold
                    .results
                    .iter()
                    .filter(|r| r.attempt == n)
                    .map(|r| r.detail.result.clone())
                    .collect(),
                claimed: fold
                    .verdicts
                    .iter()
                    .filter(|v| v.attempt == n)
                    .map(|v| {
                        v.detail
                            .cost
                            .as_ref()
                            .and_then(|c| c.get("usd"))
                            .and_then(Value::as_f64)
                            .filter(|usd| usd.is_finite() && *usd >= 0.0)
                            .map(|usd| (usd * 1_000_000.0).round() as u64)
                    })
                    .collect(),
            });
        }
        out.runs.push(RunFacts {
            standing: standing(&fold, last),
            invocation: invocation.get(&run.id).cloned(),
            id: run.id,
            first_at: at,
            reworked,
            attempts,
        });
    }
    out
}

/// Tokens per class, summed over gateway usage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    /// Uncached input.
    pub input: u64,
    /// Output.
    pub output: u64,
    /// Cache creation.
    pub cache_creation: u64,
    /// Cache read.
    pub cache_read: u64,
    /// Every class.
    pub total: u64,
    /// The attempts summed.
    pub attempts: u64,
    /// A summed usage had incomplete or unreadable requests: a lower bound.
    pub lower_bound: bool,
}

impl Tokens {
    fn add(&mut self, usage: &RecordedUsage) {
        for m in usage.models.values() {
            self.input += m.input_tokens.unwrap_or(0);
            self.output += m.output_tokens.unwrap_or(0);
            self.cache_creation += m.cache_creation_input_tokens.unwrap_or(0);
            self.cache_read += m.cache_read_input_tokens.unwrap_or(0);
            self.total += m.tokens();
        }
        self.attempts += 1;
        self.lower_bound |= usage.incomplete_requests > 0 || usage.unreadable_requests > 0;
    }
}

/// Cost per landed change under one catalog (section 3.2 item 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCost {
    /// `<version>:<digest>`, as the records name it.
    pub catalog: String,
    /// The metered attempts' summed cost, in micro-USD.
    pub micro_usd: u64,
    /// The landed runs it covers.
    pub landed_runs: u64,
    /// `microUsd / landedRuns`, rounded up.
    pub per_landed_change_micro_usd: u64,
    /// A summed usage was incomplete: a lower bound.
    pub lower_bound: bool,
}

/// Section 3.2 item 2, over every catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandedCost {
    /// Landed runs.
    pub landed_runs: u64,
    /// One entry per catalog identity seen; never summed across.
    pub by_catalog: Vec<CatalogCost>,
    /// The metered accounts it covers.
    pub accounts: Vec<String>,
    /// Attempts of landed runs it leaves out, by why.
    #[serde(serialize_with = "counts_as_rows")]
    pub attempts_left_out: BTreeMap<String, u64>,
    /// Tokens of every attempt of the landed runs, per class.
    pub tokens: Tokens,
}

/// Section 3.2 item 3.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceRate {
    /// Attempts whose acceptance in force reads `accepted`.
    pub accepted: u64,
    /// Attempts with any acceptance record.
    pub judged: u64,
    /// `accepted / judged`, absent when nothing was judged.
    pub rate: Option<f64>,
    /// Attempts with an outcome and no acceptance record, in neither term.
    pub not_accepted_yet: u64,
}

/// Section 3.2 item 4.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReworkRate {
    /// Landed or held runs with at least one rework attempt.
    pub reworked: u64,
    /// Landed or held runs.
    pub landed_or_held: u64,
    /// `reworked / landedOrHeld`, absent when there are none.
    pub rate: Option<f64>,
    /// Redeliveries, summed.
    pub redeliveries: u64,
    /// Runs with at least one redelivery.
    pub runs_redelivered: u64,
    /// `delivery-result` records, by word.
    #[serde(serialize_with = "counts_as_rows")]
    pub delivery_results: BTreeMap<String, u64>,
}

/// Judges' provider-claimed cost, never added to a gateway total (gap 2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Claimed {
    /// Verdict records.
    pub verdicts: u64,
    /// Their claimed cost, in micro-USD.
    pub micro_usd: u64,
    /// Verdicts claiming none.
    pub without_cost: u64,
}

/// Every measure over one set of attempts.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measures {
    /// Runs.
    pub runs: u64,
    /// Attempts.
    pub attempts: u64,
    /// Runs by standing.
    #[serde(serialize_with = "counts_as_rows")]
    pub standings: BTreeMap<String, u64>,
    /// Cost per landed change.
    pub cost_per_landed_change: LandedCost,
    /// The acceptance rate.
    pub acceptance: AcceptanceRate,
    /// The rework rate.
    pub rework: ReworkRate,
    /// Tokens on attempts of runs that never landed, by how the run stands.
    #[serde(serialize_with = "tokens_as_rows")]
    pub never_landed: BTreeMap<String, Tokens>,
    /// Values the records do not hold, counted by word (R-2).
    #[serde(serialize_with = "counts_as_rows")]
    pub not_recorded: BTreeMap<String, u64>,
    /// Judges' provider-claimed cost.
    pub provider_claimed: Claimed,
}

/// One attempt, with its run and the repository it was read from.
pub type Item<'a> = (&'a str, &'a RunFacts, &'a AttemptFacts);

fn count(map: &mut BTreeMap<String, u64>, word: &str) {
    *map.entry(word.to_string()).or_insert(0) += 1;
}

fn ratio(of: u64, over: u64) -> Option<f64> {
    (over > 0).then(|| ((of as f64 / over as f64) * 10_000.0).round() / 10_000.0)
}

/// One catalog's running sum: micro-USD, the landed runs it covers, and
/// whether any summed usage was incomplete.
type Summed<'a> = (u64, BTreeSet<(&'a str, &'a str)>, bool);

/// Compute every measure over `attempts`, each paired with its run.
#[must_use]
pub fn measure(attempts: &[Item<'_>]) -> Measures {
    let mut m = Measures::default();
    let mut runs: BTreeMap<(&str, &str), &RunFacts> = BTreeMap::new();
    let mut by_catalog: BTreeMap<String, Summed<'_>> = BTreeMap::new();
    let mut accounts: BTreeSet<String> = BTreeSet::new();
    let mut redelivered: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (repository, run, a) in attempts {
        let key = (*repository, run.id.as_str());
        runs.insert(key, run);
        m.attempts += 1;
        let landed = run.standing == Standing::Landed;
        let usage = a.usage.gateway();

        // R-2: every value the records do not hold, under its own word.
        if usage.is_none() {
            count(&mut m.not_recorded, a.usage.word());
        }
        if a.account.credential_type == CredentialType::NotRecorded {
            count(&mut m.not_recorded, "credential-type-not-recorded");
        }
        for (value, word) in [
            (&a.spec, "spec-not-recorded"),
            (&a.adapter, "adapter-not-recorded"),
            (&a.provider, "provider-not-recorded"),
        ] {
            if value == NOT_RECORDED {
                count(&mut m.not_recorded, word);
            }
        }
        for claim in &a.claimed {
            m.provider_claimed.verdicts += 1;
            match claim {
                Some(micro) => m.provider_claimed.micro_usd += micro,
                None => m.provider_claimed.without_cost += 1,
            }
            // Gap 2: no judge session's gateway usage is recorded.
            count(&mut m.not_recorded, "judge-usage-not-recorded");
        }
        for word in &a.delivery_results {
            count(&mut m.rework.delivery_results, word);
            // Gap 6: the hosted review's own tokens.
            count(&mut m.not_recorded, "outer-review-usage-not-recorded");
        }
        m.rework.redeliveries += a.redeliveries;
        if a.redeliveries > 0 {
            redelivered.insert(key);
        }

        // Item 3.
        match a.accepted {
            Some(accepted) => {
                m.acceptance.judged += 1;
                m.acceptance.accepted += u64::from(accepted);
            }
            None if a.concluded => m.acceptance.not_accepted_yet += 1,
            None => {}
        }

        if landed {
            // Item 2: tokens of every attempt, cost of the metered ones.
            let landed_cost = &mut m.cost_per_landed_change;
            if let Some(u) = usage {
                landed_cost.tokens.add(u);
            }
            let left_out = match (a.account.credential_type, usage) {
                (CredentialType::ApiKey, Some(u)) => match &u.cost {
                    Some(cost) => {
                        let entry = by_catalog
                            .entry(cost.catalog.clone())
                            .or_insert_with(|| (0, BTreeSet::new(), false));
                        entry.0 += cost.micro_usd;
                        entry.1.insert(key);
                        entry.2 |= u.incomplete_requests > 0 || u.unreadable_requests > 0;
                        accounts.insert(a.account.label.clone());
                        None
                    }
                    None => Some("cost-not-recorded"),
                },
                (CredentialType::ApiKey, None) => Some(a.usage.word()),
                (CredentialType::Subscription, _) => Some("subscription"),
                (CredentialType::NotRecorded, _) => Some("credential-type-not-recorded"),
            };
            if let Some(word) = left_out {
                count(&mut landed_cost.attempts_left_out, word);
            }
        } else if let Some(u) = usage {
            // Item 5.
            m.never_landed
                .entry(run.standing.word().to_string())
                .or_default()
                .add(u);
        }
    }

    m.runs = runs.len() as u64;
    for run in runs.values() {
        count(&mut m.standings, run.standing.word());
        if matches!(run.standing, Standing::Landed | Standing::Held) {
            m.rework.landed_or_held += 1;
            m.rework.reworked += u64::from(run.reworked);
        }
        if run.standing == Standing::Landed {
            m.cost_per_landed_change.landed_runs += 1;
        }
        // Gap 5: a delivered run whose end `land record` has not read.
        if run.standing == Standing::Open {
            count(&mut m.not_recorded, "end-not-read");
        }
    }
    m.rework.runs_redelivered = redelivered.len() as u64;
    m.rework.rate = ratio(m.rework.reworked, m.rework.landed_or_held);
    m.acceptance.rate = ratio(m.acceptance.accepted, m.acceptance.judged);
    m.cost_per_landed_change.accounts = accounts.into_iter().collect();
    m.cost_per_landed_change.by_catalog = by_catalog
        .into_iter()
        .map(|(catalog, (micro_usd, runs, lower_bound))| CatalogCost {
            catalog,
            micro_usd,
            landed_runs: runs.len() as u64,
            per_landed_change_micro_usd: micro_usd.div_ceil(runs.len().max(1) as u64),
            lower_bound,
        })
        .collect();
    m
}

/// One group's dimensions (section 3.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dimensions {
    /// The repository, as the register names it.
    pub repository: String,
    /// The spec.
    pub spec: String,
    /// The adapter.
    pub adapter: String,
    /// The catalog provider.
    pub provider: String,
    /// The provider account's label.
    pub account: String,
    /// Its credential type.
    pub credential_type: CredentialType,
    /// The loop invocation, with `--loop`: `none` for a run no loop named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<String>,
}

/// One group and its measures.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// Its dimensions.
    #[serde(flatten)]
    pub dimensions: Dimensions,
    /// Its measures.
    pub measures: Measures,
}

/// One repository's measures.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryLine {
    /// The repository, as the register names it.
    pub repository: String,
    /// Its measures.
    pub measures: Measures,
}

/// One account's line (section 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLine {
    /// Its label.
    pub account: String,
    /// Its credential type.
    pub credential_type: CredentialType,
    /// Its attempts.
    pub attempts: u64,
    /// Tokens per class over its gateway usage.
    pub tokens: Tokens,
    /// An `api-key` account's priced cost, per catalog. Absent otherwise: a
    /// subscription has no per-token price, and an attempt of no recorded
    /// type shows tokens only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(serialize_with = "costs_as_rows")]
    pub cost: Option<BTreeMap<String, u64>>,
    /// A subscription's headroom: `not-recorded` while no record states its
    /// window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom: Option<String>,
}

/// The whole report over every chain read.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Every measure over every attempt.
    pub total: Measures,
    /// Per repository.
    pub repositories: Vec<RepositoryLine>,
    /// Per repository, spec, adapter, provider and account (and loop).
    pub groups: Vec<Group>,
    /// Per account.
    pub accounts: Vec<AccountLine>,
    /// Every catalog identity a summed cost was recorded under.
    pub catalogs: Vec<String>,
    /// Loop records, whose own cost no record holds (gap 3): a loop's cost
    /// is its runs' attempts.
    pub loops_cost_not_recorded: u64,
}

/// Fold every chain's facts, each named by its repository.
#[must_use]
pub fn report(chains: &[(String, ChainFacts)], by_loop: bool) -> Report {
    let all: Vec<Item<'_>> = chains
        .iter()
        .flat_map(|(repository, facts)| {
            facts.runs.iter().flat_map(move |run| {
                run.attempts
                    .iter()
                    .map(move |a| (repository.as_str(), run, a))
            })
        })
        .collect();

    let mut groups: BTreeMap<Dimensions, Vec<Item<'_>>> = BTreeMap::new();
    let mut repositories: BTreeMap<&str, Vec<Item<'_>>> = BTreeMap::new();
    let mut accounts: BTreeMap<(String, CredentialType), AccountLine> = BTreeMap::new();
    let mut catalogs: BTreeSet<String> = BTreeSet::new();
    for item in &all {
        let (repository, run, a) = *item;
        let dimensions = Dimensions {
            repository: repository.to_string(),
            spec: a.spec.clone(),
            adapter: a.adapter.clone(),
            provider: a.provider.clone(),
            account: a.account.label.clone(),
            credential_type: a.account.credential_type,
            r#loop: by_loop.then(|| run.invocation.clone().unwrap_or_else(|| "none".into())),
        };
        groups.entry(dimensions).or_default().push(*item);
        repositories.entry(repository).or_default().push(*item);

        let line = accounts
            .entry((a.account.label.clone(), a.account.credential_type))
            .or_insert_with(|| AccountLine {
                account: a.account.label.clone(),
                credential_type: a.account.credential_type,
                attempts: 0,
                tokens: Tokens::default(),
                cost: (a.account.credential_type == CredentialType::ApiKey).then(BTreeMap::new),
                headroom: (a.account.credential_type == CredentialType::Subscription)
                    .then(|| NOT_RECORDED.to_string()),
            });
        line.attempts += 1;
        if let Some(u) = a.usage.gateway() {
            line.tokens.add(u);
            if let (Some(cost), Some(by)) = (&u.cost, line.cost.as_mut()) {
                *by.entry(cost.catalog.clone()).or_insert(0) += cost.micro_usd;
            }
            if a.account.credential_type == CredentialType::ApiKey
                && let Some(cost) = &u.cost
            {
                catalogs.insert(cost.catalog.clone());
            }
        }
    }

    let group = |(dimensions, items): (Dimensions, Vec<Item<'_>>)| Group {
        dimensions,
        measures: measure(&items),
    };
    Report {
        total: measure(&all),
        repositories: repositories
            .into_iter()
            .map(|(repository, items)| RepositoryLine {
                repository: repository.to_string(),
                measures: measure(&items),
            })
            .collect(),
        groups: groups.into_iter().map(group).collect(),
        accounts: accounts.into_values().collect(),
        catalogs: catalogs.into_iter().collect(),
        loops_cost_not_recorded: chains.iter().map(|(_, f)| f.loops).sum(),
    }
}

// Recorded words and catalog identities are data, not JSON member names.
// Keep maps for the fold and serialize rows at the report boundary.
fn counts_as_rows<S: serde::Serializer>(
    counts: &BTreeMap<String, u64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Row<'a> {
        word: &'a str,
        count: u64,
    }
    serializer.collect_seq(counts.iter().map(|(word, count)| Row {
        word,
        count: *count,
    }))
}

fn tokens_as_rows<S: serde::Serializer>(
    tokens: &BTreeMap<String, Tokens>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Row<'a> {
        standing: &'a str,
        tokens: &'a Tokens,
    }
    serializer.collect_seq(
        tokens
            .iter()
            .map(|(standing, tokens)| Row { standing, tokens }),
    )
}

fn costs_as_rows<S: serde::Serializer>(
    costs: &Option<BTreeMap<String, u64>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Row<'a> {
        catalog: &'a str,
        micro_usd: u64,
    }
    match costs {
        Some(costs) => serializer.collect_seq(costs.iter().map(|(catalog, micro_usd)| Row {
            catalog,
            micro_usd: *micro_usd,
        })),
        None => serializer.serialize_none(),
    }
}
