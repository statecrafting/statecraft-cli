//! A judge session: its settings document, its exchange directory and its
//! launch (spec 082 section 3.3, amending spec 004 section 3.18 rules 1 and 3).
//!
//! A judge session goes through the adapter contract and the supervised
//! launch an attempt's session goes through, with the differences section 3.3
//! lists, each enforced here by its mechanism:
//!
//! - It cannot change the candidate: it is admitted by
//!   [`crate::confinement::admit_reading`], whose writable roots are the
//!   launch's own temporary directory, which holds the provider's per-run
//!   configuration directory, and the gate log, and no Git root.
//! - It is offered no tool that writes or executes: the request and the
//!   invocation are restricted to the adapter's reading class, and the init
//!   event's tool set is checked before anything else of the session is read
//!   ([`crate::restricted::supervise_restricted`], spec 089 section 3.3).
//! - It holds no grant: its settings document is the deny floor and the run's
//!   hooks, with no permission mode ([`settings_document`]).
//! - It is not the builder: nothing resumes a session, and the per-run
//!   provider configuration directory is created empty by the admission.
//! - It reads its inputs: the launch adds its own session directory, and no
//!   other, by the provider's additional-directory argument (spec 103).
//!
//! The inputs are written into the session's exchange directory before the
//! admission, inside the attempt's exchange directory, which the session reads
//! and in which it creates nothing. Nothing here reads a verdict: the session's
//! end is handed back as the supervisor observed it.

use crate::restricted::{RestrictedFailure, supervise_restricted};
use statecraft_adapter::capabilities::ToolClasses;
use statecraft_adapter::capability::{Capability, Requested};
use statecraft_adapter::environment::ChildEnvironment;
use statecraft_adapter::manifest::Manifest;
use statecraft_adapter::protocol::{AttemptIdentity, Request};
use statecraft_adapter::supervisor::{Control, Watch};
use statecraft_adapter_claude_code::ProviderEvent;
use statecraft_adapter_claude_code::spawn::Invocation;
use std::path::{Path, PathBuf};

/// The directory of an attempt's exchange directory that holds one directory
/// per judge session.
pub const DIRECTORY: &str = "judges";

/// A judge session's settings document: the deny floor and, where the run
/// registered any, its hooks, and no permission mode. Spec 078's grant is for
/// a session whose workspace is writable.
#[must_use]
pub fn settings_document(hooks: Option<serde_json::Value>) -> String {
    let mut document = crate::session::payload();
    if let Some(hooks) = hooks {
        document["hooks"] = hooks;
    }
    format!(
        "{}\n",
        serde_json::to_string_pretty(&document).expect("a Value serializes")
    )
}

/// Where a judge session's exchange directory is, inside its attempt's.
#[must_use]
pub fn session_directory(attempt_exchange: &Path, name: &str) -> PathBuf {
    attempt_exchange.join(DIRECTORY).join(name)
}

/// What one judge session is launched with.
pub struct Judge<'a> {
    /// The product home.
    pub home: &'a Path,
    /// The operator's checkout, read-only to the session.
    pub target: &'a Path,
    /// The attempt's workspace: the session's working directory, readable
    /// and not writable.
    pub workspace: &'a Path,
    /// The run's base revision.
    pub base_commit: &'a str,
    /// The attempt's exchange directory, readable to the session.
    pub attempt_exchange: &'a Path,
    /// The protected launch records directory.
    pub records: &'a Path,
    /// The session's directory name, fresh for each session.
    pub name: &'a str,
    /// The inputs, by file name.
    pub inputs: &'a [(String, Vec<u8>)],
    /// The prompt.
    pub prompt: Vec<u8>,
    /// The run's hooks, where it registered any.
    pub hooks: Option<serde_json::Value>,
    /// The run's gate log, where the hooks hold the session's tool calls.
    pub gate: Option<&'a Path>,
    /// The constructed environment, before the admission's variables.
    pub environment: ChildEnvironment,
    /// The provider program, resolved.
    pub program: &'a Path,
    /// The child's `PATH`.
    pub path: &'a str,
    /// The executable the confinement's self-test runs.
    pub probe_executable: &'a Path,
    /// The adapter's manifest.
    pub manifest: &'a Manifest,
    /// The adapter's tool classes.
    pub classes: &'a ToolClasses,
    /// Whether the adapter takes a per-run configuration directory.
    pub per_run_config_dir: bool,
    /// The session's deadline.
    pub deadline_seconds: u64,
    /// The run.
    pub run_id: &'a str,
    /// The attempt the candidate belongs to.
    pub attempt: u32,
    /// Set when the session is to stop before its deadline: a question
    /// judge's question stopped waiting, or its attempt ended (spec 100
    /// section 3.3). `None` for a review judge.
    pub cancel: Option<&'a std::sync::atomic::AtomicBool>,
}

