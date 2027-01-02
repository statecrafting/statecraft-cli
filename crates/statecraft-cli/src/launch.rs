//! The shared attempt launch (spec 040 slice 3): begin, prepare, supervise
//! and conclude one attempt through the adapter, for `run` and for `startup
//! trial`. Moved from the binary in order, with its supervision and held
//! resources unchanged; it returns its answer and prints nothing.

#![allow(clippy::too_many_lines)]

use crate::application::{Response, failed};
use crate::attempt::{
    AttemptPlan, TrialRun, finalize_startup, manifest_adapter_name, provider_version, unlaunched,
};
use crate::exit::Exit;
use crate::render::Answer;
use crate::{adapters, bind, slice};
use statecraft_environment::time::Clock;
use statecraft_run::record::Chain;

/// The startup intent could not be recorded before admission, so nothing was
/// launched and no attempt was appended. This is not a boundary failure.
pub fn startup_record_refused(why: &str) -> Response {
    Answer::new(
        serde_json::json!({
            "outcome": "refused",
            "reason": statecraft_home::launch::STARTUP_RECORD_GUARD,
            "detail": why,
            "startup": { "launched": false, "error": why },
        }),
        Exit::Refused,
        format!("statecraft: startup refused: {why}"),
    )
}

/// Spec 019 section 3.2: the context packets could not be assembled, or the
/// manifest they compose may not execute. Refused before the intent, so no
/// attempt was appended and nothing was launched.
pub fn context_refused(detail: &str) -> Response {
    Answer::new(
        serde_json::json!({ "outcome": "refused", "reason": "context-ineligible", "detail": detail }),
        Exit::Refused,
        format!("statecraft: context refused: {detail}"),
    )
}

/// Spec 080 section 3.1: a choice the work order's rules refuse. Refused
/// before the intent, so no attempt was appended and nothing was launched.
pub fn work_order_refused(refusal: &statecraft_run::work_order::Refusal) -> Response {
    Answer::new(
        serde_json::json!({
            "outcome": "refused",
            "reason": refusal.reason(),
            "member": refusal.member,
            "detail": refusal.to_string(),
        }),
        Exit::Refused,
        format!("statecraft: work order refused: {refusal}"),
    )
    .with_kind(crate::render::ErrorKind::Refused)
}

/// Spec 095 section 3.5 (R-4): a work order that sets a token or cost limit
/// is refused at dispatch when its attempt would not be delivered through
/// the provider gateway, which is the one place its usage is counted: a
/// witnessed attempt, an adapter that declares no gateway route, or one
/// given no per-run provider configuration. `None` when the order sets no
/// limit or the attempt takes the gateway.
#[must_use]
pub fn spend_limits_refused(
    order: &statecraft_run::work_order::WorkOrder,
    witnessed: bool,
    routed: bool,
    configured: bool,
) -> Option<Response> {
    use statecraft_run::work_order::{BUDGET_COST, BUDGET_TOKENS};
    let member = if order.budget_tokens.is_some() {
        BUDGET_TOKENS
    } else if order.budget_cost_micro_usd.is_some() {
        BUDGET_COST
    } else {
        return None;
    };
    let path = if witnessed {
        "the attempt is witnessed, and a witnessed attempt keeps spec 042's delivery and \
         passes through no gateway"
    } else if !routed {
        "the adapter declares no gateway route"
    } else if !configured {
        "the adapter is given no per-run provider configuration, so no gateway is opened"
    } else {
        return None;
    };
    Some(work_order_refused(&statecraft_run::work_order::Refusal {
        member,
        detail: format!(
            "{path}; its usage cannot be counted, and a ceiling that cannot be counted is not a \
             ceiling"
        ),
    }))
}

/// Spec 080 section 3.3: the reason a malformed `project.ask` refuses the run
/// with (section 5, 2026-12-04).
pub const ASK_PATHS_MALFORMED: &str = "ask-paths-malformed";

/// Spec 080 section 3.3: the `project.ask` member of a declaration file's
/// bytes (`None` when the file does not exist), as written. No file, no
/// `project` and no `ask` all declare nothing.
///
/// # Errors
///
/// A file that does not parse, or an `ask` that is not a list of strings,
/// named: the run is refused as malformed.
pub fn ask_entries(file: Option<&[u8]>) -> Result<Option<Vec<String>>, String> {
    let path = statecraft_adapter::coverage::DECLARATION_PATH;
    let Some(bytes) = file else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("{path} does not parse as JSON: {e}"))?;
    let Some(ask) = value.get("project").and_then(|p| p.get("ask")) else {
        return Ok(None);
    };
    let Some(list) = ask.as_array() else {
        return Err(format!("{path}: `project.ask` is not a list of paths"));
    };
    list.iter()
        .enumerate()
        .map(|(i, entry)| {
            entry
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{path}: `project.ask[{i}]` is {entry}, not a path"))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

/// Whether the attempt will have an admission gate to hold a question at.
/// The launch registers one only for a project whose environment requires a
/// harness revision (spec 015 section 3.32), so an attempt that can ask is
/// refused without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskGate {
    /// The project declares no environment.
    NoEnvironment,
    /// Its environment requires no harness revision.
    NoRequiredRevision,
    /// One will be registered.
    Registered,
}

impl AskGate {
    /// For a project that declares an environment or not, and the revision it
    /// requires.
    #[must_use]
    pub fn of(environment: bool, required: Option<&str>) -> Self {
        match (environment, required) {
            (false, _) => Self::NoEnvironment,
            (true, None) => Self::NoRequiredRevision,
            (true, Some(_)) => Self::Registered,
        }
    }

    /// Why there will be none.
    const fn missing(self) -> Option<&'static str> {
        match self {
            Self::NoEnvironment => Some("the project declares no environment"),
            Self::NoRequiredRevision => Some("the project requires no harness revision"),
            Self::Registered => None,
        }
    }
}

/// Spec 080 sections 3.2, 3.3 and 3.6, and spec 089 section 3.2: what an
/// attempt's admission gate asks about, decided at dispatch, before anything
/// is appended or launched. The checks run in this order, and the first that
/// refuses answers:
///
/// 1. `ask`, the project's committed `project.ask` as read at the base: a
///    malformed member refuses [`ASK_PATHS_MALFORMED`] and names it;
/// 2. an attempt that can ask (mode `ask`, or declared ask paths) needs the
///    adapter's tool classes: `capability-undeclared` naming `tool_classes`;
/// 3. declared ask paths need a boundary that can hold a path read-only and
///    lift it for one call ([`statecraft_home::question::hold_supported`]):
///    `boundary-unavailable`;
/// 4. an attempt that can ask needs an admission gate to hold the call, so a
///    project that declares no environment, or whose environment requires no
///    harness revision, is refused `work-order-refused` naming `mode`;
/// 5. its question expiry must not exceed what some provider version was
///    measured holding a hook for (`expiry_refused`, normally
///    [`statecraft_home::question::refuses_every_version`]):
///    `work-order-refused` naming `questionExpirySeconds`. The version the
///    launch will start is not known here; [`launch_attempt`] compares the
///    expiry with the measured hold of the version its confined probe
///    reports, before the attempt's intent ([`hold_refused`]);
/// 6. spec 099 section 3.3: an attempt that can ask relies on a gate beyond
///    startup admission, so the adapter must declare `hook_failure`, what its
///    provider does with a gate hook that fails without answering:
///    `hook-failure-unmeasured` naming `mode`. The launch compares the
///    measured provider version with the probed one.
///
/// An attempt that asks nothing answers [`Asks::Nothing`] and is refused for
/// none of these.
///
/// [`Asks::Nothing`]: statecraft_home::question::Asks::Nothing
pub fn dispatch_asks(
    order: &statecraft_run::work_order::WorkOrder,
    declared: &statecraft_adapter::capabilities::AdapterCapabilities,
    ask: Result<Option<Vec<String>>, String>,
    gate: AskGate,
    expiry_refused: impl FnOnce(u64) -> Option<String>,
) -> Result<statecraft_home::question::Asks, Response> {
    use statecraft_home::question::{AskPaths, Asks};
    let malformed = |detail: String| {
        Answer::new(
            serde_json::json!({
                "outcome": "refused",
                "reason": ASK_PATHS_MALFORMED,
                "detail": detail,
            }),
            Exit::Refused,
            format!("statecraft: ask paths refused: {detail}"),
        )
        .with_kind(crate::render::ErrorKind::Refused)
    };
    let paths = match ask {
        Ok(entries) => match AskPaths::parse(&entries.unwrap_or_default()) {
            Ok(paths) => paths,
            Err(why) => return Err(malformed(why)),
        },
        Err(why) => return Err(malformed(why)),
    };
    let asking = order.mode == statecraft_run::work_order::Mode::Ask;
    if !asking && paths.is_empty() {
        return Ok(Asks::Nothing);
    }
    let adapter = &order.adapter;
    let asks = if asking {
        Asks::changing(declared, adapter)
    } else {
        Asks::paths(declared, adapter, paths.clone())
    };
    let asks = match asks {
        Ok(asks) => asks,
        Err(undeclared) => {
            let detail = format!(
                "the adapter `{adapter}` does not declare `tool_classes`, so the gate cannot say \
                 which calls are questions ({undeclared})"
            );
            return Err(Answer::new(
                serde_json::json!({
                    "outcome": "refused",
                    "reason": statecraft_adapter::capabilities::REASON,
                    "member": "mode",
                    "detail": detail,
                }),
                Exit::Refused,
                format!("statecraft: work order refused: {detail}"),
            )
            .with_kind(crate::render::ErrorKind::Refused));
        }
    };
    if !paths.is_empty()
        && let Err(why) = statecraft_home::question::hold_supported()
    {
        return Err(boundary_refused(&format!(
            "the project declares ask paths ({}), and {why}",
            paths.entries().join(", ")
        )));
    }
    if let Some(why) = gate.missing() {
        return Err(work_order_refused(&statecraft_run::work_order::Refusal {
            member: "mode",
            detail: format!(
                "{why}, so no admission gate is registered to hold a call as a question"
            ),
        }));
    }
    if let Some(detail) = expiry_refused(order.question_expiry_seconds) {
        return Err(work_order_refused(&statecraft_run::work_order::Refusal {
            member: "questionExpirySeconds",
            detail,
        }));
    }
    if let Err(unmeasured) = declared.require_hook_failure(adapter, None) {
        return Err(hook_failure_refused(&unmeasured));
    }
    Ok(asks)
}

/// Spec 080 section 3.1: the work order for the next attempt of `run_id`,
/// from what `run` was told and what the run's earlier attempts record in
/// `chain`; a name no spec defines may be one the project declares, read at
/// `base` (spec 082 section 3.2). `run` resolves it under the lock and `run
/// --dry-run` from a chain it only read (spec 094 section 3.1), through this
/// one function.
///
/// # Errors
///
/// The refusal `run` gives; nothing is recorded.
pub fn resolve_work_order(
    root: &std::path::Path,
    base: &str,
    chain: &Chain,
    run_id: &str,
    choices: &statecraft_run::work_order::Choices,
) -> Result<statecraft_run::work_order::WorkOrder, Response> {
    let ratified: Vec<String> = adapters::declarations()
        .into_iter()
        .map(|d| d.name)
        .collect();
    let mut choices = choices.clone();
    let defined = statecraft_run::work_order::DEFINED_CHECKS;
    if choices
        .checks
        .iter()
        .any(|c| !defined.contains(&c.as_str()))
    {
        match crate::decision::committed(root, base) {
            Ok(c) => choices.declared = c.declared.into_iter().map(|d| d.name).collect(),
            Err(detail) => {
                return Err(work_order_refused(&statecraft_run::work_order::Refusal {
                    member: "review",
                    detail,
                }));
            }
        }
    }
    statecraft_run::work_order::for_attempt(
        chain,
        run_id,
        &choices,
        &ratified,
        &statecraft_home::home::host_name(),
    )
    .map_err(|refusal| work_order_refused(&refusal))
}

/// Spec 080 sections 3.2, 3.3 and 3.6: [`dispatch_asks`] over the committed
/// project layer at `base`, as `run` and `run --dry-run` both decide it.
/// Spec 100 R-1: the question policy is read from the same committed layer
/// at the same base, and a malformed one refuses first, naming the entry;
/// `None` when the project declares none.
///
/// # Errors
///
/// The refusal `run` gives.
pub fn admit_asks(
    root: &std::path::Path,
    base: &str,
    order: &statecraft_run::work_order::WorkOrder,
    gate: AskGate,
) -> Result<
    (
        statecraft_home::question::Asks,
        Option<statecraft_home::question_policy::QuestionPolicy>,
    ),
    Response,
> {
    let file = match crate::coverage::declaration_at(root, base) {
        Ok(file) => file,
        Err(why) => return Err(failed(&why)),
    };
    let policy = crate::question_policy::admit(file.as_deref())?;
    let asks = dispatch_asks(
        order,
        &adapters::capabilities(),
        ask_entries(file.as_deref()),
        gate,
        statecraft_home::question::refuses_every_version,
    )?;
    Ok((asks, policy))
}

/// Spec 080 section 3.6: the question expiry exceeds what the provider
/// version the launch probed was measured holding a hook for. Refused as the
/// work order's `questionExpirySeconds`, with the comparison under
/// `hookHold`; no attempt was appended and no session started.
pub fn hold_refused(compared: &statecraft_home::question::HoldComparison) -> Response {
    let mut answer = work_order_refused(&statecraft_run::work_order::Refusal {
        member: "questionExpirySeconds",
        detail: compared.refusal.clone().unwrap_or_default(),
    });
    answer.value["hookHold"] = serde_json::to_value(compared).unwrap_or_default();
    answer
}

/// Spec 099 section 3.3: the run relies on a gate beyond startup admission
/// and what the provider does with a failed gate hook is not measured for it.
/// Refused as the work order's `mode`; nothing was launched.
pub fn hook_failure_refused(
    unmeasured: &statecraft_adapter::capabilities::HookFailureUnmeasured,
) -> Response {
    let detail = unmeasured.to_string();
    Answer::new(
        serde_json::json!({
            "outcome": "refused",
            "reason": statecraft_adapter::capabilities::HOOK_FAILURE_UNMEASURED,
            "member": "mode",
            "detail": detail,
        }),
        Exit::Refused,
        format!("statecraft: work order refused: {detail}"),
    )
    .with_kind(crate::render::ErrorKind::Refused)
}

/// `run`'s reason for a provider that does not start inside the boundary.
pub const PROVIDER_NOT_EXECUTABLE: &str = "provider-not-executable";

/// Spec 147 section 3.3: the version query inside the boundary did not exit 0,
/// so no session would start either. No attempt was spent.
pub fn provider_not_executable(why: &str) -> Response {
    Answer::new(
        serde_json::json!({ "outcome": "refused", "reason": PROVIDER_NOT_EXECUTABLE, "detail": why }),
        Exit::Refused,
        format!("statecraft: the provider does not start inside the boundary: {why}"),
    )
}

/// The confinement could not be established: nothing was launched.
pub fn boundary_refused(detail: &str) -> Response {
    Answer::new(
        serde_json::json!({ "outcome": "refused", "reason": "boundary-unavailable", "detail": detail, "platform": std::env::consts::OS }),
        Exit::Refused,
        format!("statecraft: boundary unavailable: {detail}"),
    )
}

/// Spec 002 section 3.32 rule 24: a live attempt is never replayed, and the
/// refusal names what its launch records establish; spec 003 section 3.6.1
/// rule 4, its `unknown` reconciliation where it has one; section 3.5.1
/// rule 2, the change found while that attempt's process ran. `run` gives it
/// when its intent is refused, and `run --dry-run` reports it as that step's
/// refusal (spec 094 section 3.2), read from the same record.
pub fn live_attempt_refused(
    home: &std::path::Path,
    root: &std::path::Path,
    chain: &Chain,
    managed: bool,
    live_run: &str,
    attempt: u32,
) -> Response {
    let places = statecraft_home::launch::Places::of(home, root);
    let startup = managed
        .then(|| {
            statecraft_home::launch::inspect(
                &places,
                live_run,
                Some(attempt),
                &[statecraft_home::launch::AttemptFact {
                    number: attempt,
                    outcome: None,
                }],
            )
            .ok()
        })
        .flatten();
    let reconciliation = statecraft_run::session::runs(chain)
        .into_iter()
        .find(|r| r.id == live_run)
        .and_then(|r| {
            r.attempts
                .into_iter()
                .find(|a| a.number == attempt)
                .and_then(|a| a.reconciliation)
        });
    let audit = statecraft_run::tamper::read_audit(home, root)
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.run_id == live_run && f.attempt == attempt)
        .collect();
    slice::live_attempt_answer(
        &statecraft_run::session::SessionError::LiveAttempt {
            run_id: live_run.to_string(),
            attempt,
        },
        &root.display().to_string(),
        startup,
        reconciliation,
        audit,
    )
    .erase()
}

/// The refusal of spec 214 section 3.1, its word as the reason.
fn not_taken_over(e: &statecraft_run::session::SessionError) -> Response {
    let (word, text) = ("work-not-taken-over", e.to_string());
    let detail = text.strip_prefix("work-not-taken-over: ").unwrap_or(&text);
    crate::decision::refused(word, detail)
}

