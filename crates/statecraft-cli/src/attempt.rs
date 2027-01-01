//! The attempt helpers `run` and `startup trial` share (spec 040 slice 2):
//! what an attempt asks of its session, what a trial carries through it,
//! the startup record finalized after it, and the conclusion recorded and
//! answered. Moved from the binary unchanged in behavior; each returns its
//! answer or value and prints nothing.

use crate::application::Response;
use crate::render::Answer;
use crate::slice;
use statecraft_environment::time::Clock;
use statecraft_run::record::Chain;

/// What an attempt asks of its session. `run` asks for its unit of work; the
/// managed-startup trial asks for the sentinel read (spec 002 section 3.33
/// rule 30), and nothing else differs.
pub struct AttemptPlan {
    /// The spec the run is for, which its id need not be (spec 154 section
    /// 3.11). The trial has none.
    pub spec: Option<String>,
    /// The prompt the session is given.
    pub prompt: Vec<u8>,
    /// The turn cap, if any.
    pub max_turns: Option<u32>,
    /// The session deadline, in seconds. For a unit of work this is the
    /// default budget until the work order is resolved, and the launch then
    /// uses the order's budget (spec 080 section 3.7).
    pub deadline_seconds: u64,
    /// How the unit of work was admitted, written into the intent (spec 003
    /// section 3.1.4 rule 5). The trial is not a unit of work and has none.
    pub admission: Option<statecraft_run::work::Admission>,
    /// The planning reading of the command coverage (spec 004 section 3.17
    /// rule 4). The trial has no spec, so none, and its coverage is
    /// `not-applicable`.
    pub planned: Option<statecraft_adapter::coverage::Coverage>,
    /// The repository lock `run` took before it read the override journal
    /// (spec 003 section 3.1.5 rule 8). The trial takes its own. Shared, so
    /// a spec 048 operation that launches keeps holding it after the launch
    /// until its own outcome is durable.
    pub held: Option<std::sync::Arc<statecraft_run::lock::Held>>,
    /// The revision the workspace is prepared at: `HEAD`, or for an admitted
    /// spec 027 proposal the commit its fresh observation read.
    pub base: String,
    /// The spec 027 proposal whose admission this attempt is, written into
    /// the intent.
    pub proposal: Option<String>,
    /// Whether witness capture is requested or required (spec 013 section
    /// 3.7): `run --witness` and `run --require-witness`.
    pub witness: statecraft_adapter::witness::posture::Requirement,
    /// The spec 019 task file `run --context` names: its packets are
    /// assembled, retained and composed into the attempt's manifest before
    /// the intent, and delivered beside the prompt.
    pub context: Option<std::path::PathBuf>,
    /// What `run` was told about its work order (spec 080 section 3.1). The
    /// order itself is resolved under the repository lock, from these and
    /// from what the run's earlier attempts record, and written into the
    /// intent. The trial is not a unit of work and has none.
    pub choices: Option<statecraft_run::work_order::Choices>,
    /// What the intent records about a spec 082 rework, for an attempt that
    /// is one.
    pub rework: Option<serde_json::Value>,
    /// What the intent records about a spec 131 revision of a returned
    /// draft, for an attempt that is one.
    pub revise: Option<serde_json::Value>,
    /// The trace context of the `loop run` that started this run (spec 097
    /// section 3.6 rule 2), used only when the run has none recorded and the
    /// caller gave none.
    pub from_loop: Option<statecraft_trace::context::TraceContext>,
    /// `run --discard-work` (spec 214 section 3.2). No other start sets it.
    pub discard_work: bool,
    /// The delegation `run --delegation` named (spec 154 section 3.1). A later
    /// attempt reads it from the run's record and needs none here.
    pub delegation: Option<String>,
}

/// The paragraph a `run` attempt's prompt carries after spec 084's (spec 085
/// section 3.1), ending with spec 160 section 3.1's sentence. It saves an attempt acceptance would refuse; it bounds
/// nothing, because spec 005 section 3.3 reads the candidate's diff whatever
/// the session was told.
pub const FRONT_MATTER: &str =
    "Do not edit the front matter of any spec (the block between its first two
`---` lines) or the commands in a `verify:cli` block. You may edit a spec's
body, for example to record a decision the spec left open. Whether the spec
is marked complete is decided after your work is accepted. If the work
cannot be done without such an edit, say so in your final message.
Record what you built in the body of the spec you are implementing, for
example as a dated entry among its resolved decisions: a change to code
with no edit to a spec that owns it is refused by the repository's
coupling check.";

