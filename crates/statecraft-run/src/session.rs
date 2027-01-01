//! One run, from intent to outcome, and the fold that reads runs back.
//!
//! Added by spec `006`'s additive `extends` edge on this crate. Spec 006
//! section 3.2 forbids a command from being a second implementation, and spec
//! 006 section 3.11 gives that its practical form: when a verb needs something
//! the owning library does not expose, the entry point is added **here** and the
//! binding calls it.
//!
//! # Why this is two halves and not one call
//!
//! The adapter is spec 004's, in a crate that depends on this one, so this crate
//! cannot call it. [`begin`] does everything before the child exists (resolve
//! the base, refuse a second live attempt, prepare the workspace, make the
//! intent durable) and [`conclude`] does everything after it is gone (decide the
//! outcome from the supervisor's own accounting and record it). The supervision
//! between them is the caller's, and it is the only thing the caller does.
//!
//! # Concluding an attempt does not release the workspace
//!
//! [`crate::workspace::release`] exists and its own words are "used when a run
//! ends; never during one". Concluding an **attempt** is not a run ending: spec
//! 003 section 3.4 makes a retry an appended attempt of the same run, and
//! [`crate::workspace::prepare`] is idempotent by run identity precisely so the
//! retry finds the workspace it left. Releasing here would break that, and it
//! was measured doing so: the worktree went away, the branch `release` created
//! did not, and the next attempt could not prepare. So the workspace is
//! retained and the outcome record says so.
//!
//! Nothing here reads memory as an authority: [`runs`] folds the record, which
//! is spec 003 section 3.3's rule, and [`begin`] reads the fold to find a live
//! attempt rather than trusting the process that is asking.

use crate::attempt::{Attempt, EndedBy, Outcome, Run};
use crate::record::{Chain, Entry, Identity, Kind};
use crate::refusal::{Accounting, decide_with_denials};
use crate::workspace::{self, Workspace, WorkspaceError};
use serde::{Deserialize, Serialize};
use statecraft_environment::time::{Clock, rfc3339_utc};
use std::path::Path;

/// Fold the record into every run it describes, oldest first.
///
/// Spec 006 section 3.9: inspection reads **nothing else**. Not the filesystem,
/// not the prepared worktree, not the adapter's transcript, and not memory
/// carried from an earlier command in the same process. The parameter is a
/// chain and there is no other one, which is how that is structural here rather
/// than a promise in prose.
pub fn runs(chain: &Chain) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (position, entry) in chain.positioned_entries() {
        let at = || chain.records()[position].timestamp.clone();
        // Spec 050: a halt entry is about the repository, not a run, and the
        // halt fold is its only reader. Spec 053: so is a control grant.
        // Spec 130 section 3.3: so is a ratification record. Spec 126
        // section 3.4: so is a stale halt request.
        if matches!(entry.kind, Kind::Halt | Kind::Ratification)
            || crate::input::is_repository_record(&entry)
            || crate::halt::is_stale_request_record(&entry)
        {
            continue;
        }
        let run = match out.iter_mut().find(|r| r.id == entry.run_id) {
            Some(r) => r,
            None => {
                out.push(Run::new(&entry.run_id));
                out.last_mut().expect("just pushed")
            }
        };
        match entry.kind {
            Kind::Intent if entry.subject == INTENT_SUBJECT => {
                let base = entry
                    .detail
                    .get("baseCommit")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                // An intent for an attempt number already folded is not a
                // second attempt: the record is append-only and a replayed
                // intent must not multiply what it describes.
                if !run.attempts.iter().any(|a| a.number == entry.attempt) {
                    run.append_recorded(entry.attempt, base);
                    // Section 3.1.4 rule 5. An intent without the key predates
                    // the section and stays not recorded.
                    let admission: Option<crate::work::Admission> = entry
                        .detail
                        .get("admission")
                        .and_then(|v| serde_json::from_value(v.clone()).ok());
                    if let Some(a) = run.attempts.last_mut() {
                        if let Some(crate::work::Admission::Override(o)) = &admission {
                            a.admitted_by_override = Some(o.clone());
                        }
                        if let Some(crate::work::Admission::Policy { source, .. }) = &admission {
                            a.policy_was_declared = source == "declared";
                        }
                        a.admission = admission;
                        a.started_at = Some(at());
                    }
                }
            }
            // Spec 003 section 3.6.1 rule 4. Only a reconciliation written
            // under that section counts; an older shape releases nothing.
            Kind::Reconciliation => {
                if let Some(r) = crate::reconcile::read(&entry)
                    && let Some(a) = run.attempts.iter_mut().find(|a| a.number == entry.attempt)
                    && a.outcome.is_none()
                {
                    if r.conclusive() {
                        a.outcome = Some(Outcome::Interrupted);
                        a.ended = Some((at(), EndedBy::Reconciliation));
                    }
                    a.reconciliation = Some(r);
                }
            }
            Kind::Outcome if entry.subject == OUTCOME_SUBJECT => {
                if let Some(word) = entry.detail.get("outcome").and_then(|v| v.as_str())
                    && let Some(outcome) = outcome_from_word(word)
                    && let Some(a) = run.attempts.iter_mut().find(|a| a.number == entry.attempt)
                {
                    // Written once. A second outcome record for a
                    // concluded attempt is ignored rather than allowed
                    // to rewrite one.
                    if a.outcome.is_none() {
                        a.outcome = Some(outcome);
                        a.ended = Some((at(), EndedBy::Outcome));
                        // Spec 013 section 3.7: written with the outcome, so
                        // read with it, once.
                        a.witness_posture = entry
                            .detail
                            .get("witnessPosture")
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        // Spec 084 section 3.6: written with the outcome too.
                        a.candidate = crate::candidate::Record::from_detail(&entry.detail);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The subject an intent record carries.
pub const INTENT_SUBJECT: &str = "prepare-workspace";

/// The subject an outcome record carries.
pub const OUTCOME_SUBJECT: &str = "attempt";

/// The subject the supervisor's own accounting record carries.
pub const ACCOUNTING_SUBJECT: &str = "refusals";

fn outcome_from_word(word: &str) -> Option<Outcome> {
    Outcome::all().into_iter().find(|o| o.word() == word)
}

/// Why a run could not begin or conclude.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The repository already has a live attempt.
    ///
    /// Spec 003 section 3.7: one live attempt per registered repository, with
    /// the workspace as the lock. The refusal **names** the live attempt,
    /// because "something else is running" is not something an operator can act
    /// on.
    #[error(
        "run {run_id} attempt {attempt} is live in this repository; \
         one live attempt per repository, so this is refused and nothing was prepared"
    )]
    LiveAttempt {
        /// The run that holds the lock.
        run_id: String,
        /// Its live attempt's number.
        attempt: u32,
    },
    /// The exact execution boundary could not be admitted before an attempt.
    #[error("boundary unavailable: {0}")]
    Boundary(String),
    /// The workspace could not be prepared or released.
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    /// The record could not be written.
    ///
    /// Spec 006 section 3.10: a supervisor that could not write the record is a
    /// **failure**, not a refusal. Neither the operator nor the target asked
    /// for it.
    #[error(transparent)]
    Record(#[from] crate::record::RecordError),
    /// Spec 125 section 3.6: the attempt's supervision lock could not be
    /// created or taken, so nothing was appended.
    #[error(transparent)]
    Supervision(#[from] crate::lock::LockError),
    /// Spec 050 section 3.3: the run-admission scope is halted, or the halt
    /// record cannot be read or verified. A refusal with its closed reason,
    /// decided before any intent is appended.
    #[error(transparent)]
    Halted(#[from] crate::halt::Refusal),
    /// Spec 093 section 3.5: a run with a candidate in force is never
    /// re-based, so an attempt whose base is not the run's prepared base is
    /// refused before any record is appended and any process exists.
    #[error(
        "base-differs: run {run_id} has a candidate in force, its workspace was prepared \
         from {prepared}, and this attempt's base is {base}; the workspace is not re-based, \
         so this is refused and nothing was prepared"
    )]
    BaseDiffers {
        /// The run.
        run_id: String,
        /// The run's prepared base.
        prepared: String,
        /// The attempt's base.
        base: String,
    },
    /// Spec 214 section 3.1: the start would remove a workspace that holds
    /// work its provider finished and no candidate holds. Refused before
    /// anything is recorded, removed or started.
    #[error(
        "work-not-taken-over: attempt {attempt} of run {run_id} finished its work and no \
         candidate holds it ({why}). This start would remove its workspace, the only place with \
         all its files. Copy that folder somewhere else first: {workspace}. {way_on}"
    )]
    WorkNotTakenOver {
        /// The run.
        run_id: String,
        /// The latest attempt whose provider claimed `completed`.
        attempt: u32,
        /// Why its work was not taken over, as the record holds it.
        why: String,
        /// The workspace, by its full path.
        workspace: String,
        /// What discards the files.
        way_on: String,
    },
    /// Spec 154 sections 3.1 and 3.3: a delegated attempt got no Execution
    /// block. Refused before the attempt's intent, so no attempt is spent.
    #[error("{word}: {detail}")]
    NoBlock {
        /// The refusal's word.
        word: String,
        /// What was met.
        detail: String,
    },
}

/// The subject a workspace preparation's intent and outcome carry (spec 093
/// section 3.3).
pub const PREPARATION_SUBJECT: &str = "workspace-preparation";

/// A run's prepared base (spec 093 section 3.4): the new base of its latest
/// preparation record whose outcome says `prepared`, and otherwise its first
/// attempt's base. `None` for a run with neither.
pub fn prepared_base(chain: &Chain, run_id: &str) -> Option<String> {
    prepared(chain, run_id).map(|(base, _)| base)
}

/// [`prepared_base`], with the attempt that preparation was made for.
fn prepared(chain: &Chain, run_id: &str) -> Option<(String, u32)> {
    let mut first = None;
    let mut latest = None;
    for entry in chain.entries() {
        if entry.run_id != run_id {
            continue;
        }
        let base = || {
            entry
                .detail
                .get("baseCommit")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        };
        match entry.kind {
            Kind::Intent if entry.subject == INTENT_SUBJECT && first.is_none() => {
                first = base().map(|b| (b, entry.attempt));
            }
            Kind::Outcome
                if entry.subject == PREPARATION_SUBJECT
                    && entry.detail.get("prepared") == Some(&serde_json::Value::Bool(true)) =>
            {
                let planned = entry
                    .detail
                    .get("plannedAttempt")
                    .and_then(|v| v.as_u64())
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0);
                if let Some(b) = base() {
                    latest = Some((b, planned));
                }
            }
            _ => {}
        }
    }
    latest.or(first)
}

