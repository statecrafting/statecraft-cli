//! The review records and their fold (spec 082 section 3.5).
//!
//! Five evidence subjects join the run record: `acceptance`, `review-verdict`,
//! `review-decision`, `delivery` and, from spec 087, `delivery-result`. Each is appended, names the run and the
//! attempt, and carries its own identity. Nothing here decides anything: the
//! rule is `statecraft_review`'s, and this module answers what the record
//! holds and which of it is **in force**.
//!
//! In force is a comparison, never a flag. The acceptance in force is the
//! latest acceptance record of the attempt. A verdict counts while its
//! candidate identity and its acceptance record digest are those in force; a
//! `findings` verdict bound to the candidate identity holds under any
//! acceptance of that candidate. The decision in force is the latest decision
//! bound to both. A new candidate or a new acceptance therefore changes what
//! is in force by being appended, and rewrites nothing.

use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use statecraft_review::account;
use statecraft_review::decision::{Binding, Decision, Disposition, FailedCheck};
use statecraft_review::policy::{Standing, Tamper};
use statecraft_review::verdict::{Finding, Independence, Party, Verdict, Word};
use std::collections::BTreeMap;

/// The subject of an acceptance record, written by `accept`.
pub const ACCEPTANCE_SUBJECT: &str = "acceptance";
/// The subject of a verdict record, written by `review run`.
pub const VERDICT_SUBJECT: &str = "review-verdict";
/// The subject of a decision record.
pub const DECISION_SUBJECT: &str = "review-decision";
/// The subject of a delivery record, written by `land open` and `land record`.
pub const DELIVERY_SUBJECT: &str = "delivery";
/// The subject of an outer-result record, written by `land record` (spec
/// 087 section 3.2).
pub const DELIVERY_RESULT_SUBJECT: &str = "delivery-result";
/// The subject of the intent `review run` appends before it launches a judge
/// session. Its detail carries `review`, the names the verb appends to the
/// run's review list (section 3.2), and `judges`, the count it asks for.
pub const JUDGE_INTENT_SUBJECT: &str = "judge-session";
/// The most sessions one slot is given before it is exhausted.
pub const SLOT_SESSIONS: usize = 3;
/// The most judge sessions a check gets.
pub const JUDGES_LIMIT: u8 = 3;

/// What `accept` formed, made durable (section 3.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acceptance {
    /// The acceptance's word: `accepted`, `failed`, `not-attempted` or
    /// `no-acceptance`.
    pub word: String,
    /// Why, for a word other than `accepted`: the acceptance's own reason
    /// word, for example `authority-change`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The candidate identity: the commit of the attempt's branch, where one
    /// was identified.
    pub candidate: Option<String>,
    /// That commit's tree.
    pub tree: Option<String>,
    /// The base revision.
    pub base: String,
    /// The policy digest, where one was computed.
    pub policy_digest: Option<String>,
    /// The receipt's digest, when one was minted.
    pub receipt_digest: Option<String>,
    /// The authority-set paths the candidate touched.
    #[serde(default)]
    pub authority_paths: Vec<String>,
    /// The contract comparison of spec 005 section 3.18.
    #[serde(default)]
    pub contract: Value,
    /// Spec 107 section 3.4: the declared delivery check's outcome, present
    /// when a check was declared and the spec's Verification passed. A
    /// record written before that spec has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_check: Option<DeliveryCheck>,
}

/// What the repository's declared delivery check did (spec 107 section 3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryCheck {
    /// The argument vector as declared; empty when the declaration was
    /// malformed.
    pub command: Vec<String>,
    /// `passed`, `failed` or `unknown`.
    pub state: DeliveryCheckState,
    /// The exit code, when the program ran to an exit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Why the check did not run to an answer, when `state` is `unknown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The words of spec 005 section 3.2, for the delivery check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeliveryCheckState {
    /// It ran and exited 0.
    Passed,
    /// It ran and exited non-zero.
    Failed,
    /// It did not run to an answer. Never a pass.
    Unknown,
}

