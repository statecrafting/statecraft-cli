//! The local review verbs that launch nothing (spec 082): the acceptance
//! record `accept` appends, `review show`, `review decide`, `review land` and
//! `review hold`.
//!
//! Every rule here is an owning crate's. `statecraft_review` evaluates the
//! policy and forms the decision, `statecraft_run::review` appends the
//! records and says what is in force, and `crate::accept` recomputes the
//! candidate identity by the rule acceptance used. What this module adds is
//! the order of the refusals and the one object `review show` answers.
//!
//! None of these verbs reads GitHub. `review status <pr>` (spec 062) does,
//! and takes a pull-request number; every verb here takes `<path> <run-id>`.

use crate::application::{Context, Response, Usage, failed, registered};
use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use crate::slice;
use serde_json::{Value, json};
use statecraft_review::account;
use statecraft_review::check::{self, Declared};
use statecraft_review::decision::{self as verdicts, Decision};
use statecraft_review::policy::{self, Facts, Mode, Policy};
use statecraft_run::record::Chain;
use statecraft_run::review::{
    self, ACCEPTANCE_SUBJECT, Acceptance, Asked, DECISION_SUBJECT, DeliveryResult, Fold, Recorded,
};
use std::path::{Path, PathBuf};

/// A refusal: a precondition was not met, and nothing was written.
pub fn refused(reason: &str, detail: impl Into<String>) -> Response {
    let detail = detail.into();
    Answer::new(
        json!({ "outcome": "refused", "reason": reason, "detail": detail }),
        Exit::Refused,
        format!("refused: {reason}: {detail}\n"),
    )
}

/// The one reserved expectation value: nothing is in force (spec 126
/// section 3.1).
pub const NONE: &str = "none";

/// A stale expectation (spec 126 section 3.2): exit 2, error kind `stale`,
/// nothing appended, naming the expected and the current value and carrying
/// what is in force now.
fn stale(
    reason: &str,
    expected: &str,
    current: impl Into<Value>,
    in_force: Option<(&str, Value)>,
    detail: String,
) -> Response {
    let mut value = json!({
        "outcome": "refused",
        "reason": reason,
        "expected": expected,
        "current": current.into(),
        "detail": detail,
    });
    if let Some((member, view)) = in_force {
        value[member] = view;
    }
    Answer::new(
        value,
        Exit::Refused,
        format!("refused: {reason}: {detail}\n"),
    )
    .with_kind(ErrorKind::Stale)
}

/// Who decided, in words.
fn decider(by: &verdicts::Decider) -> String {
    match by {
        verdicts::Decider::Operator { name } => format!("operator {name}"),
        verdicts::Decider::Policy { layer, .. } => format!("the policy ({layer})"),
    }
}

/// An acceptance record as `review show` renders it.
fn acceptance_view(a: &Recorded<Acceptance>, stale: bool) -> Value {
    let mut value = serde_json::to_value(a).unwrap_or_default();
    value["stale"] = Value::from(stale);
    if a.detail.suite.is_none() {
        value["suite"] = Value::from("not-recorded");
    }
    if a.detail.scope.is_none() {
        value["scope"] = Value::from("not-recorded");
    }
    value
}

pub(crate) fn now(ctx: &Context<'_>) -> String {
    statecraft_environment::time::rfc3339_utc(ctx.clock.now_unix())
}

/// The `review` member of the declaration committed at a revision, with the
/// checks it declares and the policy it supplies.
#[derive(Debug, Clone)]
pub struct Committed {
    /// The checks the project declares.
    pub declared: Vec<Declared>,
    /// The decision policy.
    pub policy: Policy,
}

/// Read `project.review` at the run's base revision, never from the
/// candidate (constitution VII). A base without a declaration supplies
/// nothing: mode `operator`, every value defaulted.
///
/// # Errors
///
/// A revision that does not resolve, a declaration that does not parse, or a
/// malformed member, naming the entry.
pub fn committed(root: &Path, base: &str) -> Result<Committed, String> {
    let review = review_at(root, base)?;
    let declared = check::declared(review.as_ref())?;
    let policy = policy::parse(review.as_ref(), &declared)?;
    Ok(Committed { declared, policy })
}

/// The `project.review` member committed at `base`, as JSON; `None` when the
/// base holds no declaration or the declaration no such member.
///
/// # Errors
///
/// A revision that does not resolve or a declaration that does not parse.
pub fn review_at(root: &Path, base: &str) -> Result<Option<Value>, String> {
    const PATH: &str = statecraft_environment::manifest::MANIFEST_PATH;
    let git = |args: &[&str]| {
        statecraft_run::trusted_git::output(root, args)
            .map(|out| out.stdout)
            .map_err(|e| format!("{PATH} at {base}: {e}"))
    };
    let listed = git(&["ls-tree", "--name-only", base, "--", PATH])?;
    let review = if listed.iter().all(u8::is_ascii_whitespace) {
        None
    } else {
        let bytes = git(&["show", &format!("{base}:{PATH}")])?;
        let declaration: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("{PATH} at {base} does not parse as JSON: {e}"))?;
        declaration
            .get("project")
            .and_then(|p| p.get("review"))
            .cloned()
    };
    Ok(review)
}

/// The judge checks a run owes: those of its review list, and those the
/// policy requires. With neither, `spec-conformance`, defaulted.
#[must_use]
pub fn judge_checks(asked: &Asked, committed: Option<&Committed>) -> (Vec<String>, bool) {
    let declared = committed.map(|c| c.declared.as_slice()).unwrap_or_default();
    let mut checks: Vec<String> = asked
        .review
        .iter()
        .filter(|name| check::is_judge_check(name, declared))
        .cloned()
        .collect();
    for required in committed.iter().flat_map(|c| &c.policy.requires.value) {
        if !checks.contains(required) {
            checks.push(required.clone());
        }
    }
    if checks.is_empty() {
        (vec![check::SPEC_CONFORMANCE.to_string()], true)
    } else {
        (checks, false)
    }
}

