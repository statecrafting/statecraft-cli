//! The decision policy (spec 082 section 3.7).
//!
//! The committed project layer supplies values: who decides, which checks are
//! required, how many readings, how independent, and what severity holds. The
//! rule those values feed is fixed here and no member changes it: a policy
//! lands only on the full condition, and in every other case its decision is
//! `hold`, naming each unmet condition.

use crate::check::{self, Declared};
use crate::decision::{Disposed, Disposition};
use crate::verdict::{Finding, Independence, Severity, Word};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The layer name recorded for a value the committed declaration supplied.
pub const PROJECT_LAYER: &str = "project";
/// What is recorded for a value no layer supplied.
pub const DEFAULTED: &str = "defaulted";
/// The attempt bound no flag and no policy value raises.
pub const ATTEMPT_BOUND: u8 = 3;

/// Who decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// A named operator, and nobody else. Also what an absent member means.
    Operator,
    /// The rule of section 3.7 over the records.
    Policy,
}

/// A value and the layer that supplied it, or that it was defaulted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supplied<T> {
    /// The value.
    pub value: T,
    /// [`PROJECT_LAYER`] or [`DEFAULTED`].
    pub layer: String,
}

/// The policy as read at the run's base revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// Who decides.
    pub mode: Supplied<Mode>,
    /// The judge checks a policy decision requires.
    pub requires: Supplied<Vec<String>>,
    /// Counting `no-findings` verdicts needed per required check.
    pub judges: Supplied<u8>,
    /// The least independence a counting verdict has.
    pub independence: Supplied<Independence>,
    /// The lowest severity that holds.
    pub blocking: Supplied<Severity>,
    /// How many attempts a run may have.
    pub max_attempts: Supplied<u8>,
    /// Who holds a delivered candidate the outer gate failed (spec 087
    /// section 3.1). A record written before the member existed reads as
    /// `operator`, defaulted.
    #[serde(default = "operator_defaulted")]
    pub redelivery: Supplied<Mode>,
    /// A digest of the `review` member as committed.
    pub digest: String,
}

fn operator_defaulted() -> Supplied<Mode> {
    supplied(None, Mode::Operator)
}

fn supplied<T>(value: Option<T>, default: T) -> Supplied<T> {
    match value {
        Some(value) => Supplied {
            value,
            layer: PROJECT_LAYER.to_string(),
        },
        None => Supplied {
            value: default,
            layer: DEFAULTED.to_string(),
        },
    }
}

fn members<'a>(
    value: Option<&'a Value>,
    at: &str,
    known: &[&str],
) -> Result<Option<&'a serde_json::Map<String, Value>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| format!("{at} is not an object"))?;
    match object.keys().find(|k| !known.contains(&k.as_str())) {
        Some(unknown) => Err(format!("{at}.{unknown} is not a member this product reads")),
        None => Ok(Some(object)),
    }
}

fn count(value: Option<&Value>, at: &str) -> Result<Option<u8>, String> {
    value
        .map(|v| {
            v.as_u64()
                .filter(|n| (1..=u64::from(ATTEMPT_BOUND)).contains(n))
                .map(|n| n as u8)
                .ok_or_else(|| format!("{at} is not a whole number from 1 to {ATTEMPT_BOUND}"))
        })
        .transpose()
}

