//! The `work`, `run` and `accept` bindings.
//!
//! Added by spec 006's additive `extends` edge on this crate. Same rule as
//! [`crate::bind`]: arguments in, **one** library operation, a value out, an exit
//! code. Spec 006 section 3.11 sharpens it for this slice: where a verb needed
//! something the owning library did not expose, the entry point was added
//! **there** (`statecraft_run::session`, `statecraft_run::work::Eligibility`,
//! `statecraft_acceptance::suite`) and these functions call it.
//!
//! Nothing here derives an answer an owning crate could have returned. The view
//! types are the exception the crate already has a reason for: spec 006 section
//! 3.4 makes this crate's JSON the contract, so the wire shape is 006's and an
//! owning crate's internal type is not it.

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use serde::Serialize;
use statecraft_acceptance::judged::NoAcceptance;
use statecraft_acceptance::outcome::{
    Acceptance, RecordedPosture, ReviewableOutcome, render_posture,
};
use statecraft_run::attempt::{Outcome, Run};
use statecraft_run::candidate::State;
use statecraft_run::report::ReportError;
use statecraft_run::session::{Concluded, SessionError};
use statecraft_run::work::{Eligibility, WorkList};

/// A ready set, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkListView {
    /// Eligible units.
    pub eligible: Vec<WorkRowView>,
    /// Ready specs the policy excluded, each with its reason.
    pub excluded: Vec<ExcludedView>,
    /// Whether the lifecycle policy was declared by the target or defaulted.
    pub policy_declared: bool,
    /// A disagreement between the target's declaration and what this product
    /// holds. The declaration still won.
    pub policy_disagreement: Option<String>,
    /// The spec-spine version whose reports this was computed from.
    pub spec_spine_version: String,
    /// Spec 131 section 3.6: drafts with a return in force that are in
    /// neither list above because they are not ready, so a return is never
    /// invisible. Absent when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub returned: Vec<ReturnedRowView>,
}

/// A draft with a return in force that `registry plan` did not offer as
/// ready (spec 131 section 3.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnedRowView {
    /// The spec id.
    pub id: String,
    /// Its status.
    pub status: String,
    /// The return in force.
    #[serde(rename = "return")]
    pub returned: statecraft_run::spec_return::View,
}

/// One eligible unit, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkRowView {
    /// The spec id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its status.
    pub status: String,
    /// **Which report field this row came from.**
    ///
    /// Spec 006 section 3.8 rule 1: a reader must never have to guess whether
    /// `ready` and `status` came from one answer. They did not, so every row
    /// says where each half came from.
    pub from_field: String,
    /// The status field's own source, which is the other report.
    pub status_from_field: String,
    /// Present when only an operator override made this eligible.
    pub admitted_by_override: Option<String>,
    /// Spec 131 section 3.6: the return in force, when the spec has one.
    #[serde(rename = "return", skip_serializing_if = "Option::is_none")]
    pub returned: Option<statecraft_run::spec_return::View>,
}

/// One excluded spec, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedView {
    /// The spec id.
    pub id: String,
    /// Its status, or `unknown` when the lifecycle report does not carry it.
    pub status: String,
    /// Why it was excluded.
    pub reason: String,
    /// Spec 131 section 3.6: the return in force, when the spec has one.
    #[serde(rename = "return", skip_serializing_if = "Option::is_none")]
    pub returned: Option<statecraft_run::spec_return::View>,
}

impl WorkListView {
    fn of(list: &WorkList) -> Self {
        Self {
            eligible: list
                .eligible
                .iter()
                .map(|i| WorkRowView {
                    id: i.id.clone(),
                    title: i.title.clone(),
                    status: i.status.clone(),
                    from_field: i.from_field.clone(),
                    status_from_field: i.status_from.clone(),
                    admitted_by_override: i
                        .admitted_by_override
                        .as_ref()
                        .map(|o| format!("{}: {}", o.operator, o.reason)),
                    returned: None,
                })
                .collect(),
            excluded: list
                .excluded
                .iter()
                .map(|e| ExcludedView {
                    id: e.id.clone(),
                    status: e.status.clone(),
                    reason: e.reason.clone(),
                    returned: None,
                })
                .collect(),
            policy_declared: !list.policy_was_defaulted(),
            policy_disagreement: list.policy_disagreement.clone(),
            spec_spine_version: list.spec_spine_version.clone(),
            returned: Vec::new(),
        }
    }
}

/// `work list <path>`
///
/// Spec 006 section 3.10: an empty ready set is **0**. It is an answer to a
/// question that was asked and answered, not a finding.
pub fn work_list_answer(list: WorkList) -> Answer<WorkListView> {
    work_list_answer_with(
        list,
        &crate::spec_return::Shown {
            in_force: std::collections::BTreeMap::new(),
        },
    )
}

/// [`work_list_answer`], with the returns in force (spec 131 section 3.6):
/// each draft that has one carries a `return` member, and a draft that is
/// not ready is listed under `returned`.
pub fn work_list_answer_with(
    list: WorkList,
    shown: &crate::spec_return::Shown,
) -> Answer<WorkListView> {
    let mut view = WorkListView::of(&list);
    for row in &mut view.eligible {
        row.returned = shown.view(&row.id).cloned();
    }
    for row in &mut view.excluded {
        row.returned = shown.view(&row.id).cloned();
    }
    for (id, held) in &shown.in_force {
        let listed =
            view.eligible.iter().any(|r| &r.id == id) || view.excluded.iter().any(|r| &r.id == id);
        if !listed {
            view.returned.push(ReturnedRowView {
                id: id.clone(),
                // The status HEAD's spec.md reads: a return stays in force
                // for a spec that is neither a draft nor approved.
                status: held.status.clone(),
                returned: held.view.clone(),
            });
        }
    }
    let mut summary = String::new();
    if view.eligible.is_empty() && view.excluded.is_empty() {
        summary.push_str("no ready specs\n");
    }
    for row in &view.eligible {
        summary.push_str(&format!(
            "eligible {:<34} {:<10} [{}] [{}]\n",
            row.id, row.status, row.from_field, row.status_from_field
        ));
        if let Some(o) = &row.admitted_by_override {
            summary.push_str(&format!("  admitted by override: {o}\n"));
        }
    }
    for row in &view.excluded {
        summary.push_str(&format!(
            "excluded {:<34} {:<10} {}\n",
            row.id, row.status, row.reason
        ));
        if let Some(r) = &row.returned {
            summary.push_str(&format!("  {}\n", r.describe()));
        }
    }
    for row in &view.eligible {
        if let Some(r) = &row.returned {
            summary.push_str(&format!("  {}: {}\n", row.id, r.describe()));
        }
    }
    for row in &view.returned {
        summary.push_str(&format!(
            "returned {:<34} {:<10} {}\n",
            row.id,
            row.status,
            row.returned.describe()
        ));
    }
    if let Some(d) = &view.policy_disagreement {
        summary.push_str(&format!("policy disagreement: {d}\n"));
    }
    summary.push_str(&format!(
        "policy {} | spec-spine {}\n",
        if view.policy_declared {
            "declared by the target"
        } else {
            "defaulted"
        },
        view.spec_spine_version
    ));
    Answer::new(view, Exit::Ok, summary)
}

/// `work show <path> <id>`
///
/// Spec 006 section 3.10: a spec excluded by spec 003 section 3.1.1 is **1**. The
/// reason is the answer, and it is not a failure.
pub fn work_show_answer(eligibility: Eligibility) -> Answer<Eligibility> {
    let exit = if eligibility.schedulable() {
        Exit::Ok
    } else {
        Exit::Finding
    };
    let summary = format!("{}\n", eligibility.describe());
    Answer::new(eligibility, exit, summary)
}

/// `work show`'s answer: the eligibility, and the return in force for the
/// spec when it has one (spec 131 section 3.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkShowView {
    /// The eligibility, as before.
    #[serde(flatten)]
    pub eligibility: Eligibility,
    /// The return in force, in full.
    #[serde(rename = "return", skip_serializing_if = "Option::is_none")]
    pub returned: Option<ReturnShowView>,
}

/// A return in force in full, with the digest of HEAD's spec.md, which is
/// the value a reader passes as `--expect-digest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnShowView {
    /// The summary every list carries.
    #[serde(flatten)]
    pub view: statecraft_run::spec_return::View,
    /// The file-bytes-sha256 digest of HEAD's spec.md.
    pub head_digest: String,
    /// The entry as the record holds it.
    pub record: statecraft_run::spec_return::Entry,
}

/// [`work_show_answer`], with the return in force for `id`.
pub fn work_show_answer_with(
    eligibility: Eligibility,
    id: &str,
    shown: &crate::spec_return::Shown,
) -> Answer<WorkShowView> {
    let returned = shown.in_force.get(id).map(|held| ReturnShowView {
        view: held.view.clone(),
        head_digest: held.head_digest.clone(),
        record: held.entry.clone(),
    });
    let base = work_show_answer(eligibility.clone());
    let mut summary = base.summary;
    if let Some(r) = &returned {
        summary.push_str(&format!(
            "{}\n  digest of HEAD's spec.md: {}\n  returned by {} at {}: {}\n",
            r.view.describe(),
            r.head_digest,
            r.record.operator,
            r.record.commit,
            r.record.reason
        ));
        for f in &r.record.findings {
            summary.push_str(&format!(
                "  {} {:<6} {}: {}\n",
                f.id, f.severity, f.anchor, f.summary
            ));
        }
    }
    Answer::new(
        WorkShowView {
            eligibility,
            returned,
        },
        base.exit,
        summary,
    )
}

/// A report gap, mapped.
///
/// Spec 006 section 3.10 and spec 003 section 3.8: a report lacking a field a
/// verb needs is **2**, naming the field and the spec-spine version. Never a
/// locally derived substitute, and nothing was done.
pub fn report_error_answer(e: &ReportError) -> Answer<String> {
    let exit = match e {
        // A missing field is a precondition that stopped the operation.
        ReportError::MissingField { .. } => Exit::Refused,
        // A corpus that does not compile is the target's state, reported as
        // itself: the operation ran and found it.
        ReportError::CorpusDoesNotCompile { .. } => Exit::Finding,
        // Spec 003 section 5, 2026-09-23: a stale ledger is the freshness
        // precondition of section 3.1.2 rule 3 unmet, and a producer that
        // refuses the target (a pin it does not satisfy) answered nothing.
        // Both are refusals: nothing was read, and nothing was done.
        ReportError::LedgerStale { .. } | ReportError::ProducerRefused { .. } => Exit::Refused,
        // spec-spine absent is a precondition, and nothing was done: spec 001
        // section 3.2 makes it the only thing that may answer a specification
        // question here, so without it there is no answer to have. An operator
        // can install it, which is what distinguishes 2 from 4.
        ReportError::NotRunnable { .. } => Exit::Refused,
        // A report this build cannot read is nobody's request.
        ReportError::Unreadable { .. } => Exit::Failed,
        // Spec 003 section 3.1.2: the producer did not answer consistently
        // from one state, which is a precondition, and nothing was done.
        ReportError::Disagreement { .. } | ReportError::Moved { .. } => Exit::Refused,
    };
    // Spec 007 section 3.2: the producer's own class, passed through. A stale
    // ledger is `stale`, a report that does not have the shape read is
    // `schema`; every other refusal is `refused`.
    let kind = match e {
        ReportError::LedgerStale { .. } => ErrorKind::Stale,
        ReportError::MissingField { .. } | ReportError::Unreadable { .. } => ErrorKind::Schema,
        _ => ErrorKind::Refused,
    };
    Answer::new(e.to_string(), exit, e.to_string()).with_kind(kind)
}

/// A concluded attempt, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcludedView {
    /// The posture folded from this attempt's durable outcome record.
    pub posture: RecordedPosture,
    /// The run.
    pub run_id: String,
    /// The attempt number.
    pub attempt: u32,
    /// The outcome the supervisor decided.
    pub outcome: String,
    /// What the adapter classified its own termination as, kept as a claim.
    pub adapter_claimed: String,
    /// How many refusals the supervisor counted.
    pub refusals: u32,
    /// Whether the base revision moved while the attempt ran.
    pub base_moved: bool,
    /// The workspace retained for the next attempt.
    pub workspace_retained: String,
    /// What the build of the candidate came to, as the outcome records it
    /// (spec 214 section 3.5). Absent where the outcome has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<statecraft_run::candidate::Record>,
    /// The attempt's startup evidence (spec 006 section 3.11.3).
    pub startup: statecraft_home::launch::RunStartup,
    /// The contract the attempt was bound to (spec 003 section 3.1.3), as its
    /// intent records it. Set by `run`; absent where nothing bound one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<statecraft_run::contract::Binding>,
}