/// Whether a run has a candidate in force (spec 093 section 3.1): an attempt
/// that completed with a committed candidate or with no candidate member,
/// or one reconciled `confirmed`.
pub fn candidate_in_force(run: &Run) -> bool {
    run.attempts.iter().any(|a| {
        let completed = a.outcome == Some(Outcome::Completed)
            && a.candidate
                .as_ref()
                .is_none_or(|c| c.state == crate::candidate::State::Committed);
        let confirmed = a
            .reconciliation
            .as_ref()
            .is_some_and(|r| r.verdict == crate::recovery::Verdict::Confirmed);
        completed || confirmed
    })
}

/// What a preparation of spec 093 section 3.2 does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    /// The workspace was absent: prepared afresh.
    Prepared,
    /// The workspace held another commit's tree: removed and prepared.
    Reprepared,
    /// The workspace already sits on the base: only recorded.
    Recorded,
}

impl Action {
    fn word(self) -> &'static str {
        match self {
            Action::Prepared => "prepared",
            Action::Reprepared => "re-prepared",
            Action::Recorded => "recorded",
        }
    }
}

/// A preparation decided by [`follow_base`].
struct Follow {
    action: Action,
    previous_base: Option<String>,
    previous_head: Option<String>,
    discarded: Vec<u32>,
    /// Spec 214 section 3.2: the work of a finished attempt is discarded
    /// because a person asked for it.
    discard_asked: bool,
}

/// The latest of `attempts` whose provider claimed `completed` and whose work
/// no record says was none (spec 214 section 3.1). Only the record is read.
fn finished_work(chain: &Chain, run: &Run, attempts: &[u32]) -> Option<u32> {
    // An `empty` candidate was read from the workspace then: of that attempt
    // and of every one before it nothing was left.
    let empty = run
        .attempts
        .iter()
        .filter(|a| {
            a.candidate
                .as_ref()
                .is_some_and(|c| c.state == crate::candidate::State::Empty)
        })
        .map(|a| a.number)
        .max()
        .unwrap_or(0);
    chain
        .entries()
        .into_iter()
        .filter(|e| {
            e.kind == Kind::Outcome
                && e.subject == OUTCOME_SUBJECT
                && e.run_id == run.id
                && e.attempt > empty
                && attempts.contains(&e.attempt)
                && e.detail.get("adapterClaimed").and_then(|v| v.as_str())
                    == Some(Outcome::Completed.word())
        })
        .map(|e| e.attempt)
        .max()
}