/// A run's latest attempt and everything the record says about its review.
pub struct Loaded {
    /// The registration's stored root.
    pub root: PathBuf,
    /// The run record.
    pub chain: Chain,
    /// The run id.
    pub run_id: String,
    /// The latest attempt.
    pub attempt: statecraft_run::Attempt,
    /// How many of the run's attempts count against `rework.max_attempts`
    /// (spec 108 section 3.1): not the latest attempt's number.
    pub counted: u32,
    /// The review records.
    pub fold: Fold,
    /// The review list and judge count.
    pub asked: Asked,
    _lock: Option<statecraft_run::lock::Held>,
}

/// Resolve the target, take the repository lock when the verb writes (spec
/// 003 section 3.1.4 rule 7), and fold the run.
///
/// # Errors
///
/// The answer to give instead: an unregistered path, a held lock, a record
/// that does not open, or a run the record does not carry.
pub fn load(ctx: &Context<'_>, path: &Path, run_id: &str, write: bool) -> Result<Loaded, Response> {
    let root = registered(ctx.registry, path)?;
    let lock = if write {
        Some(
            statecraft_run::lock::try_acquire(ctx.home, &root)
                .map_err(|e| slice::lock_busy_answer(&e.to_string()).erase())?,
        )
    } else {
        None
    };
    let (chain, _) = Chain::open(ctx.home, &root).map_err(|e| failed(&e.to_string()))?;
    let run = statecraft_run::session::runs(&chain)
        .into_iter()
        .find(|r| r.id == run_id)
        .filter(|r| !r.attempts.is_empty());
    let Some(run) = run else {
        return Err(slice::no_such_run_answer(run_id).erase());
    };
    Ok(Loaded {
        _lock: lock,
        ..Loaded::of(root, chain, &run)
    })
}

impl Loaded {
    /// What the record says of `run`, which has an attempt.
    fn of(root: PathBuf, chain: Chain, run: &statecraft_run::Run) -> Loaded {
        Loaded {
            fold: review::fold(&chain, &run.id),
            asked: review::asked(&chain, &run.id),
            root,
            chain,
            run_id: run.id.clone(),
            attempt: run.attempts.last().expect("a run with an attempt").clone(),
            counted: run.counted_attempts(),
            _lock: None,
        }
    }

    /// The acceptance in force for the latest attempt.
    pub fn acceptance(&self) -> Option<&Recorded<Acceptance>> {
        self.fold.acceptance(self.attempt.number)
    }

    /// Refuse unless the acceptance in force reads `accepted` (section 3.3
    /// condition 2).
    ///
    /// # Errors
    ///
    /// `not-accepted`.
    pub fn accepted(&self) -> Result<&Recorded<Acceptance>, Response> {
        match self.acceptance() {
            Some(a) if a.detail.accepted() => Ok(a),
            Some(a) => Err(refused(
                "not-accepted",
                format!("the acceptance in force ({}) reads {}", a.id, a.detail.word),
            )),
            None => Err(refused(
                "not-accepted",
                "the attempt has no acceptance record (not-recorded); run `accept` to give it one",
            )),
        }
    }

    /// Refuse unless the candidate identity, recomputed now by the rule
    /// acceptance used, is the one the acceptance record names (section 3.3
    /// condition 3).
    ///
    /// # Errors
    ///
    /// `candidate-moved`.
    pub fn unmoved(
        &self,
        ctx: &Context<'_>,
        acceptance: &Recorded<Acceptance>,
    ) -> Result<(), Response> {
        let moved = |detail: String| refused("candidate-moved", detail);
        let workspace = statecraft_run::workspace::workspace_path(&self.root, &self.run_id);
        let now = crate::accept::candidate_now(
            &self.root,
            ctx.home,
            &workspace,
            &self.attempt.base_commit,
            &format!("{}/{}", self.run_id, self.attempt.number),
            self.attempt.candidate.as_ref(),
        )
        .map_err(|e| moved(format!("the candidate cannot be identified now: {e}")))?;
        let recorded = acceptance.detail.candidate.as_deref().unwrap_or_default();
        if now.sha != recorded {
            return Err(moved(format!(
                "{} names candidate {recorded}; the attempt's branch is now at {}",
                acceptance.id, now.sha
            )));
        }
        if !now.work_tree_clean {
            return Err(moved(format!(
                "the workspace no longer matches candidate {recorded}: {}",
                now.dirty_paths.join(", ")
            )));
        }
        Ok(())
    }

    /// Whether the acceptance in force is stale, and the candidate
    /// reference's head when there is a recorded candidate to compare it
    /// with (spec 005 section 3.4). Spec 084 section 3.7: the candidate is
    /// the commit the attempt recorded, named by its own reference; only an
    /// attempt that recorded none is read from its branch.
    ///
    /// # Errors
    ///
    /// `candidate-unreadable`: only a reference that is absent, or at another
    /// commit, makes the acceptance stale. One that cannot be read says
    /// nothing about where it points (spec 083 section 5, 2026-12-17).
    fn candidate_head(&self) -> Result<(bool, Option<String>), Response> {
        let branch = self
            .attempt
            .candidate
            .as_ref()
            .and_then(|c| c.reference.clone())
            .unwrap_or_else(|| format!("refs/heads/statecraft/{}/work", self.run_id));
        let recorded = self
            .acceptance()
            .and_then(|a| a.detail.candidate.as_deref());
        let head = match recorded {
            None => None,
            Some(_) => {
                statecraft_run::trusted_git::private_reference_if_present(&self.root, &branch)
                    .map_err(|error| {
                        refused(
                            "candidate-unreadable",
                            format!("the candidate reference {branch} cannot be read: {error}"),
                        )
                    })?
            }
        };
        let stale = recorded.is_some_and(|candidate| head.as_deref() != Some(candidate));
        Ok((stale, head))
    }