impl ConcludedView {
    fn of(
        c: &Concluded,
        posture: RecordedPosture,
        startup: statecraft_home::launch::RunStartup,
    ) -> Self {
        Self {
            posture,
            run_id: c.run_id.clone(),
            attempt: c.attempt,
            outcome: c.outcome.word().to_string(),
            adapter_claimed: c.adapter_claimed.word().to_string(),
            refusals: c.refusals,
            base_moved: c.base_moved,
            workspace_retained: c.workspace_retained.clone(),
            candidate: c.candidate.clone(),
            startup,
            contract: None,
        }
    }
}

/// `run <path> <id>`
///
/// Spec 006 section 3.10, stated twice there and once more here: **0 means the
/// attempt reached its own end, and carries no acceptance claim whatever.** A
/// caller that wants an acceptance runs `accept` and reads its code.
pub fn run_answer(concluded: Concluded) -> Answer<ConcludedView> {
    run_answer_with_posture(
        concluded,
        statecraft_acceptance::absence::Recorded::Absent(
            statecraft_acceptance::absence::Absence::NotRecorded,
        ),
        statecraft_home::launch::RunStartup::unmanaged(),
    )
}

/// Render a concluded attempt beside the posture read from its durable record.
pub fn run_answer_with_posture(
    concluded: Concluded,
    posture: RecordedPosture,
    startup: statecraft_home::launch::RunStartup,
) -> Answer<ConcludedView> {
    let exit = match concluded.outcome {
        // Spec 006 section 3.11.3: a launch whose record was not stored is a
        // failure nobody asked for, whatever the attempt's outcome.
        _ if startup.not_stored() => Exit::Failed,
        Outcome::Completed => Exit::Ok,
        // The operation ran and reports an outcome that is not clean. Nothing
        // about the product failed.
        Outcome::Failed | Outcome::Refused | Outcome::Interrupted | Outcome::Cancelled => {
            Exit::Finding
        }
    };
    let mut summary = format!(
        "run {} attempt {}: {}\n",
        concluded.run_id,
        concluded.attempt,
        concluded.outcome.word()
    );
    if concluded.adapter_claimed != concluded.outcome {
        summary.push_str(&format!(
            "  the adapter claimed {} and the supervisor decided {}\n",
            concluded.adapter_claimed.word(),
            concluded.outcome.word()
        ));
    }
    if concluded.refusals > 0 {
        summary.push_str(&format!("  refusals counted: {}\n", concluded.refusals));
    }
    if concluded.base_moved {
        summary.push_str("  the base revision moved during the attempt\n");
    }
    // Only a completed attempt has a candidate built (spec 084 section 3.1), so
    // what a provider finished otherwise lies in the workspace alone, and a new
    // attempt may prepare that afresh (spec 093 section 3.2).
    if concluded.outcome != Outcome::Completed && concluded.adapter_claimed == Outcome::Completed {
        summary.push_str(&format!(
            "  the work was not taken over; its files are in {}\n  \
             copy that folder before running this again: a new attempt may replace it\n",
            concluded.workspace_retained
        ));
    }
    // Spec 214 section 3.5: completed, and no candidate to accept.
    if let Some(built) = &concluded.candidate
        && built.state != State::Committed
    {
        summary.push_str(&format!("  there is no candidate: {}", built.state.word()));
        if let Some(detail) = &built.detail {
            summary.push_str(&format!(": {detail}"));
        }
        summary.push('\n');
        if built.state != State::Empty {
            summary.push_str(&format!(
                "  the files are in {}\n  copy that folder before running this again\n",
                concluded.workspace_retained
            ));
        }
    }
    if concluded.outcome == Outcome::Completed {
        summary.push_str("  completed says nothing about acceptance; run `accept` for that\n");
    }
    summary.push_str(&render_posture(&posture));
    summary.push_str(&startup.describe());
    Answer::new(
        ConcludedView::of(&concluded, posture, startup),
        exit,
        summary,
    )
}

/// A session that could not begin or conclude, mapped.
pub fn session_error_answer(e: &SessionError) -> Answer<String> {
    let exit = match e {
        // A live attempt is a precondition, named (spec 003 section 3.7).
        SessionError::LiveAttempt { .. } => Exit::Refused,
        // An unresolvable base or an occupied path is also a precondition.
        SessionError::Workspace(_) | SessionError::Boundary(_) => Exit::Refused,
        // A record that could not be written is nobody's request.
        SessionError::Record(_) | SessionError::Supervision(_) => Exit::Failed,
        // Spec 050 section 3.3: halted, or a halt record that does not read.
        SessionError::Halted(_) => Exit::Refused,
        // Spec 093 section 3.5: refused before any session, naming both bases.
        SessionError::BaseDiffers { .. } => Exit::Refused,
        // Spec 214 section 3.1: finished work is kept until a person says.
        SessionError::WorkNotTakenOver { .. } => Exit::Refused,
        // Spec 154 section 3.3: no Execution block, so no attempt.
        SessionError::NoBlock { .. } => Exit::Refused,
    };
    Answer::new(e.to_string(), exit, e.to_string())
}

/// A run refused because an attempt is live, with what that attempt's launch
/// records establish (spec 002 section 3.32 rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAttemptView {
    /// The refusal, as spec 003 section 3.7 words it.
    pub refusal: String,
    /// The live run.
    pub run_id: String,
    /// Its live attempt.
    pub attempt: u32,
    /// The launch state its records establish, where it has any.
    pub launch_state: Option<String>,
    /// The attempt's latest reconciliation under spec 003 section 3.6.1, where
    /// it has one: an `unknown` that keeps it live (rule 4).
    pub reconciliation: Option<statecraft_run::reconcile::Reconciliation>,
    /// Why, in order.
    pub reasons: Vec<String>,
    /// Every change to the record found while this attempt's process ran
    /// (spec 003 section 3.5.1 rule 2).
    pub audit: Vec<statecraft_run::tamper::AuditFinding>,
    /// What to do next.
    pub next: String,
}

/// `run` refused because an attempt is live. Exit 2, as for any live attempt;
/// the answer adds what the attempt's launch records establish and infers no
/// outcome. Where the attempt carries an `unknown` reconciliation, the answer
/// names it (spec 003 section 3.6.1 rule 4).
pub fn live_attempt_answer(
    e: &SessionError,
    root: &str,
    startup: Option<statecraft_home::launch::AttemptStartup>,
    reconciliation: Option<statecraft_run::reconcile::Reconciliation>,
    audit: Vec<statecraft_run::tamper::AuditFinding>,
) -> Answer<LiveAttemptView> {
    let (run_id, attempt) = match e {
        SessionError::LiveAttempt { run_id, attempt } => (run_id.clone(), *attempt),
        _ => (String::new(), 0),
    };
    let inspect = format!("startup show {root} {run_id} --attempt {attempt}");
    let reconcile = format!(
        "run reconcile {root} {run_id} {attempt} <confirmed|absent|unknown> <launch-state> \
         <operator> <reason...>"
    );
    let next = match startup.as_ref().and_then(|s| s.next.clone()) {
        Some(next) => format!("read `{inspect}`; {next}; then `{reconcile}`"),
        None => format!(
            "read `{inspect}`; the attempt stays live until it is reconciled (spec 003 section \
             3.6.1): `{reconcile}`"
        ),
    };
    let view = LiveAttemptView {
        refusal: e.to_string(),
        run_id,
        attempt,
        launch_state: startup.as_ref().map(|s| s.verdict.word().to_string()),
        reconciliation,
        reasons: startup.map(|s| s.reasons).unwrap_or_default(),
        audit,
        next,
    };
    let mut summary = format!("{}\n", view.refusal);
    if let Some(state) = &view.launch_state {
        summary.push_str(&format!("  launch state: {state}\n"));
    }
    if let Some(r) = &view.reconciliation {
        summary.push_str(&format!(
            "  reconciliation: {}; the attempt stays live until a later reconciliation says \
             `confirmed` or `absent`\n",
            r.describe()
        ));
    }
    for reason in &view.reasons {
        summary.push_str(&format!("  - {reason}\n"));
    }
    for finding in &view.audit {
        summary.push_str(&format!("  audit: {}\n", finding.describe()));
    }
    summary.push_str(&format!("  next: {}\n", view.next));
    Answer::new(view, Exit::Refused, summary)
}

/// What `run` answers when the record changed while the attempt's process
/// ran (spec 003 section 3.5.1 rules 2 and 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordChangedView {
    /// The finding, as the audit file holds it.
    pub finding: statecraft_run::tamper::AuditFinding,
    /// Whether the finding is durable in the audit file.
    pub recorded: bool,
    /// Why it is not, where it is not.
    pub audit_error: Option<String>,
    /// The attempt stays live: nothing more is appended to a record in doubt.
    pub attempt_live: bool,
    /// What to do next.
    pub next: String,
}

/// The record changed while the process ran. A finding (exit 1) when the
/// audit file holds it; a failure (exit 4) when it could not be made durable,
/// with the finding printed so it is never dropped (rule 3). The attempt
/// stays live either way.
pub fn record_changed_answer(
    root: &str,
    finding: statecraft_run::tamper::AuditFinding,
    recorded: Result<(), String>,
) -> Answer<RecordChangedView> {
    let next = format!(
        "the record was changed by something this product did not run; if it still verifies, \
         `run reconcile {root} {} {} ...` decides the attempt, and if it does not, restore it \
         from outside this product",
        finding.run_id, finding.attempt
    );
    let mut summary = format!("{}\n", finding.describe());
    for c in &finding.changes {
        let state = |s: &Option<statecraft_run::tamper::FileState>| {
            s.as_ref().map_or("absent".to_string(), |s| {
                format!("{} bytes, sha256 {}", s.length, s.sha256)
            })
        };
        summary.push_str(&format!(
            "  {}: before {}; after {}\n",
            c.path,
            state(&c.before),
            state(&c.after)
        ));
    }
    let (exit, audit_error) = match recorded {
        Ok(()) => (Exit::Finding, None),
        Err(e) => {
            summary.push_str(&format!("  the audit file could not be written: {e}\n"));
            (Exit::Failed, Some(e))
        }
    };
    summary.push_str(&format!("  the attempt stays live\n  next: {next}\n"));
    Answer::new(
        RecordChangedView {
            finding,
            recorded: audit_error.is_none(),
            audit_error,
            attempt_live: true,
            next,
        },
        exit,
        summary,
    )
}

/// One attempt's section 3.5.1 evidence, as `run show` renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptTamperView {
    /// The attempt.
    pub attempt: u32,
    /// `checked`, or `not-recorded` for an accounting record that predates
    /// section 3.5.1 (rule 4), which is never a clean result.
    pub recorded: String,
    /// The first kind's answer, where the record carries one.
    pub write_request: Option<statecraft_run::tamper::Answer>,
    /// The second kind's answer, where the record carries one.
    pub record_change: Option<statecraft_run::tamper::Answer>,
    /// The first kind's findings.
    pub findings: Vec<statecraft_run::tamper::WriteRequest>,
    /// The second kind's findings, from the audit file.
    pub audit: Vec<statecraft_run::tamper::AuditFinding>,
}