fn word<T>(
    value: Option<&Value>,
    at: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>, String> {
    value
        .map(|v| {
            v.as_str()
                .and_then(&parse)
                .ok_or_else(|| format!("{at} is not a value this product reads"))
        })
        .transpose()
}

/// Read the `review` member of the committed project block.
///
/// An absent member is mode `operator` with every value defaulted. A
/// malformed member, a member this product does not read, and mode `policy`
/// without a required check each refuse, naming the entry.
///
/// # Errors
///
/// The entry and what is wrong with it.
pub fn parse(review: Option<&Value>, declared: &[Declared]) -> Result<Policy, String> {
    let root = members(
        review,
        "project.review",
        &["checks", "decision", "rework", "completion", "redelivery"],
    )?;
    // Spec 085 section 3.2: `completion` is `land open`'s to read and to
    // refuse; no verb here acts on it.
    let decision = members(
        root.and_then(|r| r.get("decision")),
        "project.review.decision",
        &["mode", "requires", "judges", "independence", "blocking"],
    )?;
    let rework = members(
        root.and_then(|r| r.get("rework")),
        "project.review.rework",
        &["max_attempts"],
    )?;
    let redelivery = members(
        root.and_then(|r| r.get("redelivery")),
        "project.review.redelivery",
        &["mode"],
    )?;
    let get = |key: &str| decision.and_then(|d| d.get(key));
    let mode_word = |w: &str| match w {
        "operator" => Some(Mode::Operator),
        "policy" => Some(Mode::Policy),
        _ => None,
    };
    let mode = word(get("mode"), "project.review.decision.mode", mode_word)?;
    let redelivery = word(
        redelivery.and_then(|r| r.get("mode")),
        "project.review.redelivery.mode",
        mode_word,
    )?;
    // Spec 087 section 3.1: a policy that holds a delivered candidate needs
    // a policy that decides.
    if redelivery == Some(Mode::Policy) && mode != Some(Mode::Policy) {
        return Err("project.review.redelivery.mode is `policy`, and it needs \
             project.review.decision.mode `policy`"
            .into());
    }
    let requires = get("requires")
        .map(|value| {
            let at = "project.review.decision.requires";
            let list = value
                .as_array()
                .ok_or_else(|| format!("{at} is not a list"))?;
            let mut names: Vec<String> = Vec::with_capacity(list.len());
            for (i, entry) in list.iter().enumerate() {
                let name = entry
                    .as_str()
                    .filter(|n| check::is_judge_check(n, declared))
                    .ok_or_else(|| format!("{at}[{i}] is not a judge check"))?;
                if !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
            Ok::<_, String>(names)
        })
        .transpose()?;
    if mode == Some(Mode::Policy) && requires.as_ref().is_none_or(Vec::is_empty) {
        return Err(
            "project.review.decision.requires names no check, and mode `policy` needs one".into(),
        );
    }
    Ok(Policy {
        mode: supplied(mode, Mode::Operator),
        requires: supplied(requires, Vec::new()),
        judges: supplied(count(get("judges"), "project.review.decision.judges")?, 1),
        independence: supplied(
            word(
                get("independence"),
                "project.review.decision.independence",
                Independence::parse,
            )?,
            Independence::SeparateSession,
        ),
        blocking: supplied(
            word(
                get("blocking"),
                "project.review.decision.blocking",
                Severity::parse,
            )?,
            Severity::Low,
        ),
        max_attempts: supplied(
            count(
                rework.and_then(|r| r.get("max_attempts")),
                "project.review.rework.max_attempts",
            )?,
            ATTEMPT_BOUND,
        ),
        redelivery: supplied(redelivery, Mode::Operator),
        digest: statecraft_environment::digest::digest_bytes(
            &serde_json::to_vec(&review.cloned().unwrap_or(Value::Null)).unwrap_or_default(),
        ),
    })
}

/// A verdict record as it stands against the candidate and the acceptance in
/// force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The verdict record's identity.
    pub id: String,
    /// The check it answers.
    pub check: String,
    /// The slot it fills.
    pub slot: u8,
    /// Its word.
    pub verdict: Word,
    /// Its findings.
    pub findings: Vec<Finding>,
    /// The independence it established.
    pub independence: Option<Independence>,
    /// Bound to the candidate identity and the acceptance record in force.
    pub counts: bool,
    /// A `findings` verdict bound to the candidate identity: it holds under
    /// any acceptance of that candidate.
    pub holds: bool,
}

/// The latest counting verdict of each slot of one check, in slot order.
#[must_use]
pub fn slots<'a>(standings: &'a [Standing], check: &str) -> Vec<&'a Standing> {
    let mut latest: std::collections::BTreeMap<u8, &Standing> = std::collections::BTreeMap::new();
    for standing in standings.iter().filter(|s| s.counts && s.check == check) {
        latest.insert(standing.slot, standing);
    }
    latest.into_values().collect()
}