    /// The decision in force as `review show` reports it. A new candidate
    /// leaves the run undecided (section 3.6): a decision bound to a
    /// candidate the branch has left is not in force.
    fn decision_in_force(&self, stale: bool) -> Option<&Recorded<Decision>> {
        self.fold.decision(self.attempt.number).filter(|_| !stale)
    }

    /// Spec 126 sections 3.1 and 3.2, with spec 183 section 3.2's two more:
    /// compare each expectation given with the state now in force, in the
    /// order attempt, head, acceptance, verdicts, decision, before any other
    /// refusal. Nothing is read that no operand needs.
    ///
    /// # Errors
    ///
    /// `stale-attempt`, `stale-head`, `stale-acceptance`, `stale-verdicts` or
    /// `stale-decision`, error kind `stale`, carrying what is in force now; or
    /// `candidate-unreadable`, as `review show` refuses, when the candidate's
    /// reference cannot be read.
    fn expected(&self, expect: &Expect<'_>) -> Result<(), Response> {
        let n = self.attempt.number;
        let candidate = if expect.head.is_some() || expect.verdicts.is_some() {
            Some(self.candidate_head()?)
        } else {
            None
        };
        if let Some(given) = expect.attempt
            && given != n.to_string()
        {
            return Err(stale(
                "stale-attempt",
                given,
                n.to_string(),
                Some(("attempt", Value::from(n))),
                format!("expected attempt {given}; attempt {n} is the run's latest"),
            ));
        }
        if expect.acceptance.is_none()
            && expect.decision.is_none()
            && expect.head.is_none()
            && expect.verdicts.is_none()
        {
            return Ok(());
        }
        let (stale_candidate, head) = match candidate {
            Some(candidate) => candidate,
            None => self.candidate_head()?,
        };
        if let Some(given) = expect.head
            && head.as_deref() != Some(given)
        {
            return Err(stale(
                "stale-head",
                given,
                json!(head),
                None,
                format!(
                    "expected head {given}; current head is {}",
                    head.as_deref().unwrap_or("null")
                ),
            ));
        }
        if let Some(given) = expect.acceptance {
            let acceptance = self.acceptance();
            let current = acceptance.map_or(NONE, |a| a.digest.as_str());
            if given != current {
                let detail = match acceptance {
                    Some(a) => format!(
                        "expected acceptance {given}; {} ({}) is in force, digest {current}",
                        a.id, a.detail.word
                    ),
                    None => format!("expected acceptance {given}; the attempt has none"),
                };
                let view = acceptance.map_or(Value::from("not-recorded"), |a| {
                    acceptance_view(a, stale_candidate)
                });
                return Err(stale(
                    "stale-acceptance",
                    given,
                    current,
                    Some(("acceptance", view)),
                    detail,
                ));
            }
        }
        if let Some(given) = expect.verdicts {
            let current = verdicts_digest(&self.fold, n);
            if given != current {
                return Err(stale(
                    "stale-verdicts",
                    given,
                    current.as_str(),
                    None,
                    format!("expected verdicts {given}; current verdicts digest is {current}"),
                ));
            }
        }
        if let Some(given) = expect.decision {
            let decision = self.decision_in_force(stale_candidate);
            let current = decision.map_or(NONE, |d| d.digest.as_str());
            if given != current {
                let view =
                    decision.map(|d| ("decision", serde_json::to_value(d).unwrap_or_default()));
                let detail = match decision {
                    Some(d) => format!(
                        "expected decision {given}; {} ({}) by {} is in force, digest {current}",
                        d.id,
                        if d.detail.value == verdicts::Value::Land {
                            "land"
                        } else {
                            "hold"
                        },
                        decider(&d.detail.by)
                    ),
                    None => format!("expected decision {given}; no decision is in force"),
                };
                // `decision` is absent when none is in force (section 3.2).
                return Err(stale("stale-decision", given, current, view, detail));
            }
        }
        Ok(())
    }

    fn delivered(&self) -> Result<(), Response> {
        // Spec 087: what is refused here is a decision on a delivered
        // candidate that no failed outer result admits.
        if self.fold.delivery(self.attempt.number) == account::Delivery::None {
            Ok(())
        } else {
            Err(refused(
                "delivered",
                "delivery has begun for this candidate; a pull request is withdrawn where it lives",
            ))
        }
    }

    /// Spec 087 section 3.3: once delivery has begun, the one state a hold
    /// is admitted in is a `failed` outer result for the delivered head that
    /// no decision has answered. `None` before delivery.
    ///
    /// # Errors
    ///
    /// `delivered`, in every other state after delivery.
    fn after_delivery(&self) -> Result<Option<Recorded<DeliveryResult>>, Response> {
        let n = self.attempt.number;
        if self.fold.delivery(n) == account::Delivery::None {
            return Ok(None);
        }
        match self.fold.unanswered_failure(n) {
            Some(result) => Ok(Some(result.clone())),
            None => self.delivered().map(|()| None),
        }
    }

    fn record(&mut self, ctx: &Context<'_>, decision: &Decision) -> Response {
        let recorded = match review::append(
            &mut self.chain,
            &self.run_id,
            self.attempt.number,
            DECISION_SUBJECT,
            "decision",
            decision,
            &now(ctx),
        ) {
            Ok(recorded) => recorded,
            Err(e) => return failed(&e.to_string()),
        };
        let land = decision.value == verdicts::Value::Land;
        let mut summary = format!(
            "decision: {} ({})\n  {}\n",
            if land { "land" } else { "hold" },
            recorded.id,
            decision.reason
        );
        for unmet in &decision.unmet {
            let word = serde_json::to_value(unmet.condition).unwrap_or_default();
            summary.push_str(&format!(
                "  unmet: {}{}\n",
                word.as_str().unwrap_or_default(),
                unmet
                    .check
                    .as_ref()
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default()
            ));
        }
        let exit = if land { Exit::Ok } else { Exit::Finding };
        Answer::new(json!({ "decision": recorded }), exit, summary)
    }
}