impl AttemptTamperView {
    /// One view per attempt of `run_id`: from its accounting record where it
    /// has one, and from the audit file, which names attempts whose record
    /// was left without one.
    pub fn of_run(
        entries: &[statecraft_run::record::Entry],
        run_id: &str,
        audit: &[statecraft_run::tamper::AuditFinding],
    ) -> Result<Vec<Self>, String> {
        use statecraft_run::tamper::{Answer, Checked, checked};
        let mut out: Vec<Self> = Vec::new();
        for e in entries {
            // Spec 048: a lease or an operation refusal is not an attempt's
            // accounting and carries no tamper answers.
            if e.run_id != run_id
                || e.kind != statecraft_run::record::Kind::Accounting
                || statecraft_run::operation::is_operation_record(e)
            {
                continue;
            }
            let view = match checked(&e.detail)? {
                Checked::NotRecorded => Self {
                    attempt: e.attempt,
                    recorded: "not-recorded".into(),
                    write_request: None,
                    record_change: None,
                    findings: Vec::new(),
                    audit: Vec::new(),
                },
                Checked::Checked { findings, answers } => Self {
                    attempt: e.attempt,
                    recorded: "checked".into(),
                    write_request: answers.map(|a| a.write_request),
                    record_change: answers.map(|a| a.record_change),
                    findings,
                    audit: Vec::new(),
                },
            };
            out.push(view);
        }
        for f in audit.iter().filter(|f| f.run_id == run_id) {
            match out.iter_mut().find(|v| v.attempt == f.attempt) {
                // A recorded answer is kept as recorded; one that disagrees
                // with the audit file stays visible beside its finding.
                Some(v) => {
                    v.record_change.get_or_insert(Answer::Observed);
                    v.audit.push(f.clone());
                }
                None => out.push(Self {
                    attempt: f.attempt,
                    recorded: "checked".into(),
                    write_request: None,
                    record_change: Some(Answer::Observed),
                    findings: Vec::new(),
                    audit: vec![f.clone()],
                }),
            }
        }
        out.sort_by_key(|v| v.attempt);
        Ok(out)
    }

    /// The lines `run show` prints.
    pub fn describe(&self) -> String {
        if self.recorded == "not-recorded" {
            return format!(
                "attempt {} tamper evidence: no structured finding recorded\n",
                self.attempt
            );
        }
        let word =
            |a: Option<statecraft_run::tamper::Answer>| a.map_or("not recorded", |a| a.word());
        let mut out = format!(
            "attempt {} tamper evidence: write requests {}; record changes {}\n",
            self.attempt,
            word(self.write_request),
            word(self.record_change)
        );
        for f in &self.findings {
            let classification = serde_json::to_value(f.classification)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            out.push_str(&format!(
                "  {} {} ({}) -> {}, {classification}\n",
                f.tool, f.tool_use_id, f.target, f.resolved
            ));
        }
        for f in &self.audit {
            out.push_str(&format!("  audit: {}\n", f.describe()));
        }
        out
    }
}

/// Every run for a target, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunListView {
    /// One row per run.
    pub runs: Vec<RunRowView>,
    /// The repository's halt state (spec 050), folded from the same record.
    pub halt: HaltStateView,
}

/// The halt state as `run list` renders it (spec 050 sections 3.1 and 3.4):
/// each halted scope with who halted it and why, or the reason the record
/// could not be read, in which case nothing is claimed about any scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HaltStateView {
    /// Each scope currently halted.
    pub halted: Vec<statecraft_run::halt::Halted>,
    /// `halt-state-unreadable` detail, where the fold failed closed.
    pub unreadable: Option<String>,
    /// The halt head (spec 126 section 3.3): the record hash of the latest
    /// halt or resume entry, or `null` when the record holds neither.
    pub head: Option<String>,
    /// Every queued request an applier refused stale, oldest first (spec 126
    /// section 3.4).
    pub stale_requests: Vec<statecraft_run::halt::StaleRequest>,
}

/// One run's attempts, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRowView {
    /// The run id.
    pub id: String,
    /// One entry per attempt, oldest first.
    pub attempts: Vec<AttemptRowView>,
}

/// One attempt, as the JSON contract carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptRowView {
    /// Its number within the run.
    pub number: u32,
    /// The base it resolved at its start.
    pub base_commit: String,
    /// Its outcome, or `null` while it is live.
    pub outcome: Option<String>,
    /// How its intent says the spec was admitted (spec 003 section 3.1.4 rule
    /// 5), or `null` for an intent that predates that section: not recorded.
    pub admission: Option<statecraft_run::work::Admission>,
    /// Its latest reconciliation under spec 003 section 3.6.1, or `null`. A
    /// conclusive one is why an `interrupted` outcome reads as it does (rule
    /// 4); an `unknown` one leaves the attempt live.
    pub reconciliation: Option<statecraft_run::reconcile::Reconciliation>,
    /// Its witness posture (spec 013 section 3.7); `not-recorded` for an
    /// attempt whose outcome predates that section or that has none yet.
    pub witness_posture: String,
    /// `stop-requested` while a halt has asked this attempt to stop,
    /// `stop-confirmed` once its `cancelled` outcome is durable (spec 050
    /// section 3.4), or `null` when no halt named it.
    pub stop: Option<String>,
    /// When its first intent was recorded, as recorded (spec 125 section
    /// 3.4).
    pub started_at: Option<String>,
    /// When the record that gave it its outcome was, or `null` while it has
    /// none.
    pub ended_at: Option<String>,
    /// Which record that was, `outcome` or `reconciliation`.
    pub ended_by: Option<statecraft_run::attempt::EndedBy>,
}

/// `run supervision <path>` (spec 125 section 3.6): for each live attempt,
/// whether a process holds the lock its supervisor takes. Writes nothing and
/// changes no word of the record.
pub fn run_supervision_answer(
    home: &std::path::Path,
    root: &std::path::Path,
    chain: &statecraft_run::record::Chain,
) -> Answer<serde_json::Value> {
    use statecraft_run::lock::Supervisor;
    let places = statecraft_home::launch::Places::of(home, root);
    let mut rows = Vec::new();
    let mut summary = String::new();
    let mut exit = Exit::Ok;
    for run in statecraft_run::session::runs(chain) {
        for a in run.attempts.iter().filter(|a| a.live()) {
            let supervisor = statecraft_run::lock::supervisor(chain.path(), &run.id, a.number);
            if supervisor != Supervisor::Running {
                exit = Exit::Finding;
            }
            let detail = match &supervisor {
                Supervisor::Unreadable(why) => Some(why.clone()),
                _ => None,
            };
            let fact = statecraft_home::launch::AttemptFact {
                number: a.number,
                outcome: None,
            };
            let launched =
                statecraft_home::launch::inspect(&places, &run.id, Some(a.number), &[fact])
                    .ok()
                    .and_then(|shown| shown.launched);
            let provider = launched.map(|l| {
                serde_json::json!({
                    "pid": l.pid,
                    "exists": statecraft_run::reconcile::process_exists(l.pid),
                })
            });
            summary.push_str(&format!(
                "{:<20} attempt {:<3} supervisor {}{}\n",
                run.id,
                a.number,
                supervisor.word(),
                detail
                    .as_ref()
                    .map(|d| format!(": {d}"))
                    .unwrap_or_default()
            ));
            rows.push(serde_json::json!({
                "run": run.id,
                "attempt": a.number,
                "supervisor": supervisor.word(),
                "detail": detail,
                "reconciliation": a.reconciliation.as_ref().map(|r| r.verdict),
                "provider": provider,
            }));
        }
    }
    if rows.is_empty() {
        summary.push_str("no live attempt\n");
    }
    Answer::new(serde_json::json!({ "attempts": rows }), exit, summary)
}

/// An attempt's witness posture word, `not-recorded` where none is recorded
/// or the recorded word is not one spec 013 section 3.7 names.
pub fn witness_posture_word(attempt: &statecraft_run::Attempt) -> &'static str {
    statecraft_adapter::witness::WitnessPosture::from_record(
        attempt
            .witness_posture
            .as_deref()
            .map(serde_json::Value::from)
            .as_ref(),
    )
    .word()
}

/// `run list <path>`
///
/// A fold of the record and nothing else (spec 006 section 3.9). An empty
/// register of runs is 0, for the same reason an empty ready set is.
pub fn run_list_answer(
    runs: Vec<Run>,
    halt: Result<statecraft_run::halt::HaltState, statecraft_run::halt::Refusal>,
    stale_requests: Vec<statecraft_run::halt::StaleRequest>,
) -> Answer<RunListView> {
    let (state, unreadable) = match halt {
        Ok(state) => (state, None),
        Err(e) => (Default::default(), Some(e.to_string())),
    };
    let view = RunListView {
        halt: HaltStateView {
            halted: state.halted.clone(),
            head: state.head.clone(),
            unreadable,
            stale_requests,
        },
        runs: runs
            .iter()
            .map(|r| RunRowView {
                id: r.id.clone(),
                attempts: r
                    .attempts
                    .iter()
                    .map(|a| AttemptRowView {
                        number: a.number,
                        base_commit: a.base_commit.clone(),
                        outcome: a.outcome.map(|o| o.word().to_string()),
                        admission: a.admission.clone(),
                        reconciliation: a.reconciliation.clone(),
                        witness_posture: witness_posture_word(a).to_string(),
                        stop: state.stop_of(&r.id, a.number).map(|s| s.word().to_string()),
                        started_at: a.started_at.clone(),
                        ended_at: a.ended.as_ref().map(|(at, _)| at.clone()),
                        ended_by: a.ended.as_ref().map(|(_, by)| *by),
                    })
                    .collect(),
            })
            .collect(),
    };
    let mut summary = String::new();
    if let Some(why) = &view.halt.unreadable {
        summary.push_str(&format!("halt state: {why}\n"));
    } else {
        summary.push_str(&format!(
            "halt head {}\n",
            view.halt.head.as_deref().unwrap_or("none")
        ));
    }
    for r in &view.halt.stale_requests {
        summary.push_str(&format!(
            "stale queued {} by {} at {} ({}): expected halt head {}, was {}\n",
            r.change, r.operator, r.at, r.request, r.expected, r.current
        ));
    }
    for h in &view.halt.halted {
        summary.push_str(&format!(
            "halted {:<14} by {} at {}: {}\n",
            h.scope.word(),
            h.operator,
            h.at,
            h.reason
        ));
    }
    if view.runs.is_empty() {
        summary.push_str("no runs recorded\n");
    }
    for run in &view.runs {
        for a in &run.attempts {
            summary.push_str(&format!(
                "{:<20} attempt {:<3} {:<12} base {} from {} to {}\n",
                run.id,
                a.number,
                a.outcome.clone().unwrap_or_else(|| "live".to_string()),
                a.base_commit,
                a.started_at.as_deref().unwrap_or("not recorded"),
                a.ended_at.as_deref().unwrap_or("now")
            ));
            if let Some(admission) = &a.admission {
                summary.push_str(&format!("{:<20}   {}\n", "", admission.describe()));
            }
            if let Some(r) = &a.reconciliation {
                summary.push_str(&format!("{:<20}   {}\n", "", r.describe()));
            }
            summary.push_str(&format!("{:<20}   witness {}\n", "", a.witness_posture));
            if let Some(stop) = &a.stop {
                summary.push_str(&format!("{:<20}   {stop}\n", ""));
            }
        }
    }
    Answer::new(view, Exit::Ok, summary)
}

/// `run` refused before launch by spec 050 section 3.3: a halted
/// run-admission scope, naming the scope, the operator and the reason, or a
/// halt record that could not be read or verified. A precondition, so 2 with
/// kind `refused`, and nothing was appended, prepared or launched.
pub fn halt_refused_answer(r: &statecraft_run::halt::Refusal) -> Answer<serde_json::Value> {
    use statecraft_run::halt::Refusal;
    let mut value = serde_json::json!({
        "outcome": "refused",
        "reason": r.reason(),
        "detail": r.to_string(),
    });
    if let Refusal::Halted(h) = r {
        value["halt"] = serde_json::to_value(h).unwrap_or_default();
    }
    Answer::new(value, Exit::Refused, format!("refused: {r}\n")).with_kind(ErrorKind::Refused)
}