impl DeliveryCheck {
    /// A check whose program ran to an exit: zero is a pass.
    #[must_use]
    pub fn ran(command: &[String], exit_code: i32) -> Self {
        Self {
            command: command.to_vec(),
            state: if exit_code == 0 {
                DeliveryCheckState::Passed
            } else {
                DeliveryCheckState::Failed
            },
            exit_code: Some(exit_code),
            reason: None,
        }
    }

    /// A check that did not run to an answer, and why.
    #[must_use]
    pub fn did_not_run(command: &[String], reason: &str) -> Self {
        Self {
            command: command.to_vec(),
            state: DeliveryCheckState::Unknown,
            exit_code: None,
            reason: Some(reason.to_string()),
        }
    }

    /// Whether it passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.state == DeliveryCheckState::Passed
    }
}

impl Acceptance {
    /// Whether the word is `accepted`.
    #[must_use]
    pub fn accepted(&self) -> bool {
        self.word == "accepted"
    }

    /// Whether the candidate touches the authority set: a path is listed, or
    /// the acceptance was withheld for an authority change it could not
    /// place on a path (spec 005 section 3.3.3).
    #[must_use]
    pub fn authority_change(&self) -> bool {
        !self.authority_paths.is_empty() || self.reason.as_deref() == Some("authority-change")
    }
}

/// One judge session's verdict and what it was bound to (section 3.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerdictRecord {
    /// The check the judge read for.
    pub check: String,
    /// The slot it fills, from 1.
    pub slot: u8,
    /// The verdict, its reason and its findings.
    #[serde(flatten)]
    pub verdict: Verdict,
    /// The judge's adapter, model and session identity.
    pub review_judge: Party,
    /// The builder's.
    pub builder: Party,
    /// The independence the two establish, where they establish any.
    pub independence: Option<Independence>,
    /// The cost the session reported, if it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Value>,
    /// A digest of each input the judge was given, by name. Written as a
    /// list of `{name, digest}`, since a file name is data and not a key
    /// (spec 006's naming rule); the map an earlier record wrote reads too.
    #[serde(
        default,
        serialize_with = "inputs_as_list",
        deserialize_with = "inputs_from_either"
    )]
    pub inputs: BTreeMap<String, String>,
    /// The candidate identity it read.
    pub candidate: String,
    /// The record digest of the acceptance it was read under.
    pub acceptance: String,
}

/// One input a verdict names: its file name and the digest of its bytes.
#[derive(Serialize, Deserialize)]
struct InputDigest {
    name: String,
    digest: String,
}

fn inputs_as_list<S: serde::Serializer>(
    inputs: &BTreeMap<String, String>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(inputs.iter().map(|(name, digest)| InputDigest {
        name: name.clone(),
        digest: digest.clone(),
    }))
}

fn inputs_from_either<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        List(Vec<InputDigest>),
        Map(BTreeMap<String, String>),
    }
    Ok(match Written::deserialize(deserializer)? {
        Written::List(list) => list.into_iter().map(|i| (i.name, i.digest)).collect(),
        Written::Map(map) => map,
    })
}

/// Which effect a delivery record is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    /// The one commit.
    Commit,
    /// The push of the run's branch.
    Push,
    /// The pull request.
    PullRequest,
    /// How the pull request ended, as `land record` read it.
    End,
    /// Auto-merge disabled before a redelivery's push (spec 087 section
    /// 3.5).
    Disarm,
}

/// One delivery record (sections 3.9 and 3.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    /// Which effect.
    pub effect: Effect,
    /// `intent` before the effect; after it `done` or `failed`; for
    /// [`Effect::End`], `merged` or `closed`.
    pub state: String,
    /// The candidate identity delivered.
    pub candidate: String,
    /// Everything else the effect records: the commit, its tree, the branch,
    /// the repository, the pull request, the merge commit, a failure's words.
    #[serde(default)]
    pub facts: BTreeMap<String, Value>,
}

