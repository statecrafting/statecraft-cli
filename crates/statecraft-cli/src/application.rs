//! Callable application operations (spec 040).
//!
//! Each operation performs its own authoritative admission (registration
//! resolution, locks, journal and chain reads) and returns a
//! [`Response`]: the same `render::Answer` the verb renders, with its value
//! erased to JSON, which is what the family envelope serializes anyway
//! (`Answer::envelope` converts the value and renders it in canonical key
//! order), so erasing changes no byte. Operations never print, choose a
//! format, parse argv or exit. The binary keeps those, and its adapters call
//! these functions and render what they return.
//!
//! A typed caller supplies operands and the home and registry, never a
//! pre-resolved registration: the root a record is keyed by is resolved here.
//! Operand checks the verb made after resolving the target are made after
//! resolving it here too, so the order of refusals is the verb's.

use serde_json::Value;
use statecraft_adapter::witness::posture::Requirement;
use statecraft_environment::registry::Registry;
use statecraft_environment::time::Clock;
use statecraft_run::record::Chain;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::exit::Exit;
use crate::render::Answer;
use crate::{adapters, bind, slice};

/// What an operation answers: a family-envelope answer.
pub type Response = Answer<Value>;

/// An operand an operation cannot use: the binary renders it as usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage(pub String);

/// What every operation is given: the product home, the register it resolves
/// targets against, and the clock any record it writes is stamped with.
pub struct Context<'a> {
    /// The product home.
    pub home: &'a Path,
    /// The register.
    pub registry: &'a Registry,
    /// The clock.
    pub clock: &'a dyn Clock,
}

/// A failure no request asked for: a product store that could not be read or
/// written. Its kind is the exit's default, `io`.
pub fn failed(detail: &str) -> Response {
    Answer::new(detail.to_string(), Exit::Failed, detail).erase()
}

/// The registration a typed path names, as the root it was stored under
/// (spec 003 section 3.1.4 rule 7): every record is keyed by the stored root.
pub fn registered(registry: &Registry, typed: &Path) -> Result<PathBuf, Response> {
    use statecraft_run::repository::{Unresolved, resolve};
    match resolve(registry, typed) {
        Ok(registration) => Ok(registration.root.clone()),
        Err(Unresolved::NotRegistered) => Err(bind::unregistered_answer(typed).erase()),
        Err(Unresolved::SameDirectory(roots)) => {
            Err(bind::same_directory_answer(typed, &roots).erase())
        }
    }
}

/// As [`registered`], for an operation that does not require registration:
/// an unregistered path is used as typed, a registered one as stored.
pub fn stored_or_typed(registry: &Registry, typed: &Path) -> Result<PathBuf, Response> {
    use statecraft_run::repository::{Unresolved, resolve};
    match resolve(registry, typed) {
        Ok(registration) => Ok(registration.root.clone()),
        Err(Unresolved::NotRegistered) => Ok(typed.to_path_buf()),
        Err(Unresolved::SameDirectory(roots)) => {
            Err(bind::same_directory_answer(typed, &roots).erase())
        }
    }
}

/// The clock a verb adapter gives its operation: the system clock.
///
/// In a debug build, `STATECRAFT_TEST_CLOCK` (whole seconds since the Unix
/// epoch) fixes it instead, so spec 040's differential tests can control the
/// one input a verb and its operation would otherwise disagree on. A release
/// build never reads the variable.
pub fn process_clock() -> Box<dyn Clock> {
    #[cfg(debug_assertions)]
    if let Some(at) = std::env::var("STATECRAFT_TEST_CLOCK")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
    {
        return Box::new(statecraft_environment::time::FixedClock(at));
    }
    Box::new(statecraft_environment::time::SystemClock)
}

fn now(clock: &dyn Clock) -> String {
    statecraft_environment::time::rfc3339_utc(clock.now_unix())
}

// ------------------------------------------------------------------ accept

/// `accept <path> <run-id>`: judge a run's last attempt (spec 005).
///
/// Registration is resolved first; a missing run id is usage only after it,
/// as the verb orders them.
pub fn accept(ctx: &Context<'_>, path: &Path, run_id: Option<&str>) -> Result<Response, Usage> {
    accept_with_context(ctx, path, run_id, None)
}

/// [`accept`], with the spec 019 `accept --context` file: the current
/// checkouts, the claimed citations and the evidence admissions the context
/// checks read. Without one, every check that needs a checkout reports its
/// absence and none is guessed.
pub fn accept_with_context(
    ctx: &Context<'_>,
    path: &Path,
    run_id: Option<&str>,
    context: Option<&Path>,
) -> Result<Response, Usage> {
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let Some(run_id) = run_id else {
        return Err(Usage(
            "usage: accept <path> <run-id> [--context <file>]".to_string(),
        ));
    };
    let supplied = match context.map(crate::context::read_accept_file) {
        None => crate::context::AcceptFile::default(),
        Some(Ok(f)) => f,
        Some(Err(e)) => return Err(Usage(format!("accept --context: {e}"))),
    };
    // Spec 082 section 3.5: what `accept` formed becomes a record, so a
    // verdict and a decision can name the acceptance they rest on.
    let mut formed = crate::accept::Formed::default();
    let answer = accept_registered(&root, ctx.home, run_id, &supplied, &mut formed);
    Ok(crate::decision::record_acceptance(
        ctx, &root, run_id, answer, &formed,
    ))
}

fn accept_registered(
    root: &Path,
    home: &Path,
    run_id: &str,
    supplied: &crate::context::AcceptFile,
    formed: &mut crate::accept::Formed,
) -> Response {
    let (chain, _) = match Chain::open(home, root) {
        Ok(c) => c,
        Err(e) => return failed(&e.to_string()),
    };
    let Some(run) = statecraft_run::session::runs(&chain)
        .into_iter()
        .find(|r| r.id == run_id)
    else {
        return slice::no_such_run_answer(run_id).erase();
    };
    let Some(attempt) = run.attempts.last().cloned() else {
        return slice::no_such_run_answer(run_id).erase();
    };

    // Exactly one of spec 003's five outcomes is eligible, and the other four
    // are recorded reasons rather than blanks (spec 005 section 3.1.1).
    let Some(outcome) = attempt.outcome else {
        return slice::accept_answer(statecraft_acceptance::outcome::Acceptance::None {
            reason: statecraft_acceptance::judged::NoAcceptance::CandidateUnidentified {
                detail: format!(
                    "run {run_id} attempt {} is live, so nothing identifies stable candidate bytes",
                    attempt.number
                ),
            },
        })
        .erase();
    };
    if let Err(reason) = statecraft_acceptance::judged::eligibility(outcome) {
        let refusal_count = chain
            .entries()
            .iter()
            .rev()
            .find(|e| {
                e.run_id == run_id
                    && e.kind == statecraft_run::record::Kind::Accounting
                    && !statecraft_run::operation::is_operation_record(e)
            })
            .and_then(|e| e.detail.get("count"))
            .and_then(|v| v.as_u64())
            .map(|c| c as u32);
        return slice::accept_answer(statecraft_acceptance::outcome::Acceptance::NotAttempted {
            reason,
            refusal_count,
        })
        .erase();
    }

    // Spec 005 section 3.18: the contract the attempt was bound to, compared
    // with the producer's resolution now, before anything else is observed.
    let judge = match crate::judge::report_source(root) {
        Ok(judge) => judge,
        Err(e) => return slice::report_error_answer(&e).erase(),
    };
    let contract = statecraft_acceptance::contract::check(
        &chain.entries(),
        run_id,
        attempt.number,
        root,
        &judge,
    );
    if contract.word == statecraft_acceptance::contract::Word::Stale {
        return slice::contract_stale_answer(&contract).erase();
    }
    if contract.word.moved() {
        return slice::accept_answer_with(
            statecraft_acceptance::outcome::Acceptance::None {
                reason: statecraft_acceptance::judged::NoAcceptance::ContractMoved {
                    comparison: Box::new(contract.clone()),
                },
            },
            Some(contract),
        )
        .erase();
    }

    // Spec 014 section 3.5: where a policy requires wire evidence, anything
    // but an admitted artifact or a permitted absence is ineligible, with its
    // reason, before the suite runs. The attempt outcome is not rewritten.
    let wire = statecraft_acceptance::wire::eligibility(
        &chain,
        &statecraft_run::wire::Target {
            run_id: run_id.to_string(),
            attempt: attempt.number,
        },
    );
    if let Some(reason) = &wire.ineligible {
        return slice::accept_answer_with(
            statecraft_acceptance::outcome::Acceptance::None {
                reason: statecraft_acceptance::judged::NoAcceptance::WireEvidenceIneligible {
                    state: wire.state.to_string(),
                    evidence: reason.word().to_string(),
                },
            },
            Some(contract),
        )
        .erase();
    }

    // Spec 019 section 3.8: the context checks under the policy the intent
    // recorded. A required fact that does not hold is ineligible, with every
    // reason, before the suite runs; the attempt outcome is not rewritten.
    let judgment = crate::context::judge(root, home, &chain, run_id, attempt.number, supplied);
    // Spec 020 section 3.9: the documentation inputs, beside the verdict and
    // never part of it; documentation acceptance is `not-declared`.
    let mut documentation =
        statecraft_acceptance::documentation::inputs(&chain, home, run_id, attempt.number);
    // Spec 021 section 3.10: the independent judgment, recorded, beside the
    // verdict and never part of it.
    let documentation_acceptance =
        crate::documentation::accept(root, home, &chain, &attempt, run_id, supplied);
    if let (
        statecraft_acceptance::documentation::Inputs::Declared(d),
        crate::documentation::AcceptanceView::Judged { .. },
    ) = (&mut documentation, &documentation_acceptance)
    {
        d.acceptance = statecraft_acceptance::documentation::Acceptance::Judged;
    }
    // Spec 022 section 3.9: the workflow's judgment, beside spec 021's and
    // never better than it.
    let fixed_export_acceptance = crate::fixed_export::accept(
        root,
        home,
        run_id,
        attempt.number,
        match &documentation_acceptance {
            crate::documentation::AcceptanceView::Judged { judgment } => Some(judgment),
            _ => None,
        },
        &statecraft_environment::time::SystemClock,
    );
    if let Some(reasons) = judgment.ineligible() {
        let mut answer = slice::accept_answer_with(
            statecraft_acceptance::outcome::Acceptance::None {
                reason: statecraft_acceptance::judged::NoAcceptance::ContextIneligible { reasons },
            },
            Some(contract),
        );
        answer.value.context_manifest = judgment;
        answer.value.documentation = documentation;
        answer.value.documentation_acceptance = documentation_acceptance;
        answer.value.fixed_export_acceptance = fixed_export_acceptance;
        return answer.erase();
    }

    // Spec 084 section 3.7: a completed attempt whose candidate is not a
    // commit has nothing to judge. No suite runs and no receipt is written.
    if let Some(candidate) = attempt.candidate.as_ref()
        && candidate.state != statecraft_run::candidate::State::Committed
    {
        let mut answer = slice::accept_answer_with(
            statecraft_acceptance::outcome::Acceptance::NotAttempted {
                reason: statecraft_acceptance::judged::NotAttemptedReason::NoCandidate,
                refusal_count: None,
            },
            Some(contract),
        );
        answer
            .summary
            .push_str(&format!("  candidate {}\n", candidate.describe()));
        answer.value.candidate = Some(candidate.clone());
        answer.value.context_manifest = judgment;
        answer.value.documentation = documentation;
        answer.value.documentation_acceptance = documentation_acceptance;
        answer.value.fixed_export_acceptance = fixed_export_acceptance;
        return answer.erase();
    }

    let workspace = statecraft_run::workspace::workspace_path(root, run_id);
    let context = crate::accept::Context {
        repository: root.display().to_string(),
        spec_spine_version: adapters::observed(root)
            .spec_spine
            .unwrap_or_else(|| "not-recorded".to_string()),
        adapter_version: statecraft_adapter_claude_code::manifest().version,
        attempt: format!("{run_id}/{}", attempt.number),
        // Spec 135 section 3.4 point 5: a revision's run is for its return's
        // spec; every other run is named after its spec.
        spec_id: statecraft_run::spec_return::spec_of_run(&chain, run_id),
        revise: crate::spec_return::revised_entry(home, root, &chain, run_id, attempt.number),
    };
    let (acceptance, _suite, _freshness, boundary) = crate::accept::judge_with_diagnostic(
        root,
        home,
        &workspace,
        &attempt.base_commit,
        // The attempt concluded `completed`, which spec 003 section 3.8 makes
        // impossible when the base moved: a moved base is `interrupted`.
        true,
        &context,
        attempt.candidate.as_ref(),
        formed,
    );
    // Spec 081 section 3.5: absent when the boundary could not be
    // established, whatever was read before it failed.
    let exclusions = formed.exclusions.filter(|_| boundary.is_none());
    let mut answer = slice::accept_answer_with_boundary(acceptance, Some(contract), boundary);
    if let Some(excluded) = &exclusions {
        answer.summary.push_str(&excluded.describe());
    }
    answer.value.candidate_exclusions = exclusions;
    answer.value.candidate = attempt.candidate.clone();
    answer.value.context_manifest = judgment;
    answer.value.documentation = documentation;
    answer.value.documentation_acceptance = documentation_acceptance;
    answer.value.fixed_export_acceptance = fixed_export_acceptance;
    answer.erase()
}