/// `halt` / `resume` (spec 050), from what the record returned. `earlier`
/// is what was queued before this change and appended first (section 5,
/// 2026-11-01), reported so a leftover request is never applied silently,
/// beside the queued requests refused stale (spec 126 section 3.5).
pub fn halt_change_answer(
    earlier: &statecraft_run::halt::Drained,
    result: Result<statecraft_run::halt::Applied, statecraft_run::halt::HaltError>,
) -> Answer<serde_json::Value> {
    use statecraft_run::halt::HaltError;
    let mut answer = match result {
        Ok(applied) => applied_answer(applied),
        // Spec 126 section 3.3: the expectation is not the halt head.
        Err(HaltError::Stale { expected, state }) => {
            let detail = format!(
                "expected the halt head {expected}; it is {}",
                state.head_word()
            );
            Answer::new(
                serde_json::json!({
                    "outcome": "refused",
                    "reason": statecraft_run::halt::STALE_HALT,
                    "expected": expected,
                    "current": state.head_word(),
                    "state": state,
                    "detail": detail,
                }),
                Exit::Refused,
                format!("refused: stale-halt: {detail}\n"),
            )
            .with_kind(ErrorKind::Stale)
        }
        Err(HaltError::Unreadable(r)) => return halt_refused_answer(&r),
        // Spec 050 closes `reason` to `halted` and `halt-state-unreadable`,
        // so an empty operator or reason is refused with neither, only why.
        Err(HaltError::Refused(why)) => {
            return Answer::new(
                serde_json::json!({ "outcome": "refused", "detail": why }),
                Exit::Refused,
                format!("refused: {why}\n"),
            )
            .with_kind(ErrorKind::Refused);
        }
        Err(e @ (HaltError::Record(_) | HaltError::Queue { .. })) => {
            return Answer::new(
                serde_json::json!({ "failed": e.to_string() }),
                Exit::Failed,
                format!("failed: {e}\n"),
            );
        }
    };
    let mut summary = String::new();
    if !earlier.applied.is_empty() {
        answer.value["appliedFromQueue"] =
            serde_json::to_value(&earlier.applied).unwrap_or_default();
        for e in &earlier.applied {
            let scopes: Vec<&str> = e.detail.scopes.iter().map(|s| s.word()).collect();
            summary.push_str(&format!(
                "applied a queued {} of {} by {} at {}: {}\n",
                e.change,
                scopes.join(", "),
                e.detail.operator,
                e.detail.at,
                e.detail.reason
            ));
        }
    }
    if !earlier.stale.is_empty() {
        answer.value["staleFromQueue"] = serde_json::to_value(&earlier.stale).unwrap_or_default();
        for r in &earlier.stale {
            summary.push_str(&format!(
                "refused a queued {} by {} at {} ({}): expected halt head {}, was {}\n",
                r.change, r.operator, r.at, r.request, r.expected, r.current
            ));
        }
    }
    answer.summary = format!("{summary}{}", answer.summary);
    answer
}

/// `halt` / `resume` while a `run` holds the repository lock (spec 050
/// section 5, 2026-11-01): the change is queued for that supervisor, which
/// appends it at its next poll; nothing is in the record yet. With an
/// expectation the answer names it and the request's file name (spec 126
/// section 3.5).
pub fn halt_queued_answer(
    change: &str,
    result: Result<std::path::PathBuf, statecraft_run::halt::HaltError>,
    expect_halt: Option<&str>,
) -> Answer<serde_json::Value> {
    match result {
        Ok(path) => {
            let mut answer = Answer::new(
                serde_json::json!({ "queued": change, "request": path }),
                Exit::Ok,
                format!(
                    "{change} queued for the run holding this repository's lock: {}\n\
                     it is recorded when that run's supervisor next polls, or by the next halt, \
                     resume, run or run reconcile; run list shows it once recorded\n",
                    path.display()
                ),
            );
            if let Some(expected) = expect_halt {
                answer.value["expectHalt"] = serde_json::Value::from(expected);
                answer.value["requestName"] = path
                    .file_name()
                    .map(|n| serde_json::Value::from(n.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                answer.summary.push_str(&format!(
                    "it is applied only if the halt head is still {expected}; \
                     run list names it under stale requests if not\n"
                ));
            }
            answer
        }
        Err(e) => halt_change_answer(&Default::default(), Err(e)),
    }
}

fn applied_answer(applied: statecraft_run::halt::Applied) -> Answer<serde_json::Value> {
    let scopes: Vec<&str> = applied.detail.scopes.iter().map(|s| s.word()).collect();
    let mut summary = format!(
        "{} {} by {} at {}: {}\n",
        applied.change,
        scopes.join(", "),
        applied.detail.operator,
        applied.detail.at,
        applied.detail.reason
    );
    if let Some(stop) = &applied.detail.stop_requested {
        summary.push_str(&format!(
            "stop-requested for run {} attempt {}; it is confirmed only when that \
             attempt's cancelled outcome is durable\n",
            stop.run_id, stop.attempt
        ));
    }
    if applied.change == "resume" {
        summary.push_str("nothing was restarted; a later run is a new act\n");
    }
    Answer::new(
        serde_json::to_value(&applied).unwrap_or_default(),
        Exit::Ok,
        summary,
    )
}

/// `run show <path> <run>`
///
/// The reviewable outcome of spec 005 section 3.9, folded from the record. Every
/// value names the record it came from, which is why the account is returned
/// whole rather than reshaped here.
pub fn run_show_answer(account: ReviewableOutcome) -> Answer<ReviewableOutcome> {
    // Reporting an account is what the verb is for, whatever the account says,
    // so this is 0 unless the run is not in the record at all, which the caller
    // checks before folding.
    let summary = account.render();
    Answer::new(account, Exit::Ok, summary)
}

/// `run show`, with each attempt's admission beside the account.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunShowView {
    /// The account of spec 005 section 3.9, unchanged.
    #[serde(flatten)]
    pub account: ReviewableOutcome,
    /// Each attempt's admission, by attempt number; `null` where the intent
    /// predates spec 003 section 3.1.4 (not recorded).
    pub admissions: Vec<AttemptAdmissionView>,
    /// Every reconciliation of the run, in chain order (spec 006 section
    /// 3.11.6, spec 003 section 3.6.1 rules 5 and 6).
    pub reconciliations: Vec<ReconciliationView>,
    /// Each attempt's tamper evidence (spec 003 section 3.5.1).
    pub tamper: Vec<AttemptTamperView>,
    /// Each attempt's witness posture (spec 013 section 3.7).
    pub witness: Vec<AttemptWitnessView>,
    /// Each attempt's wire evidence (spec 014 section 3.7), folded from the
    /// record alone.
    pub wire_evidence: WireEvidenceView,
    /// Each attempt's context manifest and delivery (spec 019 section 3.9),
    /// folded from the record alone; `not-recorded` for a historical attempt.
    pub context_manifest: Vec<crate::context::AttemptContextView>,
    /// Each attempt's documentation task, delivery testimony and result
    /// (spec 020 section 3.9), folded from the record alone; `not-recorded`
    /// for a historical attempt.
    pub documentation: Vec<crate::documentation::AttemptDocumentationView>,
    /// Each attempt's work order (spec 080 section 3.1), as its intent
    /// records it; `null` for an attempt whose intent predates that section
    /// or is not a unit of work: not recorded.
    pub work_orders: Vec<AttemptWorkOrderView>,
    /// Each concluded attempt's candidate (spec 084 section 3.6), as its
    /// outcome records it. An attempt with no outcome is not listed; one
    /// whose outcome carries no member (concluded before that spec, or not
    /// `completed`) has `null` here and reads `not-recorded` in the text.
    pub candidates: Vec<AttemptCandidateView>,
    /// Each question of the run still open (spec 080 section 3.4), with its
    /// age; empty when none is.
    pub open_questions: Vec<OpenQuestionView>,
    /// Each attempt's socket census (spec 096 section 3.3), as its
    /// `socket-census` record carries it; `null` for an attempt with none,
    /// which the text reads `not-recorded`.
    pub socket_census: Vec<AttemptSocketCensusView>,
}

/// One attempt's socket census, as `run show` renders it (spec 096 section
/// 3.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptSocketCensusView {
    /// The attempt.
    pub attempt: u32,
    /// The recorded census, or `null`: none was recorded.
    pub census: Option<serde_json::Value>,
}

impl AttemptSocketCensusView {
    /// Each attempt of `run` beside the census recorded for it.
    pub fn of_run(entries: &[statecraft_run::record::Entry], run: &Run) -> Vec<Self> {
        run.attempts
            .iter()
            .map(|a| Self {
                attempt: a.number,
                census: statecraft_run::socket_census::of_attempt(entries, &run.id, a.number),
            })
            .collect()
    }

    /// The text lines: the state when it is not `taken`, one line per
    /// entry, and the fixed note on what is counted; `not-recorded` for an
    /// attempt with no census, never an empty list.
    pub fn describe(&self) -> String {
        use statecraft_adapter::sockets::{Census, MEMBERS_NOTE};
        let Some(value) = &self.census else {
            return format!("attempt {} socket census not-recorded\n", self.attempt);
        };
        let Ok(census) = serde_json::from_value::<Census>(value.clone()) else {
            return format!(
                "attempt {} socket census recorded and does not read\n",
                self.attempt
            );
        };
        let mut out = format!(
            "attempt {} socket census {} at {} (group {}); {MEMBERS_NOTE}\n",
            self.attempt,
            census.state.word(),
            census.path.word(),
            census.group
        );
        for line in census.describe() {
            out.push_str(&format!("  {line}\n"));
        }
        out
    }
}

/// `run show`'s answer with each attempt's socket census beside it, and its
/// lines in the text (spec 096 section 3.3).
pub fn with_socket_census(
    mut answer: Answer<RunShowView>,
    census: Vec<AttemptSocketCensusView>,
) -> Answer<RunShowView> {
    for c in &census {
        answer.summary.push_str(&c.describe());
    }
    answer.value.socket_census = census;
    answer
}

/// A question still open, as `run show` and `run events` report it (spec 080
/// section 3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenQuestionView {
    /// `question-NNNNNN`.
    pub id: String,
    /// The attempt it holds.
    pub attempt: u32,
    /// The held call's tool, as the gate reported it. Child-attested.
    pub tool_name: String,
    /// When the supervisor recorded it, in seconds since the Unix epoch.
    pub raised_at: i64,
    /// When it expires, in the same seconds.
    pub expires_at: i64,
    /// How long it has been open, in seconds.
    pub age_seconds: i64,
}

impl OpenQuestionView {
    /// Every question of `run_id` the record holds open, oldest first, aged
    /// as of `now`.
    pub fn of_run(chain: &statecraft_run::record::Chain, run_id: &str, now: i64) -> Vec<Self> {
        statecraft_run::question::fold(chain)
            .questions
            .into_iter()
            .filter(|q| q.run_id == run_id)
            .filter_map(|q| {
                let age = q.age(now)?;
                Some(Self {
                    id: q.id,
                    attempt: q.attempt,
                    tool_name: q.call.tool_name,
                    raised_at: q.raised_at,
                    expires_at: q.expires_at,
                    age_seconds: age,
                })
            })
            .collect()
    }

    /// One line for the text rendering.
    pub fn describe(&self) -> String {
        format!(
            "attempt {} question {} open {}s: a call of {} waits for `run answer` (expires in \
             {}s)\n",
            self.attempt,
            self.id,
            self.age_seconds,
            self.tool_name,
            (self.expires_at - self.raised_at - self.age_seconds).max(0)
        )
    }
}

/// `run show`'s answer with the run's open questions beside it, and a line
/// for each in its text (spec 080 section 3.4).
pub fn with_open_questions(
    mut answer: Answer<RunShowView>,
    open: Vec<OpenQuestionView>,
) -> Answer<RunShowView> {
    for q in &open {
        answer.summary.push_str(&q.describe());
    }
    answer.value.open_questions = open;
    answer
}

/// One attempt's candidate, as `run show` renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptCandidateView {
    /// The attempt.
    pub attempt: u32,
    /// The recorded member, or `null`: none was recorded.
    pub candidate: Option<statecraft_run::candidate::Record>,
}

/// One attempt's work order, as `run show` renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptWorkOrderView {
    /// The attempt.
    pub attempt: u32,
    /// The order its intent records, or `null`: not recorded.
    pub work_order: Option<statecraft_run::work_order::WorkOrder>,
}

impl AttemptWorkOrderView {
    /// Each attempt of `run` beside the order its intent records. An order
    /// that does not read is an error, never an absent one.
    ///
    /// # Errors
    ///
    /// Which attempt's order does not read, and why.
    pub fn of_run(chain: &statecraft_run::record::Chain, run: &Run) -> Result<Vec<Self>, String> {
        let orders = statecraft_run::work_order::recorded(chain, &run.id)?;
        Ok(run
            .attempts
            .iter()
            .map(|a| AttemptWorkOrderView {
                attempt: a.number,
                work_order: orders
                    .iter()
                    .find(|(n, _)| *n == a.number)
                    .map(|(_, order)| order.clone()),
            })
            .collect())
    }
}

/// A run's wire evidence, as `run show` renders it (spec 014 section 3.7).
///
/// Folded from the run's durable record only: no network, provider,
/// sidecar, discovery or admission work. A record carries no candidate value,
/// so nothing rendered here can be a secret or raw traffic.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WireEvidenceView {
    /// One entry per attempt.
    pub attempts: Vec<AttemptWireView>,
    /// Admission records that did not decode, by position; they suppress
    /// nothing else.
    pub malformed: Vec<statecraft_run::wire::MalformedRecord>,
}

