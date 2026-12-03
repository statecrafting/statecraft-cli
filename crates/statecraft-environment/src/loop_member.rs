//! The `loop` member of the project block (spec 083 section 3.2).
//!
//! The committed declaration supplies the loop driver's values: how many
//! iterations one invocation may begin, how long it waits on one delivered
//! pull request, and the work order members a run it starts is dispatched
//! with. This module reads the member's shape and ranges and nothing else:
//! whether an adapter is ratified or a check name is defined is judged by
//! `run`, which validates the flags built from these values as it validates
//! an operator's.
//!
//! Nothing is guessed. An absent member, or one without a required member,
//! is [`LoopMemberError::NotConfigured`]; an empty `work_order` object is a
//! stated value.

use crate::digest::digest_bytes;
use serde::Serialize;
use serde_json::Value;

/// The least and most iterations one invocation may begin.
pub const MAX_RUNS_RANGE: (u64, u64) = (1, 50);
/// The least and most seconds one invocation waits on one pull request.
pub const WAIT_SECONDS_RANGE: (u64, u64) = (60, 86_400);
/// The bound spec 080 section 3.1 puts on a budget and a question expiry.
pub const DURATION_RANGE: (u64, u64) = (1, 86_400);
/// The bound spec 082 section 3.2 puts on `judges`.
pub const JUDGES_RANGE: (u64, u64) = (1, 3);

/// Why the member could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopMemberError {
    /// The member, or a member it requires, is absent. Names the member.
    NotConfigured {
        /// `loop`, `loop.max_runs`, `loop.wait_seconds` or `loop.work_order`.
        member: String,
    },
    /// A member is present and is not a value this spec admits. Names it.
    Malformed {
        /// The dotted name of the entry.
        entry: String,
        /// What was wrong with it.
        reason: String,
    },
}

impl std::fmt::Display for LoopMemberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured { member } => write!(f, "not-configured: `{member}` is absent"),
            Self::Malformed { entry, reason } => write!(f, "malformed `{entry}`: {reason}"),
        }
    }
}

impl std::error::Error for LoopMemberError {}

/// The work order members a run the driver starts is dispatched with. Each is
/// optional; an absent one is the default specs 080 and 082 fix.
///
/// Serialized for a verb's answer, so its keys follow spec 006's convention;
/// the committed spelling (`budget_seconds`) is what [`LoopMember::parse`]
/// reads.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkOrderMembers {
    /// `--adapter`.
    pub adapter: Option<String>,
    /// `--mode`: `worktree` or `ask`.
    pub mode: Option<String>,
    /// `--budget`, in seconds.
    pub budget_seconds: Option<u64>,
    /// `--question-expiry`, in seconds.
    pub question_expiry_seconds: Option<u64>,
    /// `--check`, one per name, in the order committed.
    pub review: Option<Vec<String>>,
    /// `--judges`.
    pub judges: Option<u64>,
}

impl WorkOrderMembers {
    /// The flags of `run` these members become: one flag per member present,
    /// and nothing for an absent one (section 3.2).
    #[must_use]
    pub fn flags(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut push = |flag: &str, value: String| {
            out.push(flag.to_string());
            out.push(value);
        };
        if let Some(v) = &self.adapter {
            push("--adapter", v.clone());
        }
        if let Some(v) = &self.mode {
            push("--mode", v.clone());
        }
        if let Some(v) = self.budget_seconds {
            push("--budget", format!("{v}s"));
        }
        if let Some(v) = self.question_expiry_seconds {
            push("--question-expiry", format!("{v}s"));
        }
        for name in self.review.iter().flatten() {
            push("--check", name.clone());
        }
        if let Some(v) = self.judges {
            push("--judges", v.to_string());
        }
        out
    }

    /// The names of the members the declaration left to their defaults.
    #[must_use]
    pub fn defaulted(&self) -> Vec<&'static str> {
        [
            ("adapter", self.adapter.is_none()),
            ("mode", self.mode.is_none()),
            ("budget_seconds", self.budget_seconds.is_none()),
            (
                "question_expiry_seconds",
                self.question_expiry_seconds.is_none(),
            ),
            ("review", self.review.is_none()),
            ("judges", self.judges.is_none()),
        ]
        .into_iter()
        .filter_map(|(name, absent)| absent.then_some(name))
        .collect()
    }
}