/// What the outer gate said of one delivered head, as `land record` read it
/// once (spec 087 section 3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryResult {
    /// The identity of the delivery record that names the head.
    pub delivery: String,
    /// The delivered head.
    pub head: String,
    /// The pull request's number.
    pub pull_request: u64,
    /// The hosted review's outcome word (spec 062).
    pub review: String,
    /// The identity of the review's check run, where one counted.
    pub check_run: Option<u64>,
    /// The review's findings, kept as a judge's.
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// Whether a longer list was cut to the limit.
    #[serde(default)]
    pub truncated: bool,
    /// Each required check that ended other than in success.
    #[serde(default)]
    pub failed_checks: Vec<FailedCheck>,
    /// Whether a run waits on the `statecraft-review-exception` Environment.
    pub exception_waiting: bool,
    /// `passed`, `failed` or `unreviewed`.
    pub result: String,
}

impl DeliveryResult {
    /// Section 3.2's word for a review outcome and the failed checks.
    #[must_use]
    pub fn word(review: &str, checks_failed: bool) -> &'static str {
        if review == "findings" || checks_failed {
            "failed"
        } else if review == "no-findings" {
            "passed"
        } else {
            "unreviewed"
        }
    }
}

/// The run's latest delivery: the attempt delivered and the pull request
/// and head its record names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    /// The delivered attempt.
    pub attempt: u32,
    /// The identity of the delivery record naming the head.
    pub id: String,
    /// The record's facts: the number, the branch, the repository, the head.
    pub facts: BTreeMap<String, Value>,
    /// The delivered head.
    pub head: String,
}

/// The `completion` fact of a commit effect's `done` record (spec 085
/// section 3.5): whether delivery completed the run's spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// `completed` or `not-completed`.
    pub state: String,
    /// The completion commit, when completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The digest of the policy that allowed it, when completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_digest: Option<String>,
    /// The paths the completion commit changes, when completed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// The first unmet condition's word, when not completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What was unmet, in words, when not completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Completion {
    /// The `Statecraft-Completion` value of the pull request's body.
    #[must_use]
    pub fn body_value(&self) -> String {
        match (&self.commit, &self.policy_digest, &self.reason) {
            (Some(commit), Some(digest), _) => format!("delivery {digest} commit {commit}"),
            (_, _, reason) => format!("owner {}", reason.as_deref().unwrap_or("not-configured")),
        }
    }
}

/// A record as the fold read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recorded<T> {
    /// Its identity, for example `verdict-000003`.
    pub id: String,
    /// The attempt it names.
    pub attempt: u32,
    /// The record digest: the SHA-256 of the record's payload as stored.
    pub digest: String,
    /// When it was appended.
    pub at: String,
    /// Its content.
    #[serde(flatten)]
    pub detail: T,
}

fn digest(payload: &Value) -> String {
    statecraft_environment::digest::digest_bytes(&serde_json::to_vec(payload).unwrap_or_default())
}

fn count(chain: &Chain, run_id: &str, subject: &str) -> usize {
    chain
        .entries()
        .iter()
        .filter(|e| e.kind == Kind::Evidence && e.run_id == run_id && e.subject == subject)
        .count()
}

/// Append one review record and answer it as the fold will read it.
///
/// `prefix` names the identity: `acceptance`, `verdict`, `decision`,
/// or `delivery`, numbered within the run from 1.
///
/// # Errors
///
/// [`RecordError`]; nothing was appended.
pub fn append<T: Serialize + Clone>(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    subject: &str,
    prefix: &str,
    content: &T,
    timestamp: &str,
) -> Result<Recorded<T>, RecordError> {
    let id = format!("{prefix}-{:06}", count(chain, run_id, subject) + 1);
    let mut detail = serde_json::to_value(content).map_err(|e| RecordError::Unreadable {
        path: String::new(),
        line: 0,
        detail: e.to_string(),
    })?;
    detail["id"] = Value::from(id.clone());
    let entry = Entry {
        kind: Kind::Evidence,
        run_id: run_id.to_string(),
        attempt,
        subject: subject.to_string(),
        idempotency_key: None,
        detail,
        effect_id: Identity::Absent,
    };
    let position = chain.records().len();
    chain.append(
        &format!("{run_id}/{attempt}/{subject}/{position}"),
        timestamp,
        &entry,
    )?;
    Ok(Recorded {
        id,
        attempt,
        digest: digest(&chain.records()[position].payload),
        at: timestamp.to_string(),
        detail: content.clone(),
    })
}