/// One attempt's wire evidence.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptWireView {
    /// The attempt.
    pub attempt: u32,
    /// `admitted`, `refused`, or the exact absence state: `not-recorded`,
    /// `unavailable` or `unknown`.
    pub state: String,
    /// Whether a policy requires the artifact for this attempt.
    pub required: bool,
    /// Why acceptance is ineligible on this evidence, when it is.
    pub ineligible: Option<String>,
    /// Every admission record, in chain order, duplicates included.
    pub admissions: Vec<statecraft_run::wire::Positioned>,
}

impl WireEvidenceView {
    /// Fold `run_id`'s wire evidence from `chain`.
    pub fn of_run(chain: &statecraft_run::record::Chain, run_id: &str) -> Self {
        let projection = statecraft_run::wire::project(chain, run_id);
        let attempts = projection
            .attempts
            .into_iter()
            .map(|a| {
                let e = statecraft_acceptance::wire::eligibility(
                    chain,
                    &statecraft_run::wire::Target {
                        run_id: run_id.to_string(),
                        attempt: a.attempt,
                    },
                );
                AttemptWireView {
                    attempt: a.attempt,
                    state: e.state.to_string(),
                    required: e.required,
                    ineligible: e.ineligible.map(|r| r.word().to_string()),
                    admissions: a.admissions,
                }
            })
            .collect();
        WireEvidenceView {
            attempts,
            malformed: projection.malformed,
        }
    }

    /// The human rendering, from the same value the JSON carries.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        for a in &self.attempts {
            out.push_str(&format!(
                "attempt {} wire evidence {}{}{}\n",
                a.attempt,
                a.state,
                if a.required { ", required" } else { "" },
                a.ineligible
                    .as_ref()
                    .map(|r| format!(", acceptance ineligible: {r}"))
                    .unwrap_or_default()
            ));
            for p in &a.admissions {
                if let Some(r) = &p.record {
                    out.push_str(&describe_admission(p.position, r));
                }
            }
        }
        for m in &self.malformed {
            out.push_str(&format!(
                "attempt {} wire evidence record at position {} is malformed\n",
                m.attempt, m.position
            ));
        }
        out
    }
}

fn stated<T: std::fmt::Display>(s: &statecraft_envelope::wire::Stated<T>) -> String {
    s.value()
        .map_or_else(|| s.word().to_string(), ToString::to_string)
}

fn describe_admission(
    position: usize,
    r: &statecraft_envelope::wire::record::AdmissionRecord,
) -> String {
    use statecraft_envelope::wire::Stated;
    let mut out = format!(
        "  admission at position {position}: {} {} under policy {}\n",
        r.outcome.word(),
        r.reason.word(),
        r.policy
    );
    if let Some(prior) = &r.prior {
        out.push_str(&format!(
            "    prior record {} ({})\n",
            prior.record_digest,
            prior.reason.word()
        ));
    }
    match &r.artifact {
        Stated::Known { value: a } => {
            out.push_str(&format!(
                "    artifact {} schema {} construction {}\n",
                a.evidence_type, a.schema_version, a.construction
            ));
            out.push_str(&format!(
                "    producer {} {} {}\n",
                stated(&a.producer.name),
                stated(&a.producer.revision),
                stated(&a.producer.content_digest)
            ));
            out.push_str(&format!(
                "    manifest sha256:{} {} bytes\n",
                a.manifest_digest, a.byte_length
            ));
            match &a.subject {
                Stated::Known { value: s } => out.push_str(&format!(
                    "    subject run {} attempt {} effect {}: binding {}\n",
                    s.run_id,
                    s.attempt,
                    s.sidecar_effect_id,
                    binding_word(r.binding)
                )),
                other => out.push_str(&format!(
                    "    subject {}: binding {}\n",
                    other.word(),
                    binding_word(r.binding)
                )),
            }
        }
        other => out.push_str(&format!("    artifact {}\n", other.word())),
    }
    out.push_str(&format!("    custody {}\n", r.custody.result()));
    match &r.facts {
        Stated::Known { value: f } => {
            out.push_str(&format!(
                "    completeness {} gaps {}\n",
                serde_word(&f.completeness.state),
                if f.completeness.gaps.is_empty() {
                    "none".to_string()
                } else {
                    f.completeness.gaps.join(", ")
                }
            ));
            out.push_str(&format!(
                "    retention {} ({}); redaction {} ({}) classes {}\n",
                serde_word(&f.retention.result),
                stated(&f.retention.reason),
                serde_word(&f.redaction.result),
                stated(&f.redaction.reason),
                f.redaction.field_classes.join(", ")
            ));
            for e in &f.exchanges {
                out.push_str(&format!(
                    "    exchange {} requested {} {} model {}; served {} {} model {}\n",
                    e.sequence,
                    e.requested.destination,
                    e.requested.protocol,
                    stated(&e.requested.model),
                    e.served.destination,
                    e.served.protocol,
                    stated(&e.served.model)
                ));
                for u in &e.usage.values {
                    out.push_str(&format!(
                        "      usage ({}) {} {} {}\n",
                        e.usage.label,
                        u.provider_field,
                        u.value,
                        stated(&u.unit)
                    ));
                }
                match &e.estimated_cost {
                    Stated::Known { value: c } => out.push_str(&format!(
                        "      estimated cost ({}) {} {} method {} inputs {}\n",
                        c.label,
                        c.value,
                        c.currency,
                        c.method,
                        c.inputs.join(", ")
                    )),
                    other => out.push_str(&format!("      estimated cost {}\n", other.word())),
                }
            }
            out.push_str(&format!(
                "    attestation {}\n",
                stated(&f.attestation.identity)
            ));
        }
        other => out.push_str(&format!("    facts {}\n", other.word())),
    }
    let d = &r.dimensions;
    out.push_str(&format!(
        "    dimensions integrity {} signature {} issuerTrust {} subjectBinding {}\n",
        serde_word(&d.integrity),
        serde_word(&d.signature),
        serde_word(&d.issuer_trust),
        serde_word(&d.subject_binding)
    ));
    for f in &r.findings {
        out.push_str(&format!(
            "    finding {} at {}{}\n",
            serde_word(&f.category),
            f.path,
            f.detector
                .as_ref()
                .map(|d| format!(" by {d}"))
                .unwrap_or_default()
        ));
    }
    if let Some(m) = &r.malformed {
        out.push_str(&format!("    malformed: {m}\n"));
    }
    out
}

fn binding_word(b: statecraft_envelope::wire::record::Binding) -> String {
    serde_word(&b)
}

/// The word a unit enum serializes as.
fn serde_word<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

/// One attempt's witness posture. Testimony about capture, never acceptance.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptWitnessView {
    /// The attempt.
    pub attempt: u32,
    /// Its posture word; `not-recorded` where none is recorded.
    pub posture: String,
}

/// One reconciliation record, as `run show` renders it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationView {
    /// The attempt it names.
    pub attempt: u32,
    /// Its position in the chain.
    pub position: usize,
    /// The finding, as the record's `verdict` carries it.
    pub verdict: String,
    /// `operator-declared`, or `null` for a record in the older shape, which
    /// carries no operator, reason or observation and releases nothing (rule
    /// 6).
    pub basis: Option<String>,
    /// Whether this product's own write order corroborates the finding.
    pub corroborated: bool,
    /// The launch state observed when it was written, or `null` for the older
    /// shape.
    pub observed_launch_state: Option<String>,
    /// The record whole, where it is in the shape of section 3.6.1.
    pub record: Option<statecraft_run::reconcile::Reconciliation>,
}

impl ReconciliationView {
    /// Every reconciliation record of `run_id`, from positioned entries.
    pub fn of_run(entries: &[(usize, statecraft_run::record::Entry)], run_id: &str) -> Vec<Self> {
        entries
            .iter()
            .filter(|(_, e)| {
                e.kind == statecraft_run::record::Kind::Reconciliation && e.run_id == run_id
            })
            .map(|(position, e)| match statecraft_run::reconcile::read(e) {
                Some(r) => ReconciliationView {
                    attempt: e.attempt,
                    position: *position,
                    verdict: verdict_word(r.verdict).to_string(),
                    basis: Some(r.basis.clone()),
                    corroborated: r.corroborated,
                    observed_launch_state: Some(r.observed.launch_state.word().to_string()),
                    record: Some(r),
                },
                None => ReconciliationView {
                    attempt: e.attempt,
                    position: *position,
                    verdict: e
                        .detail
                        .get("verdict")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    basis: None,
                    corroborated: false,
                    observed_launch_state: None,
                    record: None,
                },
            })
            .collect()
    }

    /// One line an operator reads.
    pub fn describe(&self) -> String {
        match &self.record {
            Some(r) => format!(
                "reconciliation #{} attempt {}: {}{}",
                self.position,
                self.attempt,
                r.describe(),
                r.replaces
                    .map_or(String::new(), |p| format!(" (replaces #{p})"))
            ),
            None => format!(
                "reconciliation #{} attempt {}: {}, in the older shape with no basis, operator, \
                 reason or observation; it releases nothing",
                self.position, self.attempt, self.verdict
            ),
        }
    }
}

fn verdict_word(v: statecraft_run::recovery::Verdict) -> &'static str {
    match v {
        statecraft_run::recovery::Verdict::Confirmed => "confirmed",
        statecraft_run::recovery::Verdict::Absent => "absent",
        statecraft_run::recovery::Verdict::Unknown => "unknown",
    }
}

/// One attempt's admission.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptAdmissionView {
    /// The attempt.
    pub attempt: u32,
    /// How it was admitted, or `null`: not recorded.
    pub admission: Option<statecraft_run::work::Admission>,
}

/// `run show <path> <run>`, with admissions (spec 003 section 3.1.4 rule 5)
/// and every reconciliation (spec 006 section 3.11.6).
#[allow(clippy::too_many_arguments)]
pub fn run_show_with_admissions(
    account: ReviewableOutcome,
    run: &Run,
    reconciliations: Vec<ReconciliationView>,
    tamper: Vec<AttemptTamperView>,
    wire_evidence: WireEvidenceView,
    context_manifest: Vec<crate::context::AttemptContextView>,
    documentation: Vec<crate::documentation::AttemptDocumentationView>,
    work_orders: Vec<AttemptWorkOrderView>,
) -> Answer<RunShowView> {
    let mut summary = account.render();
    let admissions: Vec<AttemptAdmissionView> = run
        .attempts
        .iter()
        .map(|a| AttemptAdmissionView {
            attempt: a.number,
            admission: a.admission.clone(),
        })
        .collect();
    for a in &admissions {
        summary.push_str(&format!(
            "attempt {} {}\n",
            a.attempt,
            a.admission
                .as_ref()
                .map(statecraft_run::work::Admission::describe)
                .unwrap_or_else(|| "admission not recorded".to_string())
        ));
    }
    for r in &reconciliations {
        summary.push_str(&format!("{}\n", r.describe()));
    }
    for t in &tamper {
        summary.push_str(&t.describe());
    }
    let witness: Vec<AttemptWitnessView> = run
        .attempts
        .iter()
        .map(|a| AttemptWitnessView {
            attempt: a.number,
            posture: witness_posture_word(a).to_string(),
        })
        .collect();
    for w in &witness {
        summary.push_str(&format!("attempt {} witness {}\n", w.attempt, w.posture));
    }
    summary.push_str(&wire_evidence.describe());
    summary.push_str(&crate::context::describe(&context_manifest));
    summary.push_str(&crate::documentation::describe(&documentation));
    for w in &work_orders {
        summary.push_str(&format!(
            "attempt {} work order {}\n",
            w.attempt,
            w.work_order
                .as_ref()
                .map(statecraft_run::work_order::WorkOrder::describe)
                .unwrap_or_else(|| "not recorded".to_string())
        ));
    }
    // Spec 084 section 3.6: an attempt that has an outcome and no member
    // reads `not-recorded`, never `empty`.
    let candidates: Vec<AttemptCandidateView> = run
        .attempts
        .iter()
        .filter(|a| a.outcome.is_some())
        .map(|a| AttemptCandidateView {
            attempt: a.number,
            candidate: a.candidate.clone(),
        })
        .collect();
    for c in &candidates {
        summary.push_str(&format!(
            "attempt {} candidate {}\n",
            c.attempt,
            c.candidate
                .as_ref()
                .map(statecraft_run::candidate::Record::describe)
                .unwrap_or_else(|| "not-recorded".to_string())
        ));
    }
    Answer::new(
        RunShowView {
            account,
            admissions,
            reconciliations,
            tamper,
            witness,
            wire_evidence,
            context_manifest,
            documentation,
            work_orders,
            candidates,
            open_questions: Vec::new(),
            socket_census: Vec::new(),
        },
        Exit::Ok,
        summary,
    )
}