/// The prompt of a `run` attempt: spec 084's sentence and paragraph, then
/// [`FRONT_MATTER`].
#[must_use]
pub fn run_prompt(spec_id: &str) -> String {
    format!("{}\n{FRONT_MATTER}\n", crate::candidate::prompt(spec_id))
}

impl AttemptPlan {
    /// What `run` asks: its unit of work.
    pub fn work_order(
        spec_id: &str,
        admission: statecraft_run::work::Admission,
        planned: statecraft_adapter::coverage::Coverage,
        held: std::sync::Arc<statecraft_run::lock::Held>,
    ) -> Self {
        Self {
            spec: Some(spec_id.to_string()),
            // Spec 084 section 3.8: the fixed paragraph follows the sentence;
            // spec 085 section 3.1's follows it.
            prompt: run_prompt(spec_id).into_bytes(),
            max_turns: None,
            deadline_seconds: statecraft_run::work_order::DEFAULT_BUDGET_SECONDS,
            admission: Some(admission),
            planned: Some(planned),
            held: Some(held),
            base: "HEAD".to_string(),
            proposal: None,
            witness: statecraft_adapter::witness::posture::Requirement::DEFAULT,
            context: None,
            choices: Some(statecraft_run::work_order::Choices::default()),
            rework: None,
            revise: None,
            from_loop: None,
            discard_work: false,
            delegation: None,
        }
    }

    /// What the managed-startup trial asks: the sentinel read.
    pub fn trial(deadline_seconds: u64) -> Self {
        Self {
            spec: None,
            prompt: statecraft_home::trial::prompt().into_bytes(),
            max_turns: Some(statecraft_home::trial::MAX_TURNS),
            deadline_seconds,
            admission: None,
            planned: None,
            held: None,
            base: "HEAD".to_string(),
            proposal: None,
            witness: statecraft_adapter::witness::posture::Requirement::DEFAULT,
            context: None,
            choices: None,
            rework: None,
            revise: None,
            from_loop: None,
            discard_work: false,
            delegation: None,
        }
    }
}

/// What a trial carries through its attempt, filled in as the launch goes.
pub struct TrialRun {
    /// Live or synthetic.
    pub origin: statecraft_home::trial::Origin,
    /// The session deadline, in seconds.
    pub deadline_seconds: u64,
    /// The sentinel the session is asked to read.
    pub sentinel: Option<statecraft_home::trial::Sentinel>,
    /// The provider version the probe read.
    pub probed_version: Option<String>,
    /// The settings file the launch wrote.
    pub settings_written: Option<String>,
    /// The stream entries the trial judges.
    pub entries: Vec<statecraft_home::trial::Entry>,
    /// The admission decision point, if reached.
    pub decision: Option<statecraft_home::trial::DecisionPoint>,
    /// How the process ended.
    pub process: statecraft_home::trial::ProcessEnd,
}

/// Judge and record a concluded trial, and answer it (spec 002 section 3.33).
pub fn trial_conclusion(
    places: &statecraft_home::launch::Places,
    concluded: &statecraft_run::session::Concluded,
    t: TrialRun,
) -> Answer<slice::TrialView> {
    use statecraft_home::trial;
    let attempt = statecraft_home::launch::AttemptIdentity {
        run_id: concluded.run_id.clone(),
        attempt: concluded.attempt,
    };
    let fact = statecraft_home::launch::AttemptFact {
        number: concluded.attempt,
        outcome: Some(concluded.outcome.word().to_string()),
    };
    let inspect = || {
        statecraft_home::launch::inspect(
            places,
            &attempt.run_id,
            Some(attempt.attempt),
            std::slice::from_ref(&fact),
        )
    };
    let mut not_stored = None;
    match (&t.sentinel, inspect()) {
        (None, _) => {}
        (Some(sentinel), Ok(before)) => {
            let facts = trial::Facts {
                version: trial::TRIAL_VERSION,
                origin: t.origin,
                attempt: attempt.clone(),
                deadline_seconds: t.deadline_seconds,
                max_turns: trial::MAX_TURNS,
                prompt: trial::prompt(),
                sentinel: sentinel.clone(),
                settings_written: t.settings_written,
                probed_version: t.probed_version,
                entries: t.entries,
                decision: t.decision,
                process: t.process,
            };
            match attempt.locate(places) {
                Ok(paths) => {
                    let gate = trial::read_gate(&paths);
                    let judgement = trial::judge(
                        &facts,
                        before.admission.as_deref(),
                        before
                            .intent
                            .as_ref()
                            .and_then(|i| i.required_harness.as_deref()),
                        &gate,
                        before.verdict,
                    );
                    if let Err(e) =
                        trial::write(&paths, &trial::TrialRecord::new(facts, gate, judgement))
                    {
                        not_stored = Some(format!("the trial's record could not be written: {e}"));
                    }
                }
                Err(e) => {
                    not_stored = Some(format!("the trial's record was not written: {e}"));
                }
            }
        }
        (Some(_), Err(e)) => {
            not_stored = Some(format!(
                "the attempt's records could not be read to judge the trial: {e}"
            ));
        }
    }
    slice::trial_answer(concluded, inspect(), t.sentinel.is_some(), not_stored)
}