/// Every review record of one run, oldest first.
#[derive(Debug, Clone, Default)]
pub struct Fold {
    /// Acceptance records.
    pub acceptances: Vec<Recorded<Acceptance>>,
    /// Verdict records.
    pub verdicts: Vec<Recorded<VerdictRecord>>,
    /// Decision records.
    pub decisions: Vec<Recorded<Decision>>,
    /// Delivery records.
    pub deliveries: Vec<Recorded<Delivery>>,
    /// Outer-result records.
    pub results: Vec<Recorded<DeliveryResult>>,
}

fn read<T: DeserializeOwned>(
    record: &attest_ledger_core::LedgerRecord,
    entry: &Entry,
) -> Option<Recorded<T>> {
    Some(Recorded {
        id: entry.detail.get("id")?.as_str()?.to_string(),
        attempt: entry.attempt,
        digest: digest(&record.payload),
        at: record.timestamp.clone(),
        detail: serde_json::from_value(entry.detail.clone()).ok()?,
    })
}

/// Fold the review records of one run out of the chain.
///
/// A record of one of the four subjects that does not decode is skipped, as
/// every fold of this record skips what it cannot read: it then counts toward
/// nothing, which is the direction that holds.
#[must_use]
pub fn fold(chain: &Chain, run_id: &str) -> Fold {
    let mut out = Fold::default();
    for (position, entry) in chain.positioned_entries() {
        if entry.kind != Kind::Evidence || entry.run_id != run_id {
            continue;
        }
        let record = &chain.records()[position];
        match entry.subject.as_str() {
            ACCEPTANCE_SUBJECT => out.acceptances.extend(read(record, &entry)),
            VERDICT_SUBJECT => out.verdicts.extend(read(record, &entry)),
            DECISION_SUBJECT => out.decisions.extend(read(record, &entry)),
            DELIVERY_SUBJECT => out.deliveries.extend(read(record, &entry)),
            DELIVERY_RESULT_SUBJECT => out.results.extend(read(record, &entry)),
            _ => {}
        }
    }
    out
}

/// A judge slot that is owed a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Owed {
    /// The check.
    pub check: String,
    /// The slot, from 1.
    pub slot: u8,
    /// How many sessions it has had for the candidate and acceptance in
    /// force. At [`SLOT_SESSIONS`] it is exhausted and is given no more.
    pub sessions: usize,
}

impl Owed {
    /// Whether the slot has used every session it is given.
    #[must_use]
    pub fn exhausted(&self) -> bool {
        self.sessions >= SLOT_SESSIONS
    }
}

impl Fold {
    /// The acceptance in force for an attempt: its latest acceptance record.
    #[must_use]
    pub fn acceptance(&self, attempt: u32) -> Option<&Recorded<Acceptance>> {
        self.acceptances.iter().rfind(|a| a.attempt == attempt)
    }

    /// What a verdict or a decision is bound to while it is in force.
    #[must_use]
    pub fn binding(&self, attempt: u32) -> Binding {
        let acceptance = self.acceptance(attempt);
        Binding {
            candidate: acceptance.and_then(|a| a.detail.candidate.clone()),
            acceptance: acceptance.map(|a| a.digest.clone()),
        }
    }

    /// Every verdict record of the attempt as it stands now, oldest first.
    #[must_use]
    pub fn standings(&self, attempt: u32) -> Vec<Standing> {
        let binding = self.binding(attempt);
        self.verdicts
            .iter()
            .filter(|v| v.attempt == attempt)
            .map(|v| {
                let same_candidate = binding.candidate.as_deref() == Some(&v.detail.candidate);
                Standing {
                    id: v.id.clone(),
                    check: v.detail.check.clone(),
                    slot: v.detail.slot,
                    verdict: v.detail.verdict.verdict,
                    findings: v.detail.verdict.findings.clone(),
                    independence: v.detail.independence,
                    counts: same_candidate
                        && binding.acceptance.as_deref() == Some(&v.detail.acceptance),
                    holds: same_candidate && v.detail.verdict.verdict == Word::Findings,
                }
            })
            .collect()
    }