/// Append the acceptance `accept` formed to the run record (spec 082 section
/// 3.5), and name the record in the answer. A refused `accept` (exit 2), a
/// failure and a usage error append nothing, as before.
pub fn record_acceptance(
    ctx: &Context<'_>,
    root: &Path,
    run_id: &str,
    mut answer: Response,
    formed: &crate::accept::Formed,
) -> Response {
    let Some(word) = answer.value.get("acceptance").and_then(Value::as_str) else {
        return answer;
    };
    if !matches!(answer.exit, Exit::Ok | Exit::Finding) {
        return answer;
    }
    let _lock = match statecraft_run::lock::try_acquire(ctx.home, root) {
        Ok(held) => held,
        Err(e) => return slice::lock_busy_answer(&e.to_string()).erase(),
    };
    let mut chain = match Chain::open(ctx.home, root) {
        Ok((chain, _)) => chain,
        Err(e) => return failed(&e.to_string()),
    };
    let Some(attempt) = statecraft_run::session::runs(&chain)
        .into_iter()
        .find(|r| r.id == run_id)
        .and_then(|r| r.attempts.last().cloned())
    else {
        return answer;
    };
    let receipt = answer.value.get("receipt").filter(|r| r.is_object());
    let candidate = formed.candidate.clone().or_else(|| {
        receipt
            .and_then(|r| r.get("candidate"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let tree = candidate.as_ref().and_then(|sha| {
        let out =
            statecraft_run::trusted_git::output(root, &["rev-parse", &format!("{sha}^{{tree}}")])
                .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    });
    let reason = &answer.value["reason"];
    let acceptance = Acceptance {
        word: word.to_string(),
        reason: reason
            .get("reviseWord")
            .or_else(|| reason.get("reason"))
            .or(Some(reason))
            .and_then(Value::as_str)
            .map(str::to_string),
        candidate,
        tree,
        base: attempt.base_commit.clone(),
        policy_digest: formed.policy_digest.clone(),
        receipt_digest: receipt.map(|r| {
            statecraft_environment::digest::digest_bytes(&serde_json::to_vec(r).unwrap_or_default())
        }),
        authority_paths: formed.authority_paths.clone(),
        contract: answer.value.get("contract").cloned().unwrap_or(Value::Null),
        delivery_check: formed.delivery_check.clone(),
        suite: formed.suite.as_ref().map(|checks| {
            checks
                .iter()
                .map(statecraft_acceptance::independence::Check::entry)
                .collect()
        }),
        scope: formed.scope.clone(),
    };
    // Spec 138 section 3.2: the tails are kept, flushed, before the record
    // naming them is appended; a tail that cannot be kept appends nothing.
    let tails_dir = review::output_dir(ctx.home, root, run_id, attempt.number);
    let mut kept: Vec<(String, &statecraft_run::review::Streams)> = formed
        .suite
        .iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, check)| Some(((index + 1).to_string(), check.streams.as_ref()?)))
        .collect();
    if let Some(streams) = formed
        .delivery_check
        .as_ref()
        .and_then(|c| c.streams.as_ref())
    {
        kept.push((crate::accept::DELIVERY_STEM.to_string(), streams));
    }
    if let Err(error) = crate::accept::write_tails(&tails_dir, &kept) {
        return failed(&error);
    }
    match review::append(
        &mut chain,
        run_id,
        attempt.number,
        ACCEPTANCE_SUBJECT,
        "acceptance",
        &acceptance,
        &now(ctx),
    ) {
        Ok(recorded) => {
            answer.summary.push_str(&format!(
                "  recorded as {} ({})\n",
                recorded.id, recorded.digest
            ));
            answer.value["acceptanceRecord"] =
                json!({ "id": recorded.id, "digest": recorded.digest });
            let named = matches!(
                acceptance.reason.as_deref(),
                Some("suite-did-not-pass" | "delivery-check-did-not-pass")
            );
            if let Some(lines) = named
                .then(|| crate::accept::unpassed_lines(&tails_dir, &acceptance))
                .flatten()
            {
                answer.summary.push_str(&lines);
            }
            answer
        }
        Err(e) => failed(&e.to_string()),
    }
}

/// `review show <path> <run-id> --output <n|delivery-check>` (spec 138
/// section 3.4): print the two tails of one check, and only bytes that match
/// the record. With `json` it prints nothing more than the record.
///
/// # Errors
///
/// [`Usage`] when no run id was given.
pub fn show_output(
    ctx: &Context<'_>,
    path: &Path,
    run_id: Option<&str>,
    operand: &str,
    json: bool,
) -> Result<Response, Usage> {
    use crate::accept::{DELIVERY_STEM, TailFile, read_tail};
    let Some(run_id) = run_id else {
        return Err(Usage(
            "usage: review show <path> <run-id> [--output <n|delivery-check>]".to_string(),
        ));
    };
    let l = match load(ctx, path, run_id, false) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let record = l.acceptance().map(|a| &a.detail);
    let (stem, output) = if operand == DELIVERY_STEM {
        (
            DELIVERY_STEM.to_string(),
            record
                .and_then(|a| a.delivery_check.as_ref())
                .map(|c| c.output.as_deref()),
        )
    } else {
        let entry = operand
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1)
            .and_then(|n| {
                record
                    .and_then(|a| a.suite.as_ref())
                    .and_then(|suite| suite.get(n - 1))
            });
        (
            operand.parse::<usize>().unwrap_or(0).to_string(),
            entry.map(|e| e.output.as_ref()),
        )
    };
    let Some(output) = output else {
        return Ok(refused(
            "no-such-entry",
            format!("`{operand}` names no entry of the acceptance in force"),
        ));
    };
    let Some(output) = output else {
        return Ok(refused(
            "no-output",
            format!("`{operand}` kept no output: the check passed or did not run to an exit"),
        ));
    };
    let dir = review::output_dir(ctx.home, &l.root, run_id, l.attempt.number);
    let mut text = String::new();
    let mut findings = Vec::new();
    for (stream, recorded) in [("stdout", &output.stdout), ("stderr", &output.stderr)] {
        match read_tail(&dir.join(format!("{stem}.{stream}")), recorded) {
            TailFile::Matches(bytes) => {
                text.push_str(&format!(
                    "== {stream} ({} of {} bytes) ==\n{}",
                    recorded.kept,
                    recorded.bytes,
                    String::from_utf8_lossy(&bytes)
                ));
                if !bytes.ends_with(b"\n") {
                    text.push('\n');
                }
            }
            TailFile::Missing => findings.push(format!("{stream} tail missing")),
            TailFile::Mismatch => findings.push(format!("{stream} tail does not match the record")),
        }
    }
    if !findings.is_empty() {
        let detail = findings.join("; ");
        return Ok(Answer::new(
            json!({ "outcome": "finding", "reason": "tail-unreadable", "detail": detail }),
            Exit::Finding,
            format!("{detail}\n"),
        ));
    }
    if json {
        return show(ctx, path, Some(run_id));
    }
    Ok(Answer::new(json!({ "output": operand }), Exit::Ok, text))
}

/// Where a run's latest attempt stands: what `review show` answers for one
/// run and `review list` for each.
struct Position<'a> {
    checks: Vec<String>,
    defaulted: bool,
    owed: Vec<review::Owed>,
    acceptance: Option<&'a Recorded<Acceptance>>,
    stale: bool,
    head: Option<String>,
    decision: Option<&'a Recorded<Decision>>,
    delivery: account::Delivery,
    bound: u8,
    next: account::Next,
    reason: Option<account::Reason>,
}