/// Why no session was started: the confinement or the adapter's preflight
/// refused, before anything was spawned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotLaunched {
    /// `boundary-unavailable` or `adapter-preflight`.
    pub reason: &'static str,
    /// What refused.
    pub detail: String,
}

/// A judge session's end, as its supervisor observed it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ended {
    /// The session identity the init event reported.
    pub session: Option<String>,
    /// The model the init event reported.
    pub model: Option<String>,
    /// It ended with a completed turn, by the supervisor's observation and
    /// the provider's claim both.
    pub completed: bool,
    /// The deadline ended it.
    pub timed_out: bool,
    /// The supervisor counted a refusal, or a write request a tamper check
    /// finds, for the session.
    pub refused: bool,
    /// The text of its last assistant message, where it sent one.
    pub final_message: Option<String>,
    /// The cost the provider reported, if it reported one.
    pub cost: Option<serde_json::Value>,
    /// The tool set the init event reported.
    pub applied: Option<serde_json::Value>,
    /// The supervisor's observed outcome, and the provider's claim beside
    /// it, where the session was spawned.
    pub outcome: Option<serde_json::Value>,
    /// Why the launch failed or the session was stopped, where it was: a
    /// failure to launch, or `tool-set-exceeded` with the offending names.
    pub failure: Option<String>,
    /// The directory the launch granted the session read access to: its own
    /// session directory, and nothing else (spec 103 section 3.1).
    pub granted_directory: Option<PathBuf>,
}

/// The session's init facts and its last message, read as they pass.
#[derive(Default)]
struct Reading<'a> {
    session: Option<String>,
    model: Option<String>,
    message: Option<String>,
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
}

impl Watch<(usize, ProviderEvent)> for Reading<'_> {
    fn spawned(&mut self, _pid: u32) -> Result<(), String> {
        Ok(())
    }

    fn poll(&mut self) -> Control {
        if self
            .cancel
            .is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst))
        {
            return Control::Stop("the question this judge was asked about stopped waiting".into());
        }
        Control::Continue
    }

    fn event(&mut self, event: &(usize, ProviderEvent)) -> Control {
        match &event.1 {
            ProviderEvent::System(system) if system.is_init() => {
                self.session.clone_from(&system.session_id);
                self.model.clone_from(&system.model);
            }
            ProviderEvent::Assistant(message) => {
                let text: Vec<&str> = message
                    .message
                    .get("content")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|b| b.get("type").and_then(serde_json::Value::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(serde_json::Value::as_str))
                    .collect();
                if !text.is_empty() {
                    self.message = Some(text.concat());
                }
            }
            _ => {}
        }
        Control::Continue
    }
}

fn refused(reason: &'static str, detail: impl ToString) -> NotLaunched {
    NotLaunched {
        reason,
        detail: detail.to_string(),
    }
}