/// The workspace a start would remove, or the refusal of spec 214 section 3.1
/// as `run` and its dry run both give it.
///
/// # Errors
///
/// The answer `run` gives.
pub fn would_remove(
    chain: &Chain,
    root: &std::path::Path,
    run_id: &str,
    base: &str,
    rework: bool,
    discard: bool,
) -> Result<Option<statecraft_run::session::Removal>, Response> {
    statecraft_run::session::admit_removal(chain, root, run_id, base, rework, discard)
        .map_err(|e| not_taken_over(&e))
}

/// One attempt through the adapter: begin, prepare, supervise, conclude. The
/// run path, shared by `run` and by `startup trial`.
pub fn launch_attempt(
    clock: &dyn Clock,
    root: &std::path::Path,
    home: &std::path::Path,
    run_id: &str,
    plan: AttemptPlan,
    contract: statecraft_run::contract::Binding,
    mut trial: Option<TrialRun>,
) -> Response {
    // Spec 002 section 3.25: managed execution refuses when the committed
    // requirement's content cannot be established. Judged by the library and
    // before the attempt is appended, so a refusal leaves no attempt behind.
    let layout = statecraft_home::home::Layout::new(home);
    let project_manifest = match statecraft_environment::manifest::Manifest::read(root) {
        Ok(m) => m,
        Err(e) => return failed(&e.to_string()),
    };
    let standing = match &project_manifest {
        // Nothing has resolved for this session yet, and nothing is claimed
        // to have: a mismatch is decided from the session's own startup
        // acknowledgment, before its tool calls are released (spec 002
        // section 3.32 rule 26).
        Some(manifest) => statecraft_home::required::evaluate(&layout, manifest, None),
        None => statecraft_home::required::Standing::Unrequired,
    };
    if let Some(reason) = standing.refuses_a_run() {
        return bind::harness_refused_answer(root, &reason).erase();
    }

    // Spec 003 section 3.1.4 rule 7: the repository lock, held from before
    // the intent until the outcome is durable, released by the operating
    // system when this process ends however it ends. `run` took it before it
    // read the override journal (3.1.5 rule 8).
    let _held = match plan.held {
        Some(held) => held,
        None => match statecraft_run::lock::try_acquire(home, root) {
            Ok(held) => std::sync::Arc::new(held),
            Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
                return slice::lock_busy_answer(&e.to_string()).erase();
            }
            Err(e) => return failed(&e.to_string()),
        },
    };
    // Spec 050 section 3.3: a chain that cannot be read or verified is a halt
    // state that cannot be read, and it refuses rather than admitting; the
    // halt state is then folded from the chain just opened, under the lock,
    // before anything about the attempt is prepared. `begin_checked` folds it
    // again before the intent, so no launch path skips it.
    // A chain filed under another spelling of the repository's path keeps
    // its own refusal and guidance (spec 003); it is not a record that failed
    // to read.
    let (mut chain, _) = match Chain::open(home, root) {
        Ok(c) => c,
        Err(e @ statecraft_run::record::RecordError::FiledElsewhere { .. }) => {
            return failed(&e.to_string());
        }
        Err(e) => return slice::halt_refused_answer(&statecraft_run::halt::Refusal::from(e)),
    };
    // Spec 050 section 5, 2026-11-01: a request queued while another run
    // held the lock, and left behind when that supervisor ended without
    // applying it, is appended first, so a queued halt refuses this launch.
    if let Err(e) = statecraft_run::halt::apply_pending(&mut chain, home, root) {
        return match e {
            statecraft_run::halt::HaltError::Unreadable(r) => slice::halt_refused_answer(&r),
            other => failed(&other.to_string()),
        };
    }
    if let Err(refusal) = statecraft_run::halt::admit(&chain) {
        return slice::halt_refused_answer(&refusal);
    }
    // Spec 214 section 3.1: finished work is refused here, before anything of
    // the attempt is prepared; `begin_checked` asks it again.
    if let Err(refused) = would_remove(
        &chain,
        root,
        run_id,
        &plan.base,
        plan.rework.is_some(),
        plan.discard_work,
    ) {
        return refused;
    }
    // Spec 080 section 3.1: the work order is resolved under the lock, from
    // what `run` was told and from what the run's earlier attempts record,
    // before anything is prepared; a refusal appends nothing. It is written
    // with the intent below. The trial is not a unit of work and has none.
    let work_order = match &plan.choices {
        None => None,
        Some(choices) => match resolve_work_order(root, &plan.base, &chain, run_id, choices) {
            Ok(order) => Some(order),
            Err(refused) => return refused,
        },
    };
    // Spec 080 sections 3.2, 3.3 and 3.6: what this attempt's gate asks
    // about, from the order and the committed project layer at the base,
    // decided before anything is appended. The provider version is not
    // known here, so the expiry is refused only when no measured version
    // holds it; the version the launch probes is compared below (section 5,
    // 2026-12-05).
    let (asks, question_policy) = match &work_order {
        None => (statecraft_home::question::Asks::Nothing, None),
        Some(order) => {
            let gate = AskGate::of(project_manifest.is_some(), standing.required());
            match admit_asks(root, &plan.base, order, gate) {
                Ok(admitted) => admitted,
                Err(refused) => return refused,
            }
        }
    };
    // Spec 100 section 3.1: the work order records the policy's digest.
    let work_order = work_order.map(|order| {
        order.with_question_policy(question_policy.as_ref().map(|p| p.digest.clone()))
    });
    let question_expiry = asks
        .can_ask()
        .then(|| work_order.as_ref().map(|o| o.question_expiry_seconds))
        .flatten();
    // Section 3.7: the budget replaces the plan's fixed deadline.
    let deadline_seconds = work_order
        .as_ref()
        .map_or(plan.deadline_seconds, |order| order.budget_seconds);
    // Spec 002 section 3.37: the attempt's launch records and its exchange
    // directory, in the product home and keyed as the chain just opened.
    let places = statecraft_home::launch::Places::of(home, root);
    // Spec 154 section 3.1: whether the run is delegated is fixed by its first
    // intent. What this host lacks for it is refused before anything is
    // prepared.
    let spec_id = plan.spec.clone().unwrap_or_else(|| run_id.to_string());
    let delegation = statecraft_run::spec_return::delegation_of_run(&chain, run_id)
        .or_else(|| plan.delegation.clone());
    let delegated = match &delegation {
        None => None,
        Some(id) => {
            match crate::delegated::Delegated::admit(root, home, &plan.base, id, run_id, &spec_id) {
                Ok(delegated) => Some(delegated),
                Err(refused) => return refused,
            }
        }
    };
    let sent = delegated
        .as_ref()
        .map_or(0, crate::delegated::Delegated::sent);
    // Spec 019 sections 3.1 and 3.2: the manifest is composed for the attempt
    // this intent will append, from packets assembled and retained now, and
    // refused here when it may not execute, before anything is recorded.
    let context = match &plan.context {
        None => None,
        Some(file) => {
            let number = statecraft_run::session::next_number(&chain, run_id, sent);
            match crate::context::prepare(root, home, run_id, number, file) {
                Ok(prepared) => Some(prepared),
                Err(why) => return context_refused(&why),
            }
        }
    };

    // The run id is the spec id: spec 006 section 3.1 says the operator names a
    // unit of work, and spec 003 section 3.4 makes a retry an appended attempt
    // of the same run, so a fresh id per invocation would turn every retry into
    // a new run. A revision of a returned draft is not named after its spec
    // (spec 135 section 3.4), so the plan says which spec the run is for.
    let run_id = run_id.to_string();
    let records_spec =
        delegated.is_some() || statecraft_run::spec_return::records_spec(&chain, &run_id);
    // Spec 004 section 3.17 rule 4: the intent records the planning verdict
    // and the digests of the plan and the allowance it read.
    let planning = plan.planned.as_ref().map(crate::coverage::planning_record);
    // Spec 029 section 3.3: the intent names the spec-spine this run's reads
    // were judged by, the one resolution every later step reuses.
    let judge = crate::judge::selection(root).record();
    let manifest_adapter = statecraft_adapter_claude_code::manifest();
    let initial_environment = adapters::child_environment();
    let path = initial_environment
        .variables
        .get("PATH")
        .cloned()
        .unwrap_or_default();
    let preliminary_probe =
        statecraft_adapter_claude_code::ConstructedEnvironmentProbe::from_child_environment(
            &initial_environment.variables,
        );
    let Some(program) = preliminary_probe.resolved_executable() else {
        return boundary_refused("provider executable unavailable");
    };
    let probe_executable = match statecraft_adapter::boundary::own_program() {
        Ok(program) => program,
        Err(e) => return boundary_refused(&e.to_string()),
    };
    let mut startup_prepared = None;
    let mut boundary_admission = None;
    let mut git_variables = std::collections::BTreeMap::new();
    let mut confined_probe = None;
    let mut preparation_owned = None;
    let mut startup_refusal = None;
    // Spec 080 section 3.6: the expiry rule for the version the confined
    // probe reports, compared before the attempt's intent.
    let mut hold_compared: Option<statecraft_home::question::HoldComparison> = None;
    let mut not_executable: Option<String> = None;
    let mut hook_failure_unmeasured: Option<
        statecraft_adapter::capabilities::HookFailureUnmeasured,
    > = None;
    // Spec 013: the producer is located before the child's admission, which
    // reserves the endpoint only when there is a producer to bind it.
    // Spec 047 sections 3.2 and 3.3: what this launch needs is read from the
    // selected adapter's declaration. A witness only requested of an adapter
    // that cannot carry one is not started and the degradation is recorded;
    // a required field it does not declare refuses below, before spawn.
    let declared = adapters::capabilities();
    let fitted = statecraft_adapter::capabilities::fit(
        &declared,
        &statecraft_adapter::capabilities::Needs::launch(plan.witness, project_manifest.is_some()),
    );
    let mut witness =
        crate::witness::Witness::resolve(home, fitted.witness_requirement(plan.witness))
            .degraded(&fitted.degraded);
    let reserves_witness = witness.reserves();
    let per_run_config_dir = declared.per_run_config_dir;
    // Spec 095 section 3.5: a limit that cannot be counted refuses before
    // anything is appended.
    if let Some(order) = &work_order
        && let Some(refused) = spend_limits_refused(
            order,
            reserves_witness,
            statecraft_adapter_claude_code::gateway::route().is_some(),
            per_run_config_dir,
        )
    {
        return refused;
    }
    let (placement, mut credential) =
        match place_account(home, clock, per_run_config_dir, work_order.as_ref()) {
            Ok(placed) => placed,
            Err(answer) => return answer,
        };
    let placement_detail = placement.as_ref().map(|p| serde_json::json!(p));
    let mut admission =
        |workspace: &statecraft_run::workspace::Workspace, number: u32| -> Result<(), String> {
            let identity = statecraft_home::launch::AttemptIdentity {
                run_id: run_id.clone(),
                attempt: number,
            };
            let exchange = identity.exchange_dir(&places);
            let records = identity.records_dir(&places);
            if exchange.symlink_metadata().is_ok() || records.symlink_metadata().is_ok() {
                return Err("preparation paths already exist and are not adopted".into());
            }
            preparation_owned = Some((exchange, records));
            startup_prepared = match &project_manifest {
                None => None,
                Some(manifest) => {
                    let now = statecraft_environment::time::rfc3339_utc(clock.now_unix());
                    match statecraft_home::launch::prepare(&statecraft_home::launch::Preparation {
                        root,
                        places: &places,
                        workspace: &workspace.path,
                        base_commit: &workspace.base_commit,
                        attempt: statecraft_home::launch::AttemptIdentity {
                            run_id: run_id.clone(),
                            attempt: number,
                        },
                        recorded_at: &now,
                        layout: &layout,
                        manifest,
                        adapter: statecraft_home::startup::AdapterIdentity {
                            name: manifest_adapter_name(&manifest_adapter),
                            harness: statecraft_home::session::SUPPORTED_HARNESS.to_string(),
                            version: manifest_adapter.version.clone(),
                        },
                        program: &program.display().to_string(),
                        // Spec 080 section 3.4: an attempt that can ask gets
                        // the exchange's two directories and a gate that
                        // waits past its expiry.
                        question_expiry_seconds: question_expiry,
                    }) {
                        Ok(prepared) => Some(prepared),
                        Err(why) => {
                            // Not a boundary failure: the startup intent could
                            // not be recorded, and the refusal says so.
                            startup_refusal = Some(why.to_string());
                            return Err(why.to_string());
                        }
                    }
                }
            };
            let identity = statecraft_home::launch::AttemptIdentity {
                run_id: run_id.clone(),
                attempt: number,
            };
            let exchange = identity.exchange_dir(&places);
            std::fs::create_dir_all(&exchange).map_err(|e| e.to_string())?;
            let objects = exchange.join("objects");
            std::fs::create_dir(&objects).map_err(|e| e.to_string())?;
            let common = statecraft_run::trusted_git::common(root).map_err(|e| e.to_string())?;
            let refs = common.join("refs/heads/statecraft").join(&run_id);
            let logs = common.join("logs/refs/heads/statecraft").join(&run_id);
            for directory in [&refs, &logs] {
                std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
            }
            let admin = common
                .join("worktrees")
                .join(workspace.path.file_name().ok_or("workspace has no name")?);
            if !admin.is_dir() {
                return Err("exact worktree administrative directory unavailable".into());
            }
            for (name, value) in [
                ("GIT_DIR", admin.clone()),
                ("GIT_COMMON_DIR", common.clone()),
                ("GIT_WORK_TREE", workspace.path.clone()),
                ("GIT_OBJECT_DIRECTORY", objects.clone()),
                ("GIT_ALTERNATE_OBJECT_DIRECTORIES", common.join("objects")),
            ] {
                git_variables.insert(name.into(), value.display().to_string());
            }
            let gate = identity.gate_log_path(&places);
            let gated = gate.is_file();
            // Spec 080 section 3.4: the child writes a held call there and
            // nothing else in the exchange directory.
            let questions = question_expiry
                .is_some()
                .then(|| exchange.join(statecraft_home::question::QUESTIONS));
            let admitted = statecraft_home::confinement::admit(
                statecraft_home::confinement::Roots {
                    home,
                    target: root,
                    workspace: &workspace.path,
                    exchange: &exchange,
                    records: &places.records,
                    gate: gated.then_some(gate.as_path()),
                    questions: questions.as_deref(),
                    git_writes: vec![objects, refs, logs, admin],
                    provider: per_run_config_dir,
                    authenticated: true,
                    credential: credential.take(),
                    witness: reserves_witness,
                },
                &probe_executable,
                &path,
            )?;
            admitted
                .boundary
                .resolve(&program, &path)
                .map_err(|e| e.to_string())?;
            let mut variables = initial_environment.variables.clone();
            variables.extend(admitted.variables.clone());
            variables.extend(git_variables.clone());
            let (probe, version) =
                adapters::probe_confined(home, &program, &workspace.path, &variables, &admitted);
            // Read by the `refuse` closure below, as `hook_failure_unmeasured`
            // is: a provider that does not start is not a missing boundary.
            let version = match version {
                Ok(version) => version,
                Err(no) => {
                    not_executable = Some(no.why().to_string());
                    return Err(no.why().to_string());
                }
            };
            confined_probe = Some((probe, version));
            if let Some(expiry) = question_expiry {
                let probed = confined_probe.as_ref().and_then(|(_, v)| v.as_deref());
                let compared = statecraft_home::question::compare_hold(expiry, probed);
                let refusal = compared.refusal.clone();
                hold_compared = Some(compared);
                if let Some(why) = refusal {
                    return Err(format!("questionExpirySeconds: {why}"));
                }
                // Spec 099 section 3.3: the measurement must be of the
                // version this launch starts. This `return` leaves the
                // `admission` closure, not `launch_attempt`: `begin_checked`
                // answers its `Err` as `SessionError::Boundary`, and the
                // `refuse` closure below then reads `hook_failure_unmeasured`
                // to answer as `hook-failure-unmeasured`, as it reads
                // `hold_compared` for the hold refusal just above.
                if let Err(unmeasured) =
                    declared.require_hook_failure(&manifest_adapter.adapter, probed)
                {
                    hook_failure_unmeasured = Some(unmeasured.clone());
                    return Err(unmeasured.to_string());
                }
            }
            admitted.retest(&probe_executable)?;
            boundary_admission = Some(admitted);
            Ok(())
        };
    // Spec 097 section 3.6: the trace context, decided under the lock before
    // the intent. A run's first intent records it; a later attempt continues
    // the one recorded. A trial is not a run and has none.
    let (trace_recorded, trace_context) = if plan.choices.is_some() {
        let export_configured = matches!(crate::trace::configured(home, root), Ok(Some(_)));
        match crate::trace::for_attempt(&chain, &run_id, export_configured, plan.from_loop.as_ref())
        {
            Ok(pair) => pair,
            Err(why) => return failed(&why),
        }
    } else {
        (None, None)
    };
    // Spec 004 section 5, 2026-12-30: from the intent to the outcome, a signal
    // that asks this process to end is read by the supervisor's poll, which
    // ends the provider's group first.
    let _held_signals = crate::interrupt::hold();
    // Spec 154 section 3.1: the block is asked for once the boundary is
    // admitted, so a refusal on this host spends nothing at the cell.
    let account = placement.as_ref().map(|p| p.reference.as_str());
    let mut ask = |number: u32| match &delegated {
        None => Ok(serde_json::Value::Null),
        Some(delegated) => {
            let records = statecraft_home::launch::AttemptIdentity {
                run_id: run_id.clone(),
                attempt: number,
            }
            .records_dir(&places);
            delegated.mint(number, account, &records)
        }
    };
    let session = match statecraft_run::session::begin_checked(
        &mut chain,
        root,
        &run_id,
        &plan.base,
        clock,
        &statecraft_run::session::IntentDetail {
            contract: Some(&contract),
            admission: plan.admission.as_ref(),
            posture_coverage: planning.as_ref(),
            judge: judge.as_ref(),
            proposal: plan.proposal.as_deref(),
            // Spec 019 section 3.6: the manifest and its policy, once, with
            // the intent, before the adapter process exists.
            context_manifest: context.as_ref().map(|c| &c.manifest),
            context_policy: context.as_ref().map(|c| &c.policy),
            documentation_task: None,
            work_order: work_order.as_ref(),
            rework: plan.rework.as_ref(),
            revise: plan.revise.as_ref(),
            trace_context: trace_recorded.as_ref(),
            provider_account: placement_detail.as_ref(),
            discard_work: plan.discard_work,
            spec: records_spec.then_some(spec_id.as_str()),
        },
        Some(&mut admission),
        delegated
            .is_some()
            .then_some(statecraft_run::session::Mint {
                sent,
                ask: &mut ask,
            }),
    ) {
        Ok(s) => s,
        Err(e) => {
            // Spec 154 section 3.3: no block, so no attempt. What was prepared
            // is put away as for a boundary that was not admitted.
            let no_block = match &e {
                statecraft_run::session::SessionError::NoBlock { word, detail } => {
                    Some((word.as_str(), detail))
                }
                _ => None,
            };
            let boundary = match &e {
                statecraft_run::session::SessionError::Boundary(detail) => Some(detail),
                _ => no_block.map(|(_, detail)| detail),
            };
            if let Some(detail) = boundary {
                // A startup intent that could not be recorded is refused as
                // itself, not as an unavailable boundary.
                // An expiry the probed version was not measured holding is
                // refused as the work order's, naming what was compared.
                let refuse = |suffix: String| match (&hold_compared, &startup_refusal) {
                    _ if no_block.is_some() => {
                        let (word, detail) = no_block.expect("checked");
                        crate::delegated::no_block_answer(word, &format!("{detail}{suffix}"))
                    }
                    _ if not_executable.is_some() => {
                        let why = not_executable.as_deref().unwrap_or_default();
                        let mut refused = provider_not_executable(why);
                        if !suffix.is_empty() {
                            refused.value["preparation"] = suffix.trim_start_matches("; ").into();
                        }
                        refused
                    }
                    // Set inside the `admission` closure before it
                    // returned the `Err` that brought the launch here.
                    _ if hook_failure_unmeasured.is_some() => {
                        let unmeasured = hook_failure_unmeasured.as_ref().expect("checked");
                        let mut refused = hook_failure_refused(unmeasured);
                        if !suffix.is_empty() {
                            refused.value["preparation"] = suffix.trim_start_matches("; ").into();
                        }
                        refused
                    }
                    (Some(compared), _) if compared.refusal.is_some() => {
                        let mut refused = hold_refused(compared);
                        if !suffix.is_empty() {
                            refused.value["preparation"] = suffix.trim_start_matches("; ").into();
                        }
                        refused
                    }
                    (_, Some(why)) => startup_record_refused(&format!("{why}{suffix}")),
                    _ => boundary_refused(&format!("{detail}{suffix}")),
                };
                // The refusal is durable before these supervisor-created,
                // unlaunched paths move. Retain them for diagnosis without
                // making the next attempt adopt a failed preparation.
                if let Some((exchange, records)) = &preparation_owned {
                    let archive = places.records.join("refused-preparations").join(format!(
                        "{}-{}",
                        run_id,
                        chain.entries().len()
                    ));
                    let timestamp = statecraft_environment::time::rfc3339_utc(clock.now_unix());
                    let key = format!("{run_id}/boundary-archive/{}", chain.entries().len());
                    let decision = statecraft_run::Entry {
                        kind: statecraft_run::Kind::Outcome,
                        run_id: run_id.clone(),
                        attempt: 0,
                        subject: "boundary-preparation-archive".into(),
                        effect_id: statecraft_run::Identity::Absent,
                        idempotency_key: None,
                        detail: serde_json::json!({ "refusal": detail, "exchange": exchange, "records": records, "archive": archive }),
                    };
                    if let Err(error) = chain.append(&key, &timestamp, &decision) {
                        return refuse(format!("; archive decision: {error}"));
                    }
                    let archived = (|| -> std::io::Result<()> {
                        std::fs::create_dir_all(&archive)?;
                        for (source, name) in [(exchange, "exchange"), (records, "records")] {
                            if source.symlink_metadata().is_ok() {
                                std::fs::rename(source, archive.join(name))?;
                            }
                        }
                        Ok(())
                    })();
                    if let Err(error) = archived {
                        return refuse(format!("; archive preparation: {error}"));
                    }
                }
                return refuse(String::new());
            }
            // Spec 002 section 3.32 rule 24: a live attempt is never
            // replayed, and the refusal names what its launch records
            // establish.
            if let statecraft_run::session::SessionError::LiveAttempt {
                run_id: live_run,
                attempt,
            } = &e
            {
                return live_attempt_refused(
                    home,
                    root,
                    &chain,
                    project_manifest.is_some(),
                    live_run,
                    *attempt,
                );
            }
            if let statecraft_run::session::SessionError::Halted(refusal) = &e {
                return slice::halt_refused_answer(refusal);
            }
            if let statecraft_run::session::SessionError::WorkNotTakenOver { .. } = &e {
                return not_taken_over(&e);
            }
            return slice::session_error_answer(&e).erase();
        }
    };

    // Spec 002 section 3.33 rule 31: the trial's sentinel is in the attempt's
    // own workspace before anything is prepared or launched.
    if let Some(t) = trial.as_mut() {
        match statecraft_home::trial::place_sentinel(&session.workspace.path) {
            Ok(sentinel) => t.sentinel = Some(sentinel),
            Err(e) => {
                let mut accounting = statecraft_run::refusal::Accounting::without_process();
                accounting.observe(statecraft_run::refusal::RefusalEvent {
                    guard: "trial-sentinel".to_string(),
                    detail: format!("the trial's sentinel could not be placed: {e}"),
                });
                return conclude_account(
                    clock,
                    home,
                    placement.as_ref(),
                    &mut chain,
                    &places,
                    &session,
                    boundary_admission.as_ref(),
                    statecraft_run::attempt::Outcome::Refused,
                    &accounting,
                    witness.marked(serde_json::json!({ "trialRefusal": e.to_string() })),
                    unlaunched(project_manifest.is_some(), None),
                    &contract,
                    trial,
                );
            }
        }
    }

    // Spec 004 section 3.17 rule 4: the comparison is confirmed at launch,
    // after the base commit is resolved and before the spawn, from that
    // commit and never from the reused workspace. This is the one recorded.
    // The base is the one the intent recorded, never the reused workspace's
    // `HEAD`, which a previous session may have moved (spec 003 section 3.2).
    let base_commit = session.base_commit.clone();
    let covered = match &plan.planned {
        Some(planned) => crate::coverage::at_base(root, &base_commit, planned),
        None => crate::coverage::not_applicable(root, &base_commit),
    };

    // Preflight refuses before any process is created, naming the token (spec
    // 004 section 3.3). The manifest is read here and only here.

    let manifest = &manifest_adapter;
    let environment = adapters::child_environment_with(&[], covered.as_ref().ok());
    let requested = statecraft_adapter::capability::Requested::none()
        .requiring(statecraft_adapter::capability::Capability::StructuredRefusals)
        .preferring(statecraft_adapter::capability::Capability::TurnLimit)
        .preferring(statecraft_adapter::capability::Capability::CostReport);

    let mut posture = statecraft_adapter::posture::Posture::new(
        manifest,
        statecraft_adapter::manifest::Qualification::Unqualified,
        &requested,
        &statecraft_adapter::capability::negotiate(&requested, &manifest.supports),
        &[],
        &environment,
    );
    match &covered {
        Ok(c) => posture = posture.with_coverage(c.clone()),
        // Nothing was compared; the record says why, beside the coverage line.
        Err(why) => {
            posture.coverage = statecraft_adapter::coverage::CoverageRecord::Unread(
                statecraft_adapter::coverage::Unread {
                    unread: why.clone(),
                },
            );
        }
    }
    // A launch refusal comes after the intent, so the attempt is concluded
    // `refused` under the guard `posture-coverage`, the way a preflight
    // refusal after the intent is concluded (spec 004 section 3.17 rule 4).
    let coverage_refusal = match &covered {
        Err(why) => Some(why.clone()),
        Ok(c) => c.refusal(),
    };
    if let Some(why) = coverage_refusal {
        let mut accounting = statecraft_run::refusal::Accounting::without_process();
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: statecraft_adapter::coverage::GUARD.to_string(),
            detail: why.clone(),
        });
        return conclude_account(
            clock,
            home,
            placement.as_ref(),
            &mut chain,
            &places,
            &session,
            boundary_admission.as_ref(),
            statecraft_run::attempt::Outcome::Refused,
            &accounting,
            witness
                .marked(serde_json::json!({ "postureCoverageRefusal": why, "posture": posture })),
            unlaunched(project_manifest.is_some(), None),
            &contract,
            trial,
        );
    }
    let negotiation = match statecraft_adapter::supervisor::preflight(
        manifest,
        &requested,
        &environment,
    ) {
        Ok(n) => n,
        Err(refusal) => {
            // No process was created, so the attempt is concluded as
            // refused rather than left live: an intent with no outcome
            // would send the next run to reconciliation for something that
            // never started.
            let mut accounting = statecraft_run::refusal::Accounting::without_process();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: "adapter-preflight".to_string(),
                detail: refusal.to_string(),
            });
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                boundary_admission.as_ref(),
                statecraft_run::attempt::Outcome::Refused,
                &accounting,
                witness.marked(serde_json::json!({ "preflightRefusal": refusal.to_string(), "posture": posture })),
                unlaunched(project_manifest.is_some(), None),
                &contract,
                trial,
            );
        }
    };

    // Spec 047 section 3.3: a required capability field the adapter does not
    // declare refuses before spawn, naming the field, concluded the way a
    // missing required token is above.
    if let Some(undeclared) = fitted.refusal(&manifest.adapter) {
        let mut accounting = statecraft_run::refusal::Accounting::without_process();
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: statecraft_adapter::capabilities::REASON.to_string(),
            detail: undeclared.to_string(),
        });
        return conclude_account(
            clock,
            home,
            placement.as_ref(),
            &mut chain,
            &places,
            &session,
            boundary_admission.as_ref(),
            statecraft_run::attempt::Outcome::Refused,
            &accounting,
            witness.marked(serde_json::json!({
                "capabilityRefusal": undeclared.to_string(),
                "undeclared": undeclared.fields,
                "posture": posture,
            })),
            unlaunched(project_manifest.is_some(), None),
            &contract,
            trial,
        );
    }

    let mut boundary_admission =
        boundary_admission.expect("successful boundary check admitted the launch");
    let (probe, probed_version) = confined_probe.expect("admission observed the provider version");
    if let Some(t) = trial.as_mut() {
        t.probed_version = probed_version;
    }
    posture.qualification = probe.qualification();
    // Spec 095 section 3.4: the order's limits are the gateway's to count,
    // set before the child starts. An admission that opened no gateway for
    // an order with a limit is refused rather than run without a ceiling.
    let provider_usage = boundary_admission.provider_usage();
    let limits = work_order
        .as_ref()
        .map(|order| statecraft_home::provider_token::gateway::Limits {
            tokens: order.budget_tokens,
            cost_micro_usd: order.budget_cost_micro_usd,
        })
        .unwrap_or_default();
    match &provider_usage {
        Some(meter) => meter.set_limits(limits),
        None if limits.any() => {
            let detail = "the attempt's admission opened no provider gateway, so a token or \
                          cost limit cannot be counted"
                .to_string();
            let mut accounting = statecraft_run::refusal::Accounting::without_process();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: statecraft_run::work_order::REFUSED.to_string(),
                detail: detail.clone(),
            });
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                Some(&boundary_admission),
                statecraft_run::attempt::Outcome::Refused,
                &accounting,
                witness
                    .marked(serde_json::json!({ "preflightRefusal": detail, "posture": posture })),
                unlaunched(project_manifest.is_some(), None),
                &contract,
                trial,
            );
        }
        None => {}
    }

    // Spec 002 section 5, 2026-09-25: the supervisor selects the spec-spine
    // binary a managed session's hooks use, by the convention candidates
    // alone on the child's PATH, and places it in the constructed environment
    // below over any value already there. Neither selection variable is read
    // from the operator's environment, so a shell value cannot reach a managed
    // hook. Candidates that exist with none the project admits refuse the
    // attempt before its intent is written; no candidate at all leaves the
    // hooks their absent-binary behavior.
    let supervised_spec_spine = match &project_manifest {
        None => None,
        Some(_) => {
            let selection = statecraft_home::spec_spine::for_supervisor(
                root,
                std::env::var("PATH").ok().as_deref(),
            );
            match selection.outcome {
                Ok(selected) => Some(selected.program),
                Err(statecraft_home::spec_spine::Unselected::Absent) => None,
                Err(statecraft_home::spec_spine::Unselected::Refused(why)) => {
                    let mut detail = selection.passed_over.join("; ");
                    if !detail.is_empty() {
                        detail.push_str("; ");
                    }
                    detail.push_str(&why);
                    let mut accounting = statecraft_run::refusal::Accounting::without_process();
                    accounting.observe(statecraft_run::refusal::RefusalEvent {
                        guard: statecraft_home::spec_spine::SELECTION_GUARD.to_string(),
                        detail: detail.clone(),
                    });
                    return conclude_account(
                        clock,
                        home,
                        placement.as_ref(),
                        &mut chain,
                        &places,
                        &session,
                        Some(&boundary_admission),
                        statecraft_run::attempt::Outcome::Refused,
                        &accounting,
                        witness.marked(
                            serde_json::json!({ "preflightRefusal": detail, "posture": posture }),
                        ),
                        unlaunched(true, None),
                        &contract,
                        trial,
                    );
                }
            }
        }
    };

    // Spec 002 section 3.31 rules 13 to 15: every preflight has passed, so the
    // intent is written now, before the process exists. If it cannot be,
    // nothing is launched and the attempt is refused under its own guard. A
    // repository holding no manifest is not a managed session and records no
    // startup evidence; its answer says so.

    let prepared = startup_prepared;
    let mut environment = match &prepared {
        Some(p) => {
            let binding = statecraft_home::spec_spine::managed_binding(
                &p.intent.environment(),
                supervised_spec_spine.as_deref(),
            );
            adapters::child_environment_with(&binding, covered.as_ref().ok())
        }
        None => environment,
    };
    environment
        .variables
        .extend(boundary_admission.variables.clone());
    environment.variables.extend(git_variables);
    // Spec 097 section 3.6: the attempt span's context, beside the rest of
    // what the child receives and recorded with it.
    if let Some(ctx) = &trace_context {
        environment.variables.extend(crate::trace::child_variables(
            &chain,
            &run_id,
            session.attempt,
            ctx,
        ));
    }
    environment.confinement = Some(std::sync::Arc::clone(&boundary_admission.boundary));
    posture = posture.with_confinement(boundary_admission.boundary.record().clone());

    // Spec 013: every preflight has passed and the attempt's intent is
    // durable, so the sidecar's effect intent is written and the sidecar
    // started now. A sidecar that fails after the endpoint was reserved
    // refuses the child (sections 3.3 and 4).
    let exchange = statecraft_home::launch::AttemptIdentity {
        run_id: run_id.clone(),
        attempt: session.attempt,
    }
    .exchange_dir(&places);
    let started = witness.start(
        &mut chain,
        &statecraft_environment::time::rfc3339_utc(clock.now_unix()),
        &crate::witness::Roots {
            home,
            records: &places.records,
            target: root,
            workspace: &session.workspace.path,
            exchange: &exchange,
        },
        &run_id,
        session.attempt,
        &mut boundary_admission,
        &probe_executable,
    );
    match started {
        Ok(Some(variables)) => environment.variables.extend(variables),
        Ok(None) => {}
        Err(why) => {
            let mut accounting = statecraft_run::refusal::Accounting::without_process();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: crate::witness::GUARD.to_string(),
                detail: why.clone(),
            });
            let timestamp = statecraft_environment::time::rfc3339_utc(clock.now_unix());
            if let Some(error) = witness.write_outcome(&mut chain, &timestamp) {
                accounting.observe(statecraft_run::refusal::RefusalEvent {
                    guard: crate::witness::GUARD.to_string(),
                    detail: format!("the witness outcome could not be written: {error}"),
                });
            }
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                Some(&boundary_admission),
                statecraft_run::attempt::Outcome::Refused,
                &accounting,
                witness.marked(serde_json::json!({ "witnessRefusal": why, "posture": posture })),
                unlaunched(project_manifest.is_some(), None),
                &contract,
                trial,
            );
        }
    }

    // Spec 002 section 3.27: the floor reaches a managed session through the
    // per-session settings argument. Section 3.32 rule 25: where a revision is
    // selected, the same document registers its startup hook and this
    // attempt's admission gate, so nothing depends on a registration in the
    // operator's home. The bytes are the intent's, exactly. Delivering them
    // claims nothing about enforcement; the posture below still says
    // unqualified.
    let floor: Vec<String> = statecraft_home::settings::DENY_FLOOR
        .iter()
        .map(|r| (*r).to_string())
        .collect();
    let mut invocation = statecraft_adapter_claude_code::Invocation::new(
        &program.display().to_string(),
        &floor,
        plan.max_turns,
    );
    if let Some(hooks) = prepared.as_ref().and_then(|p| p.intent.hooks()) {
        invocation = invocation.with_hooks(hooks);
    }
    let document = prepared.as_ref().map_or_else(
        statecraft_home::session::payload_json,
        statecraft_home::launch::Prepared::settings_document,
    );
    let invocation = match invocation.with_settings_document(document) {
        Ok(invocation) => invocation,
        Err(e) => return failed(&e),
    };
    // Spec 019 section 3.5: the delivered pages, read back from custody, ride
    // beside the prompt.
    let bundle: Result<Option<_>, statecraft_adapter::context::BundleError> = match &context {
        None => Ok(None),
        Some(c) => match statecraft_adapter::context::Bundle::assemble(&c.manifest, |custody| {
            statecraft_run::context::read_retained(home, custody)
                .ok()
                .flatten()
        }) {
            Ok(b) => Ok(b),
            Err(e) => Err(e),
        }
        .map(Some),
    };
    // Section 3.6: the request must carry exactly the manifest the intent
    // recorded. A refusal comes after the intent and before any process, so
    // the attempt is concluded `refused` under the guard `context-bundle`.
    let bundle = bundle.and_then(|b| {
        let recorded = statecraft_run::context::recorded_manifest(&chain, &run_id, session.attempt)
            .map_err(|why| {
                statecraft_adapter::context::BundleError::Unexpected(format!(
                    "the recorded manifest: {why}"
                ))
            })?;
        statecraft_adapter::context::check(b.as_ref(), recorded.as_ref())?;
        Ok(b)
    });
    let bundle = match bundle {
        Ok(b) => b,
        Err(why) => {
            let why = why.to_string();
            let mut accounting = statecraft_run::refusal::Accounting::without_process();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: "context-bundle".to_string(),
                detail: why.clone(),
            });
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                Some(&boundary_admission),
                statecraft_run::attempt::Outcome::Refused,
                &accounting,
                witness.marked(serde_json::json!({ "contextRefusal": why })),
                unlaunched(project_manifest.is_some(), None),
                &contract,
                trial,
            );
        }
    };
    // Spec 020 section 3.4: the request carries exactly the task the intent
    // recorded, or none when it recorded none, and every capability the task
    // requires is one the selected adapter declares. This path holds no pinned
    // skill's bytes, so a task that pins one refuses here rather than spawn
    // without it. A refusal is concluded like the context bundle's, under the
    // guard `documentation-bundle`.
    let documentation =
        statecraft_run::documentation::recorded_task(&chain, &run_id, session.attempt)
            .map_err(|why| {
                statecraft_adapter::documentation::BundleError::Task(format!(
                    "the recorded task: {why}"
                ))
            })
            .and_then(|recorded| {
                let b = recorded
                    .as_ref()
                    .map(|t| statecraft_adapter::documentation::Bundle::assemble(t, None))
                    .transpose()?;
                statecraft_adapter::documentation::check(
                    b.as_ref(),
                    recorded.as_ref(),
                    &manifest.supports,
                )?;
                Ok(b)
            });
    let documentation = match documentation {
        Ok(b) => b,
        Err(why) => {
            let why = why.to_string();
            let mut accounting = statecraft_run::refusal::Accounting::without_process();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: "documentation-bundle".to_string(),
                detail: why.clone(),
            });
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                Some(&boundary_admission),
                statecraft_run::attempt::Outcome::Refused,
                &accounting,
                witness.marked(serde_json::json!({ "documentationRefusal": why })),
                unlaunched(project_manifest.is_some(), None),
                &contract,
                trial,
            );
        }
    };
    let request = statecraft_adapter::protocol::Request {
        context: bundle,
        documentation,
        workspace: session.workspace.path.clone(),
        base_commit: session.workspace.base_commit.clone(),
        prompt: plan.prompt.clone(),
        capabilities: requested.clone(),
        deadline_seconds,
        restricted_to_reading: false,
        attempt: statecraft_adapter::protocol::AttemptIdentity {
            run_id: run_id.clone(),
            number: session.attempt,
        },
    };

    // Spec 002 section 3.32 rules 22 and 26: a managed launch is watched. The
    // spawn is confirmed on disk before the prompt is delivered, and the
    // startup decision is made at the first event after the startup hooks,
    // stopping the process when it refuses.
    let now = || {
        statecraft_environment::time::rfc3339_utc(statecraft_environment::time::Clock::now_unix(
            clock,
        ))
    };
    let mut watch = match (&prepared, &project_manifest) {
        (Some(p), Some(m)) => Some(statecraft_home::launch::LaunchWatch::new(
            &places, &layout, m, p, &now,
        )),
        _ => None,
    };
    // Spec 002 section 3.37 rule 2: a managed attempt's settings document is
    // written into its exchange directory, which `prepare` created.
    let sentinel = trial.as_ref().and_then(|t| t.sentinel.clone());
    // Spec 003 section 3.5.1 rule 1, second kind: the protected files are
    // digested after the intent is durable and before the spawn, under the
    // repository lock this process holds throughout.
    let before = statecraft_run::tamper::Snapshot::take(home, root);
    // Spec 050 section 5, 2026-11-01: while the attempt runs, its supervisor
    // polls for halt requests queued while it holds the lock, appends them,
    // and stops the attempt a halt asks to stop. It borrows the chain for the
    // supervision only. Spec 053 section 5, 2026-11-02: the same poll records
    // queued operator input `pending` and then places it. Spec 080: the same
    // poll keeps the question desk of an attempt that can ask.
    // Spec 100: the desk consults the committed policy before a question is
    // left to an operator, and runs its judge as part of this attempt.
    let judge_binding = prepared
        .as_ref()
        .map(|p| {
            statecraft_home::spec_spine::managed_binding(
                &p.intent.environment(),
                supervised_spec_spine.as_deref(),
            )
        })
        .unwrap_or_default();
    let questions = question_expiry.map(|expiry| {
        let desk = statecraft_home::question::Desk::new(
            &run_id,
            session.attempt,
            asks,
            &session.workspace.path,
            &exchange,
            expiry,
        );
        match question_policy {
            None => desk,
            Some(policy) => {
                let judge = policy.judge.as_ref().map(|spec| {
                    std::sync::Arc::new(crate::question_policy::Runner {
                        home: home.to_path_buf(),
                        target: root.to_path_buf(),
                        workspace: session.workspace.path.clone(),
                        base_commit: session.workspace.base_commit.clone(),
                        exchange: exchange.clone(),
                        records: places.records.clone(),
                        // The spec the run is for (its id, except for a
                        // revision, spec 135 section 3.4), so this reads
                        // `<spec-id>/spec.md` at the base, exactly as the
                        // review judge's inputs do in `judging.rs`.
                        spec: crate::judging::spec_at(
                            root,
                            &session.workspace.base_commit,
                            &spec_id,
                        ),
                        binding: judge_binding.clone(),
                        program: program.clone(),
                        path: path.clone(),
                        probe_executable: probe_executable.clone(),
                        classes: declared
                            .require_tool_classes(&spec.adapter)
                            .cloned()
                            .map_err(|e| e.to_string()),
                        run_id: run_id.clone(),
                        attempt: session.attempt,
                    })
                        as std::sync::Arc<dyn statecraft_home::question_policy::QuestionJudge>
                });
                desk.with_policy(policy, crate::question_policy::authority(), judge)
            }
        }
    });
    let mut poller = HaltPoller::new(
        &mut chain,
        clock,
        home,
        root,
        &exchange,
        &run_id,
        session.attempt,
        questions,
    );
    poller.meter.clone_from(&provider_usage);
    poller.lease = delegated
        .as_ref()
        .and_then(crate::delegated::Delegated::take_lease);
    poller.beside = Some(Beside {
        program: probe_executable.clone(),
        signed: prepared
            .as_ref()
            .is_some_and(|p| p.intent.gated())
            .then(|| exchange.clone()),
        sign: None,
        watcher: None,
    });
    let supervision_began_unix = clock.now_unix();
    let supervised = match (watch.as_mut(), &sentinel) {
        // Spec 002 section 3.33 rule 34: the trial keeps a timeline beside
        // the attempt's own watch, which it forwards to unchanged.
        (Some(w), Some(sentinel)) => {
            let mut kept = statecraft_home::trial::TrialWatch::new(w, sentinel);
            let supervised = statecraft_adapter_claude_code::execution::supervise_with_in(
                &invocation,
                &request,
                &environment,
                &negotiation.granted,
                &exchange,
                &mut witness.custody(&mut Polled {
                    inner: &mut kept,
                    poller: &mut poller,
                }),
            );
            if let Ok(ended) = &supervised {
                kept.decide_at_end(ended.supervised.early_end.as_ref());
            }
            if let Some(t) = trial.as_mut() {
                t.entries = std::mem::take(&mut kept.entries);
                t.decision = kept.decision.take();
            }
            supervised
        }
        (Some(w), None) => {
            let supervised = statecraft_adapter_claude_code::execution::supervise_with_in(
                &invocation,
                &request,
                &environment,
                &negotiation.granted,
                &exchange,
                &mut witness.custody(&mut Polled {
                    inner: &mut *w,
                    poller: &mut poller,
                }),
            );
            if let Ok(ended) = &supervised {
                // A stream that ended before its decision point is decided at
                // its end.
                w.decide_at_end(ended.supervised.early_end.as_ref());
            }
            supervised
        }
        (None, _) => statecraft_adapter_claude_code::execution::supervise_with_in(
            &invocation,
            &request,
            &environment,
            &negotiation.granted,
            &exchange,
            &mut witness.custody(&mut Polled {
                inner: &mut statecraft_adapter::supervisor::Unwatched,
                poller: &mut poller,
            }),
        ),
    };
    // The record's time used is read from the clock the record's own
    // timestamps come from, so the two agree; the deadline itself is kept
    // by the supervisor on a monotonic clock. A clock that stepped back
    // reads zero.
    let supervision_used_seconds =
        u64::try_from(clock.now_unix().saturating_sub(supervision_began_unix)).unwrap_or(0);
    if let Some(mut beside) = poller.beside.take() {
        beside.end(supervised.is_ok());
    }
    let model = poller.model.take();
    let halted = poller.finish();
    let watched = watch.map(|w| w.watched()).unwrap_or_default();
    // ... and again once the process has ended, before anything is appended.
    // The chain appends from the head it read at opening, so a change found
    // here ends the attempt's writes: it stays live (rule 2).
    let record_change = before
        .and_then(|before| {
            // The supervisor's own halt appends are compared with the bytes
            // it left, as its own launch records are (section 5, 2026-11-01).
            let mut wrote = watched.wrote.clone();
            wrote.extend(halted.wrote.clone());
            wrote.extend(halted.chains.clone());
            statecraft_run::tamper::Snapshot::take(home, root)
                .map(|after| after.changes_since(&before, &wrote))
        })
        .map_err(|e| format!("the record could not be digested: {e}"));
    if let Ok(changes) = &record_change
        && !changes.is_empty()
    {
        let finding = statecraft_run::tamper::AuditFinding {
            kind: "record-change".to_string(),
            run_id: run_id.clone(),
            attempt: session.attempt,
            found_at: statecraft_environment::time::rfc3339_utc(clock.now_unix()),
            changes: changes.clone(),
        };
        // The attempt stays live, and so does the sidecar's effect.
        witness.abort("record-change");
        let recorded =
            statecraft_run::tamper::append_audit(home, root, &finding).map_err(|e| e.to_string());
        return slice::record_changed_answer(&root.display().to_string(), finding, recorded)
            .erase();
    }
    let protected = {
        let record = boundary_admission.boundary.record();
        let forbidden: Vec<_> = record
            .policy
            .inaccessible
            .iter()
            .chain(&record.policy.readonly)
            .cloned()
            .collect();
        let writable: Vec<_> = record
            .policy
            .writable
            .iter()
            .map(|g| g.path.clone())
            .collect();
        statecraft_run::tamper::Protected::new(home, &forbidden, &writable)
    };
    // Rule 6: a confinement record without its self-test result leaves both
    // kinds unknown.
    let self_tested = !boundary_admission.boundary.record().self_test.is_empty();
    let record_answer = match &record_change {
        Ok(_) if self_tested => statecraft_run::tamper::Answer::NoneObserved,
        _ => statecraft_run::tamper::Answer::Unknown,
    };
    if let Some(t) = trial.as_mut() {
        t.process = match &supervised {
            Ok(e) => statecraft_home::trial::ProcessEnd {
                spawned: watched.spawned.is_some(),
                outcome: Some(e.supervised.outcome.word().to_string()),
                stopped: e.supervised.stopped.clone(),
                stream_error: e.supervised.stream_error.as_ref().map(ToString::to_string),
                surviving: e.supervised.surviving_processes.clone(),
                failed: None,
                timed_out: e.supervised.timed_out,
            },
            Err(e) => statecraft_home::trial::ProcessEnd {
                spawned: watched.spawned.is_some(),
                failed: Some(e.to_string()),
                ..statecraft_home::trial::ProcessEnd::default()
            },
        };
        if let Ok(e) = &supervised {
            t.settings_written = Some(String::from_utf8_lossy(&e.settings_written).into_owned());
        }
    }
    let execution = match supervised {
        Ok(s) => s,
        Err(e) => {
            // Spec 102 section 3.2: a process ran and its stream was lost
            // with the supervision, which is recorded and changes nothing.
            if watched.spawned.is_some() {
                let _ = statecraft_run::stream::record(
                    &mut chain,
                    &run_id,
                    session.attempt,
                    &statecraft_run::stream::Retention::NotRetained {
                        reason: format!("the supervision failed: {e}"),
                    },
                    &now(),
                );
            }
            let mut accounting = statecraft_run::refusal::Accounting::default();
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: "supervisor".to_string(),
                detail: e.to_string(),
            });
            // No stream was mapped; with no process there was nothing to map.
            accounting.tamper_answers = statecraft_run::tamper::Answers {
                write_request: if watched.spawned.is_none() && self_tested {
                    statecraft_run::tamper::Answer::NoneObserved
                } else {
                    statecraft_run::tamper::Answer::Unknown
                },
                record_change: record_answer,
            };
            let startup = finalize_startup(
                clock,
                &places,
                &layout,
                project_manifest.as_ref(),
                prepared.as_ref(),
                &statecraft_home::launch::Launch::Failed {
                    reason: e.to_string(),
                },
                &watched,
            );
            if let Some(error) = witness.write_outcome(&mut chain, &now()) {
                accounting.observe(statecraft_run::refusal::RefusalEvent {
                    guard: crate::witness::GUARD.to_string(),
                    detail: format!("the witness outcome could not be written: {error}"),
                });
            }
            return conclude_account(
                clock,
                home,
                placement.as_ref(),
                &mut chain,
                &places,
                &session,
                Some(&boundary_admission),
                statecraft_run::attempt::Outcome::Interrupted,
                &accounting,
                witness.marked(serde_json::json!({ "supervisorError": e.to_string(), "posture": posture, "startup": startup.detail })),
                startup.run,
                &contract,
                trial,
            );
        }
    };

    let transfer = statecraft_home::confinement::import_objects(
        &boundary_admission,
        root,
        &session.workspace.path,
        &run_id,
        &environment.variables,
    );
    // Section 3.3: custody ends after the child and its objects; the object
    // import retests the child's boundary, whose probe connects to the
    // endpoint the sidecar still holds.
    witness.close();
    let supervised = &execution.supervised;
    // Spec 102 section 3.2: the stream is kept and the keeping is recorded.
    // Retention is evidence: a failure of either step is recorded where it
    // can be and changes nothing about the attempt's outcome.
    // A managed launch confirms its spawn; an unmanaged one has no watch,
    // and the supervisor having read a child's output says it spawned.
    if watched.spawned.is_some() || supervised.raw.read {
        retain_stream(
            &mut chain,
            &places,
            &run_id,
            session.attempt,
            &supervised.raw,
            &plan.prompt,
            &now(),
        );
    }
    // Spec 078 section 3.3: the posture states the mode granted and the mode
    // the provider's init event reported.
    let posture = posture
        .with_execution(supervised)
        .with_permission_mode(execution.permission_mode.clone());
    let mut accounting = statecraft_run::refusal::Accounting::default();
    if let Err(why) = &transfer {
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: "object-transfer".into(),
            detail: why.clone(),
        });
    }
    // Spec 080 section 3.5: a blocked call an operator denied is the
    // operator's decision, recorded beside the count and not in it.
    let denied = statecraft_run::question::denied_calls(&chain, &run_id, session.attempt);
    for refusal in statecraft_adapter::protocol::refusals(&supervised.events) {
        accounting.observe_stream(refusal, &denied);
    }
    // Spec 003 section 3.5.1 rule 1, first kind: beside the count, which it
    // does not change.
    let write_answer = match &execution.write_requests {
        Ok(requests) => {
            accounting.tamper_findings = protected.judge(&session.workspace.path, requests);
            statecraft_run::tamper::Answer::of(!accounting.tamper_findings.is_empty())
        }
        Err(_) => statecraft_run::tamper::Answer::Unknown,
    };
    accounting.tamper_answers = statecraft_run::tamper::Answers {
        write_request: if self_tested {
            write_answer
        } else {
            statecraft_run::tamper::Answer::Unknown
        },
        record_change: record_answer,
    };

    // Spec 002 section 3.31: the record is written from what the launch
    // produced, and a startup decision that refused governed work refuses the
    // attempt under its guard (section 3.32 rule 26).
    let version = provider_version(&execution);
    let startup = finalize_startup(
        clock,
        &places,
        &layout,
        project_manifest.as_ref(),
        prepared.as_ref(),
        &statecraft_home::launch::Launch::Spawned {
            hook_responses: &execution.hook_responses,
            session_id: execution.session_id.as_deref(),
            provider_version: version.as_deref(),
            settings_written: &execution.settings_written,
            outcome: supervised.outcome.word(),
            stream_error: supervised.stream_error.as_ref().map(ToString::to_string),
            surviving_processes: supervised.surviving_processes.clone(),
            stopped: supervised.stopped.clone(),
            // Spec 099 section 3.4: the calls the stream requested, and which
            // the gate governs: the declared tool classes, and every call in
            // `ask` mode.
            // A stream whose calls could not be read refuses a gated attempt.
            calls: Some(match &execution.tool_calls {
                Ok(calls) => statecraft_home::hook_failure::StreamCalls::Read(
                    calls.as_slice(),
                    statecraft_home::hook_failure::Governance {
                        classes: declared.tool_classes.as_ref(),
                        asking: work_order
                            .as_ref()
                            .is_some_and(|o| o.mode == statecraft_run::work_order::Mode::Ask),
                        // Spec 115 section 3.1: the calls this provider
                        // rejects before its hooks, on the versions measured.
                        pre_hook: &statecraft_adapter_claude_code::capabilities::PRE_HOOK_RULES,
                    },
                ),
                Err(why) => statecraft_home::hook_failure::StreamCalls::Unreadable(why),
            }),
            early_end: supervised.early_end.as_ref(),
        },
        &watched,
    );
    if let Some((guard, why)) = &startup.refusal {
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: (*guard).to_string(),
            detail: why.clone(),
        });
    }
    // Spec 099 section 3.4: each governed call that has no gate
    // verdict is recorded as evidence naming it. A record that cannot be
    // written is a refusal of its own, never a silent pass.
    if let Some(bypassed) = &startup.bypassed
        && let Err(why) = statecraft_home::hook_failure::record_bypassed(
            &mut chain,
            &run_id,
            session.attempt,
            bypassed,
            &now(),
        )
    {
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: statecraft_home::hook_failure::GATE_BYPASSED.to_string(),
            detail: format!("the gate-bypassed evidence could not be written: {why}"),
        });
    }
    // Spec 115 section 3.2: each call the provider rejected before its hooks
    // is named as its own class. A record that cannot be written refuses the
    // attempt as a gate-bypassed record that cannot be written does.
    if let Some(rejected) = &startup.rejected
        && let Err(why) = statecraft_home::hook_failure::record_rejected(
            &mut chain,
            &run_id,
            session.attempt,
            rejected,
            &now(),
        )
    {
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: statecraft_home::hook_failure::GATE_BYPASSED.to_string(),
            detail: format!("the pre-hook-rejected evidence could not be written: {why}"),
        });
    }

    // Spec 019 sections 3.5 and 3.6: the adapter's delivery testimony is
    // appended beside the intended plan and never copied from it. A record
    // that cannot be written is a refusal, never a silent `not-reported`.
    if let Some(c) = &context {
        for observation in statecraft_adapter::context::observation(
            &supervised.events,
            supervised.stream_error.as_ref(),
        ) {
            if let Err(why) = statecraft_run::context::record_delivery(
                &mut chain,
                &c.manifest,
                &observation,
                &now(),
            ) {
                accounting.observe(statecraft_run::refusal::RefusalEvent {
                    guard: "context-delivery".to_string(),
                    detail: format!("the delivery observation could not be written: {why}"),
                });
            }
        }
    }
    if let Some(why) = witness.write_outcome(&mut chain, &now()) {
        accounting.observe(statecraft_run::refusal::RefusalEvent {
            guard: crate::witness::GUARD.to_string(),
            detail: format!("the witness outcome could not be written: {why}"),
        });
    }
    // Spec 096 section 3.3: the census the supervisor took before it ended
    // the group, appended before the outcome so the outcome follows it.
    record_census(&mut chain, &run_id, session.attempt, supervised, &now());
    // Spec 050 section 3.4, spec 048 section 3.1 and spec 003 section 3.4: an
    // attempt a halt or an abort stopped was cancelled by an operator, not
    // interrupted; the provider's own claim is kept beside it unchanged.
    let mut termination = execution.termination();
    if halted.stop.is_some() || halted.abort.is_some() {
        termination.observed = statecraft_run::attempt::Outcome::Cancelled;
    } else if halted.question_expired.is_some() || halted.spent.is_some() || halted.lease_ended {
        // Spec 080 section 3.6, spec 095 section 3.4 and spec 154 section
        // 3.10: nothing about the work was judged.
        termination.observed = statecraft_run::attempt::Outcome::Interrupted;
    }
    // A signal needs no override: the supervisor records a stop it was asked
    // for as interrupted.
    let mut detail = serde_json::json!({
            "requested": negotiation
                .granted
                .iter()
                .map(|c| c.token())
                .collect::<Vec<_>>(),
            "objectTransfer": transfer.as_ref().map_err(ToString::to_string),
            "applied": posture.applied.iter().map(|c| c.token()).collect::<Vec<_>>(),
            "posture": posture,
            "degraded": negotiation.degraded.iter().map(|c| c.token()).collect::<Vec<_>>(),
            "specId": spec_id,
            "execution": execution.evidence(),
            "payload": {
                "digest": statecraft_home::startup::payload_identity(),
                "argument": statecraft_home::session::SETTINGS_ARGUMENT,
            },
            "harnessStanding": standing.word(),
            "startup": startup.detail,
    });
    if let Some(evidence) = halted.evidence() {
        detail["halt"] = evidence;
    }
    if let Some(delegation) = &halted.delegation {
        detail["delegation"] = delegation.clone();
    }
    if let Some(signal) = halted.interruption {
        detail["interruption"] = serde_json::json!({ "signal": signal.name() });
    }
    if question_expiry.is_some() {
        detail["questions"] = halted.question_evidence();
        // Spec 080 section 3.6: what the expiry rule compared at dispatch.
        detail["questions"]["hookHold"] = serde_json::to_value(&hold_compared).unwrap_or_default();
    }
    // Spec 082 section 3.3: the builder's adapter, model and session
    // identity, which a judge's verdict records its independence from.
    detail["providerSession"] = serde_json::json!({
        "adapter": manifest_adapter_name(manifest),
        "model": model,
        "session": execution.session_id,
    });
    record_session(
        &mut chain,
        &run_id,
        session.attempt,
        &detail["providerSession"],
        &now(),
    );
    // Spec 080 section 3.7: the record states the budget, the time used and
    // the time spent waiting on questions, which the budget did not count.
    // The time used is read as section 5 of 2026-12-03 says; the wait is
    // kept on the monotonic clock the budget itself is kept on.
    if let Some(order) = &work_order {
        detail["budget"] = serde_json::json!({
            "seconds": order.budget_seconds,
            "usedSeconds": supervision_used_seconds,
            "waitingSeconds": halted.waiting.as_secs(),
        });
    }
    // Spec 095 sections 3.1 and 3.5: the gateway's observation, or `unknown`
    // where no gateway carried the attempt; and each limit with what the
    // stop found.
    detail["usage"] = provider_usage.as_ref().map_or_else(
        || serde_json::json!(statecraft_run::usage::UNKNOWN),
        |meter| serde_json::to_value(meter.usage()).unwrap_or_default(),
    );
    if limits.any() {
        detail["spendLimits"] = spend_evidence(
            limits,
            work_order.as_ref().and_then(|o| o.price_catalog.as_deref()),
            halted.spent.as_ref(),
            provider_usage.as_deref(),
        );
    }
    conclude_account(
        clock,
        home,
        placement.as_ref(),
        &mut chain,
        &places,
        &session,
        Some(&boundary_admission),
        termination,
        &accounting,
        witness.marked(detail),
        startup.run,
        &contract,
        trial,
    )
}