/// Work out [`Position`] under the declaration committed at the attempt's
/// base.
///
/// # Errors
///
/// `candidate-unreadable`.
fn position<'a>(
    l: &'a Loaded,
    committed: Result<&Committed, &String>,
) -> Result<Position<'a>, Response> {
    let n = l.attempt.number;
    let (checks, defaulted) = judge_checks(&l.asked, committed.ok());
    let owed = l.fold.owed(n, &checks, l.asked.judges);
    let acceptance = l.acceptance();
    let (stale, head) = l.candidate_head()?;
    let decision = l.decision_in_force(stale);
    let delivery = l.fold.delivery(n);
    let bound = committed.map_or(policy::ATTEMPT_BOUND, |c| c.policy.max_attempts.value);
    let (next, reason) = account::answer(&account::Situation {
        acceptance: match acceptance {
            Some(_) if stale => account::Acceptance::Absent,
            Some(a) if a.detail.accepted() => account::Acceptance::Accepted,
            Some(_) => account::Acceptance::NotAccepted,
            None => account::Acceptance::Absent,
        },
        slot_owed: owed.iter().any(|o| !o.exhausted()),
        policy_decides: committed.is_ok_and(|c| c.policy.mode.value == Mode::Policy),
        decided: match decision.map(|d| &d.detail) {
            None => account::Decided::Undecided,
            Some(d) if d.value == verdicts::Value::Land => account::Decided::Land,
            Some(d) => account::Decided::Hold {
                carries: d.carried().next().is_some(),
            },
        },
        // Spec 108 section 3.2: the counted attempts, not the ordinal.
        attempts: l.counted,
        max_attempts: u32::from(bound),
        delivery,
        // This verb reads no remote, so it never knows a pull request ended
        // before `land record` says so.
        ended_unrecorded: false,
        authority_change: acceptance.is_some_and(|a| a.detail.authority_change()),
        outer: l.fold.outer(n),
        redelivery_decides: committed.is_ok_and(|c| c.policy.redelivery.value == Mode::Policy),
        // Spec 106 section 3.1: an attempt that ended any other way than
        // `completed` is a person's, before anything is accepted for it.
        attempt_completed: l
            .attempt
            .outcome
            .is_none_or(|o| o == statecraft_run::attempt::Outcome::Completed),
    });
    Ok(Position {
        checks,
        defaulted,
        owed,
        acceptance,
        stale,
        head,
        decision,
        delivery,
        bound,
        next,
        reason,
    })
}

/// A delivery's state, in the word every answer uses.
fn delivery_word(delivery: account::Delivery) -> &'static str {
    match delivery {
        account::Delivery::None => "none",
        account::Delivery::Begun => "begun",
        account::Delivery::Opened => "opened",
        account::Delivery::Merged => "merged",
        account::Delivery::Closed => "closed",
    }
}

/// The latest record of one effect of the attempt that is not an intent.
fn delivered_by(l: &Loaded, effect: review::Effect) -> Option<&Recorded<review::Delivery>> {
    l.fold.deliveries.iter().rfind(|d| {
        d.attempt == l.attempt.number && d.detail.effect == effect && d.detail.state != "intent"
    })
}

