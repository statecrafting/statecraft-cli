//! The decision (spec 082 section 3.6).
//!
//! `land` or `hold`, and no third value: rework is a new attempt, and
//! discarding a candidate is not dispatching one. A decision is a record. It
//! names who made it, every verdict it considered and what becomes of each
//! finding, and it merges nothing.

use crate::policy::{Evaluation, Policy, Standing, Unmet, slots};
use crate::verdict::{Finding, Word};
use serde::{Deserialize, Serialize};

/// The two values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Value {
    /// The candidate goes forward: `land open` may deliver it.
    Land,
    /// It does not.
    Hold,
}

/// Who decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum Decider {
    /// An operator, by name.
    Operator {
        /// The name given.
        name: String,
    },
    /// The project's committed policy.
    Policy {
        /// The digest of the `review` member that was evaluated.
        digest: String,
        /// The layer that supplied it.
        layer: String,
    },
}

/// What becomes of a finding under a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Disposition {
    /// A rework carries it.
    Carried,
    /// An operator set it aside, under their name and reason.
    Waived,
    /// Below the policy's `blocking`: it holds nothing and is counted.
    NotBlocking,
}

/// A required check that ended other than in success: its name and its
/// conclusion, and nothing else (spec 087 section 3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedCheck {
    /// The check's name.
    pub name: String,
    /// Its conclusion, from spec 063's closed list.
    pub conclusion: String,
}

/// A finding with the verdict that reported it and what becomes of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disposed {
    /// The check the verdict answered.
    pub check: String,
    /// The verdict record's identity.
    pub verdict: String,
    /// The finding.
    #[serde(flatten)]
    pub finding: Finding,
    /// What becomes of it.
    pub disposition: Disposition,
}

/// A verdict record a decision considered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Considered {
    /// The verdict record's identity.
    pub verdict: String,
    /// Whether it counted: bound to the candidate and acceptance in force.
    pub counted: bool,
}

/// The decision record's content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    /// `land` or `hold`.
    pub value: Value,
    /// Who decided.
    pub by: Decider,
    /// An operator's reason, or the policy's own words.
    pub reason: String,
    /// The candidate identity decided on, where the attempt has one.
    pub candidate: Option<String>,
    /// The record digest of the acceptance decided under, where there is one.
    pub acceptance: Option<String>,
    /// Every verdict record considered.
    pub considered: Vec<Considered>,
    /// Every finding, with what becomes of it.
    pub findings: Vec<Disposed>,
    /// A policy hold's unmet conditions, by name.
    #[serde(default)]
    pub unmet: Vec<Unmet>,
    /// Required checks that had not returned when an operator landed.
    #[serde(default)]
    pub not_returned: Vec<String>,
    /// The policy's values with the layer of each, for a policy's decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
}

impl Decision {
    /// The findings a rework carries.
    pub fn carried(&self) -> impl Iterator<Item = &Disposed> {
        self.findings
            .iter()
            .filter(|d| d.disposition == Disposition::Carried)
    }

    /// Whether an operator made it.
    #[must_use]
    pub fn by_operator(&self) -> bool {
        matches!(self.by, Decider::Operator { .. })
    }
}

fn considered(standings: &[Standing]) -> Vec<Considered> {
    standings
        .iter()
        .map(|s| Considered {
            verdict: s.id.clone(),
            counted: s.counts,
        })
        .collect()
}

/// Every finding of a verdict that counts or holds, once each.
fn standing_findings(standings: &[Standing], disposition: Disposition) -> Vec<Disposed> {
    let mut out: Vec<Disposed> = Vec::new();
    for standing in standings
        .iter()
        .filter(|s| (s.counts || s.holds) && s.verdict == Word::Findings)
    {
        for finding in &standing.findings {
            if !out.iter().any(|d| d.finding.id == finding.id) {
                out.push(Disposed {
                    check: standing.check.clone(),
                    verdict: standing.id.clone(),
                    finding: finding.clone(),
                    disposition,
                });
            }
        }
    }
    out
}

/// What a decision is bound to: the candidate identity and the acceptance
/// record's digest, each where the attempt has one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binding {
    /// The candidate identity.
    pub candidate: Option<String>,
    /// The acceptance record's digest.
    pub acceptance: Option<String>,
}

/// An operator's `land`: every finding is `waived`, and every required check
/// with no `findings` or `no-findings` reading is `not-returned`.
#[must_use]
pub fn operator_land(
    name: &str,
    reason: &str,
    binding: Binding,
    standings: &[Standing],
    required: &[String],
) -> Decision {
    let not_returned = required
        .iter()
        .filter(|check| {
            !slots(standings, check)
                .iter()
                .any(|s| s.verdict != Word::NoVerdict)
                && !standings.iter().any(|s| s.holds && &s.check == *check)
        })
        .cloned()
        .collect();
    Decision {
        value: Value::Land,
        by: Decider::Operator {
            name: name.to_string(),
        },
        reason: reason.to_string(),
        candidate: binding.candidate,
        acceptance: binding.acceptance,
        considered: considered(standings),
        findings: standing_findings(standings, Disposition::Waived),
        unmet: Vec::new(),
        not_returned,
        policy: None,
    }
}

/// An operator's `hold`. `selected` names the findings a rework carries; all
/// of them when it is empty. The rest are `waived`.
///
/// # Errors
///
/// A selected id no finding has, named.
pub fn operator_hold(
    name: &str,
    reason: &str,
    binding: Binding,
    standings: &[Standing],
    selected: &[String],
) -> Result<Decision, String> {
    let mut findings = standing_findings(standings, Disposition::Carried);
    if let Some(unknown) = selected
        .iter()
        .find(|id| !findings.iter().any(|d| &d.finding.id == *id))
    {
        return Err(unknown.clone());
    }
    if !selected.is_empty() {
        for disposed in &mut findings {
            if !selected.contains(&disposed.finding.id) {
                disposed.disposition = Disposition::Waived;
            }
        }
    }
    Ok(Decision {
        value: Value::Hold,
        by: Decider::Operator {
            name: name.to_string(),
        },
        reason: reason.to_string(),
        candidate: binding.candidate,
        acceptance: binding.acceptance,
        considered: considered(standings),
        findings,
        unmet: Vec::new(),
        not_returned: Vec::new(),
        policy: None,
    })
}

/// The policy's decision, from its evaluation.
#[must_use]
pub fn by_policy(
    policy: &Policy,
    evaluation: Evaluation,
    binding: Binding,
    standings: &[Standing],
) -> Decision {
    let reason = if evaluation.land {
        "every condition of the policy holds".to_string()
    } else {
        format!(
            "{} condition(s) of the policy do not hold",
            evaluation.unmet.len()
        )
    };
    Decision {
        value: if evaluation.land {
            Value::Land
        } else {
            Value::Hold
        },
        by: Decider::Policy {
            digest: policy.digest.clone(),
            layer: policy.mode.layer.clone(),
        },
        reason,
        candidate: binding.candidate,
        acceptance: binding.acceptance,
        considered: considered(standings),
        findings: evaluation.findings,
        unmet: evaluation.unmet,
        not_returned: Vec::new(),
        policy: Some(policy.clone()),
    }
}