// -------------------------------------------------------- override recover

/// A recovery choice and the state it is made against (spec 003 section
/// 3.1.5 rule 5).
pub struct RecoverChoice<'a> {
    /// The choice.
    pub choice: statecraft_run::overrides::Choice,
    /// The journal digest it was made against, or `absent`.
    pub journal: &'a str,
    /// The state-authority digest, or `absent`.
    pub authority: &'a str,
    /// Who chose.
    pub operator: &'a str,
    /// Why.
    pub reason: &'a str,
}

/// `override recover <path> [<choice> ...]`: report both files, or record the
/// operator's choice against the state the digests name.
pub fn override_recover(
    ctx: &Context<'_>,
    path: &Path,
    choice: Option<RecoverChoice<'_>>,
) -> Response {
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return answer,
    };
    let Some(choice) = choice else {
        // The report takes the lock when it is free, so what it shows is not
        // a write caught half way; while another process holds it, an
        // interrupted state is a write in progress.
        let held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
            Ok(held) => Some(held),
            Err(statecraft_run::lock::LockError::Busy { .. }) => None,
            Err(e) => return failed(&e.to_string()),
        };
        return match statecraft_run::overrides::inspect(ctx.home, &root) {
            Ok(found) => {
                slice::recover_report_answer(&root.display().to_string(), &found, held.is_none())
                    .erase()
            }
            Err(e) => slice::journal_error_answer(&e).erase(),
        };
    };
    let at = now(ctx.clock);
    slice::recover_answer(statecraft_run::overrides::recover(
        &statecraft_run::overrides::RecoverRequest {
            home: ctx.home,
            target: &root,
            choice: choice.choice,
            journal: choice.journal,
            authority: choice.authority,
            operator: choice.operator,
            reason: choice.reason,
            at: &at,
        },
    ))
    .erase()
}

// ----------------------------------------------------------- run reconcile

/// The operands of `run reconcile`, as typed (spec 003 section 3.6.1).
pub struct ReconcileOperands<'a> {
    /// The target path, as typed.
    pub path: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// The attempt number, as typed.
    pub attempt: &'a str,
    /// `confirmed`, `absent` or `unknown`.
    pub finding: &'a str,
    /// The launch state the operator inspected.
    pub inspected: &'a str,
    /// Who reconciled.
    pub operator: &'a str,
    /// Why.
    pub reason: &'a str,
    /// Evidence files, hashed as read and never copied.
    pub evidence: &'a [String],
    /// The operator says that what was found is not the provider (spec 210
    /// section 3.3).
    pub not_the_provider: bool,
}