/// `review list <path>` (spec 125 section 3.3): for every run, in `run
/// list`'s order, where `review show` would say it stands. Writes nothing.
pub fn list(ctx: &Context<'_>, path: &Path) -> Response {
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return answer,
    };
    let mut chain = match Chain::read(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return failed(&e.to_string()),
    };
    // Many runs start at one base, and each read of it asks Git twice.
    let mut bases: std::collections::BTreeMap<String, Result<Committed, String>> =
        std::collections::BTreeMap::new();
    let mut rows = Vec::new();
    let mut summary = String::new();
    for run in statecraft_run::session::runs(&chain) {
        let Some(latest) = run.attempts.last() else {
            summary.push_str(&format!("{:<20} no attempt\n", run.id));
            rows.push(json!({ "run": run.id, "attempt": null, "unanswered": "no-attempt" }));
            continue;
        };
        let committed = bases
            .entry(latest.base_commit.clone())
            .or_insert_with(|| committed(&root, &latest.base_commit));
        let l = Loaded::of(root.clone(), chain, &run);
        let row = match position(&l, committed.as_ref()) {
            Ok(position) => row(&l, &position),
            Err(answer) => json!({
                "run": run.id,
                "attempt": latest.number,
                "outcome": latest.outcome.map(|o| o.word()),
                "unanswered": answer.value["reason"],
            }),
        };
        let word = |key: &str| row[key].as_str().unwrap_or_default().to_string();
        summary.push_str(&format!(
            "{:<20} attempt {:<3} {:<12} {}{}\n",
            run.id,
            latest.number,
            latest.outcome.map_or("live", |o| o.word()),
            word("next") + &word("unanswered"),
            row["nextReason"]
                .as_str()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default(),
        ));
        rows.push(row);
        chain = l.chain;
    }
    if rows.is_empty() {
        summary.push_str("no runs recorded\n");
    }
    Answer::new(json!({ "runs": rows }), Exit::Ok, summary)
}

/// One run's row of `review list`.
fn row(l: &Loaded, p: &Position<'_>) -> Value {
    let opened = delivered_by(l, review::Effect::PullRequest);
    let ended = delivered_by(l, review::Effect::End);
    let fact = |d: Option<&Recorded<review::Delivery>>, key: &str| {
        d.and_then(|d| d.detail.facts.get(key).cloned())
    };
    let mut row = json!({
        "run": l.run_id,
        "attempt": l.attempt.number,
        "outcome": l.attempt.outcome.map(|o| o.word()),
        "next": p.next,
        "acceptance": match p.acceptance {
            None => Value::from("not-recorded"),
            Some(a) => json!({
                "word": a.detail.word, "id": a.id, "stale": p.stale, "at": a.at,
            }),
        },
        "decision": p.decision.map(|d| json!({
            "value": d.detail.value, "by": d.detail.by, "id": d.id, "at": d.at,
        })),
        "delivery": {
            "state": delivery_word(p.delivery),
            "pullRequest": fact(opened, "number"),
            "url": fact(opened, "url"),
            "mergeCommit": fact(ended, "mergeCommit"),
            "openedAt": opened.map(|d| &d.at),
            "endedAt": ended.map(|d| &d.at),
        },
        "attempts": { "count": l.counted, "bound": p.bound },
    });
    if let Some(reason) = p.reason {
        row["nextReason"] = serde_json::to_value(reason).unwrap_or_default();
    }
    row
}

/// The one word `review show` and [`verdicts_digest`] give a standing.
fn standing_word(standing: &policy::Standing) -> &'static str {
    if standing.counts {
        "counted"
    } else if standing.holds {
        "holds"
    } else {
        "superseded"
    }
}

/// Spec 183 section 3.1: SHA-256 over one line per verdict record of the
/// attempt, in record order, of its digest and its standing; [`NONE`] when
/// there is no verdict record.
fn verdicts_digest(fold: &Fold, attempt: u32) -> String {
    let mut lines = String::new();
    for (record, standing) in fold
        .verdicts
        .iter()
        .filter(|v| v.attempt == attempt)
        .zip(fold.standings(attempt))
    {
        lines.push_str(&record.digest);
        lines.push(' ');
        lines.push_str(standing_word(&standing));
        lines.push('\n');
    }
    if lines.is_empty() {
        NONE.to_string()
    } else {
        statecraft_environment::digest::digest_bytes(lines.as_bytes())
    }
}