/// Why `attempt`'s work was not taken over, as far as its records say.
fn not_taken_over(chain: &Chain, run: &Run, attempt: u32) -> String {
    let found = run.attempts.iter().find(|a| a.number == attempt);
    let refusal = || {
        chain
            .entries()
            .into_iter()
            .rev()
            .find(|e| e.kind == Kind::Accounting && e.run_id == run.id && e.attempt == attempt)
            .and_then(|e| serde_json::from_value::<Accounting>(e.detail).ok())
            .and_then(|a| a.sample.into_iter().next())
            .map(|r| format!("{}: {}", r.guard, r.detail))
    };
    let why = match found.and_then(|a| a.candidate.as_ref()) {
        Some(c) => match &c.detail {
            Some(detail) => format!("{}: {detail}", c.state.word()),
            None => c.state.word().to_string(),
        },
        None => refusal().unwrap_or_else(|| {
            let word = found
                .and_then(|a| a.outcome)
                .map_or("unknown", Outcome::word);
            format!("the attempt ended {word}")
        }),
    };
    // A refused call's words are the provider's: one line, and not a long one.
    let line: String = why
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect();
    line.trim().to_string()
}

/// The workspace a start would remove (spec 214 section 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    /// Its path.
    pub workspace: std::path::PathBuf,
    /// The attempts whose tree goes with it.
    pub attempts: Vec<u32>,
}

/// Spec 214 section 3.1, asked before anything of an attempt is prepared: the
/// refusal [`begin_checked`] would give for finished work, or the workspace it
/// would remove. Everything else a begin refuses is left to it.
///
/// # Errors
///
/// [`SessionError::WorkNotTakenOver`], and no other.
pub fn admit_removal(
    chain: &Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    rework: bool,
    discard: bool,
) -> Result<Option<Removal>, SessionError> {
    if live_attempt(chain).is_some() {
        return Ok(None);
    }
    let Ok(base) = workspace::resolve_base(target, base_revision) else {
        return Ok(None);
    };
    match follow_base(chain, target, run_id, &base, rework, discard) {
        Ok(Some(follow)) if follow.action == Action::Reprepared => Ok(Some(Removal {
            workspace: workspace::workspace_path(target, run_id),
            attempts: follow.discarded,
        })),
        Err(e @ SessionError::WorkNotTakenOver { .. }) => Err(e),
        Ok(_) | Err(_) => Ok(None),
    }
}

/// Spec 093 sections 3.2 and 3.5: what the workspace must do before an
/// attempt on `base_commit` begins, or the refusal of a run whose candidate
/// keeps it on another base. `None` is today's behaviour.
fn follow_base(
    chain: &Chain,
    target: &Path,
    run_id: &str,
    base_commit: &str,
    rework: bool,
    discard: bool,
) -> Result<Option<Follow>, SessionError> {
    if rework {
        return Ok(None);
    }
    let Some(run) = runs(chain).into_iter().find(|r| r.id == run_id) else {
        return Ok(None);
    };
    let prepared = prepared(chain, run_id);
    let previous_base = prepared.as_ref().map(|(b, _)| b.clone());
    if candidate_in_force(&run) {
        return match previous_base {
            Some(p) if p != base_commit => Err(SessionError::BaseDiffers {
                run_id: run_id.to_string(),
                prepared: p,
                base: base_commit.to_string(),
            }),
            _ => Ok(None),
        };
    }
    let path = workspace::workspace_path(target, run_id);
    let head = workspace::branch_head(target, run_id);
    let action = if !path.exists() {
        if run.attempts.is_empty() {
            return Ok(None);
        }
        Action::Prepared
    } else if head.as_deref() != Some(base_commit) {
        Action::Reprepared
    } else if previous_base.as_deref().is_some_and(|p| p != base_commit) {
        Action::Recorded
    } else {
        return Ok(None);
    };
    // The attempts whose tree is removed: every one since the workspace's
    // current preparation, or every one when no record names it.
    let since = prepared.map_or(0, |(_, planned)| planned);
    let discarded: Vec<u32> = if action == Action::Reprepared {
        run.attempts
            .iter()
            .map(|a| a.number)
            .filter(|n| *n >= since)
            .collect()
    } else {
        Vec::new()
    };
    let finished = finished_work(chain, &run, &discarded);
    if let Some(attempt) = finished
        && !discard
    {
        // The command names a spec and reaches the run of that name, or under a
        // delegation the delegation's run of it (spec 154 section 5 item 9). A
        // revision's own way on is a new return: its verb takes no flag.
        let way_on = if crate::spec_return::revision_of_run(chain, run_id).is_some() {
            "A revision takes no flag that discards them (--discard-work is `run <path> \
             <spec-id>`'s alone); return the draft again to start afresh"
                .to_string()
        } else if crate::spec_return::spec_of_run(chain, run_id) == run_id {
            format!(
                "To discard the files and start afresh, add the flag: \
                 run <path> {run_id} --discard-work"
            )
        } else if let Some(delegation) = crate::spec_return::delegation_of_run(chain, run_id) {
            format!(
                "To discard the files and start afresh, add the flag: \
                 run <path> {} --delegation {delegation} --discard-work",
                crate::spec_return::spec_of_run(chain, run_id)
            )
        } else {
            "No flag discards the files of a run that is not named after its spec; a new run \
             starts afresh"
                .to_string()
        };
        return Err(SessionError::WorkNotTakenOver {
            run_id: run_id.to_string(),
            attempt,
            why: not_taken_over(chain, &run, attempt),
            workspace: path.display().to_string(),
            way_on,
        });
    }
    Ok(Some(Follow {
        action,
        previous_base,
        previous_head: head,
        discarded,
        discard_asked: finished.is_some(),
    }))
}

/// Spec 093 section 3.3: the intent, durable before the workspace is
/// touched, the preparation, and its outcome. A failure appends no attempt.
fn record_preparation(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    number: u32,
    base_commit: &str,
    timestamp: &str,
    follow: &Follow,
) -> Result<(), SessionError> {
    let path = workspace::workspace_path(target, run_id)
        .display()
        .to_string();
    let key = format!(
        "{run_id}/{number}/{PREPARATION_SUBJECT}/{}",
        chain.entries().len()
    );
    let mut detail = serde_json::json!({
        "plannedAttempt": number,
        "action": follow.action.word(),
        "baseCommit": base_commit,
        "previousBase": follow.previous_base,
        "previousHead": follow.previous_head,
        "discarded": follow.discarded,
        "workspace": path,
    });
    if follow.discard_asked {
        detail["discardAsked"] = serde_json::Value::Bool(true);
    }
    let entry = |kind, detail: serde_json::Value| Entry {
        kind,
        run_id: run_id.to_string(),
        attempt: 0,
        subject: PREPARATION_SUBJECT.to_string(),
        effect_id: Identity::Absent,
        idempotency_key: (kind == Kind::Intent).then(|| path.clone()),
        detail,
    };
    chain.append(
        &format!("{key}/intent"),
        timestamp,
        &entry(Kind::Intent, detail.clone()),
    )?;
    let result = match follow.action {
        Action::Recorded => Ok(()),
        Action::Prepared | Action::Reprepared => {
            workspace::reprepare(target, run_id, base_commit).map(|_| ())
        }
    };
    detail["prepared"] = serde_json::Value::Bool(result.is_ok());
    if let Err(e) = &result {
        detail["error"] = serde_json::Value::String(e.to_string());
    }
    chain.append(
        &format!("{key}/outcome"),
        timestamp,
        &entry(Kind::Outcome, detail),
    )?;
    result.map_err(SessionError::Workspace)
}