/// `run reconcile`: read the launch records, never launch, and record the
/// operator's finding (spec 003 section 3.6.1).
pub fn run_reconcile(ctx: &Context<'_>, op: &ReconcileOperands<'_>) -> Result<Response, Usage> {
    use statecraft_run::reconcile::{EvidenceFile, LaunchState, Observation, Request};
    use statecraft_run::recovery::Verdict;
    let usage = || {
        Usage(
            "usage: run reconcile <path> <run-id> <attempt> <confirmed|absent|unknown> \
             <launch-state> <operator> <reason...> [--evidence <file>]... \
             [--not-the-provider]"
                .to_string(),
        )
    };
    // Filed under the stored root, like every other verb that keys a record,
    // so another spelling of a registered path reads the same chain.
    let root = match stored_or_typed(ctx.registry, op.path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let run_id = op.run_id;
    let Ok(attempt) = op.attempt.parse::<u32>() else {
        return Err(usage());
    };
    let finding = match op.finding {
        "confirmed" => Verdict::Confirmed,
        "absent" => Verdict::Absent,
        "unknown" => Verdict::Unknown,
        _ => return Err(usage()),
    };
    let inspected = op.inspected;
    if LaunchState::from_word(inspected).is_none() {
        return Err(usage());
    }
    if ctx.registry.get(&root).is_none() {
        return Ok(bind::unregistered_answer(&root).erase());
    }
    let home = ctx.home;
    let mut evidence = Vec::new();
    for p in op.evidence {
        // Hashed as it is read, never held whole: its content is not copied and
        // not read for a decision (spec 003 section 3.6.1 rule 2).
        match std::fs::File::open(p).and_then(statecraft_environment::digest::digest_reader) {
            Ok((sha256, bytes)) => evidence.push(EvidenceFile {
                path: p.clone(),
                bytes,
                sha256,
            }),
            Err(e) => {
                return Ok(slice::reconcile_refused_answer(&format!(
                    "the evidence file {p} could not be read: {e}; nothing was written"
                ))
                .erase());
            }
        }
    }

    // Rule 1: a run still supervising holds the lock.
    let _held = match statecraft_run::lock::try_acquire(home, &root) {
        Ok(held) => held,
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let (mut chain, _) = match Chain::open(home, &root) {
        Ok(c) => c,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    // Rule 2: read the launch records; never launch, signal or replay.
    // Rule 3: the attempt's gate log is read whatever the manifest says, and a
    // log that exists and cannot be read fails rather than reading as
    // "nothing released".
    //
    // Spec 002 section 3.37 and 003 section 3.6.1's note: the records are in
    // the product home, or inside the target where they were written before
    // that section, never read from both; the gate log is the supervisor's
    // copy, or the exchange directory's for an attempt it did not conclude,
    // and it is child-attested either way.
    let identity = statecraft_home::launch::AttemptIdentity {
        run_id: run_id.to_string(),
        attempt,
    };
    let places = statecraft_home::launch::Places::of(home, &root);
    let (gate_log_path, gate) =
        match statecraft_home::launch::read_gate_log_checked(&places, &identity) {
            Ok((paths, gate)) => (
                gate.as_ref().map_or_else(
                    || {
                        match paths.placement {
                            statecraft_home::launch::Placement::Home => {
                                identity.gate_log_path(&places)
                            }
                            statecraft_home::launch::Placement::Target => {
                                paths.records.join(statecraft_home::launch::files::GATE_LOG)
                            }
                        }
                        .display()
                        .to_string()
                    },
                    |g| g.path.clone(),
                ),
                gate.map(|g| g.lines),
            ),
            Err(statecraft_home::launch::NotRead::NoSuchAttempt(why)) => {
                return Ok(
                    slice::reconcile_refused_answer(&format!("{why}; nothing was written")).erase(),
                );
            }
            Err(e) => return Ok(failed(&format!("{e}; nothing was written"))),
        };
    let gate_released_tool_call = gate
        .as_ref()
        .is_some_and(|g| g.iter().any(|w| w == "admitted"));
    let observation = match statecraft_environment::manifest::Manifest::read(&root) {
        Err(e) => return Ok(failed(&e.to_string())),
        Ok(None) => Observation {
            launch_state: LaunchState::Unrecorded,
            gate_released_tool_call,
            confirmed_pid: None,
            pid_exists: None,
            provider: None,
            confirmed_at: None,
            files: vec![gate_log_path],
        },
        Ok(Some(_)) => {
            let facts: Vec<statecraft_home::launch::AttemptFact> =
                statecraft_run::session::runs(&chain)
                    .into_iter()
                    .find(|r| r.id == run_id)
                    .map(|r| {
                        r.attempts
                            .iter()
                            .map(|a| statecraft_home::launch::AttemptFact {
                                number: a.number,
                                outcome: a.outcome.map(|o| o.word().to_string()),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            match statecraft_home::launch::inspect(&places, run_id, Some(attempt), &facts) {
                Ok(shown) => {
                    let pid = shown.launched.as_ref().map(|l| l.pid);
                    Observation {
                        launch_state: observed_launch_state(shown.verdict),
                        gate_released_tool_call,
                        confirmed_pid: pid,
                        pid_exists: pid.map(statecraft_run::reconcile::process_exists),
                        provider: shown.launched.as_ref().map(|l| {
                            statecraft_adapter::identity::standing(l.pid, l.identity.as_ref())
                        }),
                        confirmed_at: shown.launched.as_ref().map(|l| l.confirmed_at.clone()),
                        files: vec![
                            shown.intent_path.clone(),
                            shown.launched_path.clone(),
                            shown.admission_path.clone(),
                            shown.record_path.clone(),
                            gate_log_path,
                        ],
                    }
                }
                Err(statecraft_home::launch::NotRead::NoSuchAttempt(why)) => {
                    return Ok(slice::reconcile_refused_answer(&format!(
                        "{why}; nothing was written"
                    ))
                    .erase());
                }
                Err(e) => return Ok(failed(&e.to_string())),
            }
        }
    };
    let at = now(ctx.clock);
    let request = Request {
        run_id,
        attempt,
        finding,
        inspected,
        operator: op.operator,
        reason: op.reason,
        evidence,
        not_the_provider: op.not_the_provider,
        at: &at,
    };
    let audit = match statecraft_run::tamper::read_audit(home, &root) {
        Ok(found) => found
            .into_iter()
            .filter(|f| f.run_id == run_id && f.attempt == attempt)
            .collect(),
        Err(e) => return Ok(failed(&e)),
    };
    // What is refused writes nothing, a queued halt request included, so this
    // is asked before that request is applied. `reconcile` asks it again for
    // every caller. The answers are the same: applying a request adds records
    // of the halt, and none of this attempt's launch, outcome or provider.
    if let Err(refused) = statecraft_run::reconcile::check(&chain, &request, &observation) {
        return Ok(slice::reconcile_answer(Err(refused), audit).erase());
    }
    // Spec 050 section 5, 2026-11-01: a halt request a supervisor did not
    // live to apply is appended before this write; one that does not read
    // refuses it, since it may be a halt.
    if let Err(e) = statecraft_run::halt::apply_pending(&mut chain, home, &root) {
        return Ok(match e {
            statecraft_run::halt::HaltError::Unreadable(r) => slice::halt_refused_answer(&r),
            other => failed(&other.to_string()),
        });
    }

    Ok(slice::reconcile_answer(
        statecraft_run::reconcile::reconcile(&mut chain, &request, observation),
        audit,
    )
    .erase())
}

/// Spec 002's launch verdict as the reconciliation's observed launch state,
/// word for word and with no fallback (spec 003 section 3.6.1 rule 3).
fn observed_launch_state(
    verdict: statecraft_home::launch::Verdict,
) -> statecraft_run::reconcile::LaunchState {
    use statecraft_home::launch::Verdict as V;
    use statecraft_run::reconcile::LaunchState as S;
    match verdict {
        V::NotLaunched => S::NotLaunched,
        V::LaunchUnknown => S::LaunchUnknown,
        V::OutcomeUnknown => S::OutcomeUnknown,
        V::SpawnFailed => S::SpawnFailed,
        V::Interrupted => S::Interrupted,
        V::Mismatched | V::NotAdmitted | V::Unverified | V::Qualified => {
            S::Completed(verdict.word().to_string())
        }
    }
}

// --------------------------------------------------------------------- run

/// `run <path> <spec-id>`: one attempt at one unit of work (spec 003, through
/// spec 006 section 3.11).
///
/// Admission is the verb's, in its order: registration, then arming (spec 002
/// section 3.1), then the repository lock, held through the attempt (spec 003
/// section 3.1.5 rule 8), then the corpus report, the policy and the override
/// journal read under that lock. A missing spec id is usage only after those,
/// as the verb orders it. An unregistered or unarmed target refuses before
/// any workspace, appended attempt or provider.
pub fn run(ctx: &Context<'_>, path: &Path, spec_id: Option<&str>) -> Result<Response, Usage> {
    run_from(
        ctx,
        path,
        spec_id,
        None,
        Requirement::DEFAULT,
        None,
        &WorkOrderChoices::default(),
        None,
        &Start::default(),
    )
}

/// [`run`], with witness capture requested or required (spec 013 section 7,
/// 2026-10-17): `run --witness` and `run --require-witness`; and with the
/// spec 019 task file `run --context` names, when it names one.
pub fn run_witnessed(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    witness: Requirement,
    context: Option<&Path>,
) -> Result<Response, Usage> {
    run_ordered(
        ctx,
        path,
        spec_id,
        witness,
        context,
        &WorkOrderChoices::default(),
        &Start::default(),
    )
}

/// `run`'s usage line.
pub const RUN_USAGE: &str = "usage: run <path> <spec-id> [--witness | --require-witness] \
     [--context <file>] [--adapter <name>] [--mode <worktree|ask>] [--budget <duration>] \
     [--question-expiry <duration>] [--budget-tokens <n>] [--budget-cost <usd>] [--account <label>] \
     [--check <name>]... [--judges <n>] [--operator <name>] \
     [--dry-run] [--discard-work] [--session-metadata <key>=<value>]... [--delegation <id>] \
     | run <path> <spec-id> --rework <run-id> \
     | run <path> <spec-id> --revise <return-id> [the flags above, without --dry-run and \
     --discard-work]";

/// What `run` was told of the run itself, beside its work order.
#[derive(Debug, Clone, Copy, Default)]
pub struct Start<'a> {
    /// `--discard-work` (spec 214 section 3.2), which no other entry of the
    /// run path sets.
    pub discard_work: bool,
    /// `--delegation <id>` (spec 154): the delegation the run is under.
    pub delegation: Option<&'a str>,
}

/// What `run` was told about its work order (spec 080 section 3.1).
pub use statecraft_run::work_order::Choices as WorkOrderChoices;

/// [`run_witnessed`], with the work-order choices `run` was given (spec 080
/// section 3.1): `--adapter`, `--mode`, `--budget`, `--question-expiry`,
/// `--check` and `--operator`. The order is resolved under the repository
/// lock and written into the intent; a choice its rules refuse is refused
/// before anything is appended.
pub fn run_ordered(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    witness: Requirement,
    context: Option<&Path>,
    choices: &WorkOrderChoices,
    start: &Start<'_>,
) -> Result<Response, Usage> {
    run_from(
        ctx, path, spec_id, None, witness, context, choices, None, start,
    )
}

/// [`run_ordered`], started by `loop run` (spec 097 section 3.6 rule 2): a
/// run the caller's `TRACEPARENT` does not place records the loop's trace
/// context, `from_loop`, when there is one.
pub fn run_in_loop(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    choices: &WorkOrderChoices,
    from_loop: Option<&statecraft_trace::context::TraceContext>,
    delegation: Option<&str>,
) -> Result<Response, Usage> {
    run_from(
        ctx,
        path,
        spec_id,
        None,
        Requirement::DEFAULT,
        None,
        choices,
        from_loop,
        &Start {
            discard_work: false,
            delegation,
        },
    )
}

/// Where an admitted spec 027 proposal enters the run path: the commit its
/// fresh observation read, and the proposal the intent names.
pub struct Origin<'a> {
    /// The commit the workspace is prepared at.
    pub commit: &'a str,
    /// The admitting proposal.
    pub proposal: &'a str,
}

/// [`run`], entered by an admitted spec 027 proposal (section 3.6 step 3):
/// the same admission (registration, arming, the repository lock, the
/// report, the policy and the journal, none of them bypassed or pre-decided),
/// with the workspace prepared at the observed commit and the proposal named
/// in the intent.
pub fn run_admitted_proposal(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: &str,
    origin: &Origin<'_>,
) -> Response {
    match run_from(
        ctx,
        path,
        Some(spec_id),
        Some(origin),
        Requirement::DEFAULT,
        None,
        &WorkOrderChoices::default(),
        None,
        &Start::default(),
    ) {
        Ok(answer) => answer,
        Err(Usage(detail)) => failed(&detail),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_from(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    origin: Option<&Origin<'_>>,
    witness: Requirement,
    context: Option<&Path>,
    choices: &WorkOrderChoices,
    from_loop: Option<&statecraft_trace::context::TraceContext>,
    start: &Start<'_>,
) -> Result<Response, Usage> {
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let registration = ctx.registry.get(&root).expect("resolved above");
    if !registration.armed {
        return Ok(bind::unarmed_answer(&root).erase());
    }
    let held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => Arc::new(held),
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    run_held(
        ctx, &root, spec_id, held, origin, witness, context, choices, None, from_loop, start, None,
    )
}

/// What a rework changes in the attempt `run` launches (spec 082 section
/// 3.8): the prompt carries the findings, the base is the run's recorded
/// one, and the intent records the rework.
struct Reworked {
    prompt: String,
    base: String,
    detail: Value,
    /// Spec 131: the attempt is a revision of a returned draft, whose
    /// `detail` is written as `revise` and whose admission is the return's,
    /// not the lifecycle policy's.
    revise: Option<String>,
    /// The run the attempt is appended to.
    run: String,
}

/// `run <path> <spec-id> --rework <run-id>` (spec 082 section 3.8): a new
/// attempt of a held run, from the workspace the held candidate left, on the
/// run's recorded base, with the held decision's findings appended to the
/// prompt as one delimited block. It copies the run's work order as a retry
/// does, and is otherwise `run`, with `run`'s admission and exit codes.
///
/// # Errors
///
/// [`Usage`] when no spec id was given.
pub fn run_rework(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    run_id: &str,
) -> Result<Response, Usage> {
    use crate::decision::{committed, refused};
    let Some(spec_id) = spec_id else {
        return Err(Usage(RUN_USAGE.to_string()));
    };
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    if !ctx.registry.get(&root).is_some_and(|r| r.armed) {
        return Ok(bind::unarmed_answer(&root).erase());
    }
    let held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => Arc::new(held),
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    // The lock is this verb's, held into the launch; the fold reads under it.
    let l = match crate::decision::load(ctx, path, run_id, false) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    // Spec 135 section 3.4 point 7: `--rework` names a run of a spec's build.
    // A revision that was held is answered by `run --revise` again, or by a
    // new return.
    if statecraft_run::spec_return::revision_of_run(&l.chain, run_id).is_some() {
        return Ok(refused(
            "not-held",
            format!(
                "run {run_id} is a revision of a returned draft, and a revision is not \
                 reworked; dispatch `run --revise` for its return again, or return the draft again"
            ),
        ));
    }
    let recorded = statecraft_run::spec_return::spec_of_run(&l.chain, run_id);
    if recorded != spec_id {
        return Ok(refused(
            "not-held",
            format!("run {run_id} is for spec {recorded}, not {spec_id}"),
        ));
    }
    let bound = match committed(&l.root, &l.attempt.base_commit) {
        Ok(c) => c.policy.max_attempts.value,
        Err(e) => return Ok(refused("malformed-policy", e)),
    };
    let rework = match statecraft_run::rework::admit(&l.fold, l.attempt.number, l.counted, bound) {
        Ok(rework) => rework,
        Err(refusal) => return Ok(refused(refusal.word(), refusal.detail())),
    };
    let Some(acceptance) = l.acceptance().cloned() else {
        return Ok(refused(
            "not-held",
            "the attempt has no acceptance in force",
        ));
    };
    if let Err(answer) = l.unmoved(ctx, &acceptance) {
        return Ok(answer);
    }
    // Spec 084 section 3.5 as spec 093 section 3.4 reads it: the base the
    // workspace was last prepared from is the one every attempt builds on.
    let base = statecraft_run::session::prepared_base(&l.chain, run_id)
        .unwrap_or_else(|| l.attempt.base_commit.clone());
    let reworked = Reworked {
        prompt: rework.prompt(&crate::attempt::run_prompt(spec_id)),
        base,
        detail: rework.detail(),
        revise: None,
        run: run_id.to_string(),
    };
    drop(l);
    run_held(
        ctx,
        &root,
        Some(spec_id),
        held,
        None,
        Requirement::DEFAULT,
        None,
        &WorkOrderChoices::default(),
        Some(&reworked),
        None,
        &Start::default(),
        None,
    )
}

/// `run <path> <spec-id> --revise <return-id>` (spec 131 section 3.7): one
/// attempt against a draft returned with findings. Admitted only while the
/// return is in force and HEAD's spec.md is the text that was returned; it
/// starts from the return's commit, carries the findings in the prompt, and
/// records the return in its work order. The lifecycle policy's refusal of a
/// draft does not apply to it, and nothing else is admitted by that member.
///
/// # Errors
///
/// [`Usage`] when no spec id was given.
#[allow(clippy::too_many_arguments)]
pub fn run_revise(
    ctx: &Context<'_>,
    path: &Path,
    spec_id: Option<&str>,
    return_id: &str,
    witness: Requirement,
    context: Option<&Path>,
    choices: &WorkOrderChoices,
    delegation: Option<&str>,
) -> Result<Response, Usage> {
    let Some(spec_id) = spec_id else {
        return Err(Usage(RUN_USAGE.to_string()));
    };
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    if !ctx.registry.get(&root).is_some_and(|r| r.armed) {
        return Ok(bind::unarmed_answer(&root).erase());
    }
    let held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => Arc::new(held),
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let entries = match statecraft_run::spec_return::read(ctx.home, &root) {
        Ok(entries) => entries,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let head = match crate::spec_return::head_of(&root, spec_id) {
        Ok(head) => head,
        Err(e) => return Ok(failed(&e)),
    };
    let (status, digest) = head
        .as_ref()
        .map_or((None, String::new()), |h| (h.status(), h.digest()));
    let revision = match statecraft_run::spec_return::admit(
        &entries,
        spec_id,
        return_id,
        status.as_deref(),
        &digest,
    ) {
        Ok(revision) => revision,
        Err(refusal) => return Ok(crate::spec_return::refusal_answer(&refusal)),
    };
    let mut choices = choices.clone();
    choices.revise = Some(statecraft_run::work_order::Revise {
        return_id: revision.id.clone(),
        record_hash: revision.record_hash.clone(),
    });
    let revised = Reworked {
        prompt: revision.prompt.clone(),
        base: revision.commit.clone(),
        detail: revision.detail.clone(),
        revise: Some(revision.id.clone()),
        run: revision.run.clone(),
    };
    run_held(
        ctx,
        &root,
        Some(spec_id),
        held,
        None,
        witness,
        context,
        &choices,
        Some(&revised),
        None,
        &Start {
            discard_work: false,
            delegation,
        },
        None,
    )
}

/// [`run_from`] once registration, arming and the repository lock are
/// decided: the report, the policy and the journal read under that lock, and
/// the attempt, appended to the run `again` names where that is not the
/// spec's own. Spec 048 section 3.5 enters here, holding the lock already.
#[allow(clippy::too_many_arguments)]
fn run_held(
    ctx: &Context<'_>,
    root: &Path,
    spec_id: Option<&str>,
    held: Arc<statecraft_run::lock::Held>,
    origin: Option<&Origin<'_>>,
    witness: Requirement,
    context: Option<&Path>,
    choices: &WorkOrderChoices,
    rework: Option<&Reworked>,
    from_loop: Option<&statecraft_trace::context::TraceContext>,
    start: &Start<'_>,
    again: Option<&str>,
) -> Result<Response, Usage> {
    let report = match crate::judge::report_source(root).and_then(|cli| {
        use statecraft_run::report::ReportSource;
        cli.corpus_report(root)
    }) {
        Ok(report) => report,
        Err(e) => return Ok(slice::report_error_answer(&e).erase()),
    };
    let (policy, disagreement) =
        statecraft_run::policy::resolve(root, &statecraft_run::policy::NoDeclarationFiled, None);
    // Spec 003 section 3.1.4 rule 3 and 3.1.5 rule 3: a journal that does not
    // read or verify is a failure, never an empty set of overrides.
    let overrides = match statecraft_run::overrides::read_held(ctx.home, root, &held) {
        Ok(journal) => journal.overrides(),
        Err(e) => return Ok(slice::journal_error_answer(&e).erase()),
    };
    let work = statecraft_run::work::select(&report, &policy, &overrides, disagreement);
    let Some(spec_id) = spec_id else {
        return Err(Usage(RUN_USAGE.to_string()));
    };
    Ok(run_admitted(
        ctx, root, spec_id, work, &report, held, origin, witness, context, choices, rework,
        from_loop, start, again,
    ))
}

/// The run an attempt under `delegation` belongs to (spec 154 section 5 item
/// 9): the delegation's open run of the spec, or a new one. Read under the
/// repository lock.
fn delegated_run(
    home: &Path,
    root: &Path,
    delegation: &str,
    spec: &str,
    return_id: Option<&str>,
) -> Result<String, Response> {
    use statecraft_run::record::RecordError;
    let chain = match Chain::read(home, root) {
        Ok((chain, _)) => chain,
        Err(e @ RecordError::FiledElsewhere { .. }) => return Err(failed(&e.to_string())),
        Err(e) => {
            return Err(slice::halt_refused_answer(
                &statecraft_run::halt::Refusal::from(e),
            ));
        }
    };
    match crate::delegated::open_run(&chain, delegation, spec, return_id) {
        Some(run) => Ok(run),
        None => crate::delegated::new_run_id(spec).map_err(|why| failed(&why)),
    }
}

/// The attempt itself, once [`run`] has admitted it.
#[allow(clippy::too_many_arguments)]
fn run_admitted(
    ctx: &Context<'_>,
    root: &Path,
    spec_id: &str,
    work: statecraft_run::work::WorkList,
    report: &statecraft_run::report::CorpusReport,
    held: Arc<statecraft_run::lock::Held>,
    origin: Option<&Origin<'_>>,
    witness: Requirement,
    context: Option<&Path>,
    choices: &WorkOrderChoices,
    rework: Option<&Reworked>,
    from_loop: Option<&statecraft_trace::context::TraceContext>,
    start: &Start<'_>,
    again: Option<&str>,
) -> Response {
    // A unit of work the policy did not admit is never run, and the reason is
    // the answer (spec 003 section 3.1.1).
    let eligibility = work.eligibility_of(spec_id);
    // Spec 131 section 3.7: a revise attempt does not build the draft, so the
    // policy's refusal does not apply to it; its admission is the return's.
    let revising = rework.and_then(|r| r.revise.clone());
    let admission = match (&eligibility, &revising) {
        (_, Some(return_id)) => statecraft_run::work::Admission::Revise {
            return_id: return_id.clone(),
        },
        (statecraft_run::work::Eligibility::Eligible(item), None) => {
            // Spec 003 section 3.1.4 rule 5: how it was admitted goes into
            // the intent.
            item.admission(&work.policy)
        }
        (_, None) => return slice::work_show_answer(eligibility).erase(),
    };
    // Spec 135 section 3.4: a revise attempt belongs to the run
    // `<spec-id>.<return-id>` and never to the run named after the spec,
    // whose candidate, order and bound it would otherwise hold. A name that
    // is also a spec's is refused before anything is appended.
    // Under a delegation a run has an id of its own (spec 154 section 3.11),
    // and a revision has one of the same form.
    let delegated = match start.delegation {
        None => None,
        Some(id) => match delegated_run(ctx.home, root, id, spec_id, revising.as_deref()) {
            Ok(run) => Some(run),
            Err(answer) => return answer,
        },
    };
    let run_id = match (&delegated, rework) {
        (Some(run), _) => run.as_str(),
        (None, Some(rework)) => rework.run.as_str(),
        (None, None) => again.unwrap_or(spec_id),
    };
    if revising.is_some() && report.lifecycle_of(run_id).is_some() {
        return crate::decision::refused(
            "run-id-taken",
            format!("the revision's run would be named {run_id}, which is a spec id in the corpus"),
        );
    }
    // Spec 004 section 3.17 rule 4: the command coverage at planning, before
    // anything is appended; each refusal here creates no process.
    let planned = match crate::coverage::at_planning(root, spec_id) {
        Ok(planned) => planned,
        Err(why) => return crate::coverage::planning_refused_answer(&why, None).erase(),
    };
    if let Some(why) = planned.refusal() {
        return crate::coverage::planning_refused_answer(&why, Some(&planned)).erase();
    }
    // Spec 003 section 3.1.3: the contract is resolved by the producer and
    // written with the intent, before any effect. It is evidence, not a gate.
    let judge = match crate::judge::report_source(root) {
        Ok(judge) => judge,
        Err(e) => return slice::report_error_answer(&e).erase(),
    };
    let contract =
        statecraft_run::contract::bind(&judge, root, spec_id, report.lifecycle_of(spec_id));
    let mut plan = crate::attempt::AttemptPlan::work_order(spec_id, admission, planned, held);
    plan.witness = witness;
    plan.context = context.map(Path::to_path_buf);
    plan.choices = Some(choices.clone());
    plan.from_loop = from_loop.cloned();
    plan.discard_work = start.discard_work;
    plan.delegation = start.delegation.map(str::to_string);
    if let Some(origin) = origin {
        plan.base = origin.commit.to_string();
        plan.proposal = Some(origin.proposal.to_string());
    }
    if let Some(rework) = rework {
        plan.prompt = rework.prompt.clone().into_bytes();
        plan.base = rework.base.clone();
        if rework.revise.is_some() {
            plan.revise = Some(rework.detail.clone());
        } else {
            plan.rework = Some(rework.detail.clone());
        }
    }
    crate::launch::launch_attempt(ctx.clock, root, ctx.home, run_id, plan, contract, None)
}

// ---------------------------------------------------------- run operations

/// A spec 048 refusal: exit 2, kind `refused`, the closed reason where it has
/// one. Only a `stale-version` refusal was recorded.
fn operation_refused(r: &statecraft_run::operation::Refusal) -> Response {
    let mut value = serde_json::to_value(r).unwrap_or_default();
    value["outcome"] = Value::from("refused");
    Answer::new(value, Exit::Refused, format!("refused: {r}\n"))
        .with_kind(crate::render::ErrorKind::Refused)
}

/// Resolve the stored root, take the repository lock and open the chain, as
/// every write to the run record does (spec 003 section 3.1.4 rule 7).
/// The repository lock for a spec 048 verb, or, when a live `run` holds it,
/// the target and why, so the verb can queue its request for that run's
/// supervisor (section 5, 2026-11-02). Held, a request no supervisor lived to
/// apply is applied first, so the verb's own write follows it.
enum Locked {
    Held(PathBuf, statecraft_run::lock::Held, Chain),
    Busy(PathBuf, String),
}

fn locked_or_busy(ctx: &Context<'_>, path: &Path) -> Result<Locked, Response> {
    let root = registered(ctx.registry, path)?;
    let held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => held,
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(Locked::Busy(root, e.to_string()));
        }
        Err(e) => return Err(failed(&e.to_string())),
    };
    let mut chain = match Chain::open(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return Err(failed(&e.to_string())),
    };
    match statecraft_run::operation::apply_pending(&mut chain, ctx.home, &root) {
        // A file that does not read stops nothing: it is reported here and
        // left in place for an operator (section 5, 2026-11-02).
        Ok(drained) => {
            for why in drained.unreadable {
                eprintln!("warning: {why}; it is left in place and was not applied");
            }
        }
        Err(e) => return Err(failed(&e.to_string())),
    }
    Ok(Locked::Held(root, held, chain))
}

/// A request queued for the supervisor of the live run that holds the lock:
/// exit 0, the change is queued, not done. Its effect is read back from the
/// record (`run events`) once the supervisor applies it.
fn queued_answer(
    ctx: &Context<'_>,
    root: &Path,
    busy: &str,
    request: &statecraft_run::operation::Queued,
) -> Response {
    match statecraft_run::operation::queue(ctx.home, root, request) {
        Ok(file) => {
            let summary = format!(
                "queued for the supervisor of the live run that holds the lock ({busy}); \
                 `run events` shows it once applied\n"
            );
            let value = serde_json::json!({
                "queued": true,
                "request": request,
                "file": file.display().to_string(),
            });
            Answer::new(value, Exit::Ok, summary).erase()
        }
        Err(e) => failed(&e.to_string()),
    }
}

/// What `run lease` was told (spec 048 section 3.2).
pub struct LeaseOperands<'a> {
    /// The target.
    pub path: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// `acquire <controller>`, `release <controller> <lease>` or
    /// `break <operator> <reason...>`.
    pub words: &'a [String],
    /// The controller's process, for `acquire`: the verb's caller.
    pub pid: u32,
}

/// `run lease <path> <run-id> <acquire|release|break> ...` (spec 048 section
/// 3.2): acquire, release or break the run's one controller lease.
pub fn run_lease(ctx: &Context<'_>, op: &LeaseOperands<'_>) -> Result<Response, Usage> {
    use statecraft_run::operation::{self, Controller};
    let usage = || {
        Usage(
            "usage: run lease <path> <run-id> (acquire <controller> | release <controller> \
             <lease> | break <operator> <reason...>)"
                .to_string(),
        )
    };
    enum Act<'w> {
        Acquire(&'w str),
        Release(&'w str, u64),
        Break(&'w str, String),
    }
    let act = match op.words {
        [a, controller] if a == "acquire" => Act::Acquire(controller),
        [a, controller, lease] if a == "release" => match lease.parse::<u64>() {
            Ok(lease) => Act::Release(controller, lease),
            Err(_) => return Err(usage()),
        },
        [a, operator, reason @ ..] if a == "break" && !reason.is_empty() => {
            Act::Break(operator, reason.join(" "))
        }
        _ => return Err(usage()),
    };
    let at = now(ctx.clock);
    let run_id = op.run_id;
    let (_held, mut chain) = match locked_or_busy(ctx, op.path) {
        Ok(Locked::Held(_root, held, chain)) => (held, chain),
        Ok(Locked::Busy(root, busy)) => {
            use statecraft_run::operation::Queued;
            let request = match act {
                Act::Acquire(name) => Queued::LeaseAcquire {
                    run_id: run_id.to_string(),
                    controller: name.to_string(),
                    pid: op.pid,
                    at,
                },
                Act::Release(controller, lease) => Queued::LeaseRelease {
                    run_id: run_id.to_string(),
                    controller: controller.to_string(),
                    lease,
                    at,
                },
                Act::Break(operator, reason) => Queued::LeaseBreak {
                    run_id: run_id.to_string(),
                    operator: operator.to_string(),
                    reason,
                    at,
                },
            };
            return Ok(queued_answer(ctx, &root, &busy, &request));
        }
        Err(answer) => return Ok(answer),
    };
    let result = match act {
        Act::Acquire(name) => {
            operation::acquire(&mut chain, run_id, &Controller { name, pid: op.pid }, &at)
        }
        Act::Release(controller, lease) => {
            operation::release(&mut chain, run_id, controller, lease, &at)
        }
        Act::Break(operator, reason) => {
            operation::break_lease(&mut chain, run_id, operator, &reason, &at)
        }
    };
    Ok(match result {
        Err(e) => failed(&e.to_string()),
        Ok(Err(refusal)) => operation_refused(&refusal),
        Ok(Ok(change)) => {
            let summary = format!(
                "{} lease {} of run {run_id} for controller {}; the run is at version {}\n",
                change.change, change.lease.id, change.lease.controller, change.version
            );
            Answer::new(change, Exit::Ok, summary).erase()
        }
    })
}

/// What `run op` was told (spec 048 section 3.3).
pub struct OperationOperands<'a> {
    /// The target.
    pub path: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// `retry`, `continue` or `abort`, or their dotted names.
    pub operation: &'a str,
    /// The controller submitting it.
    pub controller: &'a str,
    /// The lease it presents.
    pub lease: &'a str,
    /// Its idempotency key.
    pub key: &'a str,
    /// The run version it was decided against.
    pub version: &'a str,
    /// Why.
    pub reason: &'a str,
}

/// `run op <path> <run-id> <retry|continue|abort> <controller> <lease> <key>
/// <version> [<reason...>]` (spec 048 sections 3.1 to 3.5).
///
/// The library decides by section 3.3's rules under the repository lock and
/// makes the intent durable. A retry then runs `run`'s own path for the run's
/// unit of work, under the lock this operation already holds (section 3.5),
/// and its outcome is appended only after that path returns. An abort's
/// effect is its `stop-requested` point. While a live run holds the lock, an
/// abort is queued for that run's supervisor and answered 0 as queued, and a
/// retry or continue is answered `lock-busy` (section 5, 2026-11-02).
pub fn run_operation(ctx: &Context<'_>, op: &OperationOperands<'_>) -> Result<Response, Usage> {
    use statecraft_run::operation::{self, Completion, Operation, Request, Submitted};
    let usage = || {
        Usage(
            "usage: run op <path> <run-id> <retry|continue|abort> <controller> <lease> <key> \
             <version> [<reason...>]"
                .to_string(),
        )
    };
    let Some(operation) = Operation::parse(op.operation) else {
        return Err(usage());
    };
    let (Ok(lease), Ok(version)) = (op.lease.parse::<u64>(), op.version.parse::<u64>()) else {
        return Err(usage());
    };
    if op.key.is_empty() || op.controller.is_empty() {
        return Err(usage());
    }
    // Section 3.5: an operation that launches is admitted as `run` is, and
    // `run` refuses an unarmed target before it takes the lock.
    if operation.launches()
        && let Ok(root) = registered(ctx.registry, op.path)
        && !ctx.registry.get(&root).is_some_and(|r| r.armed)
    {
        return Ok(bind::unarmed_answer(&root).erase());
    }
    let at = now(ctx.clock);
    let (root, held, mut chain) = match locked_or_busy(ctx, op.path) {
        Ok(Locked::Held(root, held, chain)) => (root, held, chain),
        // Section 5, 2026-11-02: a live run holds the lock, so an abort is
        // queued for its supervisor, which decides it by the same rules. A
        // retry or continue needs the slot that live attempt holds.
        Ok(Locked::Busy(root, busy)) if operation == Operation::Abort => {
            let request = statecraft_run::operation::Queued::Abort {
                run_id: op.run_id.to_string(),
                controller: op.controller.to_string(),
                lease,
                key: op.key.to_string(),
                version,
                reason: op.reason.to_string(),
                at,
            };
            return Ok(queued_answer(ctx, &root, &busy, &request));
        }
        Ok(Locked::Busy(_, busy)) => return Ok(slice::lock_busy_answer(&busy).erase()),
        Err(answer) => return Ok(answer),
    };
    // Shared with a launch, and held here until this operation's outcome is
    // durable (section 3.5).
    let held = Arc::new(held);
    let request = Request {
        run_id: op.run_id,
        controller: op.controller,
        lease,
        key: op.key,
        version,
        operation,
        reason: op.reason,
        at: &at,
    };
    let accepted = match operation::submit(&mut chain, &request) {
        Err(e) => return Ok(failed(&e.to_string())),
        Ok(Submitted::Refused(refusal)) => return Ok(operation_refused(&refusal)),
        Ok(Submitted::Replayed(recorded)) => {
            // Rule 2: nothing appended; the answer is what the key holds.
            if let Some(refusal) = &recorded.refusal {
                return Ok(operation_refused(refusal));
            }
            let summary = format!(
                "key {} is already recorded for run {} as {} at version {}; nothing was \
                 appended\n",
                recorded.key,
                op.run_id,
                recorded.operation.word(),
                recorded.version
            );
            let value = serde_json::json!({ "replayed": true, "operation": recorded });
            return Ok(Answer::new(value, Exit::Ok, summary).erase());
        }
        Ok(Submitted::Accepted(accepted)) => accepted,
    };

    let (completion_exit, launch) = match operation {
        Operation::Abort => (Exit::Ok, None),
        Operation::Retry => {
            let before = operation::fold(&chain, op.run_id).attempts.len();
            // Spec 154 section 3.11: the run's own spec is built again, in
            // that run. A revision is not: its name is no unit of work, and
            // `run` says so.
            let spec = match statecraft_run::spec_return::revision_of_run(&chain, op.run_id) {
                Some(_) => op.run_id.to_string(),
                None => statecraft_run::spec_return::spec_of_run(&chain, op.run_id),
            };
            drop(chain);
            let answer = match run_held(
                ctx,
                &root,
                Some(&spec),
                Arc::clone(&held),
                None,
                Requirement::DEFAULT,
                None,
                // Spec 080 section 3.1: a retry is a new attempt under the
                // run's work order, which it copies.
                &WorkOrderChoices::default(),
                None,
                None,
                &Start::default(),
                Some(op.run_id),
            ) {
                Ok(answer) => answer,
                Err(Usage(detail)) => failed(&detail),
            };
            chain = match Chain::open(ctx.home, &root) {
                Ok((chain, _)) => chain,
                // The launch ran and its own records are durable, but the
                // record cannot be reopened to append this operation's
                // outcome. Nothing can be written without it, so the intent
                // stays as the fold shows one no outcome followed, and a
                // re-presented key replays it rather than launching again
                // (rule 2). The answer says so instead of a bare failure.
                Err(e) => {
                    return Ok(failed(&format!(
                        "{} under key {} for run {} launched (exit {}), but the record could \
                         not be reopened to append its outcome, so the operation stays \
                         accepted with no outcome: {e}",
                        operation.word(),
                        accepted.key,
                        op.run_id,
                        answer.exit.code()
                    )));
                }
            };
            (answer.exit, Some((before, answer)))
        }
        // Submit refuses it for every adapter before any intent is appended
        // (section 3.1), so no accepted intent exists here to complete.
        Operation::Continue => {
            unreachable!("submit refuses attempt.continue for every adapter, yet accepted it")
        }
    };
    let state = operation::fold(&chain, op.run_id);
    let completion = match &launch {
        None => Completion::StopRequested,
        Some((before, answer)) => Completion::Launched {
            attempt: state.attempts.get(*before),
            exit: answer.exit.code(),
        },
    };
    let detail = match operation::complete(&mut chain, &accepted, completion, &at) {
        Ok(detail) => detail,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let mut summary = format!(
        "{} accepted for run {} under key {} at version {}: {}\n",
        operation.word(),
        op.run_id,
        accepted.key,
        accepted.version,
        detail["result"].as_str().unwrap_or_default()
    );
    let mut value = serde_json::json!({
        "replayed": false,
        "accepted": accepted,
        "outcome": detail,
    });
    if let Some((_, answer)) = launch {
        summary.push_str(&answer.summary);
        value["run"] = answer.value;
    } else {
        summary.push_str(
            "stop-requested; stop-confirmed is recorded only when the attempt's cancelled \
             outcome is durable\n",
        );
    }
    Ok(Answer::new(value, completion_exit, summary).erase())
}

/// `run events <path> <run-id> [--after <cursor>]` (spec 048 section 3.6): the
/// run's records after a cursor, with the next cursor. A read: no lease, no
/// lock, nothing written.
pub fn run_events(
    ctx: &Context<'_>,
    path: &Path,
    run_id: &str,
    after: Option<&str>,
) -> Result<Response, Usage> {
    let after = match after.map(str::parse::<u64>) {
        None => None,
        Some(Ok(cursor)) => Some(cursor),
        Some(Err(_)) => {
            return Err(Usage(
                "usage: run events <path> <run-id> [--after <cursor>]".to_string(),
            ));
        }
    };
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let chain = match Chain::open(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let events = statecraft_run::operation::events(&chain, run_id, after);
    let mut summary = format!(
        "{} record(s) of run {run_id} after {}; next cursor {}\n",
        events.events.len(),
        after.map_or("the start".to_string(), |c| c.to_string()),
        events.next.map_or("none".to_string(), |c| c.to_string())
    );
    // Spec 080 section 3.4: a question still open, with its age, whatever
    // the cursor, since its records may all precede it.
    let open = slice::OpenQuestionView::of_run(&chain, run_id, ctx.clock.now_unix());
    for q in &open {
        summary.push_str(&q.describe());
    }
    let mut value = match serde_json::to_value(&events) {
        Ok(value) => value,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    value["openQuestions"] = serde_json::json!(open);
    Ok(Answer::new(value, Exit::Ok, summary).erase())
}

/// The usage line of `record events`.
pub const RECORD_EVENTS_USAGE: &str = "usage: record events <path> [--after \
                                       <position>:<record-hash>] [--limit <1 to 10000>]";

/// `record events <path> [--after <position>:<record-hash>] [--limit <n>]`
/// (spec 125 section 3.5): the repository's whole record after a cursor, every
/// run's and those of no run. A read: no lock is taken and nothing is created,
/// not even the records directory of a repository with no chain yet.
///
/// # Errors
///
/// A cursor or a limit that does not parse is usage, before any read.
pub fn record_events(
    ctx: &Context<'_>,
    path: &Path,
    after: Option<&str>,
    limit: Option<&str>,
) -> Result<Response, Usage> {
    use statecraft_run::operation::{
        CursorRefusal, RECORD_EVENTS_DEFAULT_LIMIT, RECORD_EVENTS_MAX_LIMIT, RecordCursor,
    };
    let usage = || Usage(RECORD_EVENTS_USAGE.to_string());
    let after = after
        .map(|text| RecordCursor::parse(text).ok_or_else(usage))
        .transpose()?;
    let limit = match limit {
        None => RECORD_EVENTS_DEFAULT_LIMIT,
        Some(text) => text
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=RECORD_EVENTS_MAX_LIMIT).contains(n))
            .ok_or_else(usage)?,
    };
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let chain = match Chain::read(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let read = match statecraft_run::operation::record_events(&chain, after.as_ref(), limit) {
        Ok(read) => read,
        Err(refusal) => {
            let mut value = serde_json::json!({
                "outcome": "refused",
                "reason": refusal.reason(),
                "detail": refusal.to_string(),
            });
            match &refusal {
                CursorRefusal::Mismatch { cursor, found } => {
                    value["cursor"] = serde_json::json!(cursor);
                    value["found"] = serde_json::json!(RecordCursor {
                        position: cursor.position,
                        record_hash: found.clone(),
                    });
                }
                CursorRefusal::Ahead { cursor, head } => {
                    value["cursor"] = serde_json::json!(cursor);
                    value["head"] = serde_json::json!(head);
                }
            }
            let summary = format!("refused: {}: {refusal}\n", refusal.reason());
            return Ok(Answer::new(value, Exit::Refused, summary)
                .with_kind(crate::render::ErrorKind::Refused));
        }
    };
    let word = |cursor: &Option<RecordCursor>, none: &str| {
        cursor
            .as_ref()
            .map_or(none.to_string(), ToString::to_string)
    };
    let mut summary = format!(
        "{} record(s) after {}; next cursor {}; head {}{}\n",
        read.events.len(),
        word(&read.after, "the start"),
        word(&read.next, "none"),
        word(&read.head, "none"),
        if read.more { "; more remain" } else { "" }
    );
    let undecodable = read.events.iter().filter(|e| e.undecodable).count();
    if undecodable > 0 {
        summary.push_str(&format!(
            "{undecodable} of them do not decode as an entry\n"
        ));
    }
    if let Some(torn) = &read.torn_tail {
        summary.push_str(&format!(
            "torn tail: {} byte(s) at offset {} are an incomplete record, and are not counted\n",
            torn.bytes, torn.offset
        ));
    }
    Ok(Answer::new(read, Exit::Ok, summary).erase())
}

// --------------------------------------------------------- operator answers

/// What `run answer` was told (spec 080 section 3.5).
pub struct AnswerOperands<'a> {
    /// The target.
    pub path: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// The question, `question-NNNNNN`.
    pub question_id: &'a str,
    /// `allow` or `deny`.
    pub decision: &'a str,
    /// Who decides.
    pub operator: &'a str,
    /// Why.
    pub reason: &'a str,
    /// What a denied session is shown, if anything.
    pub note: Option<&'a str>,
    /// The CLI, or a loopback cockpit session, which needs a live grant.
    pub origin: statecraft_run::input::Origin,
    /// The state the answer is given for (spec 188 section 3.1).
    pub expected: statecraft_run::question::Expected,
}

/// The usage line of `run answer`.
pub const ANSWER_USAGE: &str = "usage: run answer <path> <run-id> <question-id> <allow|deny> \
                                <operator> <reason...> [--expect-attempt <n>] \
                                [--expect-question <record-hash>] \
                                [--expect-input <digest>] [--note <text>]";

/// `run answer <path> <run-id> <question-id> <allow|deny> <operator>
/// <reason...> [--note <text>]` (spec 080 section 3.5).
///
/// With a live run holding the lock, the answer is decided against the record
/// as it stands and, if the record would take it, queued for that run's
/// supervisor, which records it and only then writes the file the gate waits
/// for (I-1); the answer is 0 as queued. With the lock free there is no
/// supervisor, so the answer is decided and recorded here, under the lock, and
/// no gate learns of it. A question that is not open, a cockpit session with
/// no live control grant, an attempt that has ended and an empty operator or
/// reason are each refused with exit 2, and nothing is appended or queued. An
/// answer given for another state is refused before any of those, `stale` with
/// what was expected and what the record holds (spec 188 section 3.1).
pub fn run_answer(ctx: &Context<'_>, op: &AnswerOperands<'_>) -> Result<Response, Usage> {
    use statecraft_run::question::{self, Answer as Answered, Decision};
    let Some(decision) = Decision::parse(op.decision) else {
        return Err(Usage(ANSWER_USAGE.to_string()));
    };
    let now_unix = ctx.clock.now_unix();
    let answer = Answered {
        run_id: op.run_id.to_string(),
        question_id: op.question_id.to_string(),
        decision,
        operator: op.operator.to_string(),
        reason: op.reason.to_string(),
        note: op.note.map(str::to_string),
        origin: Some(op.origin.clone()),
        at: now(ctx.clock),
        answerer: None,
    };
    let refused = |e: &question::AnswerError| match e.reason() {
        Some(_) => answer_refused(e.refusal()),
        None => failed(&e.to_string()),
    };
    let (root, _held, mut chain) = match locked_or_busy(ctx, op.path) {
        Ok(Locked::Held(root, held, chain)) => (root, held, chain),
        Ok(Locked::Busy(root, busy)) => {
            // Read, not written: the supervisor holding the lock appends.
            let chain = match Chain::open(ctx.home, &root) {
                Ok((chain, _)) => chain,
                Err(e) => return Ok(failed(&e.to_string())),
            };
            if let Err(e) = question::check_answer(&chain, &answer, &op.expected, now_unix) {
                return Ok(refused(&e));
            }
            let file = match question::queue_expecting(ctx.home, &root, &answer, &op.expected) {
                Ok(file) => file,
                Err(e) => return Ok(failed(&e.to_string())),
            };
            let summary = format!(
                "{} of {} queued for the supervisor of the live run that holds the lock ({busy}); \
                 it records the answer before the gate learns of it, and `run events` shows it\n",
                decision.word(),
                op.question_id
            );
            let value = serde_json::json!({
                "queued": true,
                "answer": answer,
                "file": file.display().to_string(),
            });
            return Ok(Answer::new(value, Exit::Ok, summary).erase());
        }
        Err(answer) => return Ok(answer),
    };
    // An answer no supervisor lived to take is taken, or refused in the
    // record's terms, before this one.
    match question::apply_pending(&mut chain, ctx.home, &root, now_unix, &answer.at) {
        Ok(drained) => {
            for why in drained.unreadable {
                eprintln!("warning: {why}; it is left in place and was not applied");
            }
        }
        Err(e) => return Ok(failed(&e.to_string())),
    }
    let taken =
        match question::take_expecting(&mut chain, &answer, &op.expected, now_unix, &answer.at) {
            Ok(taken) => taken,
            Err(e) => return Ok(failed(&e.to_string())),
        };
    if let Some(refusal) = taken.refused {
        return Ok(answer_refused(refusal));
    }
    let summary = format!(
        "{} of {} recorded; no live supervisor holds the lock, so no gate learns of it\n",
        decision.word(),
        op.question_id
    );
    let value = serde_json::json!({ "queued": false, "answer": answer, "taken": taken });
    Ok(Answer::new(value, Exit::Ok, summary).erase())
}

/// An answer refused, from [`question::AnswerError::refusal`]: exit 2, and the
/// error kind `stale` when it was given for another state (spec 188 section
/// 3.1, as spec 126 section 3.2 has it).
///
/// [`question::AnswerError::refusal`]: statecraft_run::question::AnswerError::refusal
fn answer_refused(mut refusal: serde_json::Value) -> Response {
    let reason = refusal["reason"].as_str().unwrap_or("invalid-answer");
    let detail = refusal["detail"].as_str().unwrap_or_default();
    if refusal.get("expected").is_none() {
        return input_refused(reason, detail);
    }
    let summary = format!("refused: {detail}\n");
    refusal["outcome"] = serde_json::Value::from("refused");
    Answer::new(refusal, Exit::Refused, summary).with_kind(crate::render::ErrorKind::Stale)
}

// ---------------------------------------------------------- operator input

/// What `input note` or `input command` was told (spec 053 section 3).
pub struct InputOperands<'a> {
    /// The target.
    pub path: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// Note or command.
    pub kind: statecraft_run::input::InputKind,
    /// Who sends it.
    pub author: &'a str,
    /// Why.
    pub reason: &'a str,
    /// How long it stands, in seconds from now.
    pub expires_in: &'a str,
    /// The steering text, or the command.
    pub body: &'a str,
    /// A command's spec 048 operands: controller, lease, key and version.
    pub operation: Option<[&'a str; 4]>,
    /// The CLI, or a loopback cockpit session, which needs a live grant.
    pub origin: statecraft_run::input::Origin,
}

/// An input refused before or by its record: exit 2, the closed reason.
fn input_refused(reason: &str, detail: &str) -> Response {
    let value = serde_json::json!({ "reason": reason, "detail": detail, "outcome": "refused" });
    Answer::new(
        value,
        Exit::Refused,
        format!("refused: {reason}: {detail}\n"),
    )
    .with_kind(crate::render::ErrorKind::Refused)
}

/// The attempt an input is for: the run's latest. A note is then refused
/// unless it is live, by the record (section 3.3).
fn input_attempt(chain: &Chain, run_id: &str) -> Option<u32> {
    statecraft_run::session::runs(chain)
        .into_iter()
        .find(|r| r.id == run_id)
        .and_then(|r| r.attempts.last().map(|a| a.number))
}

/// `input note <path> <run-id> <author> <reason> <expires-in-seconds>
/// <body...>` and `input command <path> <run-id> <controller> <lease> <key>
/// <version> <author> <reason> <expires-in-seconds> <body...>` (spec 053
/// sections 3.1 to 3.4, operands chosen in section 5, 2026-11-02).
///
/// With the repository lock free the input is recorded `pending` here, and a
/// command is then decided by spec 048: `abort` is its `attempt.abort` with
/// the input as the reason, and any other command its `attempt.continue`,
/// refused `capability-undeclared` for every adapter. With a live run holding
/// the lock the request is queued for that run's supervisor, which records
/// it and places it, and the answer is 0 as queued. A cockpit session with no
/// live control grant is refused `control-not-granted` either way.
pub fn input_submit(ctx: &Context<'_>, op: &InputOperands<'_>) -> Result<Response, Usage> {
    use statecraft_run::input::{self, InputKind, Operands, Origin, Request, Submission};
    let usage = || {
        Usage(match op.kind {
            InputKind::Note => {
                "usage: input note <path> <run-id> <author> <reason> <expires-in-seconds> \
                 <body...>"
                    .to_string()
            }
            InputKind::Command => {
                "usage: input command <path> <run-id> <controller> <lease> <key> <version> \
                 <author> <reason> <expires-in-seconds> <body...>"
                    .to_string()
            }
        })
    };
    let Ok(seconds) = op.expires_in.parse::<i64>() else {
        return Err(usage());
    };
    if seconds <= 0 || op.body.trim().is_empty() {
        return Err(usage());
    }
    let at = now(ctx.clock);
    let operation = match (op.kind, op.operation) {
        (InputKind::Note, None) => None,
        (InputKind::Command, Some([controller, lease, key, version])) => {
            let (Ok(lease), Ok(version)) = (lease.parse::<u64>(), version.parse::<u64>()) else {
                return Err(usage());
            };
            if controller.is_empty() || key.is_empty() {
                return Err(usage());
            }
            Some(Operands {
                controller: controller.to_string(),
                lease,
                key: key.to_string(),
                version,
                at: at.clone(),
            })
        }
        _ => return Err(usage()),
    };
    // A lifetime past the end of the clock is malformed, not a note that
    // expired before it was placed.
    let now_unix = ctx.clock.now_unix();
    let Some(expires_at) = now_unix.checked_add(seconds) else {
        return Err(usage());
    };
    let request = |attempt: u32| Request {
        submission: Submission {
            kind: op.kind,
            body: op.body.to_string(),
            author: op.author.to_string(),
            reason: op.reason.to_string(),
            run_id: op.run_id.to_string(),
            attempt,
            expires_at,
            origin: op.origin.clone(),
        },
        operation: operation.clone(),
    };
    let no_run = || {
        input_refused(
            "no-such-attempt",
            &format!("the record holds no attempt of run {}", op.run_id),
        )
    };
    // Section 3.4: a cockpit session submits nothing without a live grant,
    // and learns that before anything else.
    let ungranted = |chain: &Chain| match &op.origin {
        Origin::Cockpit { session } if input::live_grant(chain, session, now_unix).is_none() => {
            let e = input::InputError::ControlNotGranted {
                session: session.clone(),
            };
            Some(input_refused(e.reason(), &e.to_string()))
        }
        _ => None,
    };
    let (root, _held, mut chain) = match locked_or_busy(ctx, op.path) {
        Ok(Locked::Held(root, held, chain)) => (root, held, chain),
        Ok(Locked::Busy(root, busy)) => {
            // Read, not written: the supervisor holding the lock appends.
            let chain = match Chain::open(ctx.home, &root) {
                Ok((chain, _)) => chain,
                Err(e) => return Ok(failed(&e.to_string())),
            };
            if let Some(refused) = ungranted(&chain) {
                return Ok(refused);
            }
            let Some(attempt) = input_attempt(&chain, op.run_id) else {
                return Ok(no_run());
            };
            let request = request(attempt);
            let file = match input::queue(ctx.home, &root, &request) {
                Ok(file) => file,
                Err(e) => return Ok(failed(&e.to_string())),
            };
            let value = serde_json::json!({
                "queued": true,
                "request": request,
                "file": file.display().to_string(),
            });
            let queued = format!(
                "queued for the supervisor of the live run that holds the lock ({busy}); it \
                 records the input pending before anything else, and `run events` shows it\n"
            );
            // Section 3.3: no state lets a continue be accepted, so the answer
            // is known; the supervisor records the input and decides it.
            if op.kind == InputKind::Command && !input::is_abort(op.body) {
                let mut answer = input_refused(
                    "capability-undeclared",
                    "no adapter declares that it can resume a provider session, so \
                     attempt.continue is refused for every adapter; the input itself is queued",
                );
                answer.value["queued"] = value;
                return Ok(answer);
            }
            return Ok(Answer::new(value, Exit::Ok, queued).erase());
        }
        Err(answer) => return Ok(answer),
    };
    // A request no supervisor lived to take is taken before this one.
    match input::apply_pending(&mut chain, ctx.home, &root, now_unix, &at) {
        Ok(drained) => {
            for why in drained.unreadable {
                eprintln!("warning: {why}; it is left in place and was not applied");
            }
        }
        Err(e) => return Ok(failed(&e.to_string())),
    }
    if let Some(refused) = ungranted(&chain) {
        return Ok(refused);
    }
    let Some(attempt) = input_attempt(&chain, op.run_id) else {
        return Ok(no_run());
    };
    let request = request(attempt);
    let taken = match input::take(&mut chain, &request, now_unix, &at) {
        Ok(taken) => taken,
        Err(e) => return Ok(failed(&e.to_string())),
    };
    if let Some(refused) = &taken.refused {
        let reason = refused["reason"].as_str().unwrap_or("invalid-input");
        let detail = refused["detail"].as_str().unwrap_or_default();
        return Ok(input_refused(reason, detail));
    }
    let id = taken.id.clone().unwrap_or_default();
    let mut summary = format!(
        "{} {id} recorded pending for run {} attempt {attempt}\n",
        match op.kind {
            InputKind::Note => "note",
            InputKind::Command => "command",
        },
        op.run_id
    );
    let mut value = serde_json::json!({ "queued": false, "input": taken });
    if let Some(decided) = &taken.operation {
        if let Some(refusal) = decided.get("refused").or_else(|| {
            decided
                .get("replayed")
                .and_then(|r| r.get("refusal"))
                .filter(|r| !r.is_null())
        }) {
            let mut answer = input_refused(
                refusal["reason"].as_str().unwrap_or("precondition"),
                refusal["detail"].as_str().unwrap_or_default(),
            );
            answer.value["input"] = value["input"].take();
            return Ok(answer);
        }
        summary.push_str(if decided.get("replayed").is_some() {
            "its abort is already recorded under that key; nothing more was appended\n"
        } else {
            "abort accepted: stop-requested; the attempt ends cancelled\n"
        });
        value["operation"] = decided.clone();
    }
    Ok(Answer::new(value, Exit::Ok, summary).erase())
}

// ----------------------------------------------------------- startup trial

/// What `startup trial` was told: the origins the operator stated (exactly
/// one is admissible) and the deadline in seconds.
pub struct TrialOperands {
    /// Each origin stated, in order.
    pub stated: Vec<statecraft_home::trial::Origin>,
    /// The deadline, in seconds.
    pub deadline: u64,
}

/// `startup trial <path> (--provider-session | --synthetic) [--deadline <s>]`
/// (spec 006 section 3.11.4, spec 002 section 3.33).
///
/// The trial drives a session, so it has `run`'s preconditions, a registered
/// and armed target, judged first. `None` operands are ones the caller could
/// not read; they are usage only after those, as the verb orders them. Every
/// refusal here comes before an attempt is appended, so a refused trial
/// spends nothing.
pub fn startup_trial(
    ctx: &Context<'_>,
    path: &Path,
    operands: Option<TrialOperands>,
) -> Result<Response, Usage> {
    use statecraft_home::trial;
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let registration = ctx.registry.get(&root).expect("resolved above");
    if !registration.armed {
        return Ok(bind::unarmed_answer(&root).erase());
    }
    let Some(operands) = operands else {
        return Err(Usage(format!(
            "usage: startup trial{}",
            crate::manage::usage(crate::commands::Verb::StartupTrial)
        )));
    };
    let refused = |why: &str| Ok(slice::trial_refused_answer(why).erase());
    let origin = match operands.stated.as_slice() {
        [one] => *one,
        [] => {
            return refused(
                "the trial runs a provider session or a local fake, and the operator must                      say which: pass --provider-session or --synthetic",
            );
        }
        _ => return refused("--provider-session and --synthetic contradict each other; pass one"),
    };
    let deadline = operands.deadline;
    if let Some(why) = trial::refuses_deadline(deadline) {
        return refused(&why);
    }
    let manifest = match statecraft_environment::manifest::Manifest::read(&root) {
        Ok(Some(m)) => m,
        Ok(None) => {
            return refused(&format!(
                "{} holds no manifest, so it is not a managed project",
                root.display()
            ));
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    let layout = statecraft_home::home::Layout::new(ctx.home);
    let standing = statecraft_home::required::evaluate(&layout, &manifest, None);
    if matches!(standing, statecraft_home::required::Standing::Unrequired) {
        return refused(
            "the project commits no harness requirement, so a run is not gated and a trial                  could not answer its question; commit one with `harness upgrade` first",
        );
    }
    if let Some(reason) = standing.refuses_a_run() {
        return Ok(bind::harness_refused_answer(&root, &reason).erase());
    }
    match Chain::open(ctx.home, &root) {
        Ok((chain, _)) => {
            if let Some(run) = statecraft_run::session::runs(&chain)
                .into_iter()
                .find(|r| r.id == trial::RUN_ID && !r.attempts.is_empty())
            {
                return refused(&format!(
                    "this project's trial is spent: run {} holds {} attempt(s). A trial \
                     happens once per project, and an uncertain one is never replayed; \
                     inspect it with `startup show {} {}`",
                    trial::RUN_ID,
                    run.attempts.len(),
                    root.display(),
                    trial::RUN_ID
                ));
            }
        }
        Err(e) => return Ok(failed(&e.to_string())),
    }
    if root.join(trial::SENTINEL).exists() {
        return refused(&format!(
            "{} already exists in the project, so the sentinel's nonce could not be the \
             only copy",
            trial::SENTINEL
        ));
    }
    Ok(crate::launch::launch_attempt(
        ctx.clock,
        &root,
        ctx.home,
        trial::RUN_ID,
        crate::attempt::AttemptPlan::trial(deadline),
        statecraft_run::contract::Binding::not_a_unit_of_work(),
        Some(crate::attempt::TrialRun {
            origin,
            deadline_seconds: deadline,
            sentinel: None,
            probed_version: None,
            settings_written: None,
            entries: Vec::new(),
            decision: None,
            process: statecraft_home::trial::ProcessEnd::default(),
        }),
    ))
}