/// `review show <path> <run-id>`: the account of section 3.11. Writes
/// nothing.
///
/// # Errors
///
/// [`Usage`] when no run id was given.
pub fn show(ctx: &Context<'_>, path: &Path, run_id: Option<&str>) -> Result<Response, Usage> {
    let Some(run_id) = run_id else {
        return Err(Usage("usage: review show <path> <run-id>".to_string()));
    };
    let l = match load(ctx, path, run_id, false) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let n = l.attempt.number;
    let committed = committed(&l.root, &l.attempt.base_commit);
    let Position {
        checks,
        defaulted,
        owed,
        acceptance,
        stale,
        head,
        decision,
        delivery,
        bound,
        next,
        reason,
    } = match position(&l, committed.as_ref()) {
        Ok(position) => position,
        Err(answer) => return Ok(answer),
    };

    let standings = l.fold.standings(n);
    let verdicts: Vec<Value> = l
        .fold
        .verdicts
        .iter()
        .filter(|v| v.attempt == n)
        .zip(&standings)
        .map(|(record, standing)| {
            let mut value = serde_json::to_value(record).unwrap_or_default();
            value["standing"] = Value::from(standing_word(standing));
            value
        })
        .collect();
    let tamper = match review::tamper(&l.chain, run_id, n) {
        policy::Tamper::Clean => "clean",
        policy::Tamper::Found => "found",
        policy::Tamper::Unchecked => "unchecked",
    };
    let verdicts_digest = verdicts_digest(&l.fold, n);
    let mut review_list = vec![json!({
        "name": check::ACCEPTANCE,
        "state": if acceptance.is_some() && !stale { "returned" } else { "missing" },
    })];
    for name in &checks {
        let missing = owed.iter().any(|o| &o.check == name);
        review_list.push(json!({
            "name": name,
            "state": if missing { "missing" } else { "returned" },
            "defaulted": defaulted,
        }));
    }
    let next_word = serde_json::to_value(next).unwrap_or_default();
    let fact = |effect: review::Effect, key: &str| {
        delivered_by(&l, effect).and_then(|d| d.detail.facts.get(key).cloned())
    };
    let mut value = json!({
        "run": run_id,
        "attempt": n,
        "acceptance": match acceptance {
            Some(a) => acceptance_view(a, stale),
            None => Value::from("not-recorded"),
        },
        "candidate": acceptance.and_then(|a| a.detail.candidate.as_ref()).map(|identity| json!({
            "identity": identity,
            "tree": acceptance.and_then(|a| a.detail.tree.clone()),
            "branchHead": head,
        })),
        "reviewList": review_list,
        "judges": l.asked.judges,
        "owed": owed,
        "verdicts": verdicts,
        "verdictsDigest": verdicts_digest,
        "tamper": tamper,
        "decision": decision,
        "policy": match &committed {
            Ok(c) => serde_json::to_value(&c.policy).unwrap_or_default(),
            Err(e) => json!({ "malformed": e }),
        },
        "attempts": { "count": l.counted, "bound": bound },
        "delivery": {
            "state": delivery_word(delivery),
            "pullRequest": fact(review::Effect::PullRequest, "number"),
            "url": fact(review::Effect::PullRequest, "url"),
            "mergeCommit": fact(review::Effect::End, "mergeCommit"),
            // Spec 087 section 3.3: the outer result for the delivered head.
            "result": l.fold.outer_result(n),
            "records": l.fold.deliveries.iter().filter(|d| d.attempt == n).collect::<Vec<_>>(),
        },
        "next": next_word,
    });
    // Spec 083 section 3.14: present exactly when `next` is `operator`.
    if let Some(reason) = reason {
        value["nextReason"] = serde_json::to_value(reason).unwrap_or_default();
    }
    let mut summary = format!(
        "run {run_id} attempt {n}, {} of at most {bound} counted\n",
        l.counted
    );
    summary.push_str(&format!(
        "  tamper      {tamper}\n  verdictsDigest {verdicts_digest}\n"
    ));
    summary.push_str(&match acceptance {
        Some(a) => format!(
            "  acceptance  {} ({}){}\n",
            a.detail.word,
            a.id,
            if stale { ", stale" } else { "" }
        ),
        None => "  acceptance  not-recorded\n".to_string(),
    });
    // Spec 128 section 3.6: the canvas row "Scope held".
    if let Some(a) = acceptance {
        let line = a.detail.scope.as_ref().map(|scope| scope.line());
        summary.push_str(&format!(
            "  Scope: {}\n",
            line.as_deref().unwrap_or("not recorded")
        ));
    }
    // Spec 138 section 3.4: the first check that did not pass, and where its
    // tails are, when they still match the record.
    if let Some(a) = acceptance.filter(|a| !a.detail.accepted()) {
        let dir = review::output_dir(ctx.home, &l.root, run_id, n);
        if let Some(lines) = crate::accept::unpassed_lines(&dir, &a.detail) {
            summary.push_str(&lines);
        }
    }
    for entry in value["reviewList"].as_array().into_iter().flatten().skip(1) {
        summary.push_str(&format!(
            "  check       {} {}\n",
            entry["name"].as_str().unwrap_or_default(),
            entry["state"].as_str().unwrap_or_default()
        ));
    }
    summary.push_str(&match decision {
        Some(d) => format!(
            "  decision    {} ({})\n",
            if d.detail.value == verdicts::Value::Land {
                "land"
            } else {
                "hold"
            },
            d.id
        ),
        None => "  decision    none in force\n".to_string(),
    });
    summary.push_str(&format!(
        "  delivery    {}\n  next        {}{}\n",
        value["delivery"]["state"].as_str().unwrap_or_default(),
        next_word.as_str().unwrap_or_default(),
        value["nextReason"]
            .as_str()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default()
    ));
    let exit = if decision.is_some_and(|d| d.detail.value == verdicts::Value::Land) {
        Exit::Ok
    } else {
        Exit::Finding
    };
    Ok(Answer::new(value, exit, summary))
}

/// `review decide <path> <run-id>`: evaluate the committed policy and record
/// its decision. Exit 0 for `land`, 1 for `hold`.
///
/// # Errors
///
/// [`Usage`] when no run id was given.
pub fn decide(ctx: &Context<'_>, path: &Path, run_id: Option<&str>) -> Result<Response, Usage> {
    let Some(run_id) = run_id else {
        return Err(Usage("usage: review decide <path> <run-id>".to_string()));
    };
    let mut l = match load(ctx, path, run_id, true) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let n = l.attempt.number;
    let committed = match committed(&l.root, &l.attempt.base_commit) {
        Ok(c) => c,
        Err(e) => return Ok(refused("malformed-policy", e)),
    };
    if committed.policy.mode.value == Mode::Operator {
        return Ok(refused(
            "operator-required",
            "the declaration committed at the run's base gives no policy the decision; \
             `review land` or `review hold` records a named operator's",
        ));
    }
    match l.after_delivery() {
        Err(answer) => return Ok(answer),
        Ok(None) => {}
        Ok(Some(_)) if committed.policy.redelivery.value == Mode::Operator => {
            return Ok(refused(
                "operator-required",
                "the outer gate failed the delivered head, and the declaration committed at the \
                 run's base gives no policy the hold (project.review.redelivery); `review hold` \
                 records a named operator's",
            ));
        }
        Ok(Some(result)) => {
            let decision =
                verdicts::delivery_hold(&committed.policy, l.fold.binding(n), &failed_of(&result));
            return Ok(l.record(ctx, &decision));
        }
    }
    if let Some(d) = l.fold.decision(n).filter(|d| d.detail.by_operator()) {
        return Ok(refused(
            "operator-decided",
            format!(
                "{} is an operator's decision; the policy does not replace it",
                d.id
            ),
        ));
    }
    // A candidate acceptance withheld for an authority change is the one
    // acceptance that is not `accepted` and still gets a decision: the
    // policy holds it, naming the condition (section 3.13).
    let acceptance = match l.acceptance() {
        Some(a) if a.detail.word == "failed" && a.detail.authority_change() => a.clone(),
        _ => match l.accepted() {
            Ok(a) => a.clone(),
            Err(answer) => return Ok(answer),
        },
    };
    if let Err(answer) = l.unmoved(ctx, &acceptance) {
        return Ok(answer);
    }
    let standings = l.fold.standings(n);
    let waived = l.fold.waived(n);
    let evaluation = policy::evaluate(
        &committed.policy,
        &Facts {
            tamper: review::tamper(&l.chain, run_id, n),
            authority_change: acceptance.detail.authority_change(),
            standings: &standings,
            waived: &waived,
        },
    );
    let decision =
        verdicts::by_policy(&committed.policy, evaluation, l.fold.binding(n), &standings);
    Ok(l.record(ctx, &decision))
}