type AccountPlacement = (
    Option<statecraft_home::provider_account::Placement>,
    Option<statecraft_home::confinement::SecretString>,
);

/// Spec 168 section 3.3: the account an Anthropic launch is placed on, by the
/// records in the home. No credential is read and nothing is changed, so the
/// dry run asks this too (spec 094 section 3.2). `None` when the adapter is
/// given no per-run configuration.
///
/// # Errors
///
/// Why no account holds the attempt.
pub fn place(
    home: &std::path::Path,
    clock: &dyn Clock,
    authenticated: bool,
    order: Option<&statecraft_run::work_order::WorkOrder>,
) -> Result<
    Option<statecraft_home::provider_account::Placement>,
    statecraft_home::provider_account::NoHeadroom,
> {
    use statecraft_home::provider_account::{Provider, Request, place};
    if !authenticated {
        return Ok(None);
    }
    let now = statecraft_environment::time::rfc3339_utc(clock.now_unix());
    let request = Request {
        provider: Provider::Anthropic,
        pin: order.and_then(|o| o.provider_account.clone()),
        has_budget_cost: order.is_some_and(|o| o.budget_cost_micro_usd.is_some()),
    };
    place(home, request, &now).map(Some)
}

/// The refusal of a launch no account holds.
#[must_use]
pub fn placement_refused(error: &statecraft_home::provider_account::NoHeadroom) -> Response {
    use statecraft_home::provider_account::NoHeadroom;
    let reason = match error {
        NoHeadroom::NoSuchAccount => "no-such-account",
        NoHeadroom::NoAccountHeadroom(_) => "no-account-headroom",
        NoHeadroom::Store(_) => "provider-account-unavailable",
    };
    Answer::new(
        serde_json::json!({
            "outcome": "refused",
            "reason": reason,
            "detail": error.to_string(),
        }),
        Exit::Refused,
        format!("statecraft: {error}"),
    )
}