/// Write the inputs, admit the reading confinement, and launch and supervise
/// one judge session restricted to the reading class.
///
/// # Errors
///
/// [`NotLaunched`] when the session's directory cannot be written, the
/// adapter's preflight refuses or the confinement cannot be admitted. A
/// session that was spawned, or whose spawn failed, is an [`Ended`].
pub fn launch(judge: Judge<'_>) -> Result<Ended, NotLaunched> {
    let unavailable = |e: String| refused("boundary-unavailable", e);
    let directory = session_directory(judge.attempt_exchange, judge.name);
    std::fs::create_dir_all(directory.parent().unwrap_or(judge.attempt_exchange))
        .map_err(|e| unavailable(e.to_string()))?;
    std::fs::create_dir(&directory).map_err(|e| {
        unavailable(format!(
            "the session's exchange directory {}: {e}",
            directory.display()
        ))
    })?;
    for (name, bytes) in judge.inputs {
        std::fs::write(directory.join(name), bytes).map_err(|e| unavailable(e.to_string()))?;
    }
    let request = Request {
        workspace: judge.workspace.to_path_buf(),
        base_commit: judge.base_commit.to_string(),
        prompt: judge.prompt,
        capabilities: Requested::none()
            .requiring(Capability::StructuredRefusals)
            .preferring(Capability::CostReport),
        deadline_seconds: judge.deadline_seconds,
        attempt: AttemptIdentity {
            run_id: judge.run_id.to_string(),
            number: judge.attempt,
        },
        context: None,
        documentation: None,
        restricted_to_reading: false,
    }
    .restrict_to_reading();
    let negotiation = statecraft_adapter::supervisor::preflight(
        judge.manifest,
        &request.capabilities,
        &judge.environment,
    )
    .map_err(|e| refused("adapter-preflight", e))?;
    let admitted = crate::confinement::admit_reading(
        crate::confinement::Roots {
            home: judge.home,
            target: judge.target,
            workspace: judge.workspace,
            exchange: judge.attempt_exchange,
            records: judge.records,
            gate: judge.gate,
            questions: None,
            git_writes: Vec::new(),
            provider: judge.per_run_config_dir,
            authenticated: true,
            credential: None,
            witness: false,
        },
        judge.probe_executable,
        judge.path,
    )
    .map_err(unavailable)?;
    admitted
        .boundary
        .resolve(judge.program, judge.path)
        .map_err(|e| unavailable(e.to_string()))?;
    let mut environment = judge.environment;
    environment.variables.extend(admitted.variables.clone());
    environment.confinement = Some(std::sync::Arc::clone(&admitted.boundary));
    let floor: Vec<String> = crate::settings::DENY_FLOOR
        .iter()
        .map(|r| (*r).to_string())
        .collect();
    // Spec 103 section 3.1: the inputs are outside the working directory,
    // and a session with no permission mode is denied a read there unless
    // the launch adds the directory. Exactly its own, as the prompt names it.
    let mut invocation = Invocation::new(&judge.program.display().to_string(), &floor, None)
        .restricted_to_reading(judge.classes)
        .with_additional_directory(&directory);
    if let Some(hooks) = judge.hooks.clone() {
        invocation = invocation.with_hooks(hooks);
    }
    let invocation = invocation
        .with_settings_document(settings_document(judge.hooks))
        .map_err(|e| refused("adapter-preflight", e))?;

    let mut reading = Reading {
        cancel: judge.cancel,
        ..Reading::default()
    };
    let supervised = supervise_restricted(
        &invocation,
        &request,
        &environment,
        &negotiation.granted,
        judge.classes,
        &directory,
        &mut reading,
    );
    admitted.revoke_provider_gateway();
    let mut ended = Ended {
        session: reading.session,
        model: reading.model,
        final_message: reading.message,
        granted_directory: Some(directory.clone()),
        ..Ended::default()
    };
    match supervised {
        Ok(session) => {
            let execution = &session.execution;
            let termination = execution.termination();
            ended.completed = termination.observed == statecraft_run::attempt::Outcome::Completed
                && termination.adapter_claimed == statecraft_run::attempt::Outcome::Completed;
            ended.timed_out = execution.supervised.timed_out;
            ended.outcome = Some(serde_json::json!({
                "observed": termination.observed.word(),
                "adapterClaimed": termination.adapter_claimed.word(),
                "streamError": execution.supervised.stream_error.as_ref().map(ToString::to_string),
            }));
            ended.applied = serde_json::to_value(&session.applied.applied).ok();
            ended.cost = execution
                .result
                .as_ref()
                .and_then(|r| r.total_cost_usd)
                .map(|usd| serde_json::json!({ "usd": usd }));
            let record = admitted.boundary.record();
            let forbidden: Vec<PathBuf> = record
                .policy
                .inaccessible
                .iter()
                .chain(&record.policy.readonly)
                .cloned()
                .collect();
            let writable: Vec<PathBuf> = record
                .policy
                .writable
                .iter()
                .map(|g| g.path.clone())
                .collect();
            let protected =
                statecraft_run::tamper::Protected::new(judge.home, &forbidden, &writable);
            let tampered = match &execution.write_requests {
                Ok(requests) => !protected.judge(judge.workspace, requests).is_empty(),
                Err(_) => false,
            };
            ended.refused = tampered
                || !statecraft_adapter::protocol::refusals(&execution.supervised.events).is_empty();
        }
        Err(RestrictedFailure::Exceeded {
            exceeded, applied, ..
        }) => {
            ended.applied = applied.and_then(|a| serde_json::to_value(&a.applied).ok());
            ended.failure = Some(exceeded.to_string());
        }
        Err(RestrictedFailure::Launch(e)) => {
            ended.failure = Some(format!("the judge session could not be launched: {e}"));
        }
    }
    Ok(ended)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Spec 100 section 3.3: a question judge whose question stopped
    /// waiting is stopped at the supervisor's next poll; a review judge,
    /// given no cancel, never is.
    #[test]
    fn a_cancelled_judge_is_stopped_at_the_next_poll() {
        let cancel = AtomicBool::new(false);
        let mut reading = Reading {
            cancel: Some(&cancel),
            ..Reading::default()
        };
        assert_eq!(reading.poll(), Control::Continue);
        cancel.store(true, Ordering::SeqCst);
        assert!(matches!(reading.poll(), Control::Stop(_)));
        assert_eq!(Reading::default().poll(), Control::Continue);
    }
}