/// The refusal for a run id the record does not carry.
pub fn no_such_run_answer(run_id: &str) -> Answer<String> {
    let detail =
        format!("the record carries no run `{run_id}`; `run list` names every run it does carry");
    Answer::new(detail.clone(), Exit::Refused, detail)
}

/// `accept <path> <run>`
///
/// Spec 006 section 3.10, four rows at once. **Every unsuccessful answer is a
/// finding, not a failure and not a silent zero**, except the one precondition
/// that stopped the operation before it judged anything:
///
/// - the attempt outcome is not `completed`: `not-attempted` with the reason
///   named, exit 1;
/// - the suite failed: a finding with no receipt, exit 1;
/// - the suite never ran: no acceptance and the unrun checks counted, exit 1,
///   which is neither a pass nor a fail;
/// - the policy digest could not be computed at the base: refused, exit 2, and
///   the reason is recorded.
pub fn accept_answer(acceptance: Acceptance) -> Answer<AcceptView> {
    accept_answer_with(acceptance, None)
}

/// What `accept` answers: the acceptance, and beside it the contract
/// comparison of spec 005 section 3.18, which never goes into the receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AcceptView {
    /// The acceptance, as the library concluded it.
    #[serde(flatten)]
    pub acceptance: Acceptance,
    /// Whether the contract the attempt was bound to still holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<statecraft_acceptance::contract::Comparison>,
    /// Boundary preparation refusal, separate from the acceptance verdict.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boundary: Option<crate::accept::BoundaryDiagnostic>,
    /// Spec 081 section 3.5: what candidate identification left unread as
    /// ignored at the base. Present whenever the workspace was read to its
    /// end, with zeros when nothing was excluded.
    #[serde(
        rename = "candidateExclusions",
        skip_serializing_if = "Option::is_none"
    )]
    pub candidate_exclusions: Option<statecraft_run::candidate::Exclusions>,
    /// Spec 084 section 3.7: the candidate the attempt's outcome records,
    /// which is what was judged or why nothing was. Absent for an attempt
    /// concluded before that spec.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<statecraft_run::candidate::Record>,
    /// Spec 019 section 3.9: the attempt's context manifest, every check's
    /// result and eligibility under its recorded policy; `not-recorded` for
    /// an attempt that bound no context packet.
    #[serde(rename = "contextManifest")]
    pub context_manifest: crate::context::Judgment,
    /// Spec 020 section 3.9: the attempt's documentation task, delivery and
    /// raw result as inputs, with acceptance judged under spec 021 when its
    /// prerequisites exist; `not-recorded` for an attempt with no documentation task.
    pub documentation: statecraft_acceptance::documentation::Inputs,
    /// Spec 021 section 3.10: the documentation judgment, recorded, every
    /// dimension and the outcome; `not-recorded` for an attempt with no
    /// documentation task.
    #[serde(rename = "documentationAcceptance")]
    pub documentation_acceptance: crate::documentation::AcceptanceView,
    /// Spec 022 section 3.9: the fixed-export workflow's judgment, recorded;
    /// `not-recorded` for an attempt outside the profile.
    #[serde(rename = "fixedExportAcceptance")]
    pub fixed_export_acceptance: crate::fixed_export::AcceptanceView,
}

/// A stale ledger at `accept`: refused before anything is judged, and nothing
/// is recorded (spec 005 section 3.18 rule 2).
pub fn contract_stale_answer(
    comparison: &statecraft_acceptance::contract::Comparison,
) -> Answer<statecraft_acceptance::contract::Comparison> {
    Answer::new(
        comparison.clone(),
        Exit::Refused,
        format!(
            "accept refused before judging anything\n{}",
            comparison.describe()
        ),
    )
}

/// [`accept_answer`], with the contract comparison beside the acceptance.
pub fn accept_answer_with(
    acceptance: Acceptance,
    contract: Option<statecraft_acceptance::contract::Comparison>,
) -> Answer<AcceptView> {
    accept_answer_with_boundary(acceptance, contract, None)
}