/// A run that has begun: its workspace exists and its intent is durable.
#[derive(Debug, Clone)]
pub struct Session {
    /// The run.
    pub run_id: String,
    /// Which attempt this is within it.
    pub attempt: u32,
    /// The prepared workspace.
    pub workspace: Workspace,
    /// The base revision as it was named.
    pub base_revision: String,
    /// The commit the base revision resolved to when this attempt began, as
    /// its intent records it under `baseCommit`. Distinct from the
    /// workspace's own `base_commit`, which for a reused workspace is that
    /// worktree's `HEAD` and may carry commits a previous session made there.
    pub base_commit: String,
    /// The attempt's supervision lock (spec 125 section 3.6), taken before
    /// the intent and released with the last copy of this session, which
    /// outlives the conclusion that borrows it.
    _supervision: std::sync::Arc<crate::lock::Held>,
}

/// Begin a run: refuse a second live attempt, prepare, and record the intent.
///
/// The order is load-bearing. The intent is written and fsynced **before** the
/// workspace exists, which is spec 003 section 3.6's rule that intent is durable
/// before the effect; a crash between the two leaves an intent with no outcome,
/// which is exactly what reconciliation is for.
pub fn begin(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    clock: &dyn Clock,
) -> Result<Session, SessionError> {
    begin_bound(chain, target, run_id, base_revision, clock, None)
}

/// [`begin`], writing the attempt's contract into its intent (section 3.1.3
/// rule 2): once, with the intent, before any effect.
pub fn begin_bound(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    clock: &dyn Clock,
    contract: Option<&crate::contract::Binding>,
) -> Result<Session, SessionError> {
    begin_admitted(chain, target, run_id, base_revision, clock, contract, None)
}

/// [`begin_bound`], writing how the spec was admitted into the intent as well
/// (section 3.1.4 rule 5): once, with the intent, before any effect.
pub fn begin_admitted(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    clock: &dyn Clock,
    contract: Option<&crate::contract::Binding>,
    admission: Option<&crate::work::Admission>,
) -> Result<Session, SessionError> {
    begin_with(
        chain,
        target,
        run_id,
        base_revision,
        clock,
        &IntentDetail {
            discard_work: false,
            spec: None,
            contract,
            admission,
            posture_coverage: None,
            judge: None,
            proposal: None,
            context_manifest: None,
            context_policy: None,
            documentation_task: None,
            work_order: None,
            rework: None,
            revise: None,
            trace_context: None,
            provider_account: None,
        },
    )
}

/// What an intent carries beyond its base, each written once, with the
/// intent, before any effect.
#[derive(Debug, Clone, Copy, Default)]
pub struct IntentDetail<'a> {
    /// Spec 214 section 3.2: a person asked that finished work no candidate
    /// holds be discarded (`run --discard-work`). Recorded with the
    /// preparation that does it, and not with the intent.
    pub discard_work: bool,
    /// Spec 154 section 3.11: the spec the run is for, where its id does not
    /// say so. Absent for every run named after its spec.
    pub spec: Option<&'a str>,
    /// Spec 168 section 3.3: placement, written once before any effect.
    pub provider_account: Option<&'a serde_json::Value>,
    /// The attempt's contract (section 3.1.3 rule 2).
    pub contract: Option<&'a crate::contract::Binding>,
    /// How the spec was admitted (section 3.1.4 rule 5).
    pub admission: Option<&'a crate::work::Admission>,
    /// The planning reading of spec 004 section 3.17 rule 4: the verdict and
    /// the digests of the plan and the allowance planning read. Written under
    /// `postureCoverage`; this crate carries it and judges nothing about it.
    pub posture_coverage: Option<&'a serde_json::Value>,
    /// The spec-spine one resolution selected for this operation (spec 029
    /// section 3.3). Written under `judge`.
    pub judge: Option<&'a statecraft_environment::judge::JudgeRecord>,
    /// The spec 027 proposal whose admission caused this attempt. Written
    /// under `proposal`; an intent without it was admitted by `run`.
    pub proposal: Option<&'a str>,
    /// The spec 019 task manifest for this attempt. Written under
    /// `contextManifest`; an intent without it renders `not-recorded`.
    pub context_manifest: Option<&'a crate::context::Manifest>,
    /// The spec 019 section 3.8 acceptance policy for that manifest. Written
    /// under `contextPolicy`, with the manifest, before any effect.
    pub context_policy: Option<&'a crate::context::ContextPolicy>,
    /// The spec 020 documentation task for this attempt. Written under
    /// `documentationTask`, with the manifest it names, before any effect;
    /// an intent without it renders `not-recorded`.
    pub documentation_task: Option<&'a crate::documentation::DocumentationTask>,
    /// The spec 080 work order the attempt is dispatched under. Written under
    /// `workOrder`, beside the contract and under the same rule; an intent
    /// without it predates spec 080 or is not a unit of work.
    pub work_order: Option<&'a crate::work_order::WorkOrder>,
    /// The spec 082 rework this attempt is: the held decision, the finding
    /// ids and the digest of the block its prompt carries. Written under
    /// `rework`; an intent without it is no rework.
    pub rework: Option<&'a serde_json::Value>,
    /// The spec 131 revision this attempt is: the return, the finding ids
    /// and the digest of the block its prompt carries. Written under
    /// `revise`; an intent without it is no revision.
    pub revise: Option<&'a serde_json::Value>,
    /// Spec 097 section 3.6: the trace context in effect, written under
    /// `traceContext` beside the work order in the run's first intent only.
    /// It is not a member of the order or of its digest; an intent without
    /// it had no context in effect.
    pub trace_context: Option<&'a statecraft_trace::context::TraceContext>,
}

/// The trace context `run_id`'s first attempt intent recorded (spec 097
/// section 3.6), or `None` when it recorded none or the run has no intent.
/// A context that does not read is none: the projection exports nothing for
/// it, and nothing else reads it.
#[must_use]
pub fn trace_context(
    chain: &Chain,
    run_id: &str,
) -> Option<statecraft_trace::context::TraceContext> {
    let first = chain
        .entries()
        .into_iter()
        .find(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT && e.run_id == run_id)?;
    serde_json::from_value(
        first
            .detail
            .get(statecraft_trace::context::INTENT_KEY)?
            .clone(),
    )
    .ok()
}