/// The hold's view of an outer result (spec 087 section 3.3).
fn failed_of(result: &Recorded<DeliveryResult>) -> verdicts::Failed<'_> {
    verdicts::Failed {
        result: &result.id,
        findings: &result.detail.findings,
        failed_checks: &result.detail.failed_checks,
    }
}

/// What an operator's decision verb was given.
pub struct Operands<'a> {
    /// The target.
    pub path: &'a Path,
    /// The run.
    pub run_id: Option<&'a str>,
    /// Who decides.
    pub operator: Option<&'a str>,
    /// Why.
    pub reason: &'a str,
    /// `review hold --finding`: the findings a rework carries.
    pub findings: &'a [String],
    /// What the caller saw (spec 126).
    pub expect: Expect<'a>,
}

/// The expected-state operands of `review land` and `review hold` (spec 126
/// section 3.1), each as given; `None` where it was not given. A value is
/// compared as an exact string, and [`NONE`] is the one reserved word. Spec
/// 183 section 3.2 adds the head and the verdicts, on `review land` alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct Expect<'a> {
    /// `--expect-attempt <n>`.
    pub attempt: Option<&'a str>,
    /// `--expect-head <commit>`.
    pub head: Option<&'a str>,
    /// `--expect-verdicts <digest|none>`.
    pub verdicts: Option<&'a str>,
    /// `--expect-acceptance <record-digest|none>`.
    pub acceptance: Option<&'a str>,
    /// `--expect-decision <record-digest|none>`.
    pub decision: Option<&'a str>,
}

fn named<'a>(op: &Operands<'a>, usage: &str) -> Result<(&'a str, &'a str), Usage> {
    match (op.run_id, op.operator) {
        (Some(run), Some(operator)) => Ok((run, operator)),
        _ => Err(Usage(usage.to_string())),
    }
}

fn stated(operator: &str, reason: &str) -> Result<(), Response> {
    if operator.trim().is_empty() || reason.trim().is_empty() {
        return Err(refused(
            "operator-and-reason-required",
            "an operator's decision names who made it and why; neither may be empty",
        ));
    }
    Ok(())
}

/// `review land <path> <run-id> <operator> <reason...>`: record an
/// operator's `land`. An operator may land over findings, over a
/// `no-verdict` and with no judge run at all; an operator cannot land what
/// acceptance did not accept.
///
/// # Errors
///
/// [`Usage`] when the run id or the operator is missing.
pub fn land(ctx: &Context<'_>, op: &Operands<'_>) -> Result<Response, Usage> {
    let (run_id, operator) = named(
        op,
        "usage: review land <path> <run-id> <operator> <reason...>",
    )?;
    let mut l = match load(ctx, op.path, run_id, true) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let n = l.attempt.number;
    let checked = l
        .expected(&op.expect)
        .and_then(|()| stated(operator, op.reason))
        .and_then(|()| l.delivered())
        .and_then(|()| l.accepted().cloned())
        .and_then(|acceptance| l.unmoved(ctx, &acceptance));
    if let Err(answer) = checked {
        return Ok(answer);
    }
    let committed = committed(&l.root, &l.attempt.base_commit).ok();
    let (required, _) = judge_checks(&l.asked, committed.as_ref());
    let decision = verdicts::operator_land(
        operator,
        op.reason,
        l.fold.binding(n),
        &l.fold.standings(n),
        &required,
    );
    Ok(l.record(ctx, &decision))
}

/// `review hold <path> <run-id> <operator> <reason...> [--finding <id>]...`:
/// record an operator's `hold`. It requires only that the attempt exists.
///
/// # Errors
///
/// [`Usage`] when the run id or the operator is missing.
pub fn hold(ctx: &Context<'_>, op: &Operands<'_>) -> Result<Response, Usage> {
    let (run_id, operator) = named(
        op,
        "usage: review hold <path> <run-id> <operator> <reason...> [--finding <id>]...",
    )?;
    let mut l = match load(ctx, op.path, run_id, true) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let n = l.attempt.number;
    let failure = match l
        .expected(&op.expect)
        .and_then(|()| stated(operator, op.reason))
        .and_then(|()| l.after_delivery())
    {
        Ok(failure) => failure,
        Err(answer) => return Ok(answer),
    };
    let held = match &failure {
        // Spec 087 section 3.3: on a failed delivery, `--finding` selects
        // among the outer result's findings.
        Some(result) => verdicts::operator_delivery_hold(
            operator,
            op.reason,
            l.fold.binding(n),
            &failed_of(result),
            op.findings,
        ),
        None => verdicts::operator_hold(
            operator,
            op.reason,
            l.fold.binding(n),
            &l.fold.standings(n),
            op.findings,
        ),
    };
    let decision = match held {
        Ok(decision) => decision,
        Err(unknown) => {
            return Ok(refused(
                "unknown-finding",
                format!(
                    "no verdict that counts or holds for this candidate has a finding `{unknown}`"
                ),
            ));
        }
    };
    let mut answer = l.record(ctx, &decision);
    // An operator's hold is what was asked for: recorded, exit 0.
    answer.exit = Exit::Ok;
    Ok(answer)
}