    /// The decision in force: the latest decision record bound to the
    /// candidate and the acceptance in force.
    #[must_use]
    pub fn decision(&self, attempt: u32) -> Option<&Recorded<Decision>> {
        let binding = self.binding(attempt);
        self.decisions.iter().rfind(|d| {
            d.attempt == attempt
                && d.detail.candidate == binding.candidate
                && d.detail.acceptance == binding.acceptance
        })
    }

    /// Finding ids an operator's decision waived for the candidate in force.
    #[must_use]
    pub fn waived(&self, attempt: u32) -> Vec<String> {
        let binding = self.binding(attempt);
        self.decisions
            .iter()
            .filter(|d| {
                d.attempt == attempt
                    && d.detail.by_operator()
                    && d.detail.candidate.is_some()
                    && d.detail.candidate == binding.candidate
            })
            .flat_map(|d| d.detail.findings.iter())
            .filter(|f| f.disposition == Disposition::Waived)
            .map(|f| f.finding.id.clone())
            .collect()
    }

    /// The slots still owed a reading, for these checks and this many judges.
    ///
    /// A slot is settled by a `findings` or `no-findings` verdict that
    /// counts, and by a `findings` verdict that holds: a verdict is not
    /// re-rolled, and accepting the same bytes again does not buy a second
    /// reading of a check that reported a finding.
    #[must_use]
    pub fn owed(&self, attempt: u32, checks: &[String], judges: u8) -> Vec<Owed> {
        let standings = self.standings(attempt);
        let mut out = Vec::new();
        for check in checks {
            for slot in 1..=judges {
                let of_slot = || {
                    standings
                        .iter()
                        .filter(move |s| &s.check == check && s.slot == slot)
                };
                if of_slot().any(|s| s.holds || (s.counts && s.verdict != Word::NoVerdict)) {
                    continue;
                }
                out.push(Owed {
                    check: check.clone(),
                    slot,
                    sessions: of_slot().filter(|s| s.counts).count(),
                });
            }
        }
        out
    }

    /// How far delivery of the attempt has gone.
    #[must_use]
    pub fn delivery(&self, attempt: u32) -> account::Delivery {
        let of = |effect: Effect, state: &str| {
            self.deliveries.iter().any(|d| {
                d.attempt == attempt && d.detail.effect == effect && d.detail.state == state
            })
        };
        if of(Effect::End, "merged") {
            account::Delivery::Merged
        } else if of(Effect::End, "closed") {
            account::Delivery::Closed
        } else if of(Effect::PullRequest, "done") {
            account::Delivery::Opened
        } else if self.deliveries.iter().any(|d| d.attempt == attempt) {
            account::Delivery::Begun
        } else {
            account::Delivery::None
        }
    }
}

impl Fold {
    /// The run's latest delivery, across its attempts: the latest record of
    /// an opened (or, for a redelivery, updated) pull request.
    #[must_use]
    pub fn delivered(&self) -> Option<Delivered> {
        let record = self
            .deliveries
            .iter()
            .rfind(|d| d.detail.effect == Effect::PullRequest && d.detail.state == "done")?;
        let facts = record.detail.facts.clone();
        let head = facts
            .get("head")
            .or_else(|| facts.get("commit"))
            .and_then(Value::as_str)?
            .to_string();
        Some(Delivered {
            attempt: record.attempt,
            id: record.id.clone(),
            facts,
            head,
        })
    }

    /// The outer result recorded for the run's latest delivery, when that
    /// delivery is of `attempt`.
    #[must_use]
    pub fn outer_result(&self, attempt: u32) -> Option<&Recorded<DeliveryResult>> {
        let delivered = self.delivered().filter(|d| d.attempt == attempt)?;
        self.results
            .iter()
            .rfind(|r| r.detail.delivery == delivered.id && r.detail.head == delivered.head)
    }

    /// A `failed` outer result for `attempt`'s delivery that no decision has
    /// answered yet: the one state that admits a hold after delivery (spec
    /// 087 section 3.3).
    #[must_use]
    pub fn unanswered_failure(&self, attempt: u32) -> Option<&Recorded<DeliveryResult>> {
        self.outer_result(attempt)
            .filter(|r| r.detail.result == "failed" && self.held_on(attempt).is_none())
    }

