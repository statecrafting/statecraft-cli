//! The verdict a judge returns (spec 082 sections 3.3 and 3.4).
//!
//! A judge's answer is the last fenced JSON block of its final message. It is
//! read by its structure and never by searching text: a message that says "no
//! findings" in prose and carries no block is `no-verdict`. Exactly one of
//! three verdicts comes back, and `no-verdict` is the absence of a reading,
//! named: it is never counted as `no-findings`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most findings one verdict keeps.
pub const FINDINGS_LIMIT: usize = 50;
/// The most bytes a finding's summary keeps.
pub const SUMMARY_LIMIT: usize = 500;

/// What a judge concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Word {
    /// The block says so and lists none.
    NoFindings,
    /// The block says so and lists at least one.
    Findings,
    /// Anything else. Not a pass, and not a finding against the candidate.
    NoVerdict,
}

/// Why there is no verdict: a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// No block, an unknown `verdict`, a list that contradicts it, or a
    /// finding without a path or a summary.
    Malformed,
    /// The session ended without a final message.
    Missing,
    /// The session's deadline passed.
    Deadline,
    /// The candidate's diff was larger than a session is given.
    Oversized,
    /// The judge's session is not shown to differ from the builder's.
    NotIndependent,
    /// The supervisor counted a refusal or recorded a tamper finding for the
    /// judge session.
    JudgeRefused,
    /// Any termination other than a completed turn.
    SessionFailed,
}

/// How serious a finding is. Ordered, so a policy can name the lowest
/// severity that holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Wording, style, redundancy, hypothetical misuse.
    Low,
    /// Names an input on which the change misbehaves.
    Medium,
    /// As `medium`, and the default for an answer that does not say.
    High,
}

impl Severity {
    /// Spec 068 section 3.1's rule: a severity that is missing or not one of
    /// the three words is read as `high`, so a malformed answer never relaxes
    /// a gate.
    #[must_use]
    pub fn read(value: Option<&Value>) -> Self {
        match value.and_then(Value::as_str) {
            Some("low") => Severity::Low,
            Some("medium") => Severity::Medium,
            _ => Severity::High,
        }
    }

    /// The word a policy names it by.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "low" => Some(Severity::Low),
            "medium" => Some(Severity::Medium),
            "high" => Some(Severity::High),
            _ => None,
        }
    }
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Spec 068 section 3.2's construction over path, line and summary.
    pub id: String,
    /// A workspace-relative path.
    pub path: String,
    /// The line, where the judge named one.
    pub line: Option<u64>,
    /// Its severity.
    pub severity: Severity,
    /// One line, at most [`SUMMARY_LIMIT`] bytes. A judge's words.
    pub summary: String,
}

/// A finding's id: the first twelve hex digits of the SHA-256 of its path,
/// line and summary joined by a newline, a null line written as the empty
/// string (spec 068 section 3.2).
#[must_use]
pub fn finding_id(path: &str, line: Option<u64>, summary: &str) -> String {
    let line = line.map(|n| n.to_string()).unwrap_or_default();
    let material = format!("{path}\n{line}\n{summary}");
    let mut id = statecraft_environment::digest::digest_bytes(material.as_bytes());
    id.truncate(12);
    id
}

/// A verdict as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    /// The one word.
    pub verdict: Word,
    /// Why, when the word is `no-verdict`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    /// The findings, at most [`FINDINGS_LIMIT`].
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// Whether a longer list was cut to the limit.
    #[serde(default)]
    pub truncated: bool,
}

impl Verdict {
    /// The absence of a reading, named.
    #[must_use]
    pub fn none(reason: Reason) -> Self {
        Self {
            verdict: Word::NoVerdict,
            reason: Some(reason),
            findings: Vec::new(),
            truncated: false,
        }
    }
}

/// The last fenced JSON block of a message: `None` when there is no block, or
/// when the last one opened is never closed. A question judge's answer is read
/// by the same rule (spec 100 section 3.3).
#[must_use]
pub fn last_block(message: &str) -> Option<String> {
    let mut last = None;
    let mut lines = message.lines();
    while let Some(line) = lines.next() {
        if line.trim() != "```json" {
            continue;
        }
        let mut block = String::new();
        let mut closed = false;
        for line in lines.by_ref() {
            if line.trim() == "```" {
                closed = true;
                break;
            }
            block.push_str(line);
            block.push('\n');
        }
        last = closed.then_some(block);
    }
    last
}

/// One line of at most [`SUMMARY_LIMIT`] bytes, cut on a character boundary.
fn one_line(summary: &str) -> String {
    let line = summary.trim().lines().next().unwrap_or_default().trim_end();
    let mut end = line.len().min(SUMMARY_LIMIT);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_string()
}

fn finding(value: &Value) -> Option<Finding> {
    let path = value
        .get("path")?
        .as_str()
        .filter(|p| crate::check::relative(p))?;
    let summary = one_line(value.get("summary")?.as_str()?);
    if summary.is_empty() {
        return None;
    }
    // A line that is absent, null or not a positive whole number is no line.
    let line = value.get("line").and_then(Value::as_u64).filter(|n| *n > 0);
    Some(Finding {
        id: finding_id(path, line, &summary),
        path: path.to_string(),
        line,
        severity: Severity::read(value.get("severity")),
        summary,
    })
}