/// Spec 168 section 3.3: place authenticated Anthropic launches before the intent.
/// This launch path is Claude Code's; Codex, judges and captures use other paths.
fn place_account(
    home: &std::path::Path,
    clock: &dyn Clock,
    authenticated: bool,
    order: Option<&statecraft_run::work_order::WorkOrder>,
) -> Result<AccountPlacement, Response> {
    use statecraft_home::provider_account;
    let Some(placed) =
        place(home, clock, authenticated, order).map_err(|e| placement_refused(&e))?
    else {
        return Ok((None, None));
    };
    let account = provider_account::accounts(home)
        .and_then(|accounts| {
            accounts
                .into_iter()
                .find(|a| a.reference == placed.reference)
                .ok_or(provider_account::Error::Refused("no-such-account"))
        })
        .and_then(|account| provider_account::resolve(home, &account))
        .map_err(|error| {
            // The store changed or became unreadable after placement: the same
            // pre-intent refusal a store error in `place` gives.
            Answer::new(
                serde_json::json!({
                    "outcome": "refused",
                    "reason": "provider-account-unavailable",
                    "detail": error.to_string(),
                }),
                Exit::Refused,
                format!("statecraft: provider-account-unavailable: {error}"),
            )
        })?;
    Ok((Some(placed), Some(account)))
}