/// Acceptance with the concrete boundary refusal beside its verdict.
pub fn accept_answer_with_boundary(
    acceptance: Acceptance,
    contract: Option<statecraft_acceptance::contract::Comparison>,
    boundary: Option<crate::accept::BoundaryDiagnostic>,
) -> Answer<AcceptView> {
    let exit = match &acceptance {
        Acceptance::Accepted { .. } => Exit::Ok,
        Acceptance::Failed { .. } => Exit::Finding,
        Acceptance::NotAttempted {
            reason: statecraft_acceptance::judged::NotAttemptedReason::BoundaryUnavailable,
            ..
        } => Exit::Refused,
        Acceptance::NotAttempted { .. } => Exit::Finding,
        Acceptance::None { reason } => match reason {
            // A digest nobody can compute identifies no policy, so nothing was
            // judged: that is a precondition, which is 2.
            NoAcceptance::PolicyDigestUncomputable { .. } => Exit::Refused,
            NoAcceptance::CandidateUnidentified { .. } | NoAcceptance::BaseUnidentified { .. } => {
                Exit::Refused
            }
            // The suite never ran. The operation ran and reports that, which is
            // a finding: not a pass and not a fail.
            NoAcceptance::SuiteDidNotRun { .. } => Exit::Finding,
            // The operation ran and found that the contract moved: a finding.
            NoAcceptance::ContractMoved { .. } => Exit::Finding,
            // Required wire evidence is not admitted (spec 014 section 3.5):
            // the operation ran and found it, which is a finding.
            NoAcceptance::WireEvidenceIneligible { .. } => Exit::Finding,
            // A required context fact did not hold (spec 019 section 3.8):
            // the operation ran and found it, which is a finding.
            NoAcceptance::ContextIneligible { .. } => Exit::Finding,
        },
    };

    let mut summary = format!("acceptance: {}\n", acceptance.word());
    match &acceptance {
        Acceptance::Accepted { receipt } => {
            summary.push_str(&format!(
                "  receipt over candidate {} at base {}, {} check(s)\n",
                receipt.candidate,
                receipt.base,
                receipt.suite.len()
            ));
            summary.push_str(
                "  a receipt is evidence that a suite passed over these bytes; it is not a \
                 permission and nothing here publishes\n",
            );
        }
        Acceptance::Failed { reason } => {
            summary.push_str(&format!("  no receipt: {reason:?}\n"));
        }
        Acceptance::NotAttempted {
            reason,
            refusal_count,
        } => {
            summary.push_str(&format!("  reason: {}\n", reason.word()));
            if let Some(count) = refusal_count {
                summary.push_str(&format!("  refusals counted: {count}\n"));
            }
            summary.push_str("  no receipt\n");
        }
        Acceptance::None {
            reason: NoAcceptance::ContractMoved { .. },
        } => {
            summary.push_str(
                "  no acceptance: the contract the attempt was bound to is not the one the \
                 producer resolves now\n",
            );
        }
        Acceptance::None {
            reason: NoAcceptance::WireEvidenceIneligible { state, evidence },
        } => {
            summary.push_str(&format!(
                "  no acceptance: required wire evidence is {state} ({evidence}); the attempt \
                 outcome is unchanged and this is not a judgment of the work\n"
            ));
        }
        Acceptance::None { reason } => {
            summary.push_str(&format!("  {reason:?}\n"));
        }
    }
    if let Some(c) = &contract {
        summary.push_str(&c.describe());
    }
    if let Some(b) = &boundary {
        summary.push_str(&format!(
            "  {} boundary {}: {}\n",
            b.platform, b.step, b.detail
        ));
    }
    Answer::new(
        AcceptView {
            acceptance,
            contract,
            boundary,
            candidate_exclusions: None,
            candidate: None,
            context_manifest: crate::context::Judgment::NotRecorded,
            documentation: statecraft_acceptance::documentation::Inputs::NotRecorded,
            documentation_acceptance: crate::documentation::AcceptanceView::NotRecorded,
            fixed_export_acceptance: crate::fixed_export::AcceptanceView::NotRecorded,
        },
        exit,
        summary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 096 R-3: the census is appended as the attempt's evidence before
    /// its outcome, `run show` renders it beside the attempt with the note
    /// on what is counted, and an attempt with none reads `not-recorded`.
    #[test]
    fn census_r3_the_record_precedes_the_outcome_and_run_show_renders_it() {
        use statecraft_adapter::sockets::{Census, CensusEntry, CensusPath, MEMBERS_NOTE};
        use statecraft_run::record::{Chain, Entry, Identity, Kind};
        let home = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let entry = |kind, attempt, subject: &str, detail| Entry {
            kind,
            run_id: "r".into(),
            attempt,
            subject: subject.into(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        };
        let t = "2026-12-05T00:00:00Z";
        for attempt in [1, 2] {
            chain
                .append(
                    &format!("r/{attempt}/intent"),
                    t,
                    &entry(
                        Kind::Intent,
                        attempt,
                        statecraft_run::session::INTENT_SUBJECT,
                        serde_json::json!({}),
                    ),
                )
                .unwrap();
        }
        let mut census = Census::gone(41, CensusPath::Completed);
        census.entries = Some(vec![CensusEntry {
            protocol: "tcp".into(),
            local_address: "127.0.0.1:5173".into(),
            state: "listen".into(),
            pid: 42,
            process_name: "server".into(),
        }]);
        let supervised = statecraft_adapter::supervisor::Supervised::<statecraft_adapter::Event> {
            events: Vec::new(),
            outcome: Outcome::Completed,
            stream_error: None,
            surviving_processes: None,
            stopped: None,
            timed_out: false,
            raw: Default::default(),
            census: Some(census),
            early_end: None,
        };
        assert!(crate::launch::record_census(
            &mut chain,
            "r",
            1,
            &supervised,
            t
        ));
        let without = statecraft_adapter::supervisor::Supervised {
            census: None,
            ..supervised
        };
        assert!(!crate::launch::record_census(
            &mut chain, "r", 2, &without, t
        ));
        for attempt in [1, 2] {
            chain
                .append(
                    &format!("r/{attempt}/outcome"),
                    t,
                    &entry(
                        Kind::Outcome,
                        attempt,
                        statecraft_run::session::OUTCOME_SUBJECT,
                        serde_json::json!({ "outcome": "completed" }),
                    ),
                )
                .unwrap();
        }
        let entries = chain.entries();
        let census_at = entries
            .iter()
            .position(|e| e.subject == "socket-census")
            .unwrap();
        let outcome_at = entries
            .iter()
            .position(|e| e.kind == Kind::Outcome && e.attempt == 1)
            .unwrap();
        assert!(census_at < outcome_at);

        let run = statecraft_run::session::runs(&chain).remove(0);
        let views = AttemptSocketCensusView::of_run(&entries, &run);
        assert_eq!(views.len(), 2);
        let first = views[0].describe();
        assert!(
            first.starts_with("attempt 1 socket census taken at completed (group 41)"),
            "{first}"
        );
        assert!(first.contains(MEMBERS_NOTE));
        assert!(
            first.contains("  tcp 127.0.0.1:5173 listen pid 42 (server)\n"),
            "{first}"
        );
        assert_eq!(
            views[1].describe(),
            "attempt 2 socket census not-recorded\n"
        );
        let value = serde_json::to_value(&views).unwrap();
        assert_eq!(value[0]["census"]["entries"][0]["processName"], "server");
        assert!(value[1]["census"].is_null());
    }
    use statecraft_run::policy::{Overrides, Policy};
    use statecraft_run::report::{CorpusReport, ReadySpec, SpecLifecycle};
    use statecraft_run::work::select;

    fn accounting(attempt: u32, detail: serde_json::Value) -> statecraft_run::record::Entry {
        statecraft_run::record::Entry {
            kind: statecraft_run::record::Kind::Accounting,
            run_id: "r".into(),
            attempt,
            subject: "refusals".into(),
            idempotency_key: None,
            detail,
            effect_id: statecraft_run::record::Identity::Absent,
        }
    }

    /// Spec 003 section 3.5.1 rule 4: an accounting record in the older shape
    /// reads as "no structured finding recorded", never as a clean result, and
    /// an empty new one reads as checked.
    #[test]
    fn an_older_accounting_shape_reads_as_no_structured_finding_recorded() {
        let entries = [
            accounting(
                1,
                serde_json::json!({"count": 0, "sample": [], "tamper_attempts": []}),
            ),
            accounting(
                2,
                serde_json::json!({"count": 0, "sample": [], "tamperFindings": [],
                    "tamperAnswers": {"writeRequest": "none-observed", "recordChange": "unknown"}}),
            ),
        ];
        let views = AttemptTamperView::of_run(&entries, "r", &[]).unwrap();
        assert_eq!(views[0].recorded, "not-recorded");
        assert_eq!(
            views[0].describe(),
            "attempt 1 tamper evidence: no structured finding recorded\n"
        );
        assert_eq!(views[1].recorded, "checked");
        assert_eq!(
            views[1].describe(),
            "attempt 2 tamper evidence: write requests none observed; record changes unknown\n"
        );
    }

    fn list(ready: &[(&str, &str)]) -> WorkList {
        select(
            &CorpusReport {
                spec_spine_version: "0.20.0".into(),
                ready: ready
                    .iter()
                    .map(|(id, _)| ReadySpec {
                        id: (*id).to_string(),
                        title: "t".into(),
                        status: None,
                    })
                    .collect(),
                lifecycle: ready
                    .iter()
                    .map(|(id, status)| SpecLifecycle {
                        id: (*id).to_string(),
                        status: (*status).to_string(),
                        implementation: Some("pending".into()),
                        obligations: vec![],
                    })
                    .collect(),
                status_source: statecraft_run::report::StatusSource::ListOnly,
            },
            &Policy::default_policy(),
            &Overrides::none(),
            None,
        )
    }

    #[test]
    fn an_empty_ready_set_is_zero_and_not_a_finding() {
        let a = work_list_answer(list(&[]));
        assert_eq!(a.exit, Exit::Ok);
        assert!(a.summary.contains("no ready specs"));
    }

    #[test]
    fn every_row_names_the_report_each_half_came_from() {
        let a = work_list_answer(list(&[("010", "approved")]));
        let row = &a.value.eligible[0];
        assert!(row.from_field.contains("registry plan"));
        assert_eq!(
            row.status_from_field,
            statecraft_run::report::StatusSource::ListOnly.describe()
        );
        // And the human rendering carries both, so the two are never conflated
        // by a reader either.
        assert!(a.summary.contains("registry plan"));
        assert!(a.summary.contains("registry list"));
    }

    #[test]
    fn a_draft_is_listed_as_excluded_with_its_reason_and_is_never_scheduled() {
        let a = work_list_answer(list(&[("011", "draft")]));
        assert_eq!(a.exit, Exit::Ok);
        assert!(a.value.eligible.is_empty());
        assert_eq!(a.value.excluded.len(), 1);
        assert_eq!(a.value.excluded[0].status, "draft");
    }

    #[test]
    fn a_ready_spec_the_lifecycle_report_does_not_carry_is_excluded_as_unknown() {
        let report = CorpusReport {
            spec_spine_version: "0.20.0".into(),
            ready: vec![ReadySpec {
                id: "012".into(),
                title: "t".into(),
                status: None,
            }],
            lifecycle: vec![],
            status_source: statecraft_run::report::StatusSource::ListOnly,
        };
        let a = work_list_answer(select(
            &report,
            &Policy::default_policy(),
            &Overrides::none(),
            None,
        ));
        assert_eq!(a.value.excluded[0].status, "unknown");
        assert!(a.value.excluded[0].reason.contains("status is unknown"));
    }

    #[test]
    fn work_show_on_an_excluded_spec_is_a_finding_and_not_a_failure() {
        let a = work_show_answer(list(&[("011", "draft")]).eligibility_of("011"));
        assert_eq!(a.exit, Exit::Finding);
        assert_ne!(a.exit, Exit::Failed);
    }

    #[test]
    fn a_missing_report_field_refuses_naming_the_field_and_the_version() {
        let e = ReportError::MissingField {
            command: "registry plan --json".into(),
            field: "status".into(),
            version: "0.20.0".into(),
        };
        let a = report_error_answer(&e);
        assert_eq!(a.exit, Exit::Refused);
        assert!(a.summary.contains("status"));
        assert!(a.summary.contains("0.20.0"));
    }

    #[test]
    fn an_absent_spec_spine_is_a_precondition_and_a_report_it_cannot_read_is_a_failure() {
        let absent = report_error_answer(&ReportError::NotRunnable {
            path: "/t".into(),
            detail: "no such file".into(),
        });
        assert_eq!(absent.exit, Exit::Refused);
        assert!(absent.summary.contains("spec-spine"));

        let unreadable = report_error_answer(&ReportError::Unreadable {
            command: "registry plan --json".into(),
            version: "0.20.0".into(),
            detail: "not the JSON this build reads".into(),
        });
        assert_eq!(unreadable.exit, Exit::Failed);
    }

    #[test]
    fn a_completed_run_is_zero_and_says_so_carries_no_acceptance_claim() {
        let a = run_answer(Concluded {
            run_id: "r1".into(),
            attempt: 1,
            outcome: Outcome::Completed,
            adapter_claimed: Outcome::Completed,
            refusals: 0,
            base_moved: false,
            workspace_retained: "/w".into(),
            candidate: None,
        });
        assert_eq!(a.exit, Exit::Ok);
        assert!(a.summary.contains("says nothing about acceptance"));
    }

    #[test]
    fn a_refused_run_is_a_finding_and_retains_the_adapters_disagreeing_claim() {
        let a = run_answer(Concluded {
            run_id: "r1".into(),
            attempt: 1,
            outcome: Outcome::Refused,
            adapter_claimed: Outcome::Completed,
            refusals: 2,
            base_moved: false,
            workspace_retained: "/w".into(),
            candidate: None,
        });
        assert_eq!(a.exit, Exit::Finding);
        assert_eq!(a.value.adapter_claimed, "completed");
        assert_eq!(a.value.outcome, "refused");
        assert!(a.summary.contains("refusals counted: 2"));
    }

    /// The adapter's claim is what tells finished work from a dead attempt:
    /// only then does the answer say where the files are.
    #[test]
    fn a_run_that_finished_and_was_not_taken_over_says_where_its_files_are() {
        let told = |outcome, adapter_claimed| {
            let a = run_answer(Concluded {
                run_id: "r1".into(),
                attempt: 1,
                outcome,
                adapter_claimed,
                refusals: 0,
                base_moved: false,
                workspace_retained: "/w/r1".into(),
                candidate: None,
            });
            assert_eq!(a.value.workspace_retained, "/w/r1");
            a.summary.contains(
                "  the work was not taken over; its files are in /w/r1\n  \
                 copy that folder before running this again: a new attempt may replace it\n",
            )
        };
        for outcome in [Outcome::Refused, Outcome::Interrupted, Outcome::Cancelled] {
            assert!(told(outcome, Outcome::Completed), "{outcome:?}");
            assert!(!told(outcome, outcome), "{outcome:?}");
        }
        assert!(!told(Outcome::Completed, Outcome::Completed));
    }

    #[test]
    fn a_live_attempt_refuses_the_second_run_rather_than_failing_it() {
        let a = session_error_answer(&SessionError::LiveAttempt {
            run_id: "r1".into(),
            attempt: 1,
        });
        assert_eq!(a.exit, Exit::Refused);
        assert!(a.summary.contains("r1"));
    }

    #[test]
    fn a_witness_posture_is_shown_as_recorded_and_its_absence_as_not_recorded() {
        let mut run = Run::new("r1");
        for recorded in [None, Some("witness-not-requested"), Some("witnessed-ish")] {
            run.append_attempt("abc");
            let attempt = run.attempts.last_mut().unwrap();
            attempt.outcome = Some(statecraft_run::Outcome::Completed);
            attempt.witness_posture = recorded.map(str::to_string);
        }
        let a = run_list_answer(vec![run], Ok(Default::default()), Vec::new());
        let words: Vec<_> = a.value.runs[0]
            .attempts
            .iter()
            .map(|a| a.witness_posture.as_str())
            .collect();
        assert_eq!(
            words,
            ["not-recorded", "witness-not-requested", "not-recorded"]
        );
        assert!(
            a.summary.contains("witness witness-not-requested"),
            "{}",
            a.summary
        );
    }

    #[test]
    fn a_live_attempt_shows_as_live_and_never_as_an_outcome() {
        let mut run = Run::new("r1");
        run.append_attempt("abc");
        let a = run_list_answer(vec![run], Ok(Default::default()), Vec::new());
        assert_eq!(a.value.runs[0].attempts[0].outcome, None);
        assert!(a.summary.contains("live"));
    }

    #[test]
    fn an_attempt_that_is_not_completed_is_a_finding_with_no_receipt() {
        let a = accept_answer(Acceptance::NotAttempted {
            reason: statecraft_acceptance::judged::NotAttemptedReason::AttemptRefused,
            refusal_count: Some(2),
        });
        assert_eq!(a.exit, Exit::Finding);
        assert!(a.summary.contains("attempt-refused"));
        assert!(a.summary.contains("refusals counted: 2"));
        assert!(a.summary.contains("no receipt"));
        assert!(a.value.acceptance.receipt().is_none());
    }

    #[test]
    fn a_suite_that_never_ran_is_a_finding_and_neither_a_pass_nor_a_fail() {
        let a = accept_answer(Acceptance::None {
            reason: NoAcceptance::SuiteDidNotRun { unrun_checks: 3 },
        });
        assert_eq!(a.exit, Exit::Finding);
        assert_ne!(a.exit, Exit::Ok);
        assert_ne!(a.exit, Exit::Failed);
        assert!(a.summary.contains("3"));
    }

    #[test]
    fn an_uncomputable_policy_digest_refuses_and_the_reason_is_recorded() {
        let a = accept_answer(Acceptance::None {
            reason: NoAcceptance::PolicyDigestUncomputable {
                detail: "the base does not resolve".into(),
            },
        });
        assert_eq!(a.exit, Exit::Refused);
        assert!(a.summary.contains("does not resolve"));
    }

    #[test]
    fn a_failed_suite_is_a_finding_with_no_receipt() {
        let a = accept_answer(Acceptance::Failed {
            reason: statecraft_acceptance::receipt::NoReceipt::SuiteDidNotPass { unrun_checks: 0 },
        });
        assert_eq!(a.exit, Exit::Finding);
        assert!(a.value.acceptance.receipt().is_none());
    }

    #[test]
    fn a_run_the_record_does_not_carry_is_a_refusal() {
        let a = no_such_run_answer("nope");
        assert_eq!(a.exit, Exit::Refused);
        assert!(a.summary.contains("nope"));
    }
}

/// Why `startup trial` refused before an attempt was appended (spec 006
/// section 3.11.4, exit 2).
pub fn trial_refused_answer(reason: &str) -> Answer<serde_json::Value> {
    Answer::new(
        serde_json::json!({ "operation": "trial-refused", "reason": reason }),
        Exit::Refused,
        format!("startup trial refused: {reason}\nNothing was launched.\n"),
    )
}

/// What `startup trial` answers once its attempt is concluded.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialView {
    /// The trial's run.
    pub run_id: String,
    /// Its attempt.
    pub attempt: u32,
    /// The attempt's outcome.
    pub outcome: String,
    /// The attempt's startup records, read back, with the trial's section.
    pub startup: Option<statecraft_home::launch::AttemptStartup>,
    /// Why something was not stored or not read, where it was not.
    pub not_stored: Option<String>,
}

/// Map a concluded trial onto spec 006 section 3.11.4's codes.
pub fn trial_answer(
    concluded: &Concluded,
    shown: Result<statecraft_home::launch::AttemptStartup, statecraft_home::launch::NotRead>,
    sentinel_placed: bool,
    not_stored: Option<String>,
) -> Answer<TrialView> {
    use statecraft_home::trial::TrialVerdict;
    let mut not_stored = not_stored;
    let startup = match shown {
        Ok(s) => Some(s),
        Err(e) => {
            not_stored.get_or_insert(format!("the trial's records could not be read back: {e}"));
            None
        }
    };
    let trial = startup.as_ref().and_then(|s| s.trial.as_ref());
    if sentinel_placed && not_stored.is_none() {
        match trial {
            None => {
                not_stored = Some("the trial's record was written and is not there".to_string());
            }
            Some(t) if !t.agrees => {
                not_stored = Some(
                    "the trial's judgement read back from disk differs from the one written"
                        .to_string(),
                );
            }
            Some(_) => {}
        }
    }
    let exit = match (&not_stored, trial.map(|t| t.judgement.verdict)) {
        (Some(_), _) => Exit::Failed,
        (None, Some(TrialVerdict::Established)) => Exit::Ok,
        _ => Exit::Finding,
    };
    let mut summary = format!(
        "startup trial: run {} attempt {}: {}\n",
        concluded.run_id,
        concluded.attempt,
        concluded.outcome.word()
    );
    if !sentinel_placed {
        summary
            .push_str("  no sentinel was placed and no session was started; the trial is spent\n");
    }
    if let Some(s) = &startup {
        summary.push_str(&s.describe());
    }
    if let Some(why) = &not_stored {
        summary.push_str(&format!("NOT STORED: {why}\n"));
    }
    Answer::new(
        TrialView {
            run_id: concluded.run_id.clone(),
            attempt: concluded.attempt,
            outcome: concluded.outcome.word().to_string(),
            startup,
            not_stored,
        },
        exit,
        summary,
    )
}

/// The overrides in force for one repository, as the JSON contract carries
/// them (spec 006 section 3.11.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverridesView {
    /// The repository.
    pub repository: String,
    /// Each override in force, oldest grant first.
    pub in_force: Vec<statecraft_run::overrides::InForce>,
    /// Whether the journal ends in a torn line, which is not in force.
    pub torn_last_line: bool,
    /// An intended line the journal does not hold complete: an interrupted
    /// write, never in force (spec 003 section 3.1.5 rule 4).
    pub intended_line: Option<statecraft_run::overrides::Intended>,
    /// The SHA-256 of the journal's state authority as read, or `null` where
    /// there is none.
    pub authority: Option<String>,
}