    /// The decision in force for `attempt` when it is a hold recorded on its
    /// delivery's outer result.
    #[must_use]
    pub fn held_on(&self, attempt: u32) -> Option<&Recorded<Decision>> {
        let result = self.outer_result(attempt)?;
        self.decision(attempt).filter(|d| {
            d.detail
                .delivery
                .as_ref()
                .is_some_and(|o| o.result == result.id)
        })
    }

    /// The outer result for the account (spec 087 section 3.3).
    #[must_use]
    pub fn outer(&self, attempt: u32) -> account::Outer {
        match self.outer_result(attempt).map(|r| r.detail.result.as_str()) {
            None => account::Outer::None,
            Some("failed") => account::Outer::Failed {
                held: self
                    .held_on(attempt)
                    .map(|d| d.detail.carried().next().is_some()),
            },
            Some("passed") => account::Outer::Passed,
            Some(_) => account::Outer::Unreviewed,
        }
    }

    /// The attempts that delivered to the run's pull request, oldest first.
    #[must_use]
    pub fn delivered_attempts(&self) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for d in &self.deliveries {
            if d.detail.effect == Effect::PullRequest
                && d.detail.state == "done"
                && !out.contains(&d.attempt)
            {
                out.push(d.attempt);
            }
        }
        out
    }
}

/// What the run was asked to return: its review list and its judge count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asked {
    /// Every name in the review list, in the order it was added.
    pub review: Vec<String>,
    /// How many judge sessions each check gets.
    pub judges: u8,
}

/// Read the run's review list and judge count from its intents: each
/// attempt's work order, and each judge session's intent.
///
/// The list is the work order's (spec 080 section 3.8), added to and never
/// reduced; an intent that predates the work order asked for `acceptance`,
/// which every run owes. The judge count is the highest any of them names,
/// never above [`JUDGES_LIMIT`], and 1 when none does.
#[must_use]
pub fn asked(chain: &Chain, run_id: &str) -> Asked {
    let mut review = vec![statecraft_review::check::ACCEPTANCE.to_string()];
    let mut judges = 1u8;
    let mut add = |names: &mut dyn Iterator<Item = &str>, count: Option<u64>| {
        for name in names {
            if !review.iter().any(|n| n == name) {
                review.push(name.to_string());
            }
        }
        if let Some(n) = count {
            judges = judges.max(n.min(u64::from(JUDGES_LIMIT)) as u8);
        }
    };
    for entry in chain.entries().iter().filter(|e| e.run_id == run_id) {
        if entry.kind != Kind::Intent {
            continue;
        }
        let order = if entry.subject == crate::session::INTENT_SUBJECT {
            &entry.detail[crate::work_order::INTENT_KEY]
        } else if entry.subject == JUDGE_INTENT_SUBJECT {
            &entry.detail
        } else {
            continue;
        };
        add(
            &mut order["review"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
            order["judges"].as_u64(),
        );
    }
    Asked { review, judges }
}

/// What the attempt's accounting record says about tampering (spec 003
/// section 3.5.1): `Clean` only when the record has a `tamperFindings` member
/// that is empty and both kinds of evidence were examined and observed
/// nothing. A kind nobody examined is `Unchecked`, never clean.
#[must_use]
pub fn tamper(chain: &Chain, run_id: &str, attempt: u32) -> Tamper {
    use crate::tamper::{Answer, Checked};
    let entries = chain.entries();
    let Some(accounting) = entries.iter().rfind(|e| {
        e.kind == Kind::Accounting
            && e.run_id == run_id
            && e.attempt == attempt
            && e.subject == crate::session::ACCOUNTING_SUBJECT
    }) else {
        return Tamper::Unchecked;
    };
    let Ok(Checked::Checked { findings, answers }) = crate::tamper::checked(&accounting.detail)
    else {
        return Tamper::Unchecked;
    };
    let kinds = answers.map(|a| [a.write_request, a.record_change]);
    if !findings.is_empty() || kinds.is_some_and(|k| k.contains(&Answer::Observed)) {
        Tamper::Found
    } else if kinds.is_some_and(|k| k == [Answer::NoneObserved; 2]) {
        Tamper::Clean
    } else {
        Tamper::Unchecked
    }
}