/// A run attempt that never reached its launch: no record to write.
pub fn unlaunched(managed: bool, error: Option<String>) -> statecraft_home::launch::RunStartup {
    statecraft_home::launch::RunStartup {
        managed,
        error,
        ..statecraft_home::launch::RunStartup::unmanaged()
    }
}

/// The adapter name a manifest declares.
pub fn manifest_adapter_name(manifest: &statecraft_adapter::manifest::Manifest) -> String {
    manifest.adapter.clone()
}

/// The provider version the stream's init event reported.
pub fn provider_version(
    execution: &statecraft_adapter_claude_code::execution::Execution,
) -> Option<String> {
    execution
        .supervised
        .events
        .iter()
        .find_map(|event| match event {
            statecraft_adapter::protocol::Event::Init {
                provider_version, ..
            } => Some(provider_version.clone()),
            _ => None,
        })
}

/// What finalizing an attempt's startup evidence produced, for the record and
/// for the answer.
pub struct Finalized {
    /// The run's startup.
    pub run: statecraft_home::launch::RunStartup,
    /// The detail recorded with the outcome.
    pub detail: serde_json::Value,
    /// The guard and reason, when the record refuses the attempt.
    pub refusal: Option<(&'static str, String)>,
    /// Spec 099 section 3.4: the governed calls the record says ran without
    /// a gate verdict, for the evidence records naming them.
    pub bypassed: Option<statecraft_home::hook_failure::Bypassed>,
    /// Spec 115 section 3.2: the governed calls without a verdict the
    /// provider rejected before its hooks, for the evidence records naming
    /// them.
    pub rejected: Option<statecraft_home::hook_failure::PreHookRejected>,
}

/// Write the attempt's record (spec 002 section 3.31), or say why it was not
/// stored. The judgement is the library's; this places its answer.
pub fn finalize_startup(
    clock: &dyn Clock,
    places: &statecraft_home::launch::Places,
    layout: &statecraft_home::home::Layout,
    manifest: Option<&statecraft_environment::manifest::Manifest>,
    prepared: Option<&statecraft_home::launch::Prepared>,
    launch: &statecraft_home::launch::Launch<'_>,
    watched: &statecraft_home::launch::Watched,
) -> Finalized {
    let (Some(manifest), Some(prepared)) = (manifest, prepared) else {
        return Finalized {
            run: statecraft_home::launch::RunStartup::unmanaged(),
            detail: serde_json::json!({ "managed": false }),
            refusal: None,
            bypassed: None,
            rejected: None,
        };
    };
    let launched = watched.spawned.is_some();
    let admission = watched.admission.as_ref().map(|a| {
        format!(
            "{} at {}: {}",
            a.decision.describe(),
            a.decided_at,
            a.reason
        )
    });
    let now = statecraft_environment::time::rfc3339_utc(clock.now_unix());
    match statecraft_home::launch::finalize(
        places, layout, manifest, prepared, launch, watched, &now,
    ) {
        Ok((record, path)) => {
            let harness = record.launch.as_ref().map(|l| l.harness.describe());
            let refusal = statecraft_home::launch::refuses_the_attempt(&record);
            Finalized {
                detail: serde_json::json!({
                    "managed": true,
                    "intent": prepared.path.display().to_string(),
                    "intentDigest": prepared.digest,
                    "record": path.display().to_string(),
                    "observed": harness,
                    "standing": record.standing.word(),
                    "admission": watched.admission,
                    "spawnConfirmed": watched.spawned.is_some() && watched.confirmation_error.is_none(),
                }),
                run: statecraft_home::launch::RunStartup {
                    managed: true,
                    launched,
                    intent: Some(prepared.path.display().to_string()),
                    record: Some(path.display().to_string()),
                    verdict: None,
                    observed: harness,
                    admission,
                    error: None,
                },
                refusal,
                bypassed: record.launch.as_ref().and_then(|l| l.gate_bypassed.clone()),
                rejected: record
                    .launch
                    .as_ref()
                    .and_then(|l| l.pre_hook_rejected.clone()),
            }
        }
        Err(e) => Finalized {
            detail: serde_json::json!({
                "managed": true,
                "intent": prepared.path.display().to_string(),
                "intentDigest": prepared.digest,
                "record": serde_json::Value::Null,
                "notStored": e.to_string(),
            }),
            run: statecraft_home::launch::RunStartup {
                managed: true,
                launched,
                intent: Some(prepared.path.display().to_string()),
                record: None,
                verdict: None,
                observed: None,
                admission,
                error: Some(format!("the startup record could not be written: {e}")),
            },
            refusal: None,
            bypassed: None,
            rejected: None,
        },
    }
}

/// Conclude an attempt and answer it: the three calls spec 006 section 3.11
/// leaves to the caller share this one conclusion, and each argument is a
/// different fact it records.
#[allow(clippy::too_many_arguments)]
pub fn conclude(
    clock: &dyn Clock,
    chain: &mut Chain,
    places: &statecraft_home::launch::Places,
    session: &statecraft_run::session::Session,
    boundary: Option<&statecraft_home::confinement::Admission>,
    termination: impl Into<statecraft_run::session::Termination>,
    accounting: &statecraft_run::refusal::Accounting,
    mut detail: serde_json::Value,
    mut startup: statecraft_home::launch::RunStartup,
    contract: &statecraft_run::contract::Binding,
    trial: Option<TrialRun>,
) -> Response {
    // Spec 051 section 3.2: the attempt has an outcome, so a copy of its
    // gateway token the child made is refused from here on.
    if let Some(boundary) = boundary {
        boundary.revoke_provider_gateway();
    }
    let termination: statecraft_run::session::Termination = termination.into();
    // Spec 101 section 3.3: the record names where the operator's token came
    // from, by class only, and a refused launch drops a cached helper token.
    if let Some(boundary) = boundary {
        if let Some(backend) = boundary.credential_backend() {
            detail["credentialBackend"] = serde_json::Value::from(backend.word());
        }
        if termination.observed == statecraft_run::attempt::Outcome::Refused {
            boundary.forget_cached_token();
        }
    }
    let mut accounting = accounting.clone();
    // Spec 013 section 3.7: every attempt records exactly one witness
    // posture. A caller that started no sidecar leaves it to the default,
    // which is what an attempt that requested none is.
    if detail.get("witnessPosture").is_none() {
        detail["witnessPosture"] = serde_json::Value::from(
            statecraft_adapter::witness::WitnessPosture::WitnessNotRequested.word(),
        );
    }
    detail["privateReferenceCleanup"] = match boundary.map_or_else(
        || Ok(Vec::new()),
        |boundary| statecraft_home::confinement::remove_extra_refs(boundary, &session.run_id),
    ) {
        Ok(removed) => serde_json::json!({ "removed": removed }),
        Err(error) => {
            accounting.observe(statecraft_run::refusal::RefusalEvent {
                guard: "private-reference-cleanup".into(),
                detail: error.clone(),
            });
            serde_json::json!({ "refused": error })
        }
    };
    // Spec 084 section 3.1: a `run` attempt that completes has its candidate
    // built here, after the import and the reference cleanup above and before
    // the outcome is appended. The trial is not a unit of work and has none.
    // Spec 093 section 3.4: the base of the workspace's latest recorded
    // preparation, which is the first attempt's until one is re-prepared.
    let prepared_base = statecraft_run::session::prepared_base(chain, &session.run_id)
        .unwrap_or_else(|| session.base_commit.clone());
    // The adapter's posture carries this member as text or as null
    // (`surviving_processes: Option<String>`), never as a list. Null is the
    // only value that says every process ended; any other value, of whatever
    // shape, withholds the build.
    let survivors = detail
        .pointer("/execution/survivingProcesses")
        .filter(|v| !v.is_null())
        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string));
    let builds = trial.is_none();
    let mut candidate = || {
        builds.then(|| {
            crate::candidate::build(&crate::candidate::Attempt {
                target: &places.target,
                workspace: &session.workspace.path,
                run_id: &session.run_id,
                number: session.attempt,
                base: &session.base_commit,
                prepared_base: &prepared_base,
                survivors: survivors.clone(),
            })
        })
    };
    match statecraft_run::session::conclude_with_candidate(
        chain,
        &places.target,
        session,
        termination,
        &accounting,
        detail,
        clock,
        &mut candidate,
    ) {
        Ok(concluded) => {
            if let Some(t) = trial {
                return trial_conclusion(places, &concluded, t).erase();
            }
            let account = statecraft_acceptance::suite::fold(&session.run_id, &chain.entries());
            // The verdict is read back from what was written, beside the
            // outcome just recorded, so the answer is the persisted judgement
            // and not the one this process happened to hold (002 section 3.31
            // rule 21).
            if startup.managed {
                let fact = statecraft_home::launch::AttemptFact {
                    number: concluded.attempt,
                    outcome: Some(concluded.outcome.word().to_string()),
                };
                match statecraft_home::launch::inspect(
                    places,
                    &concluded.run_id,
                    Some(concluded.attempt),
                    &[fact],
                ) {
                    Ok(shown) => startup.verdict = Some(shown.verdict),
                    Err(e) if startup.error.is_none() => {
                        startup.error =
                            Some(format!("the startup records could not be read back: {e}"));
                    }
                    Err(_) => {}
                }
            }
            let mut answer = slice::run_answer_with_posture(concluded, account.posture, startup);
            // Spec 003 section 3.1.3: what this attempt was bound to, as its
            // intent records it.
            answer.value.contract = Some(contract.clone());
            answer
                .summary
                .push_str(&format!("contract  {}\n", contract.describe()));
            answer.erase()
        }
        Err(e) => slice::session_error_answer(&e).erase(),
    }
}