/// The member, read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopMember {
    /// The iterations one invocation may begin.
    pub max_runs: u64,
    /// The seconds one invocation waits on one delivered pull request.
    pub wait_seconds: u64,
    /// The work order members.
    pub work_order: WorkOrderMembers,
    /// A digest of the member as committed, so a record can name the values a
    /// loop ran under.
    pub digest: String,
}

fn malformed(entry: &str, reason: impl Into<String>) -> LoopMemberError {
    LoopMemberError::Malformed {
        entry: entry.to_string(),
        reason: reason.into(),
    }
}

fn ranged(value: &Value, entry: &str, (low, high): (u64, u64)) -> Result<u64, LoopMemberError> {
    match value.as_u64() {
        Some(n) if (low..=high).contains(&n) => Ok(n),
        Some(n) => Err(malformed(entry, format!("{n} is outside {low} to {high}"))),
        None => Err(malformed(entry, "not a whole number")),
    }
}

fn word(value: &Value, entry: &str) -> Result<String, LoopMemberError> {
    match value.as_str() {
        Some(s)
            if !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
        {
            Ok(s.to_string())
        }
        Some(_) => Err(malformed(
            entry,
            "not a name of lowercase letters, digits and hyphens",
        )),
        None => Err(malformed(entry, "not a string")),
    }
}

impl LoopMember {
    /// Read the `loop` member of a project block.
    ///
    /// # Errors
    ///
    /// [`LoopMemberError::NotConfigured`] when the member or a required
    /// member is absent, and [`LoopMemberError::Malformed`] for an unknown
    /// member, a wrong type or a value outside its range.
    pub fn parse(member: Option<&Value>) -> Result<Self, LoopMemberError> {
        let not_configured = |member: &str| LoopMemberError::NotConfigured {
            member: member.to_string(),
        };
        let value = member.ok_or_else(|| not_configured("loop"))?;
        let object = value
            .as_object()
            .ok_or_else(|| malformed("loop", "not an object"))?;
        for key in object.keys() {
            if !["max_runs", "wait_seconds", "work_order"].contains(&key.as_str()) {
                return Err(malformed(&format!("loop.{key}"), "unknown member"));
            }
        }
        let max_runs = ranged(
            object
                .get("max_runs")
                .ok_or_else(|| not_configured("loop.max_runs"))?,
            "loop.max_runs",
            MAX_RUNS_RANGE,
        )?;
        let wait_seconds = ranged(
            object
                .get("wait_seconds")
                .ok_or_else(|| not_configured("loop.wait_seconds"))?,
            "loop.wait_seconds",
            WAIT_SECONDS_RANGE,
        )?;
        let order = object
            .get("work_order")
            .ok_or_else(|| not_configured("loop.work_order"))?
            .as_object()
            .ok_or_else(|| malformed("loop.work_order", "not an object"))?;
        let mut work_order = WorkOrderMembers::default();
        for (key, v) in order {
            let entry = format!("loop.work_order.{key}");
            match key.as_str() {
                "adapter" => work_order.adapter = Some(word(v, &entry)?),
                "mode" => {
                    let mode = word(v, &entry)?;
                    if mode != "worktree" && mode != "ask" {
                        return Err(malformed(&entry, "not `worktree` or `ask`"));
                    }
                    work_order.mode = Some(mode);
                }
                "budget_seconds" => {
                    work_order.budget_seconds = Some(ranged(v, &entry, DURATION_RANGE)?);
                }
                "question_expiry_seconds" => {
                    work_order.question_expiry_seconds = Some(ranged(v, &entry, DURATION_RANGE)?);
                }
                "review" => {
                    let names = v
                        .as_array()
                        .ok_or_else(|| malformed(&entry, "not a list"))?
                        .iter()
                        .map(|name| word(name, &entry))
                        .collect::<Result<Vec<_>, _>>()?;
                    work_order.review = Some(names);
                }
                "judges" => work_order.judges = Some(ranged(v, &entry, JUDGES_RANGE)?),
                _ => return Err(malformed(&entry, "unknown member")),
            }
        }
        // `serde_json` keeps object keys sorted, so these bytes do not depend
        // on the order the declaration wrote its members in.
        let digest = format!("sha256:{}", digest_bytes(value.to_string().as_bytes()));
        Ok(Self {
            max_runs,
            wait_seconds,
            work_order,
            digest,
        })
    }
}
