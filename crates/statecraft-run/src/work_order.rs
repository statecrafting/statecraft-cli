//! The work order a run is dispatched under (spec 080 section 3.1).
//!
//! `run` accepts six choices and records them, with their defaults when not
//! given, as `detail.workOrder` in the attempt's intent, beside
//! `detail.contract` and under the same rule: written once, before any
//! effect, and never rewritten (R-1). The order also names the host and
//! carries one digest over the six members.
//!
//! A retry is a new attempt under the run's order: [`for_attempt`] copies the
//! order the run's first intent recorded, adds to its review list, and
//! refuses a choice that would change any other member. Nothing here reads
//! anything but the chain it is handed.

use crate::record::{Chain, Kind};
use serde::{Deserialize, Serialize};
use statecraft_environment::digest::digest_bytes;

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
/// Every check name an approved spec defines.
pub const DEFINED_CHECKS: [&str; 1] = [ACCEPTANCE];
/// The operator when `--operator` is not given: the record asserts nobody.
pub const NOT_RECORDED: &str = "not-recorded";
/// The closed reason of every refusal this module decides.
pub const REFUSED: &str = "work-order-refused";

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

/// The work order, as an intent records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkOrder {
    /// The ratified adapter the attempt runs.
    pub adapter: String,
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
    /// The host's name as the product home reports it.
    pub host: String,
    /// One digest over the six members above `host`.
    pub digest: String,
}

/// What `run` was told; each absent choice takes its default, or on a retry
/// the run's recorded value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// `--adapter <name>`.
    pub adapter: Option<String>,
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

/// The digest over the six members of section 3.1's table, as canonical
/// JSON with sorted keys. The host is not among them.
#[must_use]
pub fn digest_of(order: &WorkOrder) -> String {
    // A sorted map of the six members, so the bytes digested do not depend
    // on how `serde_json` happens to order an object's keys.
    let members: std::collections::BTreeMap<&str, serde_json::Value> = [
        ("adapter", serde_json::json!(order.adapter)),
        ("budgetSeconds", serde_json::json!(order.budget_seconds)),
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
    let canonical = serde_json::to_vec(&members).unwrap_or_default();
    digest_bytes(&canonical)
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

fn add_checks(review: &mut Vec<String>, checks: &[String]) -> Result<(), Refusal> {
    for check in checks {
        if !DEFINED_CHECKS.contains(&check.as_str()) {
            return Err(refuse(
                "review",
                format!(
                    "no approved spec defines the check `{check}`; the defined checks are: {}",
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
/// defines, or an empty operator.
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
    add_checks(&mut review, &choices.checks)?;
    let mut order = WorkOrder {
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
/// added to it; a choice that names another adapter, mode, budget, expiry
/// or operator is refused, naming the member.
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
    let mut order = first.clone();
    order.review = review_of(&orders);
    add_checks(&mut order.review, &choices.checks)?;
    order.digest = digest_of(&order);
    Ok(order)
}

impl WorkOrder {
    /// One line an operator reads.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "adapter {}, mode {}, budget {}s, question expiry {}s, review [{}], operator {}, \
             host {}, digest {}",
            self.adapter,
            self.mode.word(),
            self.budget_seconds,
            self.question_expiry_seconds,
            self.review.join(", "),
            self.operator,
            self.host,
            self.digest
        )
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
    fn the_digest_is_over_the_six_members_in_sorted_key_order() {
        let order = resolve(&Choices::default(), &["claude-code".to_string()], "h").unwrap();
        let canonical = "{\"adapter\":\"claude-code\",\"budgetSeconds\":900,\"mode\":\"worktree\",\
                         \"operator\":\"not-recorded\",\"questionExpirySeconds\":1800,\
                         \"review\":[\"acceptance\"]}";
        assert_eq!(order.digest, digest_bytes(canonical.as_bytes()));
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