/// [`begin_admitted`], with every part of the intent's detail named.
pub fn begin_with(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    clock: &dyn Clock,
    intent: &IntentDetail<'_>,
) -> Result<Session, SessionError> {
    begin_checked(
        chain,
        target,
        run_id,
        base_revision,
        clock,
        intent,
        None,
        None,
    )
}

/// Admission callback, invoked before the attempt intent becomes durable.
pub type BoundaryCheck<'a> = dyn FnMut(&Workspace, u32) -> Result<(), String> + 'a;

/// Spec 154 section 3.1: what a delegated attempt asks of the cell, last of
/// all before its intent.
pub struct Mint<'a> {
    /// The highest number a mint was already sent under for this run. The
    /// attempt takes a higher one, whatever became of that mint.
    pub sent: u32,
    /// Asks for the attempt's block, and answers what the intent records of
    /// it under [`crate::spec_return::DELEGATION_KEY`]; or the refusal's word
    /// and detail.
    pub ask: &'a mut dyn FnMut(u32) -> Result<serde_json::Value, (String, String)>,
}

/// The number the next attempt of `run_id` takes: after the highest one
/// recorded, and after `sent`, the highest a mint was sent under (spec 154
/// section 3.1).
#[must_use]
pub fn next_number(chain: &Chain, run_id: &str, sent: u32) -> u32 {
    runs(chain)
        .iter()
        .find(|r| r.id == run_id)
        .map_or(1, |r| r.next_attempt())
        .max(sent.saturating_add(1))
}

/// Remove what was prepared for a run that never had an attempt (spec 154
/// section 3.3): its workspace and its private branch.
fn remove_unused(target: &Path, workspace: &Workspace) -> Result<(), WorkspaceError> {
    workspace::release(target, workspace)?;
    workspace::delete_branch(target, workspace)
}