#[cfg(test)]
mod tests {
    /// Spec 085 section 3.1: the run's prompt carries the fixed paragraph,
    /// after spec 084's.
    #[test]
    fn the_run_prompt_carries_the_front_matter_paragraph_after_the_work() {
        let prompt = super::run_prompt("107-x");
        assert!(
            prompt.starts_with(&crate::candidate::prompt("107-x")),
            "{prompt}"
        );
        assert!(
            prompt.ends_with(&format!("{}\n", super::FRONT_MATTER)),
            "{prompt}"
        );
        assert!(prompt.contains(
            "Do not edit the front matter of any spec (the block between its first two\n`---` lines)"
        ));
        assert!(prompt.contains(
            "If the work\ncannot be done without such an edit, say so in your final message."
        ));
    }

    /// Spec 160 section 3.1, the sentence that closes the paragraph.
    const RECORD: &str = "Record what you built in the body of the spec you are implementing, for
example as a dated entry among its resolved decisions: a change to code
with no edit to a spec that owns it is refused by the repository's
coupling check.";

    /// Spec 160 V-1: the run prompt and a rework prompt (spec 082) both carry
    /// the paragraph, after spec 084's sentence and paragraph, ending with
    /// the sentence.
    #[test]
    fn the_run_and_rework_prompts_end_the_paragraph_with_the_record_sentence() {
        assert!(super::FRONT_MATTER.ends_with(RECORD));
        assert!(super::FRONT_MATTER.starts_with("Do not edit the front matter of any spec"));
        let work = crate::candidate::prompt("160-x");
        let run = super::run_prompt("160-x");
        assert_eq!(run, format!("{work}\n{}\n", super::FRONT_MATTER));
        let rework = statecraft_run::rework::Rework {
            decision: "decision-1".to_owned(),
            findings: vec!["finding-1".to_owned()],
            block: "The reviewer held the change.\n".to_owned(),
            block_digest: String::new(),
        };
        let reworked = rework.prompt(&run);
        assert!(reworked.starts_with(&run), "{reworked}");
        let at = reworked.find(super::FRONT_MATTER).expect("the paragraph");
        assert!(at > reworked.find(&work).expect("the work"), "{reworked}");
        assert!(reworked.contains(&format!("{RECORD}\n")), "{reworked}");
    }
}