/// Read a judge's final message.
///
/// `None` is a session that ended without one: `missing`. Everything that is
/// not a well-formed `no-findings` or `findings` block is `malformed`.
#[must_use]
pub fn read(final_message: Option<&str>) -> Verdict {
    let Some(message) = final_message else {
        return Verdict::none(Reason::Missing);
    };
    let malformed = || Verdict::none(Reason::Malformed);
    let Some(block) = last_block(message)
        .and_then(|block| serde_json::from_str::<Value>(&block).ok())
        .filter(Value::is_object)
    else {
        return malformed();
    };
    let listed: &[Value] = match block.get("findings") {
        None | Some(Value::Null) => &[],
        Some(Value::Array(list)) => list,
        Some(_) => return malformed(),
    };
    match block.get("verdict").and_then(Value::as_str) {
        Some("no-findings") if listed.is_empty() => Verdict {
            verdict: Word::NoFindings,
            reason: None,
            findings: Vec::new(),
            truncated: false,
        },
        Some("findings") if !listed.is_empty() => {
            let Some(findings) = listed
                .iter()
                .take(FINDINGS_LIMIT)
                .map(finding)
                .collect::<Option<Vec<_>>>()
            else {
                return malformed();
            };
            Verdict {
                verdict: Word::Findings,
                reason: None,
                findings,
                truncated: listed.len() > FINDINGS_LIMIT,
            }
        }
        _ => malformed(),
    }
}

/// The findings of a hosted review's record (spec 087 section 3.2), kept as
/// a judge's are: each by spec 068's rule, at most [`FINDINGS_LIMIT`], and
/// whether a longer list was cut. A listed finding that does not read (no
/// workspace-relative path, or no summary) is not kept; the review's outcome
/// is the record's own word, not this list's.
#[must_use]
pub fn hosted_findings(listed: Option<&Value>) -> (Vec<Finding>, bool) {
    let listed = listed
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let findings: Vec<Finding> = listed.iter().filter_map(finding).collect();
    let truncated = findings.len() > FINDINGS_LIMIT;
    (
        findings.into_iter().take(FINDINGS_LIMIT).collect(),
        truncated,
    )
}

/// How a judge session ended, as its supervisor observed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionEnd<'a> {
    /// The supervisor counted a refusal, or recorded a tamper finding, for
    /// the session.
    pub refused: bool,
    /// The session's deadline ended it.
    pub timed_out: bool,
    /// It ended with a completed turn.
    pub completed: bool,
    /// The text of its final message, where it sent one.
    pub final_message: Option<&'a str>,
    /// What its independence from the builder was established to be.
    pub independence: Option<Independence>,
}

/// The verdict a judge session's end gives (section 3.4).
///
/// The supervisor's observations come first, and each makes the verdict
/// `no-verdict` whatever the session returned: a refusal (`judge-refused`),
/// the deadline, any end but a completed turn (`session-failed`), and a
/// session not shown to differ from the builder's (`not-independent`). Only
/// then is the final message read.
#[must_use]
pub fn of_session(end: &SessionEnd<'_>) -> Verdict {
    if end.refused {
        Verdict::none(Reason::JudgeRefused)
    } else if end.timed_out {
        Verdict::none(Reason::Deadline)
    } else if !end.completed {
        Verdict::none(Reason::SessionFailed)
    } else if end.independence.is_none() {
        Verdict::none(Reason::NotIndependent)
    } else {
        read(end.final_message)
    }
}

/// What is recorded about a session, for the judge and for the builder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Party {
    /// The adapter's name.
    pub adapter: String,
    /// The model the init event reported, where one was recorded.
    pub model: Option<String>,
    /// The provider's session identity, where one was recorded.
    pub session: Option<String>,
}

/// What a judge's independence from the builder is established to be.
/// Ordered: each level includes the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Independence {
    /// The session identities differ: the judge did not have the builder's
    /// context. Not a claim that two sessions of one model err independently.
    SeparateSession,
    /// And the reported models differ.
    SeparateModel,
    /// And the adapters differ.
    SeparateAdapter,
}

impl Independence {
    /// The word a policy names it by.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "separate-session" => Some(Independence::SeparateSession),
            "separate-model" => Some(Independence::SeparateModel),
            "separate-adapter" => Some(Independence::SeparateAdapter),
            _ => None,
        }
    }
}

/// Derive the one word from the two parties. `None` when the session
/// identities are not both recorded and different: such a judge's verdict is
/// `no-verdict`, `not-independent`. An identity that is not recorded
/// establishes nothing.
#[must_use]
pub fn independence(judge: &Party, builder: &Party) -> Option<Independence> {
    let differ = |a: &Option<String>, b: &Option<String>| match (a, b) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    if !differ(&judge.session, &builder.session) {
        return None;
    }
    if !differ(&judge.model, &builder.model) {
        return Some(Independence::SeparateSession);
    }
    if judge.adapter == builder.adapter {
        return Some(Independence::SeparateModel);
    }
    Some(Independence::SeparateAdapter)
}