/// Prepare under a distinct effect intent, then admit the exact boundary.
/// A refusal records the preparation effect but appends no attempt. `mint`,
/// for a delegated attempt, is asked once the boundary is admitted and its
/// preparation is recorded.
#[allow(clippy::too_many_arguments)]
pub fn begin_checked(
    chain: &mut Chain,
    target: &Path,
    run_id: &str,
    base_revision: &str,
    clock: &dyn Clock,
    intent: &IntentDetail<'_>,
    mut check: Option<&mut BoundaryCheck<'_>>,
    mint: Option<Mint<'_>>,
) -> Result<Session, SessionError> {
    let IntentDetail {
        contract,
        admission,
        posture_coverage,
        judge,
        proposal,
        context_manifest,
        context_policy,
        documentation_task,
        work_order,
        rework,
        revise,
        trace_context,
        provider_account,
        discard_work,
        spec,
    } = *intent;
    // Spec 050 section 3.3: the halt state is folded from the chain the caller
    // opened under the lock, every time, before anything is appended. A halted
    // run-admission scope and an unreadable record both refuse here.
    crate::halt::admit(chain)?;
    for run in runs(chain) {
        if let Some(live) = run.live_attempt() {
            return Err(SessionError::LiveAttempt {
                run_id: run.id.clone(),
                attempt: live.number,
            });
        }
    }

    let base_commit = workspace::resolve_base(target, base_revision)?;
    let number = next_number(chain, run_id, mint.as_ref().map_or(0, |m| m.sent));
    let timestamp = rfc3339_utc(clock.now_unix());
    // Spec 019 section 3.6: a manifest for another attempt binds nothing, so
    // it refuses before any effect rather than being recorded.
    if let Some(manifest) = context_manifest
        && (manifest.run_id != run_id || manifest.attempt != number)
    {
        return Err(SessionError::Boundary(format!(
            "context-manifest-binding: the manifest names run {} attempt {}, \
             this intent is run {run_id} attempt {number}",
            manifest.run_id, manifest.attempt
        )));
    }

    // Spec 020 sections 3.2 and 3.3: a task binds only its own attempt, the
    // manifest recorded with it, and a candidate the review policy accepts;
    // otherwise it refuses before any effect.
    if let Some(task) = documentation_task {
        let refuse = |why: String| SessionError::Boundary(format!("documentation-task: {why}"));
        task.validate().map_err(|e| refuse(e.to_string()))?;
        if task.run_id != run_id || task.attempt != number {
            return Err(refuse(format!(
                "the task names run {} attempt {}, this intent is run {run_id} attempt {number}",
                task.run_id, task.attempt
            )));
        }
        let Some(manifest) = context_manifest else {
            return Err(refuse(format!(
                "the task names manifest {} and the intent records none",
                task.context_manifest_digest
            )));
        };
        task.check_manifest(manifest)
            .map_err(|e| refuse(e.to_string()))?;
        task.check_candidate(&base_commit)
            .map_err(|e| refuse(e.to_string()))?;
    }

    // Spec 125 section 3.6: held from before anything is appended.
    let supervision = crate::lock::acquire_supervision(chain.path(), run_id, number)?;
    let follows = crate::reconcile::since_last_intent(chain);
    // Spec 093: the workspace follows the base while the run has no
    // candidate in force, and a run that has one is refused here, before
    // any record and any process, when its base is not the prepared one.
    if let Some(follow) = follow_base(
        chain,
        target,
        run_id,
        &base_commit,
        rework.is_some(),
        discard_work,
    )? {
        record_preparation(
            chain,
            target,
            run_id,
            number,
            &base_commit,
            &timestamp,
            &follow,
        )?;
    }
    let prepared = if let Some(check) = check.as_mut() {
        let subject = "boundary-preparation";
        let key = format!("{run_id}/{number}/{subject}/{}", chain.entries().len());
        chain.append(
            &format!("{key}/intent"),
            &timestamp,
            &Entry {
                kind: Kind::Intent,
                run_id: run_id.into(),
                attempt: 0,
                subject: subject.into(),
                effect_id: Identity::Absent,
                idempotency_key: Some(
                    workspace::workspace_path(target, run_id)
                        .display()
                        .to_string(),
                ),
                detail: serde_json::json!({ "baseCommit": base_commit, "plannedAttempt": number }),
            },
        )?;
        let workspace = workspace::prepare(target, run_id, base_revision);
        let result = match &workspace {
            Ok(workspace) => check(workspace, number),
            Err(error) => Err(format!("workspace preparation: {error}")),
        };
        chain.append(&format!("{key}/outcome"), &timestamp, &Entry {
            kind: Kind::Outcome, run_id: run_id.into(), attempt: 0,
            subject: subject.into(), effect_id: Identity::Absent, idempotency_key: None,
            detail: serde_json::json!({ "admitted": result.is_ok(), "refusal": result.as_ref().err(), "branchMigration": workspace.as_ref().ok().and_then(|workspace| workspace.migrated_from.as_ref().map(|old| serde_json::json!({ "from": old, "to": workspace.branch }))) }),
        })?;
        result.map_err(SessionError::Boundary)?;
        Some(workspace?)
    } else {
        None
    };
    let delegation = match mint {
        None => None,
        Some(mint) => match (mint.ask)(number) {
            Ok(recorded) => Some(recorded),
            Err((word, mut detail)) => {
                let begun = runs(chain)
                    .iter()
                    .any(|r| r.id == run_id && !r.attempts.is_empty());
                if let Some(workspace) = prepared.as_ref().filter(|_| !begun)
                    && let Err(e) = remove_unused(target, workspace)
                {
                    detail.push_str(&format!("; the workspace prepared for it is left: {e}"));
                }
                return Err(SessionError::NoBlock { word, detail });
            }
        },
    };

    chain.append(
        &format!("{run_id}/{number}/intent"),
        &timestamp,
        &Entry {
            kind: Kind::Intent,
            run_id: run_id.to_string(),
            attempt: number,
            subject: INTENT_SUBJECT.to_string(),
            // Section 3.3.1 clause 9: this section writes no identity. The
            // prepare-workspace intent is folded by the legacy pairing.
            effect_id: Identity::Absent,
            // The workspace path is the idempotency key: preparing twice for
            // one run prepares once, which is what makes the key real rather
            // than declared.
            idempotency_key: Some(
                workspace::workspace_path(target, run_id)
                    .display()
                    .to_string(),
            ),
            detail: {
                let mut detail = serde_json::json!({
                    "baseRevision": base_revision,
                    "baseCommit": base_commit,
                });
                if let Some(spec) = spec {
                    detail[crate::spec_return::SPEC_KEY] = spec.into();
                }
                if let Some(delegation) = delegation {
                    detail[crate::spec_return::DELEGATION_KEY] = delegation;
                }
                if let Some(account) = provider_account {
                    detail["providerAccount"] = account.clone();
                }
                if let Some(contract) = contract {
                    detail["contract"] = serde_json::to_value(contract)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Spec 080 section 3.1: the work order, once, with the intent,
                // before any effect.
                if let Some(order) = work_order {
                    detail[crate::work_order::INTENT_KEY] = serde_json::to_value(order)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Spec 097 section 3.6: the trace context, beside the order
                // and not in it.
                if let Some(context) = trace_context {
                    detail[statecraft_trace::context::INTENT_KEY] = serde_json::to_value(context)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Spec 082 section 3.8: what the rework carries, with the
                // intent, before any effect.
                if let Some(rework) = rework {
                    detail[crate::rework::INTENT_KEY] = rework.clone();
                }
                if let Some(revise) = revise {
                    detail[crate::spec_return::INTENT_KEY] = revise.clone();
                }
                if let Some(admission) = admission {
                    detail["admission"] = serde_json::to_value(admission)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Section 3.6.1 rule 4: the attempts reconciled since the
                // previous intent, whichever run they belong to.
                if !follows.is_empty() {
                    detail["follows"] = serde_json::Value::Array(follows);
                }
                if let Some(coverage) = posture_coverage {
                    detail["postureCoverage"] = coverage.clone();
                }
                if let Some(judge) = judge {
                    detail["judge"] = serde_json::to_value(judge)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Spec 027 section 3.7: the admitting proposal, once, with the
                // intent, before any effect.
                if let Some(proposal) = proposal {
                    detail["proposal"] = serde_json::Value::String(proposal.to_string());
                }
                // Spec 019 section 3.6: the complete manifest, once, with the
                // intent, before the adapter process exists.
                if let Some(manifest) = context_manifest {
                    detail[crate::context::INTENT_KEY] = serde_json::to_value(manifest)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                if let Some(policy) = context_policy {
                    detail[crate::context::POLICY_KEY] = serde_json::to_value(policy)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                // Spec 020 section 3.2: the complete task, once, with the
                // intent, before any adapter process starts.
                if let Some(task) = documentation_task {
                    detail[crate::documentation::INTENT_KEY] = serde_json::to_value(task)
                        .unwrap_or_else(|e| serde_json::json!({ "unserializable": e.to_string() }));
                }
                detail
            },
        },
    )?;

    let workspace = match prepared {
        Some(workspace) => workspace,
        None => workspace::prepare(target, run_id, base_revision)?,
    };
    Ok(Session {
        run_id: run_id.to_string(),
        attempt: number,
        workspace,
        base_revision: base_revision.to_string(),
        base_commit,
        _supervision: std::sync::Arc::new(supervision),
    })
}

/// What concluding a run decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concluded {
    /// The run.
    pub run_id: String,
    /// The attempt.
    pub attempt: u32,
    /// The outcome the supervisor decided, which no exit code overruled.
    pub outcome: Outcome,
    /// What the adapter classified its own termination as.
    ///
    /// Retained beside the decision, in a field named for a claim. Spec 003
    /// section 3.5 gives the count to the supervisor precisely so this cannot
    /// be the answer.
    pub adapter_claimed: Outcome,
    /// How many refusals the supervisor counted.
    pub refusals: u32,
    /// Whether the base revision moved while the attempt ran.
    pub base_moved: bool,
    /// The workspace this attempt used, retained for the next attempt.
    pub workspace_retained: String,
    /// What the build of the candidate came to, as the outcome records it
    /// (spec 084 section 3.6); `None` where the outcome has no such member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<crate::candidate::Record>,
}

/// The mapped termination beside the adapter's own claim about it.
///
/// These are distinct inputs: a provider's error flag need not mean the work
/// failed, and a completed claim need not survive the supervisor's accounting.
#[derive(Debug, Clone)]
pub struct Termination {
    /// The termination observed through the adapter's protocol mapping.
    pub observed: Outcome,
    /// The adapter's claim, retained in the existing `adapterClaimed` field.
    pub adapter_claimed: Outcome,
    /// Where `observed` is `refused` only because the provider's terminal
    /// reported denials, what they were and the outcome without them (spec
    /// 080 section 3.5), reconciled against the accounting's operator
    /// denials by [`crate::refusal::decide_with_denials`]. `None` for every
    /// other termination, which is decided as [`crate::refusal::decide`]
    /// decides it.
    pub denials: Option<crate::refusal::ProviderDenials>,
}

impl From<Outcome> for Termination {
    fn from(outcome: Outcome) -> Self {
        Self {
            observed: outcome,
            adapter_claimed: outcome,
            denials: None,
        }
    }
}

/// Conclude an attempt: decide, record the accounting and the outcome.
///
/// `detail` is whatever the caller wants the outcome record to carry for a later
/// fold; spec 005 section 3.9's account is read back from it, so a caller that
/// recorded less would produce an account with more absences, never a wrong one.
pub fn conclude(
    chain: &mut Chain,
    target: &Path,
    session: &Session,
    adapter_said: Outcome,
    accounting: &Accounting,
    detail: serde_json::Value,
    clock: &dyn Clock,
) -> Result<Concluded, SessionError> {
    conclude_observed(
        chain,
        target,
        session,
        adapter_said.into(),
        accounting,
        detail,
        clock,
    )
}

/// Conclude with a mapped termination independent of the adapter's claim.
///
/// Uses the same refusal accounting, base-movement rule and record shape as
/// [`conclude`], whose callers supply the same value for both inputs.
pub fn conclude_observed(
    chain: &mut Chain,
    target: &Path,
    session: &Session,
    termination: Termination,
    accounting: &Accounting,
    detail: serde_json::Value,
    clock: &dyn Clock,
) -> Result<Concluded, SessionError> {
    conclude_with_candidate(
        chain,
        target,
        session,
        termination,
        accounting,
        detail,
        clock,
        &mut || None,
    )
}

/// [`conclude_observed`], building the candidate of a completed attempt.
///
/// Spec 084 section 3.1: `candidate` is called once, only when the outcome
/// decided here is `completed`, and before that outcome is appended, so the
/// outcome record carries what the build came to as its `candidate` member.
/// No other outcome calls it, and an attempt it returns `None` for records
/// no member.
#[allow(clippy::too_many_arguments)]
pub fn conclude_with_candidate(
    chain: &mut Chain,
    target: &Path,
    session: &Session,
    termination: Termination,
    accounting: &Accounting,
    detail: serde_json::Value,
    clock: &dyn Clock,
    candidate: &mut dyn FnMut() -> Option<crate::candidate::Record>,
) -> Result<Concluded, SessionError> {
    let timestamp = rfc3339_utc(clock.now_unix());

    // The supervisor's own accounting, recorded as its own entry: spec 003
    // section 3.5 puts it where the supervised process cannot reach it, and a
    // field inside the outcome record would be a field the outcome could be
    // rewritten without.
    chain.append(
        &format!("{}/{}/accounting", session.run_id, session.attempt),
        &timestamp,
        &Entry {
            kind: Kind::Accounting,
            run_id: session.run_id.clone(),
            attempt: session.attempt,
            subject: ACCOUNTING_SUBJECT.to_string(),
            effect_id: Identity::Absent,
            idempotency_key: None,
            detail: serde_json::to_value(accounting).unwrap_or(serde_json::Value::Null),
        },
    )?;

    // Section 3.8: a base revision that moves during an attempt makes the
    // outcome `interrupted`. Observed here, before the workspace is released,
    // because releasing it destroys the evidence.
    let moved = workspace::base_moved(target, &session.workspace, &session.base_revision);
    let decided = if moved {
        Outcome::Interrupted
    } else {
        // Spec 080 section 3.5: a refusal resting only on denials an
        // operator answered is not a refusal; any other stands.
        decide_with_denials(
            termination.observed,
            termination.denials.as_ref(),
            accounting,
        )
    };
    // The candidate goes on the outcome record itself, not into `detail`:
    // a caller's `detail` that is not an object would otherwise drop it,
    // and section 3.1 requires a completed outcome to carry it.
    let built = if decided == Outcome::Completed {
        candidate()
    } else {
        None
    };
    let mut record = merge(
        serde_json::json!({
            "outcome": decided.word(),
            "adapterClaimed": termination.adapter_claimed.word(),
            "refusals": accounting.count,
            "baseMoved": moved,
            "baseCommit": session.workspace.base_commit,
            "workspaceRetained": session.workspace.path.display().to_string(),
        }),
        detail,
    );
    if let (Some(built), Some(members)) = (&built, record.as_object_mut()) {
        members.insert(
            "candidate".into(),
            serde_json::to_value(built).unwrap_or(serde_json::Value::Null),
        );
    }

    chain.append(
        &format!("{}/{}/outcome", session.run_id, session.attempt),
        &timestamp,
        &Entry {
            kind: Kind::Outcome,
            run_id: session.run_id.clone(),
            attempt: session.attempt,
            subject: OUTCOME_SUBJECT.to_string(),
            effect_id: Identity::Absent,
            idempotency_key: None,
            detail: record,
        },
    )?;

    // Spec 050 section 3.4 and spec 048 section 3.1: a stop asked of this
    // attempt, by a halt or by an abort, is confirmed only now, after its
    // `cancelled` outcome is durable, and never for another outcome.
    if decided == Outcome::Cancelled {
        crate::halt::confirm_stop(chain, &session.run_id, session.attempt, &timestamp).map_err(
            |e| match e {
                crate::halt::HaltError::Record(r) => SessionError::Record(r),
                crate::halt::HaltError::Unreadable(r) => SessionError::Halted(r),
                // `Refused` is the empty operator or reason of a halt or
                // resume request, `Queue` a request file and `Stale` an
                // expectation; confirm_stop takes none of them.
                e @ (crate::halt::HaltError::Refused(_)
                | crate::halt::HaltError::Queue { .. }
                | crate::halt::HaltError::Stale { .. }) => {
                    unreachable!("confirm_stop validates no request and queues none, yet: {e}")
                }
            },
        )?;
        crate::operation::confirm_stop(chain, &session.run_id, session.attempt, &timestamp)?;
    }

    Ok(Concluded {
        run_id: session.run_id.clone(),
        attempt: session.attempt,
        outcome: decided,
        adapter_claimed: termination.adapter_claimed,
        refusals: accounting.count,
        base_moved: moved,
        workspace_retained: session.workspace.path.display().to_string(),
        candidate: built,
    })
}

fn merge(mut base: serde_json::Value, extra: serde_json::Value) -> serde_json::Value {
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

/// The attempt a run's fold says is live, if any.
///
/// A convenience over [`runs`], and deliberately not a second source of truth:
/// it folds the same record.
pub fn live_attempt(chain: &Chain) -> Option<Attempt> {
    runs(chain)
        .into_iter()
        .find_map(|r| r.live_attempt().cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_environment::time::FixedClock;

    fn git(dir: &Path, args: &[&str]) {
        let out = crate::hermetic_git::command()
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]);
        git(dir.path(), &["config", "user.email", "t@example.com"]);
        git(dir.path(), &["config", "user.name", "t"]);
        std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "--quiet", "-m", "one"]);
        dir
    }

    #[test]
    fn boundary_refusal_records_preparation_without_appending_an_attempt() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let mut refuse = |_: &Workspace, _: u32| Err("fixed probe refused".into());
        let result = begin_checked(
            &mut chain,
            target.path(),
            "r1",
            "HEAD",
            &FixedClock(0),
            &IntentDetail::default(),
            Some(&mut refuse),
            None,
        );
        assert!(matches!(result, Err(SessionError::Boundary(_))));
        assert!(live_attempt(&chain).is_none());
        assert!(runs(&chain).iter().all(|run| run.attempts.is_empty()));
        assert_eq!(chain.entries().len(), 2);
        assert_eq!(chain.entries()[1].detail["admitted"], false);
        let mut admit = |_: &Workspace, _: u32| Ok(());
        let session = begin_checked(
            &mut chain,
            target.path(),
            "r1",
            "HEAD",
            &FixedClock(1),
            &IntentDetail::default(),
            Some(&mut admit),
            None,
        )
        .unwrap();
        assert_eq!(session.attempt, 1);
    }

    #[test]
    fn a_run_that_begins_and_concludes_folds_back_out_of_the_record() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();

        let session = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();
        assert_eq!(session.attempt, 1);
        // The intent is durable before the workspace exists, so the fold sees a
        // live attempt while the run is still in flight.
        assert!(live_attempt(&chain).is_some());

        let concluded = conclude(
            &mut chain,
            target.path(),
            &session,
            Outcome::Completed,
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(1),
        )
        .unwrap();
        assert_eq!(concluded.outcome, Outcome::Completed);
        assert!(live_attempt(&chain).is_none());

        let folded = runs(&chain);
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].attempts.len(), 1);
        assert_eq!(folded[0].attempts[0].outcome, Some(Outcome::Completed));
    }

    #[test]
    fn a_completed_outcome_carries_its_candidate_whatever_the_detail() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let session = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();

        let record = crate::candidate::Record {
            state: crate::candidate::State::Empty,
            commit: None,
            tree: None,
            parent: session.workspace.base_commit.clone(),
            reference: None,
            entries: None,
            bytes: None,
            exclusions: None,
            detail: None,
        };
        let built = record.clone();
        conclude_with_candidate(
            &mut chain,
            target.path(),
            &session,
            Outcome::Completed.into(),
            &Accounting::default(),
            serde_json::Value::Null,
            &FixedClock(1),
            &mut || Some(built.clone()),
        )
        .unwrap();

        let outcome = chain
            .entries()
            .into_iter()
            .rev()
            .find(|e| e.kind == Kind::Outcome)
            .unwrap();
        assert_eq!(
            outcome.detail.get("candidate"),
            Some(&serde_json::to_value(&record).unwrap())
        );
    }

    #[test]
    fn a_second_run_while_one_is_live_is_refused_naming_the_live_attempt() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();

        match begin(&mut chain, target.path(), "r2", "HEAD", &FixedClock(1)) {
            Err(SessionError::LiveAttempt { run_id, attempt }) => {
                assert_eq!(run_id, "r1");
                assert_eq!(attempt, 1);
            }
            other => panic!("expected a refusal naming the live attempt, got {other:?}"),
        }
        // And nothing was prepared for the second run.
        assert!(!workspace::workspace_path(target.path(), "r2").exists());
    }

    #[test]
    fn a_retry_appends_a_second_attempt_rather_than_rewriting_the_first() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();

        let first = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();
        conclude(
            &mut chain,
            target.path(),
            &first,
            Outcome::Failed,
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(1),
        )
        .unwrap();

        let second = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(2)).unwrap();
        assert_eq!(second.attempt, 2);
        // The same workspace, found rather than rebuilt, which is what
        // `prepare`'s idempotence by run identity is for.
        assert_eq!(second.workspace.path, first.workspace.path);
        let folded = runs(&chain);
        assert_eq!(folded[0].attempts.len(), 2);
        // The first attempt's outcome is untouched.
        assert_eq!(folded[0].attempts[0].outcome, Some(Outcome::Failed));
    }

    #[test]
    fn a_refusal_counted_by_the_supervisor_overrules_a_completed_adapter_claim() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let session = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();

        let mut accounting = Accounting::default();
        accounting.observe(crate::refusal::RefusalEvent {
            guard: "permission-deny-rule/Bash".into(),
            detail: "denied".into(),
        });

        let concluded = conclude(
            &mut chain,
            target.path(),
            &session,
            Outcome::Completed,
            &accounting,
            serde_json::json!({}),
            &FixedClock(1),
        )
        .unwrap();
        assert_eq!(concluded.outcome, Outcome::Refused);
        // And the adapter's claim survives beside the decision.
        assert_eq!(concluded.adapter_claimed, Outcome::Completed);
        assert_eq!(concluded.refusals, 1);
    }

    #[test]
    fn an_intent_with_no_outcome_folds_as_a_live_attempt_and_not_as_an_outcome() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();

        let folded = runs(&chain);
        assert_eq!(folded[0].attempts[0].outcome, None);
        assert!(folded[0].attempts[0].live());
        // Reconciliation, not inference, is what resolves it.
        assert_eq!(crate::recovery::unmatched_intents(&chain).len(), 1);
    }

    #[test]
    fn the_fold_reads_the_record_and_nothing_else() {
        let home = tempfile::tempdir().unwrap();
        let target = repo();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let session = begin(&mut chain, target.path(), "r1", "HEAD", &FixedClock(0)).unwrap();
        conclude(
            &mut chain,
            target.path(),
            &session,
            Outcome::Completed,
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(1),
        )
        .unwrap();

        // Re-opened from bytes, with no memory of the process that wrote them.
        let (reopened, report) = Chain::open(home.path(), target.path()).unwrap();
        assert!(report.records >= 3);
        assert_eq!(runs(&reopened), runs(&chain));
    }

    #[test]
    fn the_witness_posture_is_folded_with_the_outcome_and_only_once() {
        let home = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let entry = |kind, attempt, subject: &str, detail| Entry {
            kind,
            run_id: "r1".into(),
            attempt,
            subject: subject.into(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        };
        let records = [
            entry(
                Kind::Intent,
                1,
                INTENT_SUBJECT,
                serde_json::json!({ "baseCommit": "a" }),
            ),
            entry(
                Kind::Outcome,
                1,
                OUTCOME_SUBJECT,
                serde_json::json!({ "outcome": "completed" }),
            ),
            entry(
                Kind::Intent,
                2,
                INTENT_SUBJECT,
                serde_json::json!({ "baseCommit": "a" }),
            ),
            entry(
                Kind::Outcome,
                2,
                OUTCOME_SUBJECT,
                serde_json::json!({ "outcome": "failed", "witnessPosture": "witness-not-requested" }),
            ),
            entry(
                Kind::Outcome,
                2,
                OUTCOME_SUBJECT,
                serde_json::json!({ "outcome": "completed", "witnessPosture": "witnessed" }),
            ),
        ];
        for (n, record) in records.iter().enumerate() {
            chain.append(&format!("k{n}"), "t", record).unwrap();
        }
        let run = runs(&chain).remove(0);
        assert_eq!(run.attempts[0].witness_posture, None);
        assert_eq!(
            run.attempts[1].witness_posture.as_deref(),
            Some("witness-not-requested")
        );
    }
}