/// What the attempt's accounting record says about tampering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tamper {
    /// The record has a `tamperFindings` member and it is empty.
    Clean,
    /// The member is present and lists a finding.
    Found,
    /// There is no such member, or no such record.
    Unchecked,
}

/// A condition of section 3.7 that does not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Condition {
    /// The attempt's tamper findings are not empty.
    Tamper,
    /// The attempt's tamper findings were never checked.
    TamperUnchecked,
    /// The acceptance record lists an authority-set path.
    AuthorityChange,
    /// A required check has too few readings, and no reading is owed a word.
    VerdictMissing,
    /// A required check's reading came back `no-verdict`.
    NoVerdict,
    /// A required check's `no-findings` reading is not independent enough.
    Independence,
    /// A verdict that counts or holds carries a finding at or above
    /// `blocking`.
    Findings,
    /// The outer gate failed the delivered head (spec 087 section 3.3).
    DeliveryFailed,
}

/// One unmet condition, with the check it is about where it is about one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unmet {
    /// Which condition.
    pub condition: Condition,
    /// The required check, for the three conditions that name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

/// What a policy decision is evaluated over.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// The attempt's tamper accounting.
    pub tamper: Tamper,
    /// Whether the acceptance record lists an authority-set path, or names
    /// an authority change as its reason.
    pub authority_change: bool,
    /// Every verdict record of the attempt, oldest first.
    pub standings: &'a [Standing],
    /// Finding ids an operator's decision waived for this candidate.
    pub waived: &'a [String],
}

/// What the rule concluded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    /// Whether every condition holds.
    pub land: bool,
    /// Each condition that does not.
    pub unmet: Vec<Unmet>,
    /// Every finding of a verdict that counts or holds, with what becomes of
    /// it.
    pub findings: Vec<Disposed>,
}

/// Evaluate the fixed rule of section 3.7.
///
/// The acceptance being `accepted` and the candidate not having moved are the
/// caller's to refuse on before this is reached: they are not conditions a
/// decision records.
#[must_use]
pub fn evaluate(policy: &Policy, facts: &Facts<'_>) -> Evaluation {
    let mut unmet = Vec::new();
    let mut push = |condition, check: Option<&str>| {
        unmet.push(Unmet {
            condition,
            check: check.map(str::to_string),
        });
    };
    match facts.tamper {
        Tamper::Clean => {}
        Tamper::Found => push(Condition::Tamper, None),
        Tamper::Unchecked => push(Condition::TamperUnchecked, None),
    }
    if facts.authority_change {
        push(Condition::AuthorityChange, None);
    }
    for check in &policy.requires.value {
        let slots = slots(facts.standings, check);
        let passes = |s: &&&Standing| s.verdict == Word::NoFindings;
        let enough = |s: &&&Standing| s.independence >= Some(policy.independence.value);
        let good = slots.iter().filter(passes).filter(enough).count();
        if good >= usize::from(policy.judges.value) {
            continue;
        }
        let condition = if slots.iter().filter(passes).any(|s| !enough(&s)) {
            Condition::Independence
        } else if slots.iter().any(|s| s.verdict == Word::NoVerdict) {
            Condition::NoVerdict
        } else {
            Condition::VerdictMissing
        };
        push(condition, Some(check));
    }
    let mut findings: Vec<Disposed> = Vec::new();
    for standing in facts
        .standings
        .iter()
        .filter(|s| (s.counts || s.holds) && s.verdict == Word::Findings)
    {
        for finding in &standing.findings {
            if findings.iter().any(|d| d.finding.id == finding.id) {
                continue;
            }
            let disposition = if facts.waived.contains(&finding.id) {
                Disposition::Waived
            } else if finding.severity >= policy.blocking.value {
                Disposition::Carried
            } else {
                Disposition::NotBlocking
            };
            findings.push(Disposed {
                check: standing.check.clone(),
                verdict: standing.id.clone(),
                finding: finding.clone(),
                disposition,
            });
        }
    }
    if findings
        .iter()
        .any(|d| d.disposition == Disposition::Carried)
    {
        push(Condition::Findings, None);
    }
    Evaluation {
        land: unmet.is_empty(),
        unmet,
        findings,
    }
}