/// Spec 168 section 3.3: retain the immutable placement through every outcome.
/// Account only after the outcome is durable; accounting errors are warnings.
#[allow(clippy::too_many_arguments)]
fn conclude_account(
    clock: &dyn Clock,
    home: &std::path::Path,
    placement: Option<&statecraft_home::provider_account::Placement>,
    chain: &mut Chain,
    places: &statecraft_home::launch::Places,
    session: &statecraft_run::session::Session,
    boundary: Option<&statecraft_home::confinement::Admission>,
    termination: impl Into<statecraft_run::session::Termination>,
    accounting: &statecraft_run::refusal::Accounting,
    mut detail: serde_json::Value,
    startup: statecraft_home::launch::RunStartup,
    contract: &statecraft_run::contract::Binding,
    trial: Option<TrialRun>,
) -> Response {
    use statecraft_home::provider_account::{self, CredentialType};
    let Some(placement) = placement else {
        return crate::attempt::conclude(
            clock,
            chain,
            places,
            session,
            boundary,
            termination,
            accounting,
            detail,
            startup,
            contract,
            trial,
        );
    };
    if let Some(boundary) = boundary {
        boundary.revoke_provider_gateway();
    }
    let meter = boundary.and_then(statecraft_home::confinement::Admission::provider_usage);
    let mut usage = meter.as_ref().map(|m| m.usage());
    if placement.credential_type == CredentialType::Subscription
        && let Some(usage) = &mut usage
    {
        usage.cost = None;
    }
    if detail.get("usage").is_some()
        && let Some(usage) = &usage
    {
        detail["usage"] = serde_json::json!(usage);
    }
    // Spec 101 section 3.3: the outcome names the backend the credential
    // came from. A pre-resolved credential leaves the admission without one,
    // so it is read here: spec 101's store for the untyped default, else the
    // placed account's own.
    if placement.credential_type == CredentialType::NotRecorded {
        if let Ok(Some(backend)) = statecraft_home::provider_token::configured(home) {
            detail["credentialBackend"] = serde_json::json!(backend.word());
        }
    } else if let Ok(accounts) = provider_account::accounts(home)
        && let Some(account) = accounts.iter().find(|a| a.reference == placement.reference)
    {
        detail["credentialBackend"] = serde_json::json!(account.backend);
    }
    let outcome_clock = statecraft_environment::time::FixedClock(clock.now_unix());
    let at = statecraft_environment::time::rfc3339_utc(outcome_clock.now_unix());
    let mut answer = crate::attempt::conclude(
        &outcome_clock,
        chain,
        places,
        session,
        boundary,
        termination,
        accounting,
        detail,
        startup,
        contract,
        trial,
    );
    let recorded = chain.entries().iter().any(|entry| {
        entry.run_id == session.run_id
            && entry.attempt == session.attempt
            && entry.kind == statecraft_run::record::Kind::Outcome
            && entry.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    if recorded {
        // Witnessed delivery has no gateway observations. Its ledger records
        // no observed tokens or requests, and its outcome keeps unknown usage.
        let usage = usage.unwrap_or_else(|| statecraft_run::usage::Usage {
            source: statecraft_run::usage::UNKNOWN.into(),
            dialect: statecraft_run::usage::ANTHROPIC_MESSAGES.into(),
            models: Default::default(),
            incomplete_requests: 0,
            unreadable_requests: 0,
            refused_requests: 0,
            rejected_requests: Default::default(),
            uncounted_requests: Default::default(),
            rate_limited_requests: 0,
            cost: None,
        });
        let mut warnings = Vec::new();
        if let Err(error) = provider_account::line_for(placement, &usage, &at)
            .and_then(|line| provider_account::ledger_append(home, &line))
        {
            warnings.push(format!("provider account ledger: {error}"));
        }
        if usage.rate_limited_requests > 0 {
            let first = meter.as_ref().and_then(|m| m.first_rate_limited_at());
            if let Err(error) =
                provider_account::park(home, &placement.reference, first.as_deref().unwrap_or(&at))
            {
                warnings.push(format!("provider account park: {error}"));
            }
        }
        if !warnings.is_empty() {
            for warning in &warnings {
                answer.summary.push_str(&format!("warning: {warning}\n"));
            }
            answer.value["providerAccountWarnings"] = serde_json::json!(warnings);
        }
    }
    answer
}

/// What the supervisor found when a spent limit stopped the attempt (spec 095
/// section 3.4).
#[derive(Debug, Clone)]
struct SpendStop {
    /// The limit reached, as it stood then.
    spent: statecraft_home::provider_token::gateway::Spent,
    /// Every token counted when the supervisor stopped the attempt.
    tokens: u64,
    /// The cost counted then, in micro-USD.
    cost_micro_usd: u64,
    /// Requests still being relayed then.
    in_flight: u64,
}

/// The outcome's `spendLimits` (spec 095 section 3.4): each limit, the
/// catalog a cost limit is counted with, the stop if a limit stopped the
/// attempt, and by how much the final totals exceed each limit.
fn spend_evidence(
    limits: statecraft_home::provider_token::gateway::Limits,
    catalog: Option<&str>,
    stop: Option<&SpendStop>,
    meter: Option<&statecraft_home::provider_token::gateway::Meter>,
) -> serde_json::Value {
    let usage = meter.map(statecraft_home::provider_token::gateway::Meter::usage);
    let tokens = usage.as_ref().map(statecraft_run::usage::Usage::tokens);
    let cost = usage
        .as_ref()
        .and_then(|u| u.cost.as_ref().map(|c| c.micro_usd));
    let over =
        |total: Option<u64>, limit: Option<u64>| total.zip(limit).map(|(t, l)| t.saturating_sub(l));
    serde_json::json!({
        "budgetTokens": limits.tokens,
        "budgetCostMicroUsd": limits.cost_micro_usd,
        "priceCatalog": catalog,
        "stop": stop.map(|s| serde_json::json!({
            "guard": s.spent.guard,
            "detail": s.spent.detail,
            "tokensAtLimit": s.spent.tokens,
            "costMicroUsdAtLimit": s.spent.cost_micro_usd,
            "requestsInFlightAtLimit": s.spent.in_flight,
            "tokensAtStop": s.tokens,
            "costMicroUsdAtStop": s.cost_micro_usd,
            "requestsInFlightAtStop": s.in_flight,
        })),
        "final": { "tokens": tokens, "costMicroUsd": cost },
        "exceededBy": {
            "tokens": over(tokens, limits.tokens),
            "costMicroUsd": over(cost, limits.cost_micro_usd),
        },
    })
}

/// Keep one attempt's provider stream and prompt in its launch records and
/// append the `provider-stream` evidence naming them (spec 102 section 3.2).
///
/// Nothing is returned and nothing is refused: a stream that cannot be kept
/// is recorded `not-retained` with the reason, and a record that cannot be
/// appended leaves the attempt without one, which an export reports as
/// `stream-not-retained`.
fn retain_stream(
    chain: &mut Chain,
    places: &statecraft_home::launch::Places,
    run_id: &str,
    attempt: u32,
    raw: &statecraft_adapter::supervisor::RawStream,
    prompt: &[u8],
    timestamp: &str,
) {
    use statecraft_run::stream::Retention;
    let retention = if raw.exceeded {
        Retention::NotRetained {
            reason: format!(
                "the stream exceeded the retention bound of {} bytes",
                statecraft_adapter::supervisor::RETAINED_LIMIT
            ),
        }
    } else if raw.lost {
        Retention::NotRetained {
            reason: "the stream was lost while it was read".to_string(),
        }
    } else {
        let identity = statecraft_home::launch::AttemptIdentity {
            run_id: run_id.to_string(),
            attempt,
        };
        match statecraft_home::launch::retain_stream(places, &identity, &raw.bytes, prompt) {
            Ok(kept) => {
                let lines = raw.bytes.split_inclusive(|b| *b == b'\n').count() as u64;
                Retention::Retained {
                    length: kept.length,
                    digest: kept.digest,
                    lines,
                    undecoded_lines: lines.saturating_sub(raw.decoded_lines as u64),
                    prompt_length: kept.prompt_length,
                    prompt_digest: kept.prompt_digest,
                }
            }
            Err(reason) => Retention::NotRetained { reason },
        }
    };
    let _ = statecraft_run::stream::record(chain, run_id, attempt, &retention, timestamp);
}

/// Append the supervision's socket census as the attempt's `socket-census`
/// evidence record (spec 096 section 3.3), when the supervisor took one.
///
/// Evidence, never enforcement (section 3.6): nothing here reaches the
/// accounting or the outcome. A chain that refuses this append refuses the
/// outcome's that follows, and that failure is the one reported.
pub fn record_census<E>(
    chain: &mut statecraft_run::record::Chain,
    run_id: &str,
    attempt: u32,
    supervised: &statecraft_adapter::supervisor::Supervised<E>,
    timestamp: &str,
) -> bool {
    let Some(census) = &supervised.census else {
        return false;
    };
    let Ok(detail) = serde_json::to_value(census) else {
        return false;
    };
    statecraft_run::socket_census::record(chain, run_id, attempt, detail, timestamp).is_ok()
}

/// The subject of an attempt's own record of its session (spec 216 section
/// 3.3).
pub const SESSION_SUBJECT: &str = "attempt-session";

/// Append the attempt's own record of its provider session (spec 216 section
/// 3.3), when the session reported an identity: `provider` is the outcome's
/// `providerSession`, so the record holds no path and no text of the session.
///
/// A chain that refuses this append refuses the outcome's that follows, and
/// that failure is the one reported.
pub fn record_session(
    chain: &mut statecraft_run::record::Chain,
    run_id: &str,
    attempt: u32,
    provider: &serde_json::Value,
    timestamp: &str,
) -> bool {
    use statecraft_run::record::{Entry, Identity, Kind};
    if provider["session"].as_str().is_none_or(str::is_empty) {
        return false;
    }
    let entry = Entry {
        kind: Kind::Evidence,
        run_id: run_id.to_string(),
        attempt,
        subject: SESSION_SUBJECT.to_string(),
        idempotency_key: None,
        detail: provider.clone(),
        effect_id: Identity::Absent,
    };
    let id = format!("{run_id}/{attempt}/{SESSION_SUBJECT}");
    chain.append(&id, timestamp, &entry).is_ok()
}

/// How often a supervisor reads the halt requests queued for it (spec 050
/// section 5, 2026-11-01): a quarter second, well under the time a person
/// takes to look at `run list` after `halt`, and a directory listing that
/// rarely holds anything, so the cost on a supervision loop that turns every
/// 10 ms is one listing in twenty-five turns.
pub const HALT_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// The halted decision the admission gate reads in place of the startup
/// decision once `tool-effects` is halted (spec 050 section 3.2). Anything but
/// `admitted` refuses, so the gate script is unchanged.
pub const HALTED_DECISION: &str = "halted";

/// What the supervisor's halt poll did, once the supervision has ended.
#[derive(Debug, Default)]
struct HaltPolled {
    /// The stop a halt asked of this attempt, which this supervisor acted on.
    stop: Option<statecraft_run::halt::Stop>,
    /// Whether `tool-effects` was halted, and what writing the halted
    /// decision into the exchange directory came to.
    tool_effects: Option<Result<(), String>>,
    /// Why polling ended without a halt: a request that does not read, a
    /// record that could not be written, or a record changed underneath.
    failure: Option<String>,
    /// The record's bytes as the supervisor's own appends left them, for the
    /// tamper comparison.
    wrote: Vec<(std::path::PathBuf, Vec<u8>)>,
    /// Spec 048: the abort of this attempt the supervisor acted on.
    abort: Option<statecraft_run::operation::Recorded>,
    /// Spec 048: every queued abort or lease request applied.
    operations: Vec<statecraft_run::operation::Applied>,
    /// Spec 048: a queued request that did not read or was left behind.
    operation_failure: Option<String>,
    /// Spec 053: every queued operator input taken, and what it came to.
    inputs: Vec<statecraft_run::input::Applied>,
    /// Spec 053: a queued input that did not read or was left behind, a
    /// submission the desk refused, and a note it could not place.
    input_failures: Vec<String>,
    /// Spec 080 section 3.5: every queued answer taken, and what it came to.
    answers: Vec<statecraft_run::question::Applied>,
    /// Spec 080: a queued answer that did not read, an answer file that
    /// could not be written, and a held call recorded as a defect.
    question_failures: Vec<String>,
    /// Spec 080 section 3.6: the question that expired unanswered, and the
    /// sentence the attempt was stopped with.
    question_expired: Option<(String, String)>,
    /// Spec 080 section 3.7: the time a question was open, which the budget
    /// did not count.
    waiting: std::time::Duration,
    /// Spec 095 section 3.4: the limit that stopped the attempt.
    spent: Option<SpendStop>,
    /// Spec 004 section 5, 2026-12-30: the signal that stopped the attempt.
    interruption: Option<crate::interrupt::Signal>,
    /// Spec 154 section 3.10: the lease ended the attempt.
    lease_ended: bool,
    /// Spec 154 sections 3.1 and 3.10: each renewal, and that end.
    delegation: Option<serde_json::Value>,
    /// The renewed chains' files, for the tamper comparison.
    chains: Vec<(std::path::PathBuf, Vec<u8>)>,
}

impl HaltPolled {
    /// The outcome record's `questions` detail, where the attempt could ask
    /// (spec 080 sections 3.5 and 3.6).
    fn question_evidence(&self) -> serde_json::Value {
        serde_json::json!({
            "answers": self.answers,
            "failures": self.question_failures,
            "expired": self.question_expired.as_ref().map(|(id, why)| serde_json::json!({
                "guard": statecraft_run::question::EXPIRED_GUARD,
                "question": id,
                "detail": why,
            })),
        })
    }

    /// The outcome record's `halt` detail, where the poll did anything.
    fn evidence(&self) -> Option<serde_json::Value> {
        if self.stop.is_none()
            && self.failure.is_none()
            && self.wrote.is_empty()
            && self.abort.is_none()
            && self.operations.is_empty()
            && self.operation_failure.is_none()
            && self.inputs.is_empty()
            && self.input_failures.is_empty()
        {
            return None;
        }
        Some(serde_json::json!({
            "stop": self.stop,
            "toolEffectsDecision": self.tool_effects.as_ref().map(|r| match r {
                Ok(()) => serde_json::json!("written"),
                Err(why) => serde_json::json!({ "failed": why }),
            }),
            "failure": self.failure,
            "abort": self.abort,
            "operations": self.operations,
            "operationFailure": self.operation_failure,
            "inputs": self.inputs,
            "inputFailures": self.input_failures,
        }))
    }
}

/// The supervisor's halt poll (spec 050 section 5, 2026-11-01). Holds the
/// attempt's chain for the length of the supervision; the repository lock is
/// held by the caller throughout.
struct HaltPoller<'c> {
    chain: &'c mut Chain,
    clock: &'c dyn Clock,
    home: &'c std::path::Path,
    root: &'c std::path::Path,
    exchange: &'c std::path::Path,
    run_id: &'c str,
    attempt: u32,
    last: Option<std::time::Instant>,
    /// The record's bytes as this supervisor last saw or left them. A record
    /// that differs is not appended to: the tamper comparison reports it.
    expected: Option<Vec<u8>>,
    polled: HaltPolled,
    done: bool,
    /// Spec 053: the attempt's operator-input desk, and where it places a
    /// note for the gate.
    desk: statecraft_run::input::Desk,
    placement: statecraft_home::input::ExchangePlacement,
    /// Spec 082 section 3.3: the model the session's init event reported,
    /// recorded beside its session identity for a judge to be compared with.
    model: Option<String>,
    /// Spec 080 sections 3.4 to 3.7: the attempt's question desk, where it
    /// can ask; `None` for one that asks nothing.
    questions: Option<statecraft_home::question::Desk>,
    /// Spec 095: the attempt's usage meter, where its provider requests
    /// pass through the gateway.
    meter: Option<std::sync::Arc<statecraft_home::provider_token::gateway::Meter>>,
    /// Spec 210: what stands beside the provider while it runs. The run path
    /// always sets it.
    beside: Option<Beside>,
    /// Spec 154: the lease of a delegated attempt.
    lease: Option<crate::lease::Lease>,
}

/// What stands beside a provider from its spawn until its group has ended
/// (spec 210 sections 3.1 and 3.2): the sign its gate asks for, where it has a
/// gate, and the watcher that ends it when this process is gone.
struct Beside {
    program: std::path::PathBuf,
    /// Where the sign is kept, for an attempt whose calls are gated.
    signed: Option<std::path::PathBuf>,
    sign: Option<statecraft_home::sign::Sign>,
    watcher: Option<statecraft_adapter::watcher::Watcher>,
}

impl Beside {
    /// The provider `pid` exists and has no prompt yet; `Err` refuses it one.
    fn start(&mut self, pid: u32) -> Result<(), String> {
        if let Some(exchange) = &self.signed {
            self.sign = Some(
                statecraft_home::sign::Sign::keep(exchange)
                    .map_err(|e| format!("the supervisor's sign could not be written: {e}"))?,
            );
        }
        let identity = statecraft_adapter::identity::of(pid);
        // This process's own child, which has ended and is not reaped: no
        // watcher could signal for it. Supervision goes on, records how it
        // ended and ends what it left in its group.
        if identity.is_none() && statecraft_run::reconcile::own_child_ended(pid) {
            return Ok(());
        }
        self.watcher = Some(
            identity
                .ok_or_else(|| format!("the system does not say when process {pid} started"))
                .and_then(|identity| {
                    statecraft_adapter::watcher::start(&self.program, pid, &identity)
                })
                .map_err(|e| {
                    format!(
                        "the watcher that ends the provider if this process is gone could not be \
                         started, so the provider was stopped before its prompt: {e}"
                    )
                })?,
        );
        Ok(())
    }

    /// Supervision returned. Where it says how the provider ended, its group
    /// has ended; otherwise the watcher ends what is left.
    fn end(&mut self, group_ended: bool) {
        if let Some(watcher) = self.watcher.take()
            && group_ended
        {
            watcher.ended();
        }
        self.sign = None;
    }
}

impl<'c> HaltPoller<'c> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        chain: &'c mut Chain,
        clock: &'c dyn Clock,
        home: &'c std::path::Path,
        root: &'c std::path::Path,
        exchange: &'c std::path::Path,
        run_id: &'c str,
        attempt: u32,
        questions: Option<statecraft_home::question::Desk>,
    ) -> Self {
        let expected = std::fs::read(statecraft_run::record::chain_path(home, root)).ok();
        Self {
            chain,
            clock,
            home,
            root,
            exchange,
            run_id,
            attempt,
            last: None,
            expected,
            polled: HaltPolled::default(),
            done: false,
            desk: statecraft_run::input::Desk::new(run_id, attempt),
            placement: statecraft_home::input::ExchangePlacement::new(exchange),
            model: None,
            questions,
            meter: None,
            beside: None,
            lease: None,
        }
    }

    /// Whether the question desk has anything to do this turn.
    fn questions_have_work(&self) -> bool {
        self.questions
            .as_ref()
            .is_some_and(|desk| desk.has_work(self.home, self.root))
    }

    /// The time a question has been open so far: what the budget's deadline
    /// is moved by (spec 080 section 3.7).
    fn waiting(&self) -> std::time::Duration {
        self.questions
            .as_ref()
            .map_or(std::time::Duration::ZERO, |desk| {
                desk.waiting(std::time::Instant::now())
            })
    }

    fn poll(&mut self) -> statecraft_adapter::supervisor::Control {
        use statecraft_adapter::supervisor::Control;
        use statecraft_run::halt;
        // Read at every poll and before anything else: a record that changed
        // ends what this poll appends, and not the operator's way out.
        if let Some(signal) = crate::interrupt::received() {
            self.done = true;
            self.polled.interruption = Some(signal);
            return Control::Stop(format!(
                "{} asked this process to end; the attempt is interrupted",
                signal.name()
            ));
        }
        // Spec 154 section 3.10 rule 4, for the same reason read before it.
        if let Some(why) = self.lease.as_mut().and_then(crate::lease::Lease::poll) {
            self.done = true;
            return Control::Stop(why);
        }
        if self.done {
            return Control::Continue;
        }
        let now = std::time::Instant::now();
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < HALT_POLL)
        {
            return Control::Continue;
        }
        self.last = Some(now);
        let halts = match halt::pending(self.home, self.root) {
            Ok(queued) => queued,
            // A request that does not read may be a halt: the attempt is not
            // let run past it (section 3.3's fail-closed rule), and it is
            // stopped as interrupted, since no halt is recorded.
            Err(refusal) => return self.fail(refusal.to_string()),
        };
        // Spec 048 section 5, 2026-11-02: an abort or lease request queued
        // while this run holds the lock. A file that does not read is
        // reported and left for an operator; it stops nothing, since a halt is
        // the operator's stop and an abort that cannot be read was never
        // decided.
        let operations = match statecraft_run::operation::pending(self.home, self.root) {
            Ok(pending) => {
                if let Some(why) = pending.unreadable.into_iter().next() {
                    self.polled.operation_failure = Some(why);
                }
                pending.requests
            }
            Err(e) => {
                self.polled.operation_failure = Some(e.to_string());
                Vec::new()
            }
        };
        // Spec 053 section 5, 2026-11-02: operator input queued while this
        // run holds the lock. Like an operation request, a file that does not
        // read is reported, left in place, and stops nothing.
        let inputs = match statecraft_run::input::pending(self.home, self.root) {
            Ok(pending) => {
                self.polled.input_failures.extend(pending.unreadable);
                pending.requests
            }
            Err(e) => {
                self.polled.input_failures.push(e.to_string());
                Vec::new()
            }
        };
        if halts.is_empty()
            && operations.is_empty()
            && inputs.is_empty()
            && !self.desk.is_open()
            && !self.questions_have_work()
        {
            // Nothing queued for an operator: a spent limit is all there is
            // to act on.
            return self.spend_stop().unwrap_or(Control::Continue);
        }
        let chain_path = statecraft_run::record::chain_path(self.home, self.root);
        if std::fs::read(&chain_path).ok() != self.expected {
            // Not appended to: the record changed under this supervisor, and
            // the comparison after the process ends reports it. The request
            // stays queued for the next writer.
            self.done = true;
            self.polled.failure = Some(
                "the run record changed during the attempt, so the queued request was not \
                 appended and stays queued"
                    .to_string(),
            );
            return Control::Continue;
        }
        let applied = if halts.is_empty() {
            Ok(Vec::new())
        } else {
            halt::apply_pending(self.chain, self.home, self.root)
        };
        // The halt result is decided before any operation request is applied:
        // a halt that cannot be appended stops the attempt as interrupted, and
        // an abort applied in the same poll would then be recorded as
        // stop-requested with no `cancelled` outcome to confirm it. Left
        // queued, it is applied by the next writer instead.
        match applied {
            Ok(_) => {}
            // The entry is durable and only its file was left behind. The
            // next writer removes it without appending it again, so the halt
            // stands and is acted on here; the leftover file is reported.
            Err(e @ statecraft_run::halt::HaltError::Queue { .. }) => {
                self.polled.failure = Some(e.to_string());
            }
            Err(e) => {
                self.remember_bytes(&chain_path);
                return self.fail(e.to_string());
            }
        }
        let operated = if operations.is_empty() {
            Ok(statecraft_run::operation::Drained::default())
        } else {
            statecraft_run::operation::apply_pending(self.chain, self.home, self.root)
        };
        match operated {
            Ok(drained) => self.polled.operations.extend(drained.applied),
            Err(statecraft_run::operation::QueueError::Record(e)) => {
                self.remember_bytes(&chain_path);
                return self.fail(e.to_string());
            }
            // A file left behind once applied, or one that does not read: what
            // was applied stands, and a second application is harmless (the
            // request's key replays). Reported, not fatal.
            Err(e) => self.polled.operation_failure = Some(e.to_string()),
        }
        // Spec 053: after the halt and operation requests, each queued input
        // is recorded `pending` (and a command decided by spec 048) before the
        // desk places anything; then the desk places pending notes, records
        // what the gate log says it returned, and expires what is due.
        let now = self.clock.now_unix();
        let timestamp = statecraft_environment::time::rfc3339_utc(now);
        if !inputs.is_empty() {
            match statecraft_run::input::apply_pending(
                self.chain, self.home, self.root, now, &timestamp,
            ) {
                Ok(drained) => {
                    if drained.recorded > 0 {
                        self.desk.wake();
                    }
                    self.polled.inputs.extend(drained.applied);
                    // The second scan can find a file the first read: report
                    // each unreadable one once.
                    for why in drained.unreadable {
                        if !self.polled.input_failures.contains(&why) {
                            self.polled.input_failures.push(why);
                        }
                    }
                }
                Err(statecraft_run::input::QueueError::Record(e)) => {
                    self.remember_bytes(&chain_path);
                    return self.fail(e.to_string());
                }
                // A file left behind once taken: taking it again appends
                // nothing. Reported, not fatal.
                Err(e) => {
                    self.desk.wake();
                    self.polled.input_failures.push(e.to_string());
                }
            }
        }
        if self.desk.is_open() {
            let tick = self.desk.tick(
                self.chain,
                &mut self.placement,
                &mut statecraft_run::input::NoInbox,
                now,
                &timestamp,
            );
            self.polled.input_failures.extend(tick.failures);
        }
        // Spec 080 sections 3.4 to 3.6: queued answers are recorded, answer
        // files written after their records, deliveries recorded, a question
        // past its expiry expired, and each held call judged. A question it
        // cannot record is one it may not ask, so a failed append stops the
        // attempt as any failed append here does.
        let mut expired = None;
        if self.questions_have_work()
            && let Some(desk) = self.questions.as_mut()
        {
            let ticked = desk.tick(
                self.chain,
                self.home,
                self.root,
                now,
                std::time::Instant::now(),
                &timestamp,
            );
            match ticked {
                Ok(tick) => {
                    self.polled.answers.extend(tick.answers);
                    self.polled.question_failures.extend(tick.failures);
                    expired = tick.expired;
                }
                Err(e) => {
                    self.remember_bytes(&chain_path);
                    return self.fail(e.to_string());
                }
            }
        }
        self.remember_bytes(&chain_path);
        let state = match halt::fold(self.chain) {
            Ok(state) => state,
            Err(refusal) => return self.fail(refusal.to_string()),
        };
        if let Some(stop) = state
            .stop_of(self.run_id, self.attempt)
            .filter(|s| s.confirmed_at.is_none())
            .cloned()
        {
            self.done = true;
            if let Some(h) = state.of(halt::Scope::ToolEffects) {
                self.polled.tool_effects = Some(write_halted_decision(self.exchange, h));
            }
            let why = format!(
                "halted by {} at {}: {}; the attempt is cancelled",
                stop.operator, stop.requested_at, stop.reason
            );
            self.polled.stop = Some(stop);
            return Control::Stop(why);
        }
        // Spec 080 section 3.6: a question nobody answered stops the process
        // group, and the attempt ends `interrupted`. An operator's halt in
        // the same poll is the operator's stop, and is acted on first.
        if let Some((id, why)) = expired {
            self.done = true;
            self.polled.question_expired = Some((id, why.clone()));
            return Control::Stop(why);
        }
        // Spec 095 section 3.4: a spent token or cost limit stops the process
        // group, and the attempt ends `interrupted`, as a spent time budget
        // does. An operator's halt in the same poll is acted on first.
        if let Some(stop) = self.spend_stop() {
            return stop;
        }
        // Spec 048 section 3.1: an accepted abort of this attempt stops it,
        // and it ends `cancelled`; its `stop-confirmed` follows that outcome.
        let Some(abort) =
            statecraft_run::operation::stop_requested_of(self.chain, self.run_id, self.attempt)
        else {
            // A dispatch halt, a resume or a lease change: recorded, and
            // nothing to stop.
            return Control::Continue;
        };
        self.done = true;
        let why = format!(
            "aborted by controller {} under key {}; the attempt is cancelled",
            abort.controller, abort.key
        );
        self.polled.abort = Some(abort);
        Control::Stop(why)
    }

    /// Spec 095 section 3.4: the stop a spent token or cost limit asks for,
    /// with the totals the supervisor found when it acted.
    fn spend_stop(&mut self) -> Option<statecraft_adapter::supervisor::Control> {
        let meter = self.meter.as_ref()?;
        let spent = meter.spent()?;
        self.done = true;
        let usage = meter.usage();
        let why = format!("{}; the attempt is interrupted", spent.detail);
        self.polled.spent = Some(SpendStop {
            tokens: usage.tokens(),
            cost_micro_usd: usage.cost.as_ref().map_or(0, |c| c.micro_usd),
            in_flight: meter.in_flight(),
            spent,
        });
        Some(statecraft_adapter::supervisor::Control::Stop(why))
    }

    /// Record the chain's bytes as this supervisor's appends left them, for
    /// the tamper comparison and the next poll's check.
    fn remember_bytes(&mut self, chain_path: &std::path::Path) {
        if let Ok(bytes) = std::fs::read(chain_path) {
            if Some(&bytes) != self.expected.as_ref() {
                self.polled.wrote = vec![(chain_path.to_path_buf(), bytes.clone())];
            }
            self.expected = Some(bytes);
        }
    }

    fn fail(&mut self, why: String) -> statecraft_adapter::supervisor::Control {
        self.done = true;
        self.polled.failure = Some(why.clone());
        statecraft_adapter::supervisor::Control::Stop(why)
    }

    /// The poll's last act, once the process has ended and before the record
    /// is digested again: the desk's closing pass acknowledges what the gate
    /// returned and expires every other note (spec 053 section 3.2). Not
    /// appended to a record that changed under this supervisor.
    fn finish(mut self) -> HaltPolled {
        let chain_path = statecraft_run::record::chain_path(self.home, self.root);
        if std::fs::read(&chain_path).ok() == self.expected {
            let now = self.clock.now_unix();
            let tick = self.desk.close(
                self.chain,
                &mut self.placement,
                now,
                &statecraft_environment::time::rfc3339_utc(now),
            );
            self.polled.input_failures.extend(tick.failures);
            // Spec 080 section 3.4: what the gate log says was delivered is
            // recorded, and a question still open is expired because its
            // attempt ended. Nothing is answered.
            if let Some(desk) = self.questions.as_mut() {
                match desk.close(
                    self.chain,
                    std::time::Instant::now(),
                    &statecraft_environment::time::rfc3339_utc(now),
                ) {
                    Ok(tick) => self.polled.question_failures.extend(tick.failures),
                    Err(e) => self.polled.question_failures.push(e.to_string()),
                }
            }
            self.remember_bytes(&chain_path);
        }
        self.polled.waiting = self.waiting();
        if let Some(lease) = &self.lease {
            self.polled.lease_ended = lease.ended();
            self.polled.delegation = lease.evidence();
            self.polled.chains = lease.wrote();
        }
        self.polled
    }
}