/// `override show <path>`
pub fn override_show_answer(
    repository: &str,
    journal: &statecraft_run::overrides::Journal,
) -> Answer<OverridesView> {
    let in_force = journal.in_force();
    let mut summary = String::new();
    if in_force.is_empty() {
        summary.push_str("no override in force; the lifecycle policy decides alone\n");
    }
    if let Some(torn) = journal.torn() {
        summary.push_str(&format!(
            "a torn last line ({} byte(s)) is not in force; the next grant or revocation cuts it \
             off\n",
            torn.len()
        ));
    }
    if let Some(i) = journal.intended() {
        summary.push_str(&format!(
            "an intended line at position {} was never appended complete; it is not in force, \
             and the next grant or revocation clears it\n",
            i.position
        ));
    }
    for o in &in_force {
        summary.push_str(&format!(
            "{}  by {} ({}), granted {}, {}: {}\n",
            o.spec_id,
            o.operator,
            o.operator_provenance,
            o.granted_at,
            o.verification.word(),
            o.reason
        ));
    }
    Answer::new(
        OverridesView {
            repository: repository.to_string(),
            in_force,
            torn_last_line: journal.torn().is_some(),
            intended_line: journal.intended().cloned(),
            authority: journal.authority().map(str::to_string),
        },
        Exit::Ok,
        summary,
    )
}

/// What `override grant` or `override revoke` recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverrideChangeView {
    /// `granted` or `revoked`.
    pub change: &'static str,
    /// The override as it was granted.
    pub r#override: statecraft_run::overrides::InForce,
}

/// `override grant` / `override revoke`, from what the journal returned.
pub fn override_change_answer(
    change: &'static str,
    result: Result<statecraft_run::overrides::InForce, statecraft_run::overrides::JournalError>,
) -> Answer<serde_json::Value> {
    match result {
        Ok(o) => {
            let summary = format!(
                "{change} override for {} by {} ({}): {}\nit admits this one spec past the \
                 lifecycle policy and nothing else; it does not ratify the spec\n",
                o.spec_id, o.operator, o.operator_provenance, o.reason
            );
            Answer::new(
                serde_json::to_value(OverrideChangeView {
                    change,
                    r#override: o,
                })
                .unwrap_or_default(),
                Exit::Ok,
                summary,
            )
        }
        Err(e) => journal_error_answer(&e),
    }
}

/// A journal that could not be used (spec 006 section 3.11.8's amendment of
/// 3.11.5): a refusal, a pending line or a write in progress is 2, and a
/// journal that does not verify or disagrees with its authority is 4.
pub fn journal_error_answer(
    e: &statecraft_run::overrides::JournalError,
) -> Answer<serde_json::Value> {
    use statecraft_run::overrides::JournalError;
    let why = match e {
        JournalError::Refused(why) => why.clone(),
        other => other.to_string(),
    };
    if e.is_refusal() {
        Answer::new(
            serde_json::json!({ "refused": why }),
            Exit::Refused,
            format!("refused: {why}\n"),
        )
    } else {
        Answer::new(
            serde_json::json!({ "failed": why }),
            Exit::Failed,
            format!("failed: {why}\n"),
        )
    }
}

/// `override recover <path>`: both files as found, their state and the
/// choices it allows (spec 006 section 3.11.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverReportView {
    /// The repository.
    pub repository: String,
    /// The journal, and its SHA-256 or `absent`.
    pub journal: statecraft_run::overrides::FileFound,
    /// Its complete lines.
    pub journal_lines: u64,
    /// The state authority, and its SHA-256 or `absent`.
    pub authority: statecraft_run::overrides::FileFound,
    /// The count the authority records, where it parsed.
    pub authority_lines: Option<u64>,
    /// The intended line it records.
    pub intended_line: Option<statecraft_run::overrides::Intended>,
    /// The byte length of a torn final line.
    pub torn_bytes: Option<u64>,
    /// The state's word.
    pub state: &'static str,
    /// What it means.
    pub detail: String,
    /// The choices it allows, none where the files agree.
    pub allowed: Vec<statecraft_run::overrides::Choice>,
    /// Whether another process held the repository lock while this was read.
    pub in_progress: bool,
}

/// `override recover <path>`, from what [`statecraft_run::overrides::inspect`]
/// found. 0 where nothing needs recovery, 1 for a state that does, and 2 for
/// an interrupted write while another process holds the lock.
pub fn recover_report_answer(
    repository: &str,
    found: &statecraft_run::overrides::Found,
    busy: bool,
) -> Answer<RecoverReportView> {
    let allowed = found.state.allowed();
    let in_progress = busy
        && matches!(
            found.state,
            statecraft_run::overrides::State::IntentWithoutLine
                | statecraft_run::overrides::State::IntentTorn
                | statecraft_run::overrides::State::Pending
        );
    let mut summary = format!(
        "journal   {} ({})\nauthority {} ({})\nstate     {}: {}\n",
        found.journal.path,
        found.journal.sha256,
        found.authority.path,
        found.authority.sha256,
        found.state.word(),
        found.state.describe()
    );
    let exit = if in_progress {
        summary.push_str("another process holds the repository lock: a write is in progress\n");
        Exit::Refused
    } else if allowed.is_empty() {
        Exit::Ok
    } else {
        let words: Vec<&str> = allowed.iter().map(|c| c.word()).collect();
        summary.push_str(&format!(
            "choices   {}\nrecord one with: override recover {repository} <choice> {} {} \
             <operator> <reason...>\n",
            words.join(", "),
            found.journal.sha256,
            found.authority.sha256
        ));
        Exit::Finding
    };
    Answer::new(
        RecoverReportView {
            repository: repository.to_string(),
            journal: found.journal.clone(),
            journal_lines: found.journal_lines(),
            authority: found.authority.clone(),
            authority_lines: found.authority_lines(),
            intended_line: found.intended().cloned(),
            torn_bytes: found.torn_bytes(),
            state: found.state.word(),
            detail: found.state.describe(),
            allowed,
            in_progress,
        },
        exit,
        summary,
    )
}

/// `override recover <path> <choice> ...`, from what the journal returned.
pub fn recover_answer(
    result: Result<statecraft_run::overrides::Recovered, statecraft_run::overrides::JournalError>,
) -> Answer<serde_json::Value> {
    match result {
        Ok(r) => {
            let mut summary = format!(
                "recorded {} against the state {} (journal {}, authority {})\n",
                r.choice.word(),
                r.found.state,
                r.found.journal,
                r.found.authority
            );
            if let Some(v) = &r.voids {
                summary.push_str(&format!(
                    "voided the pending line {v}; it was never in force\n"
                ));
            }
            if let Some(p) = &r.preserved {
                summary.push_str(&format!(
                    "the journal as found is preserved at {} ({})\n",
                    p.path, p.sha256
                ));
            }
            if matches!(
                r.choice,
                statecraft_run::overrides::Choice::AdoptAsRead
                    | statecraft_run::overrides::Choice::AdoptPrefix
                    | statecraft_run::overrides::Choice::AdoptEmpty
            ) {
                summary.push_str(
                    "the adopted baseline is operator-adopted, not verified; every grant before \
                     this line carries that label\n",
                );
            }
            summary.push_str(&format!("{} override(s) in force\n", r.in_force.len()));
            Answer::new(
                serde_json::to_value(&r).unwrap_or_default(),
                Exit::Ok,
                summary,
            )
        }
        Err(e) => journal_error_answer(&e),
    }
}

/// Another process holds the repository lock (spec 003 section 3.1.4 rule 7):
/// a precondition, so a refusal, and nothing was written.
pub fn lock_busy_answer(detail: &str) -> Answer<String> {
    Answer::new(
        detail.to_string(),
        Exit::Refused,
        format!("refused: {detail}\n"),
    )
}

/// `run reconcile` refused before the run crate was asked: an evidence file
/// that cannot be read, or an attempt the launch records cannot name. A
/// precondition, so exit 2, and nothing was written (spec 006 section 3.11.6).
pub fn reconcile_refused_answer(detail: &str) -> Answer<serde_json::Value> {
    Answer::new(
        serde_json::json!({ "refused": detail }),
        Exit::Refused,
        format!("refused: {detail}\n"),
    )
}

/// `run reconcile`, from what the run crate returned (spec 006 section 3.11.6).
/// A successful answer names every change to the record found while the
/// attempt's process ran (spec 003 section 3.5.1 rule 2).
pub fn reconcile_answer(
    result: Result<
        statecraft_run::reconcile::Reconciliation,
        statecraft_run::reconcile::ReconcileError,
    >,
    audit: Vec<statecraft_run::tamper::AuditFinding>,
) -> Answer<serde_json::Value> {
    use statecraft_run::reconcile::{ProviderStanding, ReconcileError};
    match result {
        Ok(r) => {
            let mut summary = format!("{}\n", r.describe());
            summary.push_str(if r.conclusive() {
                "the attempt is resolved and reads `interrupted`; a later `run` is permitted and \
                 names it\n"
            } else {
                "the attempt stays live and unresolved; `run` stays refused until a later \
                 reconciliation says `confirmed` or `absent`\n"
            });
            if let Some(pid) = r.observed.confirmed_pid {
                summary.push_str(&format!(
                    "process {pid} was confirmed at launch; {}. Reconciling stops nothing\n",
                    match r.observed.provider {
                        Some(ProviderStanding::Another) =>
                            "that id is not this provider's any more, by its start or its boot",
                        Some(ProviderStanding::Unknown(_)) =>
                            "whether it still runs could not be told, and the operator said that \
                             what was found is not the provider",
                        _ => "it does not run now, nor does any process of its group",
                    }
                ));
            }
            for finding in &audit {
                summary.push_str(&format!("audit: {}\n", finding.describe()));
            }
            let mut value = serde_json::to_value(&r).unwrap_or_default();
            value["audit"] = serde_json::to_value(&audit).unwrap_or_default();
            Answer::new(value, Exit::Ok, summary)
        }
        Err(ReconcileError::Provider {
            word,
            pid,
            confirmed_at,
            command,
            why,
        }) => Answer::new(
            serde_json::json!({
                "refused": why,
                "reason": word,
                "pid": pid,
                "confirmedAt": confirmed_at,
                "command": command,
            }),
            Exit::Refused,
            format!("refused: {why}\n"),
        ),
        Err(ReconcileError::Refused(why)) => Answer::new(
            serde_json::json!({ "refused": why }),
            Exit::Refused,
            format!("refused: {why}\n"),
        ),
        Err(e) => Answer::new(
            serde_json::json!({ "failed": e.to_string() }),
            Exit::Failed,
            format!("failed: {e}\n"),
        ),
    }
}