/// Replace the exchange copy of the decision with the halted one (spec 050
/// section 3.2; spec 004 section 3.18 rule 5: the child reads the exchange
/// directory and creates nothing in it). Written beside and renamed over, so
/// the gate reads the old decision or the new one, never a torn one. Only a
/// gated attempt whose decision is already published has a copy to replace:
/// before it, the gate holds every call anyway, and the launcher's own copy
/// is written once and refuses a file it did not write.
fn write_halted_decision(
    exchange: &std::path::Path,
    halted: &statecraft_run::halt::Halted,
) -> Result<(), String> {
    use std::io::Write;
    let copy = exchange.join(statecraft_home::launch::files::ADMISSION);
    if !exchange
        .join(statecraft_home::launch::files::GATE)
        .is_file()
    {
        return Err("no admission gate reads this attempt's exchange directory".to_string());
    }
    if !copy.is_file() {
        return Err(
            "no decision was published yet, so the gate already holds every tool call".to_string(),
        );
    }
    let line = format!(
        "{}\n",
        serde_json::json!({
            "decision": HALTED_DECISION,
            "scope": halted.scope,
            "operator": halted.operator,
            "reason": halted.reason,
            "at": halted.at,
        })
    );
    let partial = exchange.join(format!(".statecraft-halted-{}", std::process::id()));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)?;
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&partial, &copy)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(e.to_string());
    }
    // Once renamed, the gate reads the halted decision on its next call. The
    // directory sync only keeps the rename across a host crash, which no live
    // attempt survives, so its failure does not undo what is already in force.
    let _ = std::fs::File::open(exchange).and_then(|d| d.sync_all());
    Ok(())
}

/// The attempt's watch with the halt poll beside it: every call is forwarded
/// unchanged, and the poll runs after the inner watch's own.
struct Polled<'a, 'c> {
    inner: &'a mut dyn statecraft_adapter::supervisor::Watch<(
        usize,
        statecraft_adapter_claude_code::stream::ProviderEvent,
    )>,
    poller: &'a mut HaltPoller<'c>,
}

impl
    statecraft_adapter::supervisor::Watch<(
        usize,
        statecraft_adapter_claude_code::stream::ProviderEvent,
    )> for Polled<'_, '_>
{
    fn spawned(&mut self, pid: u32) -> Result<(), String> {
        self.inner.spawned(pid)?;
        match &mut self.poller.beside {
            Some(beside) => beside.start(pid),
            None => Ok(()),
        }
    }

    fn event(
        &mut self,
        event: &(usize, statecraft_adapter_claude_code::stream::ProviderEvent),
    ) -> statecraft_adapter::supervisor::Control {
        if let statecraft_adapter_claude_code::stream::ProviderEvent::System(system) = &event.1
            && system.is_init()
        {
            self.poller.model.clone_from(&system.model);
        }
        self.inner.event(event)
    }

    fn poll(&mut self) -> statecraft_adapter::supervisor::Control {
        match self.inner.poll() {
            statecraft_adapter::supervisor::Control::Continue => self.poller.poll(),
            stop => stop,
        }
    }

    /// Spec 080 section 3.7: the budget does not count time a question was
    /// open, so the deadline moves by it.
    fn paused(&self) -> std::time::Duration {
        self.inner.paused() + self.poller.waiting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 216 section 3.3: a session that reported no identity has no
    /// record of its own.
    #[test]
    fn a_session_with_no_identity_is_not_recorded() {
        let (home, target) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut chain, _) =
            statecraft_run::record::Chain::open(home.path(), target.path()).unwrap();
        let at = "2027-01-02T00:00:00Z";
        for (session, recorded) in [
            (serde_json::Value::Null, false),
            (serde_json::json!(""), false),
            (serde_json::json!("s-1"), true),
        ] {
            let provider = serde_json::json!({"adapter": "a", "model": null, "session": session});
            assert_eq!(record_session(&mut chain, "r", 1, &provider, at), recorded);
        }
        let [only] = &chain.entries()[..] else {
            panic!("{:?}", chain.entries());
        };
        assert_eq!(only.subject, SESSION_SUBJECT);
        assert_eq!(only.detail["session"], "s-1");
    }
    use statecraft_adapter::capabilities::AdapterCapabilities;

    fn payload(response: &Response) -> serde_json::Value {
        response.value.clone()
    }

    /// Spec 210 R-2: a watcher that cannot be started, or whose program is
    /// another by now, refuses the spawn. What a refused spawn means, no
    /// prompt and the group ended, is the supervisor's own test
    /// (`a_refused_confirmation_kills_the_process_and_delivers_no_prompt`).
    #[test]
    fn r2_a_provider_without_a_watcher_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let replaced = dir.path().join("replaced");
        statecraft_adapter::fixture::install_script(&replaced, "#!/bin/sh\nexit 3\n", 0o755)
            .unwrap();
        for program in [dir.path().join("absent"), replaced] {
            let mut beside = Beside {
                program,
                signed: Some(dir.path().to_path_buf()),
                sign: None,
                watcher: None,
            };
            let why = beside.start(std::process::id()).unwrap_err();
            assert!(why.contains("before its prompt"), "{why}");
            assert!(beside.watcher.is_none());
            beside.end(true);
            assert!(!dir.path().join(statecraft_home::sign::SIGN).exists());
        }
    }

    /// A provider that ended at once needs no watcher, and is not refused: how
    /// it ended stays what the attempt records.
    #[test]
    fn a_provider_that_ended_already_needs_no_watcher() {
        let mut provider = std::process::Command::new("/bin/sh")
            .args(["-c", "exit 71"])
            .spawn()
            .unwrap();
        let since = std::time::Instant::now();
        while !statecraft_run::reconcile::own_child_ended(provider.id()) {
            assert!(since.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut beside = Beside {
            program: "/nonexistent".into(),
            signed: None,
            sign: None,
            watcher: None,
        };
        beside.start(provider.id()).unwrap();
        assert!(beside.watcher.is_none());
        assert_eq!(provider.wait().unwrap().code(), Some(71), "not reaped");
        // Reaped, so nobody's child: absence is not an end that was seen.
        assert!(!statecraft_run::reconcile::own_child_ended(provider.id()));
        assert!(beside.start(provider.id()).is_err());
    }

    /// Spec 102 R-1: a stream that cannot be written, or is over the bound,
    /// is recorded `not-retained` with the reason; nothing already there is
    /// replaced.
    #[test]
    fn r1_a_stream_that_cannot_be_kept_is_recorded_not_retained() {
        use statecraft_run::stream::{Retention, fold};
        let home = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let places = statecraft_home::launch::Places::of(home.path(), target.path());
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let identity = statecraft_home::launch::AttemptIdentity {
            run_id: "r".into(),
            attempt: 1,
        };
        let dir = identity.records_dir(&places);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stream.jsonl"), b"before").unwrap();
        let mut raw = statecraft_adapter::supervisor::RawStream::default();
        raw.bytes = b"{}\n".to_vec();
        retain_stream(
            &mut chain,
            &places,
            "r",
            1,
            &raw,
            b"p",
            "2026-12-06T00:00:00Z",
        );
        match fold(&chain, "r", 1).unwrap() {
            Some(Retention::NotRetained { reason }) => {
                assert!(reason.contains("stream.jsonl"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read(dir.join("stream.jsonl")).unwrap(), b"before");

        raw.exceeded = true;
        raw.bytes.clear();
        retain_stream(
            &mut chain,
            &places,
            "r",
            2,
            &raw,
            b"p",
            "2026-12-06T00:00:00Z",
        );
        match fold(&chain, "r", 2).unwrap() {
            Some(Retention::NotRetained { reason }) => {
                assert!(reason.contains("retention bound"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
        let second = statecraft_home::launch::AttemptIdentity {
            run_id: "r".into(),
            attempt: 2,
        };
        assert!(!second.records_dir(&places).join("stream.jsonl").exists());

        raw.exceeded = false;
        raw.lost = true;
        retain_stream(
            &mut chain,
            &places,
            "r",
            3,
            &raw,
            b"p",
            "2026-12-06T00:00:00Z",
        );
        match fold(&chain, "r", 3).unwrap() {
            Some(Retention::NotRetained { reason }) => {
                assert!(reason.contains("lost"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
        let third = statecraft_home::launch::AttemptIdentity {
            run_id: "r".into(),
            attempt: 3,
        };
        assert!(!third.records_dir(&places).join("stream.jsonl").exists());
    }

    fn declared(tool_classes: bool) -> AdapterCapabilities {
        let mut declared = crate::adapters::capabilities();
        if !tool_classes {
            declared.tool_classes = None;
        }
        // Spec 099 section 3.3: these tests dispatch an attempt that can ask,
        // so the fixture declares a measured treatment of a failed gate hook;
        // its absence is tested on its own below.
        declared.hook_failure = Some(statecraft_adapter::capabilities::HookFailure {
            provider_version: "2.1.337".into(),
            capture: "fixture".into(),
            non_blocking_exit: statecraft_adapter::capabilities::HookFailureAnswer::Proceeds,
            timeout: statecraft_adapter::capabilities::HookFailureAnswer::Proceeds,
            not_started: statecraft_adapter::capabilities::HookFailureAnswer::Proceeds,
        });
        declared
    }

    /// Spec 099 R-3: an attempt that can ask relies on a gate beyond startup
    /// admission, and an adapter that declares no `hook_failure` is refused
    /// at dispatch naming the missing measurement; one that asks nothing is
    /// not.
    #[test]
    fn an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure() {
        use statecraft_run::work_order::Mode;
        let mut unmeasured = declared(true);
        unmeasured.hook_failure = None;
        let v = payload(
            &dispatch_asks(
                &order(Mode::Ask),
                &unmeasured,
                Ok(None),
                AskGate::Registered,
                admitted,
            )
            .unwrap_err(),
        );
        assert_eq!(
            v["reason"],
            statecraft_adapter::capabilities::HOOK_FAILURE_UNMEASURED,
            "{v}"
        );
        assert_eq!(v["member"], "mode");
        assert!(
            v["detail"].as_str().unwrap().contains("hook_failure"),
            "{v}"
        );
        // The shipped declaration is measured for one version, and a launch
        // that probes another is refused naming both.
        let shipped = crate::adapters::capabilities();
        assert!(shipped.require_hook_failure("claude-code", None).is_ok());
        assert!(
            shipped
                .require_hook_failure("claude-code", Some("2.1.358 (Claude Code)"))
                .is_ok()
        );
        let other = shipped
            .require_hook_failure("claude-code", Some("2.1.345"))
            .unwrap_err();
        assert_eq!(other.measured.as_deref(), Some("2.1.358"));
        let worktree = order(Mode::Worktree);
        assert_eq!(
            dispatch_asks(
                &worktree,
                &unmeasured,
                Ok(None),
                AskGate::Registered,
                admitted
            )
            .ok(),
            Some(statecraft_home::question::Asks::Nothing)
        );
    }

    fn order(mode: statecraft_run::work_order::Mode) -> statecraft_run::work_order::WorkOrder {
        statecraft_run::work_order::resolve(
            &statecraft_run::work_order::Choices {
                adapter: Some("fixture".into()),
                mode: Some(mode),
                ..statecraft_run::work_order::Choices::default()
            },
            &["fixture".to_string()],
            "host",
        )
        .unwrap()
    }

    fn admitted(_: u64) -> Option<String> {
        None
    }

    /// Spec 089 R-2: an adapter with no classes is refused
    /// `capability-undeclared` naming `tool_classes`.
    #[test]
    fn ask_mode_tool_classes_undeclared_is_refused_capability_undeclared() {
        use statecraft_run::work_order::Mode;
        let refused = dispatch_asks(
            &order(Mode::Ask),
            &declared(false),
            Ok(None),
            AskGate::Registered,
            admitted,
        );
        let v = payload(&refused.unwrap_err());
        assert_eq!(v["reason"], "capability-undeclared", "{v}");
        assert_eq!(v["member"], "mode");
        assert!(
            v["detail"].as_str().unwrap().contains("`tool_classes`"),
            "{v}"
        );
    }

    /// Spec 089 section 4 and spec 080 section 3.6: an adapter that declares
    /// classes is refused by the expiry rule while no hold is measured, and
    /// with a measured hold at least the expiry, `ask` is dispatched with the
    /// adapter's classes.
    #[test]
    fn ask_mode_tool_classes_declared_is_refused_by_expiry_and_dispatched_under_a_measured_hold() {
        use statecraft_home::question::{Asks, refuses_expiry, refuses_expiry_in};
        use statecraft_run::work_order::Mode;
        let ask = order(Mode::Ask);
        let unmeasured = |expiry| refuses_expiry(expiry, None);
        let refused = dispatch_asks(
            &ask,
            &declared(true),
            Ok(None),
            AskGate::Registered,
            unmeasured,
        );
        let v = payload(&refused.unwrap_err());
        assert_eq!(v["reason"], "work-order-refused", "{v}");
        assert_eq!(v["member"], "questionExpirySeconds");
        let table = [("9.9.9", 1800)];
        let measured = |expiry| refuses_expiry_in(&table, expiry, Some("9.9.9 (Claude Code)"));
        let asks = dispatch_asks(
            &ask,
            &declared(true),
            Ok(None),
            AskGate::Registered,
            measured,
        )
        .unwrap_or_else(|r| panic!("{}", r.value));
        assert_eq!(
            asks,
            Asks::changing(&declared(true), "fixture").unwrap(),
            "the adapter's classes decide what is a question"
        );
    }

    /// Spec 080 section 3.6 and section 5 of 2026-12-05: dispatch refuses an
    /// expiry no measured version holds, and admits one some version holds;
    /// the version the launch then probes is compared, and a refusal is the
    /// work order's, naming the version and both numbers under `hookHold`.
    #[test]
    fn hook_hold_dispatch_and_the_probed_version_are_compared_against_an_injected_table() {
        use statecraft_home::question::{compare_hold_in, refuses_every_version_in};
        use statecraft_run::work_order::Mode;
        let ask = order(Mode::Ask);
        let table = [("9.9.9", 1830), ("9.9.8", 60)];
        let at_dispatch = |expiry| refuses_every_version_in(&table, expiry);
        assert!(
            dispatch_asks(
                &ask,
                &declared(true),
                Ok(None),
                AskGate::Registered,
                at_dispatch
            )
            .is_ok()
        );
        let none = |expiry| refuses_every_version_in(&[], expiry);
        let v = payload(
            &dispatch_asks(&ask, &declared(true), Ok(None), AskGate::Registered, none).unwrap_err(),
        );
        assert_eq!(v["member"], "questionExpirySeconds", "{v}");
        assert!(
            v["detail"].as_str().unwrap().contains("for 0 seconds"),
            "{v}"
        );

        let expiry = ask.question_expiry_seconds;
        assert!(
            compare_hold_in(&table, expiry, Some("9.9.9"))
                .refusal
                .is_none()
        );
        let short = compare_hold_in(&table, expiry, Some("9.9.8"));
        let v = payload(&hold_refused(&short));
        assert_eq!(v["reason"], "work-order-refused", "{v}");
        assert_eq!(v["member"], "questionExpirySeconds", "{v}");
        assert_eq!(v["hookHold"]["providerVersion"], "9.9.8", "{v}");
        assert_eq!(v["hookHold"]["measuredHoldSeconds"], 60, "{v}");
        assert_eq!(v["hookHold"]["questionExpirySeconds"], expiry, "{v}");
        let detail = v["detail"].as_str().unwrap();
        assert!(
            detail.contains("9.9.8") && detail.contains("for 60 seconds"),
            "{detail}"
        );
    }

    /// Spec 080 sections 3.2 and 3.3: `worktree` with no ask path asks
    /// nothing; a malformed `project.ask` refuses naming it; declared ask
    /// paths refuse `boundary-unavailable`, since no boundary can hold a path
    /// and lift it for one call; and an attempt that can ask with no gate to
    /// hold its calls is refused.
    #[test]
    fn question_dispatch_refuses_what_cannot_ask_and_admits_what_asks_nothing() {
        use statecraft_home::question::Asks;
        use statecraft_run::work_order::Mode;
        let worktree = order(Mode::Worktree);
        let classes = declared(true);
        let nothing = dispatch_asks(
            &worktree,
            &declared(false),
            Ok(None),
            AskGate::NoEnvironment,
            |_| Some("never asked".into()),
        );
        assert_eq!(nothing.ok(), Some(Asks::Nothing));
        let empty = dispatch_asks(
            &worktree,
            &classes,
            Ok(Some(vec![])),
            AskGate::Registered,
            admitted,
        );
        assert_eq!(
            empty.ok(),
            Some(Asks::Nothing),
            "an empty list declares nothing"
        );

        for ask in [
            Ok(Some(vec!["../Cargo.toml".to_string()])),
            Err("`project.ask` is not a list of paths".to_string()),
        ] {
            let v = payload(
                &dispatch_asks(&worktree, &classes, ask, AskGate::Registered, admitted)
                    .unwrap_err(),
            );
            assert_eq!(v["reason"], ASK_PATHS_MALFORMED, "{v}");
        }

        let paths = Ok(Some(vec!["Cargo.toml".to_string()]));
        let v = payload(
            &dispatch_asks(&worktree, &classes, paths, AskGate::Registered, admitted).unwrap_err(),
        );
        assert_eq!(v["reason"], "boundary-unavailable", "{v}");
        assert!(v["detail"].as_str().unwrap().contains("Cargo.toml"), "{v}");

        let v = payload(
            &dispatch_asks(
                &order(Mode::Ask),
                &classes,
                Ok(None),
                AskGate::NoEnvironment,
                admitted,
            )
            .unwrap_err(),
        );
        assert_eq!(v["reason"], "work-order-refused", "{v}");
        assert_eq!(v["member"], "mode", "{v}");
        assert_eq!(
            v["detail"],
            "the work order's `mode` is refused: the project declares no environment, so no \
             admission gate is registered to hold a call as a question"
        );
        let none = AskGate::of(true, None);
        let v = payload(
            &dispatch_asks(&order(Mode::Ask), &classes, Ok(None), none, admitted).unwrap_err(),
        );
        assert_eq!(v["reason"], "work-order-refused", "{v}");
        assert_eq!(v["member"], "mode", "{v}");
        assert_eq!(AskGate::of(false, None), AskGate::NoEnvironment);
        assert_eq!(AskGate::of(true, Some("d")), AskGate::Registered);
    }

    /// Spec 080 section 3.3: `project.ask` is read as written, and anything
    /// that is not a list of strings is named.
    #[test]
    fn question_ask_entries_are_read_from_the_declaration_and_malformed_ones_named() {
        assert_eq!(ask_entries(None), Ok(None));
        assert_eq!(ask_entries(Some(br#"{"project":{}}"#)), Ok(None));
        assert_eq!(
            ask_entries(Some(br#"{"project":{"ask":["Cargo.toml",".github/**"]}}"#)),
            Ok(Some(vec!["Cargo.toml".into(), ".github/**".into()]))
        );
        let named = ask_entries(Some(br#"{"project":{"ask":["a",7]}}"#)).unwrap_err();
        assert!(named.contains("`project.ask[1]`"), "{named}");
        assert!(ask_entries(Some(br#"{"project":{"ask":"Cargo.toml"}}"#)).is_err());
        assert!(ask_entries(Some(b"not json")).is_err());
    }

    /// A clock an attempt's poll reads, moved by the test.
    struct Stepped(std::cell::Cell<i64>);

    impl Clock for Stepped {
        fn now_unix(&self) -> i64 {
            self.0.get()
        }
    }

    const NOW: i64 = 1_793_000_000;
    const RUN: &str = "run-1";
    const EXPIRY: u64 = 600;

    /// A live attempt 1 of [`RUN`], an exchange directory that can ask, and
    /// one held call published in it as the gate publishes one.
    struct Asking {
        home: tempfile::TempDir,
        target: tempfile::TempDir,
        exchange: tempfile::TempDir,
        workspace: tempfile::TempDir,
        name: String,
        digest: String,
    }

    impl Asking {
        fn new() -> Self {
            let f = Self {
                home: tempfile::tempdir().unwrap(),
                target: tempfile::tempdir().unwrap(),
                exchange: tempfile::tempdir().unwrap(),
                workspace: tempfile::tempdir().unwrap(),
                name: String::new(),
                digest: String::new(),
            };
            Chain::open(f.home.path(), f.target.path())
                .unwrap()
                .0
                .append(
                    "run-1/1/intent",
                    "t0",
                    &statecraft_run::Entry {
                        kind: statecraft_run::Kind::Intent,
                        run_id: RUN.into(),
                        attempt: 1,
                        subject: statecraft_run::session::INTENT_SUBJECT.into(),
                        effect_id: statecraft_run::Identity::Absent,
                        idempotency_key: None,
                        detail: serde_json::json!({ "baseCommit": "abc" }),
                    },
                )
                .unwrap();
            statecraft_home::question::Exchange::create(f.exchange.path()).unwrap();
            let call = serde_json::to_vec(&serde_json::json!({
                "tool_name": "Bash",
                "tool_use_id": "toolu_01",
                "tool_input": { "command": "cargo add serde" },
            }))
            .unwrap();
            let digest = statecraft_environment::digest::digest_bytes(&call);
            let name = format!("{digest}.42.1");
            std::fs::write(
                f.exchange
                    .path()
                    .join(statecraft_home::question::QUESTIONS)
                    .join(format!("{name}{}", statecraft_home::question::CALL_SUFFIX)),
                call,
            )
            .unwrap();
            Self { name, digest, ..f }
        }

        fn desk(&self) -> statecraft_home::question::Desk {
            statecraft_home::question::Desk::new(
                RUN,
                1,
                statecraft_home::question::Asks::changing(&declared(true), "fixture").unwrap(),
                self.workspace.path(),
                self.exchange.path(),
                EXPIRY,
            )
        }

        fn questions(&self) -> Vec<statecraft_run::question::Question> {
            let chain = Chain::open(self.home.path(), self.target.path()).unwrap().0;
            statecraft_run::question::fold(&chain).questions
        }
    }

    /// Spec 080 sections 3.4 and 3.5, I-1: the supervisor's poll records a
    /// held call as a question, takes the operator's queued answer, writes
    /// the answer file only once the answer is recorded, and its last pass
    /// reports what it took.
    #[test]
    fn question_held_call_is_recorded_by_the_poll_and_answered_after_its_record() {
        use statecraft_adapter::supervisor::Control;
        use statecraft_run::question::{Answer, Decision, State};
        let f = Asking::new();
        let clock = Stepped(std::cell::Cell::new(NOW));
        let mut chain = Chain::open(f.home.path(), f.target.path()).unwrap().0;
        let mut poller = HaltPoller::new(
            &mut chain,
            &clock,
            f.home.path(),
            f.target.path(),
            f.exchange.path(),
            RUN,
            1,
            Some(f.desk()),
        );
        assert_eq!(poller.poll(), Control::Continue);
        let questions = f.questions();
        assert_eq!(questions.len(), 1, "{questions:?}");
        assert_eq!(questions[0].state, State::Open);
        assert_eq!(questions[0].call.tool_use_id, "toolu_01");
        let answer_file = f
            .exchange
            .path()
            .join(statecraft_home::question::ANSWERS)
            .join(format!(
                "{}{}",
                f.name,
                statecraft_home::question::ANSWER_SUFFIX
            ));
        assert!(
            !answer_file.exists(),
            "nothing is answered before an operator"
        );

        let answer = Answer {
            run_id: RUN.into(),
            question_id: questions[0].id.clone(),
            decision: Decision::Allow,
            operator: "ada".into(),
            reason: "the dependency is approved".into(),
            note: None,
            origin: Some(statecraft_run::input::Origin::Cli),
            at: "t2".into(),
            answerer: None,
        };
        statecraft_run::question::queue(f.home.path(), f.target.path(), &answer).unwrap();
        clock.0.set(NOW + 5);
        poller.last = None;
        assert_eq!(poller.poll(), Control::Continue);
        let questions = f.questions();
        assert_eq!(questions[0].state, State::Allowed);
        let written = std::fs::read_to_string(&answer_file).unwrap();
        assert!(
            written.starts_with(&format!("allow {} toolu_01", f.digest)),
            "{written}"
        );
        let polled = poller.finish();
        assert_eq!(polled.answers.len(), 1);
        assert!(polled.answers[0].taken.recorded);
        assert!(polled.question_expired.is_none());
    }

    /// Spec 080 section 3.6, R-5: a question nobody answers is recorded
    /// expired at its expiry and the poll stops the attempt under
    /// `question-expired`; nothing answers it.
    #[test]
    fn question_unanswered_at_its_expiry_stops_the_attempt_under_question_expired() {
        use statecraft_adapter::supervisor::Control;
        use statecraft_run::question::{EXPIRED_GUARD, State};
        let f = Asking::new();
        let clock = Stepped(std::cell::Cell::new(NOW));
        let mut chain = Chain::open(f.home.path(), f.target.path()).unwrap().0;
        let mut poller = HaltPoller::new(
            &mut chain,
            &clock,
            f.home.path(),
            f.target.path(),
            f.exchange.path(),
            RUN,
            1,
            Some(f.desk()),
        );
        assert_eq!(poller.poll(), Control::Continue);
        clock.0.set(NOW + i64::try_from(EXPIRY).unwrap() - 1);
        poller.last = None;
        assert_eq!(poller.poll(), Control::Continue, "not yet expired");
        clock.0.set(NOW + i64::try_from(EXPIRY).unwrap());
        poller.last = None;
        let Control::Stop(why) = poller.poll() else {
            panic!("the expired question did not stop the attempt");
        };
        assert!(why.starts_with(EXPIRED_GUARD), "{why}");
        let polled = poller.finish();
        let (id, _) = polled.question_expired.clone().unwrap();
        let evidence = polled.question_evidence();
        assert_eq!(evidence["expired"]["guard"], EXPIRED_GUARD);
        assert_eq!(evidence["expired"]["question"], id.as_str());
        let questions = f.questions();
        assert_eq!(questions[0].state, State::Expired);
        assert!(questions[0].answer.is_none());
        assert!(
            std::fs::read_dir(f.exchange.path().join(statecraft_home::question::ANSWERS))
                .unwrap()
                .next()
                .is_none(),
            "no answer file is written for an expired question"
        );
    }

    /// Spec 080 section 3.7: an attempt that asks nothing has no desk, and
    /// its deadline is not moved.
    #[test]
    fn question_desk_absent_moves_no_deadline() {
        let f = Asking::new();
        let clock = Stepped(std::cell::Cell::new(NOW));
        let mut chain = Chain::open(f.home.path(), f.target.path()).unwrap().0;
        let poller = HaltPoller::new(
            &mut chain,
            &clock,
            f.home.path(),
            f.target.path(),
            f.exchange.path(),
            RUN,
            1,
            None,
        );
        assert_eq!(poller.waiting(), std::time::Duration::ZERO);
        assert!(!poller.questions_have_work());
    }
}
