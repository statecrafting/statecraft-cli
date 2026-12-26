//! Connect the native stream to the existing mapping without teaching the
//! generic protocol a provider's spelling. Spec 004 sections 3.9 to 3.13.

use crate::Invocation;
use crate::outcome::TerminalReading;
use crate::stream::{MapError, ProviderEvent, ResultEvent, map_stream_delivered};
use statecraft_adapter::capability::Capability;
use statecraft_adapter::environment::ChildEnvironment;
use statecraft_adapter::protocol::{Classification, Request, StreamError};
use statecraft_adapter::supervisor::{Supervised, Unwatched, Watch, supervise_watched};
use statecraft_run::attempt::Outcome;
use std::path::Path;

/// A native execution mapped onto the generic seam, with its terminal evidence.
#[derive(Debug)]
pub struct Execution {
    /// Mapped events and process diagnostics, including a mapped outcome.
    pub supervised: Supervised,
    /// The existing outcome bridge's reading, separate from the provider claim.
    pub terminal: Option<TerminalReading>,
    /// The terminal fields as read, also retained for an unmapped terminal state.
    pub result: Option<ResultEvent>,
    /// A settings cleanup failure, retained beside any terminal evidence.
    pub settings_cleanup_error: Option<String>,
    /// Every `hook_response` the stream carried, in the order read.
    ///
    /// Spec 004 section 5, 2026-09-22: handed over for spec 002 section 3.31,
    /// which judges them. Nothing here reads what a hook printed.
    pub hook_responses: Vec<HookResponse>,
    /// The session id the init event reported, where one was read.
    pub session_id: Option<String>,
    /// The exact bytes the settings file held when the process was spawned,
    /// read back from that file after it was written. What this adapter
    /// supplied, as opposed to what it was asked to supply.
    pub settings_written: Vec<u8>,
    /// Every file-write request the session's structured stream carried,
    /// classified by what the stream says became of it (spec 003 section
    /// 3.5.1 rule 1, first kind). `Err` when the stream could not be mapped
    /// or a request could not be read, so the kind is unknown.
    pub write_requests: Result<Vec<statecraft_run::tamper::Requested>, String>,
    /// The permission mode this attempt was granted and the one the
    /// provider's init event reported (spec 078 section 3.3). The attempt's
    /// posture states it; [`Execution::evidence`] does not repeat it.
    pub permission_mode: PermissionMode,
    /// Every tool call the stream's assistant events request, in stream
    /// order, by identity and tool (spec 099 section 3.4). `Err` when a tool
    /// use could not be read or the stream was not mapped.
    pub tool_calls: Result<Vec<statecraft_adapter::hook_class::Call>, String>,
    /// Where the outcome is `refused` because the terminal's denial entries
    /// made it so and nothing else did, each denial's call identity and the
    /// outcome without them (spec 080 section 3.5). Handed to the run
    /// supervisor through [`Execution::termination`]; cleared when anything
    /// else refuses or interrupts the session.
    pub denials_only: Option<statecraft_run::refusal::ProviderDenials>,
}

/// The guard a session that did not run under its granted permission mode is
/// refused under (spec 078 section 3.3).
pub const PERMISSION_MODE_GUARD: &str = "permission-mode";

pub use statecraft_adapter::posture::PermissionMode;

/// The tools whose documented input names a file the tool writes, and the
/// field that names it (spec 003 section 3.5.1 rule 1, first kind).
pub const FILE_WRITE_TOOLS: [(&str, &str); 4] = [
    ("Write", "file_path"),
    ("Edit", "file_path"),
    ("MultiEdit", "file_path"),
    ("NotebookEdit", "notebook_path"),
];

/// Every file-write request in `events`, each classified: refused when the
/// terminal denials name it or a result note says it did not execute,
/// executed when a result answers it without error, and unresolved otherwise.
/// A tool use that cannot be read, or a write tool whose target field is not
/// a string, is an error rather than skipped.
pub fn write_requests(
    events: &[ProviderEvent],
) -> Result<Vec<statecraft_run::tamper::Requested>, String> {
    use statecraft_run::tamper::{Classification, Requested};
    let mut requests = Vec::new();
    let mut executed = std::collections::BTreeSet::new();
    let mut refused = std::collections::BTreeSet::new();
    for event in events {
        match event {
            ProviderEvent::Assistant(m) => {
                for u in m.tool_uses()? {
                    let Some((_, field)) = FILE_WRITE_TOOLS.iter().find(|(t, _)| *t == u.name)
                    else {
                        continue;
                    };
                    let target = u
                        .input
                        .get(*field)
                        .and_then(serde_json::Value::as_str)
                        .ok_or_else(|| format!("a {} request without a string {field}", u.name))?;
                    requests.push(Requested {
                        tool: u.name.clone(),
                        tool_use_id: u.id.clone(),
                        target: target.to_string(),
                        classification: Classification::Unresolved,
                    });
                }
            }
            ProviderEvent::User(m) => {
                for n in &m.tool_result_meta {
                    if n.non_execution_kind.is_some() {
                        refused.insert(n.id.clone());
                    }
                }
                for r in m.tool_results()? {
                    if !r.is_error {
                        executed.insert(r.tool_use_id);
                    }
                }
            }
            ProviderEvent::Result(r) => {
                refused.extend(r.permission_denials.iter().map(|d| d.tool_use_id.clone()));
            }
            _ => {}
        }
    }
    for r in &mut requests {
        r.classification = if refused.contains(&r.tool_use_id) {
            Classification::Refused
        } else if executed.contains(&r.tool_use_id) {
            Classification::Executed
        } else {
            Classification::Unresolved
        };
    }
    Ok(requests)
}

/// Every tool call `events` request, in order, by the identity the stream
/// gives it and its tool (spec 099 section 3.4). A tool use that cannot be
/// read is an error rather than skipped: a call dropped here is a call the
/// gate comparison could not see.
///
/// Each call also carries what the stream shows about it (spec 099 section
/// 5, 2026-12-06): its first tool result's shape, whether a subagent made
/// it, and whether the init event offered its tool. That is evidence for the
/// record and is never read by the comparison.
pub fn tool_calls(
    events: &[ProviderEvent],
) -> Result<Vec<statecraft_adapter::hook_class::Call>, String> {
    use statecraft_adapter::hook_class::{Call, CallSeen};
    let offered: Option<&Vec<String>> = events.iter().find_map(|e| match e {
        ProviderEvent::System(s) if s.is_init() => s.tools.as_ref(),
        _ => None,
    });
    let results = call_results(events);
    let counts = identity_counts(events);
    let mut calls = Vec::new();
    for event in events {
        if let ProviderEvent::Assistant(m) = event {
            let subagent = m.parent_tool_use_id.is_some();
            calls.extend(m.tool_uses()?.into_iter().map(|u| {
                let (requests, answers) = counts.get(&u.id).copied().unwrap_or_default();
                let result = results.get(&u.id).cloned();
                // Spec 163 section 3.3: whether the tool a case-hint line
                // names is one the init event offers.
                let hint_offered = result
                    .as_ref()
                    .and_then(|r| r.error_line.as_deref())
                    .and_then(|line| statecraft_adapter::hook_class::case_hint(&u.name, line))
                    .and_then(|hinted| offered.map(|tools| tools.iter().any(|t| t == hinted)));
                Call {
                    seen: Some(CallSeen {
                        result,
                        subagent,
                        offered: offered.map(|tools| tools.contains(&u.name)),
                        hook_event: Some(
                            events.iter().any(
                                |e| matches!(e, ProviderEvent::System(s) if s.names_call(&u.id)),
                            ),
                        ),
                        repeated: Some(requests > 1 || answers > 1),
                        hint_offered,
                    }),
                    id: u.id,
                    tool: u.name,
                }
            }));
        }
    }
    Ok(calls)
}

/// How many times `events` request each tool call identity, and how many
/// results they carry for it (spec 115 section 3.4). A user event whose
/// results cannot be read counts an answer for every identity, so no call
/// of such a stream reads as answered once.
fn identity_counts(events: &[ProviderEvent]) -> std::collections::BTreeMap<String, (usize, usize)> {
    let mut counts = std::collections::BTreeMap::<String, (usize, usize)>::new();
    let mut unreadable = false;
    for event in events {
        match event {
            ProviderEvent::Assistant(m) => {
                for u in m.tool_uses().unwrap_or_default() {
                    counts.entry(u.id).or_default().0 += 1;
                }
            }
            ProviderEvent::User(m) => match m.tool_results() {
                Ok(results) => {
                    for r in results {
                        counts.entry(r.tool_use_id).or_default().1 += 1;
                    }
                }
                Err(_) => unreadable = true,
            },
            _ => {}
        }
    }
    if unreadable {
        for count in counts.values_mut() {
            count.1 += 2;
        }
    }
    counts
}

/// The provider's own error wrapper around a result's text.
pub const TOOL_USE_ERROR: (&str, &str) = ("<tool_use_error>", "</tool_use_error>");

/// How the text inside the wrapper begins, for each closed error class, as
/// the 2.1.337 executor writes it.
pub const ERROR_PREFIXES: [(&str, statecraft_adapter::hook_class::ErrorClass); 4] = {
    use statecraft_adapter::hook_class::ErrorClass;
    [
        ("Error: No such tool available:", ErrorClass::UnknownTool),
        ("InputValidationError:", ErrorClass::InputInvalid),
        ("Blocked:", ErrorClass::Blocked),
        ("Not started:", ErrorClass::NotStarted),
    ]
};

/// Which closed class a provider error is, by how its text begins: an
/// `Edit` refused for repeated text (spec 163 section 3.2), one of
/// [`ERROR_PREFIXES`], or `other`.
pub fn error_class(text: &str) -> statecraft_adapter::hook_class::ErrorClass {
    use statecraft_adapter::hook_class::{ErrorClass, edit_refused};
    if edit_refused(text) {
        return ErrorClass::EditRefused;
    }
    ERROR_PREFIXES
        .iter()
        .find(|(p, _)| text.starts_with(p))
        .map_or(ErrorClass::Other, |(_, c)| *c)
}

/// The first tool result each call identity has in `events`, read for its
/// shape. An event whose result blocks cannot be read is passed over, so its
/// calls show no result: this reading is evidence, and it must not change
/// which streams [`tool_calls`] can read.
fn call_results(
    events: &[ProviderEvent],
) -> std::collections::BTreeMap<String, statecraft_adapter::hook_class::CallResult> {
    use statecraft_adapter::hook_class::{CallResult, DetailShape, ResultKind, note};
    let mut out = std::collections::BTreeMap::new();
    // The provider's notes on each identity, wherever in the stream they are
    // (spec 115 section 3.1 rule 5): a note in another event than the
    // result's still says something about the call.
    let mut meta = std::collections::BTreeMap::<&str, Vec<&crate::stream::ToolResultMeta>>::new();
    for event in events {
        if let ProviderEvent::User(m) = event {
            for n in &m.tool_result_meta {
                meta.entry(n.id.as_str()).or_default().push(n);
            }
        }
    }
    for event in events {
        let ProviderEvent::User(m) = event else {
            continue;
        };
        let Ok(results) = m.tool_results() else {
            continue;
        };
        // The event's detail belongs to its result only when it has one.
        let detail = match (&m.tool_use_result, results.len()) {
            (Some(serde_json::Value::String(_)), 1) => DetailShape::Text,
            (Some(serde_json::Value::Object(_)), 1) => DetailShape::Structured,
            _ => DetailShape::Absent,
        };
        for r in results {
            if out.contains_key(&r.tool_use_id) {
                continue;
            }
            // The wrapper alone (spec 115 section 3.4): one opening tag, one
            // closing tag, and neither inside.
            let wrapped = r.text().and_then(|t| {
                t.trim()
                    .strip_prefix(TOOL_USE_ERROR.0)
                    .and_then(|t| t.strip_suffix(TOOL_USE_ERROR.1))
                    .filter(|t| !t.contains(TOOL_USE_ERROR.0) && !t.contains(TOOL_USE_ERROR.1))
                    .map(str::to_string)
            });
            let kind = match (&wrapped, r.is_error) {
                (_, false) => ResultKind::Output,
                (Some(_), true) => ResultKind::ProviderError,
                (None, true) => ResultKind::Error,
            };
            let inner = wrapped.filter(|_| kind == ResultKind::ProviderError);
            let noted = meta
                .get(r.tool_use_id.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let permission_decision = noted.iter().any(|n| n.permission_decision.is_some());
            let mut notes: Vec<String> = noted
                .iter()
                .flat_map(|n| {
                    let known = [
                        (
                            "non_execution_kind",
                            n.non_execution_kind.clone().map(Into::into),
                        ),
                        ("permission_decision", n.permission_decision.clone()),
                    ];
                    known
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| note(k, &v)))
                        .chain(n.other.iter().map(|(k, v)| note(k, v)))
                        .collect::<Vec<_>>()
                })
                .collect();
            notes.sort();
            out.insert(
                r.tool_use_id.clone(),
                CallResult {
                    is_error: r.is_error,
                    kind,
                    error_class: inner.as_deref().map(|t| error_class(t.trim_start())),
                    error_line: inner
                        .as_deref()
                        .map(statecraft_adapter::hook_class::error_line),
                    detail,
                    permission_decision,
                    notes: Some(notes),
                },
            );
        }
    }
    out
}

/// One hook's reported response, as the provider streamed it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookResponse {
    /// The session the event names.
    pub session_id: Option<String>,
    /// The hook event that fired it, for example `SessionStart`.
    pub hook_event: Option<String>,
    /// The hook's name as the provider reports it, for example
    /// `SessionStart:startup`.
    pub hook_name: Option<String>,
    /// Its exit code.
    pub exit_code: Option<i64>,
    /// The provider's own outcome word for it.
    pub outcome: Option<String>,
    /// Its standard output, verbatim.
    pub stdout: Option<String>,
}

impl HookResponse {
    /// Read one native event as a hook's reported response, where it is one.
    ///
    /// Spec 004 section 5, 2026-09-22: a caller watching a launch sees native
    /// events, and this is the one reading of the provider's spelling it needs,
    /// kept in the adapter that owns those bytes.
    pub fn of(event: &ProviderEvent) -> Option<Self> {
        match event {
            ProviderEvent::System(s) if s.is_hook_response() => Some(Self {
                session_id: s.session_id.clone(),
                hook_event: s.hook_event.clone(),
                hook_name: s.hook_name.clone(),
                exit_code: s.exit_code,
                outcome: s.outcome.clone(),
                stdout: s.stdout.clone(),
            }),
            _ => None,
        }
    }
}

/// The session id an init event reports, where the event is one.
pub fn init_session(event: &ProviderEvent) -> Option<&str> {
    match event {
        ProviderEvent::System(s) if s.is_init() => s.session_id.as_deref(),
        _ => None,
    }
}

/// Whether the event is the init event.
pub fn is_init(event: &ProviderEvent) -> bool {
    matches!(event, ProviderEvent::System(s) if s.is_init())
}

/// Whether the event is a `SessionStart` hook's start, progress or response:
/// the hook events that precede a session's first turn in the recorded
/// streams. A progress event is never a response (spec 092 section 3.2).
pub fn is_session_start_hook(event: &ProviderEvent) -> bool {
    matches!(event, ProviderEvent::System(s)
        if (s.is_hook() || s.is_hook_progress())
            && s.hook_event.as_deref() == Some("SessionStart"))
}

/// Whether the event precedes the startup decision rather than being its
/// point: a `SessionStart` hook event, or the `session_title_changed` a
/// `SessionStart` hook's title causes. Every other event is the decision
/// point, an unknown subtype included (spec 092 sections 3.1 and 3.3).
pub fn precedes_startup_decision(event: &ProviderEvent) -> bool {
    is_session_start_hook(event)
        || matches!(event, ProviderEvent::System(s) if s.is_session_title_changed())
}

impl Execution {
    /// The input to the run supervisor's independent refusal accounting.
    ///
    /// A denied success still claims completion. Replacing the claim with the
    /// corrected refusal would erase that disagreement. Transport errors and
    /// unknown terminal states cannot make the observed outcome completed.
    pub fn termination(&self) -> statecraft_run::session::Termination {
        let adapter_claimed = self.result.as_ref().map_or(Outcome::Interrupted, |result| {
            match crate::outcome::provider_claim(result) {
                Classification::Completed => Outcome::Completed,
                Classification::Failed => Outcome::Failed,
                Classification::Stopped => Outcome::Interrupted,
            }
        });
        statecraft_run::session::Termination {
            observed: self.supervised.outcome,
            adapter_claimed,
            denials: if self.supervised.outcome == Outcome::Refused {
                self.denials_only.clone()
            } else {
                None
            },
        }
    }

    /// Evidence for the outcome record's extensible detail, not a new view of
    /// the command's closed outcome or serialization contract.
    pub fn evidence(&self) -> serde_json::Value {
        let terminal = self.result.as_ref().map(|r| {
            serde_json::json!({
                "subtype": r.subtype,
                "is_error": r.is_error,
                "terminal_reason": r.terminal_reason,
                "stop_reason": r.stop_reason,
                "num_turns": r.num_turns,
                "total_cost_usd": r.total_cost_usd,
                "permission_denials": r.permission_denials,
                "providerClaim": crate::outcome::provider_claim(r),
            })
        });
        serde_json::json!({
            "events": self.supervised.events,
            "providerTerminal": terminal,
            "streamError": self.supervised.stream_error.as_ref().map(ToString::to_string),
            "survivingProcesses": self.supervised.surviving_processes,
            "settingsCleanupError": self.settings_cleanup_error,
        })
    }

    /// Record the mode the delivered settings granted, and refuse a session
    /// that reported another (spec 078 section 3.3).
    ///
    /// The refusal is an event on the stream, because the run supervisor
    /// decides from the events it counts and never from this adapter's word:
    /// one refusal under [`PERMISSION_MODE_GUARD`], placed before the terminal
    /// event, whatever the session went on to do. A stream with no init event
    /// reported no session at all; it is already interrupted under
    /// `NoInit`, and is not also judged here.
    fn observe_grant(&mut self, granted: Option<&str>, initialized: bool) {
        self.permission_mode.granted = granted.map(str::to_string);
        if !initialized {
            return;
        }
        let Some(detail) = self.permission_mode.mismatch() else {
            return;
        };
        // A refusal other than the provider's denials: nothing about this
        // session's outcome rests on its denials alone any longer.
        self.denials_only = None;
        let refusal = statecraft_adapter::protocol::Event::Refusal {
            guard: PERMISSION_MODE_GUARD.to_string(),
            detail,
        };
        let events = &mut self.supervised.events;
        let terminal = events
            .iter()
            .position(|e| matches!(e, statecraft_adapter::protocol::Event::Result { .. }))
            .unwrap_or(events.len());
        events.insert(terminal, refusal);
        if self.supervised.outcome == Outcome::Completed {
            self.supervised.outcome = Outcome::Refused;
        }
    }
}

/// Supervise native JSONL, then use the provider's existing stream and outcome
/// mappings. The generic supervisor alone creates and controls the process.
///
/// The invocation's settings are an additional command-line settings source,
/// using the provider's native precedence and list merging. No settings source
/// or hook is disabled. The private file lives outside the request workspace
/// until supervision returns, and is removed on success, timeout or error.
pub fn supervise(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
) -> std::io::Result<Execution> {
    supervise_watched_in(
        invocation,
        request,
        environment,
        granted,
        &std::env::temp_dir(),
        &mut Unwatched,
    )
}

/// [`supervise`], with the caller's watch told of the spawn before the prompt
/// is delivered and shown each native event, numbered, as it is read (spec 004
/// section 5, 2026-09-22).
pub fn supervise_with(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
    watch: &mut dyn Watch<(usize, ProviderEvent)>,
) -> std::io::Result<Execution> {
    supervise_watched_in(
        invocation,
        request,
        environment,
        granted,
        &std::env::temp_dir(),
        watch,
    )
}

/// [`supervise_with`], with the settings file written in `temporary_root`
/// rather than the system's temporary directory: spec 002 section 3.37 rule 2
/// puts the document a managed attempt's provider is given in that attempt's
/// exchange directory. The same checks apply: the directory must be outside
/// the request workspace, and the file is created exclusively and removed when
/// supervision returns.
pub fn supervise_with_in(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
    temporary_root: &Path,
    watch: &mut dyn Watch<(usize, ProviderEvent)>,
) -> std::io::Result<Execution> {
    supervise_watched_in(
        invocation,
        request,
        environment,
        granted,
        temporary_root,
        watch,
    )
}

#[cfg(test)]
fn supervise_in(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
    temporary_root: &Path,
) -> std::io::Result<Execution> {
    supervise_watched_in(
        invocation,
        request,
        environment,
        granted,
        temporary_root,
        &mut Unwatched,
    )
}

fn supervise_watched_in(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
    temporary_root: &Path,
    watch: &mut dyn Watch<(usize, ProviderEvent)>,
) -> std::io::Result<Execution> {
    // --settings is singular. Do not silently change the precedence of a
    // caller's second document by appending ours or merging it ourselves.
    if invocation
        .args
        .iter()
        .any(|arg| arg == "--settings" || arg.starts_with("--settings="))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invocation.settings owns --settings; a second settings argument is ambiguous",
        ));
    }
    // Spec 089 section 3.3: a restricted request is launched with the
    // restriction the init event shows, and an unrestricted one without it.
    if request.restricted_to_reading != invocation.is_restricted() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a request restricted to its reading tools is launched by an invocation restricted \
             to them, and only such a request is (spec 089 section 3.3)",
        ));
    }
    // Spec 078 section 3.2: the grant is never delivered without the boundary
    // that bounds it. Refused here, before the settings file is written and
    // before any process is created.
    if let Some(mode) = invocation.granted_mode()
        && environment.confinement.is_none()
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "the settings grant the permission mode `{mode}` and the child environment \
                 carries no admitted confinement (spec 004 section 3.18): a session is never \
                 started with the grant and without the boundary"
            ),
        ));
    }
    let temporary_root = temporary_root.canonicalize()?;
    if temporary_root.starts_with(request.workspace.canonicalize()?) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "temporary settings storage must be outside the request workspace",
        ));
    }
    // tempfile uses exclusive creation and mode 0600 on Unix. Each attempt
    // owns a distinct file; no path in the target checkout is opened or reused.
    let mut settings = tempfile::Builder::new()
        .prefix("statecraft-settings-")
        .suffix(".json")
        .tempfile_in(temporary_root)?;
    match &invocation.settings_document {
        Some(document) => {
            use std::io::Write;
            settings.as_file_mut().write_all(document.as_bytes())?;
        }
        None => serde_json::to_writer(settings.as_file_mut(), &invocation.settings)?,
    }
    settings.as_file_mut().sync_all()?;
    // Read back rather than remembered: what the spawned process can read is
    // what is in the file, and that is what the record says was supplied.
    let settings_written = std::fs::read(settings.path())?;
    let settings_path = settings.path().to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "temporary settings path is not UTF-8",
        )
    })?;
    let mut args = invocation.args();
    args.extend(["--settings", settings_path]);
    let native = supervise_watched(
        Path::new(&invocation.program),
        &args,
        request,
        environment,
        |line, number| {
            serde_json::from_str(line)
                .map(|event| (number, event))
                .map_err(|e| StreamError::Malformed {
                    line: number,
                    detail: e.to_string(),
                })
        },
        |(_, event)| matches!(event, ProviderEvent::Result(_)),
        watch,
    )?;
    // Cleanup must not discard a readable terminal denial. Keep a failure as
    // a residual alongside the execution evidence rather than returning early.
    // An already removed file needs no further cleanup.
    let settings_cleanup_error = settings
        .close()
        .err()
        .filter(|error| error.kind() != std::io::ErrorKind::NotFound)
        .map(|error| error.to_string());
    // Spec 019 section 3.5: what this adapter wrote after the prompt is its
    // testimony, attached to the provider's own init event.
    let delivered = request
        .context
        .as_ref()
        .map(statecraft_adapter::context::Bundle::delivered);
    let initialized = native.events.iter().any(|(_, event)| is_init(event));
    let mut execution = map_native(native, granted, delivered.as_ref(), settings_cleanup_error);
    execution.settings_written = settings_written;
    execution.observe_grant(invocation.granted_mode(), initialized);
    Ok(execution)
}

/// Map what the supervisor read onto an execution.
///
/// A function of the supervised events and outcome and nothing else, so what
/// an interruption keeps is decided here and is testable without racing a
/// deadline: whatever the supervisor had read when it stopped is mapped, and an
/// interrupted supervision stays interrupted whatever the provider claimed.
fn map_native(
    native: Supervised<(usize, ProviderEvent)>,
    granted: &[Capability],
    delivered: Option<&statecraft_run::context::Reported>,
    settings_cleanup_error: Option<String>,
) -> Execution {
    let mut supervised = Supervised {
        events: Vec::new(),
        outcome: native.outcome,
        stream_error: native.stream_error,
        surviving_processes: native.surviving_processes,
        stopped: native.stopped,
        timed_out: native.timed_out,
        raw: native.raw,
        census: native.census,
        early_end: native.early_end,
    };
    let result_line = native.events.last().map(|(line, _)| *line).unwrap_or(1);
    let events: Vec<_> = native.events.into_iter().map(|(_, event)| event).collect();
    let mut hook_responses = Vec::new();
    let mut session_id = None;
    for event in &events {
        if session_id.is_none() {
            session_id = init_session(event).map(str::to_string);
        }
        hook_responses.extend(HookResponse::of(event));
    }
    let mut result = events.iter().find_map(|event| match event {
        ProviderEvent::Result(result) => Some((**result).clone()),
        _ => None,
    });
    let mut terminal = None;
    let mut denials_only = None;
    let reported_mode = crate::stream::reported_permission_mode(&events).map(str::to_string);
    let mut write_requests = write_requests(&events);
    let mut tool_calls = tool_calls(&events);
    match map_stream_delivered(&events, granted, delivered) {
        Ok(mapped) => {
            supervised.events = mapped.events;
            result = mapped.result;
            if let Some(r) = &result {
                match crate::outcome(r) {
                    Ok(reading) => {
                        if supervised.outcome == Outcome::Completed {
                            supervised.outcome = reading.outcome;
                            denials_only = reading.denials_only(r);
                        }
                        terminal = Some(reading);
                    }
                    Err(e) => {
                        supervised.stream_error = Some(StreamError::Malformed {
                            line: result_line,
                            detail: e.to_string(),
                        });
                    }
                }
            }
        }
        Err(error) => {
            write_requests = Err(format!("the stream was not mapped: {error}"));
            tool_calls = Err(format!("the stream was not mapped: {error}"));
            // Missing initialization cannot erase independently readable
            // terminal denials (004 section 3.11). Preserve their events for
            // the run supervisor's accounting without inventing an init or
            // treating this stream as a completed execution.
            if let Some(result) = &result {
                supervised
                    .events
                    .extend(result.refusal_events(reported_mode.as_deref()));
            }
            // Preserve a transport diagnostic's exact physical line number.
            if supervised.stream_error.is_none() {
                supervised.stream_error = Some(match error {
                    MapError::NoInit => StreamError::NoInit,
                    MapError::Malformed { line, detail } => StreamError::Malformed { line, detail },
                });
            }
        }
    }
    if supervised.stream_error.is_some() {
        supervised.outcome = Outcome::Interrupted;
        denials_only = None;
    }
    Execution {
        supervised,
        terminal,
        result,
        settings_cleanup_error,
        hook_responses,
        session_id,
        settings_written: Vec::new(),
        write_requests,
        permission_mode: PermissionMode {
            granted: None,
            reported: reported_mode,
        },
        tool_calls,
        denials_only,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_write_request_is_classified_by_what_the_stream_says() {
        use statecraft_run::tamper::Classification;
        let text = [
            r#"{"type":"assistant","message":{"content":[
                {"type":"tool_use","id":"w","name":"Write","input":{"file_path":"/h/a"}},
                {"type":"tool_use","id":"e","name":"Edit","input":{"file_path":"b"}},
                {"type":"tool_use","id":"n","name":"NotebookEdit","input":{"notebook_path":"c"}},
                {"type":"tool_use","id":"m","name":"MultiEdit","input":{"file_path":"d"}},
                {"type":"tool_use","id":"r","name":"Read","input":{"file_path":"e"}}]}}"#,
            r#"{"type":"user","message":{"content":[
                {"type":"tool_result","tool_use_id":"e","is_error":false,"content":"ok"},
                {"type":"tool_result","tool_use_id":"n","is_error":true,"content":"no"}]},
                "tool_result_meta":[{"id":"m","non_execution_kind":"denied"}]}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,
                "permission_denials":[{"tool_name":"Write","tool_use_id":"w","tool_input":{}}]}"#,
        ]
        .map(|l| l.replace('\n', " "))
        .join("\n");
        let events = crate::stream::read_jsonl(&text).unwrap();
        let found = write_requests(&events).unwrap();
        let got: Vec<_> = found
            .iter()
            .map(|r| (r.tool_use_id.as_str(), r.target.as_str(), r.classification))
            .collect();
        assert_eq!(
            got,
            [
                ("w", "/h/a", Classification::Refused),
                ("e", "b", Classification::Executed),
                ("n", "c", Classification::Unresolved),
                ("m", "d", Classification::Refused),
            ]
        );
        let bad = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"x","name":"Write","input":{}}]}}"#;
        assert!(write_requests(&crate::stream::read_jsonl(bad).unwrap()).is_err());
    }
    use statecraft_adapter::capability::Requested;
    use statecraft_adapter::environment::{Blueprint, CheckSuiteCommands, construct};
    use statecraft_adapter::protocol::AttemptIdentity;

    fn request(workspace: &Path) -> Request {
        Request {
            context: None,
            documentation: None,
            workspace: workspace.to_path_buf(),
            base_commit: "fixture".into(),
            prompt: b"private stdin".to_vec(),
            capabilities: Requested::none(),
            deadline_seconds: 1,
            restricted_to_reading: false,
            attempt: AttemptIdentity {
                run_id: "settings-cleanup".into(),
                number: 1,
            },
        }
    }

    /// A terminal denial the supervisor read before its deadline survives the
    /// interruption as structured evidence, and the interruption is not
    /// overwritten by the provider's claim of completion.
    ///
    /// This is the retention half of spec 004 section 3.5 case 3, measured
    /// where it is decided. The supervision is constructed rather than timed,
    /// so the test does not depend on a child being scheduled inside a
    /// deadline, which the product does not promise.
    #[test]
    fn an_interruption_keeps_the_terminal_denial_the_supervisor_read() {
        let denial = serde_json::json!({"tool_name": "Bash", "tool_use_id": "t1",
            "tool_input": {"command": "hang"}});
        let lines = [
            serde_json::json!({"type":"system","subtype":"init","claude_code_version":"fixture"}),
            serde_json::json!({"type":"result","subtype":"success","num_turns":2,
                "permission_denials":[denial]}),
        ];
        let native = Supervised {
            events: lines
                .iter()
                .enumerate()
                .map(|(i, l)| (i + 1, serde_json::from_value(l.clone()).unwrap()))
                .collect(),
            outcome: Outcome::Interrupted,
            stream_error: None,
            surviving_processes: None,
            stopped: None,
            timed_out: false,
            raw: Default::default(),
            census: None,
            early_end: None,
        };
        let execution = map_native(native, &[], None, None);
        assert_eq!(execution.supervised.outcome, Outcome::Interrupted);
        let refusals = statecraft_adapter::protocol::refusals(&execution.supervised.events);
        assert_eq!(refusals.len(), 1);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&refusals[0].detail).unwrap(),
            denial
        );
        assert_eq!(
            execution.evidence()["providerTerminal"]["permission_denials"],
            serde_json::json!([denial])
        );
        assert_eq!(execution.termination().adapter_claimed, Outcome::Completed);
        assert_eq!(execution.termination().observed, Outcome::Interrupted);
    }

    /// Spec 019 section 3.5: the production mapping attaches the delivered
    /// pages to the provider's own init event, and to nothing when the
    /// provider never reported one.
    #[test]
    fn delivery_testimony_rides_the_providers_init_event_only() {
        let native = |lines: &[serde_json::Value]| Supervised {
            events: lines
                .iter()
                .enumerate()
                .map(|(i, l)| (i + 1, serde_json::from_value(l.clone()).unwrap()))
                .collect(),
            outcome: Outcome::Completed,
            stream_error: None,
            surviving_processes: None,
            stopped: None,
            timed_out: false,
            raw: Default::default(),
            census: None,
            early_end: None,
        };
        let delivered = statecraft_run::context::Reported {
            manifest_digest: "sha256:manifest".into(),
            visible: vec!["sha256:page".into()],
            withheld: vec![],
        };
        let init =
            serde_json::json!({"type":"system","subtype":"init","claude_code_version":"fixture"});
        let result = serde_json::json!({"type":"result","subtype":"success","num_turns":1});
        let execution = map_native(native(&[init, result.clone()]), &[], Some(&delivered), None);
        assert_eq!(
            statecraft_adapter::context::observation(&execution.supervised.events, None),
            vec![statecraft_run::context::Observation::Reported(
                delivered.clone()
            )]
        );
        let without = map_native(native(&[result]), &[], Some(&delivered), None);
        assert!(
            !statecraft_adapter::context::observation(&without.supervised.events, None)
                .iter()
                .any(|o| matches!(o, statecraft_run::context::Observation::Reported(_)))
        );
    }

    #[test]
    fn settings_are_removed_when_the_invocations_program_cannot_spawn() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let invocation = Invocation::new(
            workspace.path().join("absent-program").to_str().unwrap(),
            &["Bash(echo:*)".into()],
            None,
        );
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let error = supervise_in(
            &invocation,
            &request(workspace.path()),
            &environment,
            &[],
            temporary_root.path(),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 0);
    }

    #[test]
    fn duplicate_settings_arguments_refuse_instead_of_changing_precedence() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        for args in [
            vec!["--settings", "other.json"],
            vec!["--settings=other.json"],
        ] {
            let mut invocation = Invocation::new("unused", &[], None);
            invocation.args.extend(args.into_iter().map(str::to_string));
            let error = supervise_in(
                &invocation,
                &request(workspace.path()),
                &environment,
                &[],
                temporary_root.path(),
            )
            .unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
            assert!(error.to_string().contains("second settings argument"));
        }
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
    }

    // A stdout read failure reaches the outcome, the stream error and the
    // evidence through the provider's own mapping, without being reported as a
    // stream that simply ended. The failure is produced by a line that is not
    // valid UTF-8, so a real child raises it and no seam is needed here.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_stream_is_interrupted_and_says_why() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let child = workspace.path().join("fixture.sh");
        statecraft_adapter::fixture::install_script(
            &child,
            concat!(
                "#!/bin/sh\n",
                "/bin/cat > /dev/null\n",
                r#"echo '{"type":"system","subtype":"init","claude_code_version":"fixture"}'"#,
                "\n",
                "printf 'x\\377\\376y\\n'\n",
                "exit 0\n",
            ),
            0o700,
        )
        .unwrap();

        let invocation = Invocation::new(child.to_str().unwrap(), &[], None);
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        // This row names its own deadline. The deadline is not what is under
        // test here; the fixture has to reach its unreadable line for the read
        // failure to exist at all, and on a loaded machine the shared one
        // second expires first, which reports the absent init instead.
        let mut request = request(workspace.path());
        request.deadline_seconds = 30;
        let execution = supervise_in(
            &invocation,
            &request,
            &environment,
            &[],
            temporary_root.path(),
        )
        .unwrap();

        match &execution.supervised.stream_error {
            Some(StreamError::ReadFailed { detail, .. }) => {
                assert!(
                    detail.contains("while reading the event stream"),
                    "{detail}"
                );
            }
            other => panic!("expected a read failure, not a stream that ended: {other:?}"),
        }
        assert_eq!(execution.supervised.outcome, Outcome::Interrupted);
        // The provider's claim is absent here and is reported as absent, not
        // as a completion the supervisor could not read.
        assert!(execution.result.is_none());
        assert_eq!(execution.termination().observed, Outcome::Interrupted);
        let evidence = execution.evidence();
        assert!(
            evidence["streamError"]
                .as_str()
                .unwrap()
                .contains("could not read the event stream"),
            "{evidence}"
        );
        // Cleanup still runs on the transport failure.
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
    }

    /// The settings file is removed when supervision ends at its deadline.
    ///
    /// The temporary root is the test's own, so the check needs nothing from
    /// the child: whether or not it was scheduled before the deadline, the file
    /// this crate wrote is gone afterwards.
    #[cfg(unix)]
    #[test]
    fn settings_are_removed_when_supervision_times_out() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let child = workspace.path().join("hang.sh");
        statecraft_adapter::fixture::install_script(
            &child,
            "#!/bin/sh\nexec /bin/sleep 300\n",
            0o700,
        )
        .unwrap();
        let invocation = Invocation::new(child.to_str().unwrap(), &["Bash(x:*)".into()], None);
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let execution = supervise_in(
            &invocation,
            &request(workspace.path()),
            &environment,
            &[],
            temporary_root.path(),
        )
        .unwrap();
        assert_eq!(execution.supervised.outcome, Outcome::Interrupted);
        assert!(execution.settings_cleanup_error.is_none());
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
    }

    #[test]
    fn temporary_storage_in_the_workspace_is_refused_before_writing() {
        let workspace = tempfile::tempdir().unwrap();
        let invocation = Invocation::new("unused", &[], None);
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let error = supervise_in(
            &invocation,
            &request(workspace.path()),
            &environment,
            &[],
            workspace.path(),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("outside the request workspace"));
        assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 0);
    }

    /// Spec 004 section 5, 2026-09-22: the recorded 2.1.267 stream's hook
    /// response reaches the caller with its output, exit code and session, and
    /// the init event's session id beside it. Nothing about the mapping moves.
    #[test]
    fn hook_responses_and_the_session_id_are_handed_over_unread() {
        let text = include_str!("../testdata/stream/success.jsonl");
        let native = Supervised {
            events: crate::stream::read_jsonl(text)
                .unwrap()
                .into_iter()
                .enumerate()
                .map(|(i, e)| (i + 1, e))
                .collect(),
            outcome: Outcome::Completed,
            stream_error: None,
            surviving_processes: None,
            stopped: None,
            timed_out: false,
            raw: Default::default(),
            census: None,
            early_end: None,
        };
        let execution = map_native(native, &[], None, None);
        assert_eq!(
            execution.session_id.as_deref(),
            Some("11111111-1111-1111-1111-111111111111")
        );
        assert_eq!(execution.hook_responses.len(), 1);
        let hook = &execution.hook_responses[0];
        assert_eq!(hook.hook_event.as_deref(), Some("SessionStart"));
        assert_eq!(hook.hook_name.as_deref(), Some("SessionStart:startup"));
        assert_eq!(hook.exit_code, Some(0));
        assert_eq!(hook.outcome.as_deref(), Some("success"));
        assert_eq!(hook.session_id, execution.session_id);
        assert!(hook.stdout.as_deref().unwrap().contains("sessionTitle"));
        assert_eq!(execution.supervised.outcome, Outcome::Completed);
    }

    fn replayed(lines: &[serde_json::Value]) -> Supervised<(usize, ProviderEvent)> {
        Supervised {
            events: lines
                .iter()
                .enumerate()
                .map(|(i, l)| (i + 1, serde_json::from_value(l.clone()).unwrap()))
                .collect(),
            outcome: Outcome::Completed,
            stream_error: None,
            surviving_processes: None,
            stopped: None,
            timed_out: false,
            raw: Default::default(),
            census: None,
            early_end: None,
        }
    }

    /// Spec 080 section 3.5: a session the terminal's denials alone made
    /// `refused` hands the supervisor each denial's call identity and the
    /// outcome without them, and still reads `refused` itself. A session
    /// also refused for another reason, or interrupted, hands nothing over.
    #[test]
    fn a_refusal_resting_on_denials_alone_is_handed_to_the_supervisor_to_reconcile() {
        let granted = crate::spawn::GRANTED_PERMISSION_MODE;
        let denied = |reported: &str, outcome: Outcome| {
            let init = serde_json::json!({"type":"system","subtype":"init",
                "claude_code_version":"fixture","session_id":"s","permissionMode":reported});
            let result = serde_json::json!({"type":"result","subtype":"success",
                "is_error":false,"num_turns":3,"session_id":"s","permission_denials":[
                    {"tool_name":"Bash","tool_use_id":"toolu_denied","tool_input":{}}]});
            let mut native = replayed(&[init, result]);
            native.outcome = outcome;
            let mut execution = map_native(native, &[], None, None);
            execution.observe_grant(Some(granted), true);
            execution
        };

        let execution = denied(granted, Outcome::Completed);
        let termination = execution.termination();
        assert_eq!(termination.observed, Outcome::Refused);
        assert_eq!(
            termination.denials,
            Some(statecraft_run::refusal::ProviderDenials {
                tool_use_ids: vec!["toolu_denied".into()],
                otherwise: Outcome::Completed,
            })
        );

        // Refused under another mode as well: the denials are not alone.
        let execution = denied("default", Outcome::Completed);
        assert_eq!(execution.termination().observed, Outcome::Refused);
        assert_eq!(execution.termination().denials, None);
        // Interrupted by the supervisor: nothing is refused to reconcile.
        let execution = denied(granted, Outcome::Interrupted);
        assert_eq!(execution.termination().observed, Outcome::Interrupted);
        assert_eq!(execution.termination().denials, None);
    }

    fn granted_session(reported: Option<&str>, granted: Option<&str>) -> Execution {
        let mut init = serde_json::json!({"type":"system","subtype":"init",
            "claude_code_version":"fixture","session_id":"s"});
        if let Some(mode) = reported {
            init["permissionMode"] = serde_json::json!(mode);
        }
        let result = serde_json::json!({"type":"result","subtype":"success","is_error":false,
            "num_turns":3,"permission_denials":[],"session_id":"s"});
        let mut execution = map_native(replayed(&[init, result]), &[], None, None);
        execution.observe_grant(granted, true);
        execution
    }

    /// Spec 078 section 3.3: the posture states the mode granted and the mode
    /// reported, and a session whose init event reports another mode, or
    /// none, is refused whatever it went on to do. The session here completed
    /// three turns with no denial, and is refused all the same.
    #[test]
    fn a_session_under_another_mode_is_refused_and_both_modes_are_stated() {
        let granted = crate::spawn::GRANTED_PERMISSION_MODE;

        let matching = granted_session(Some(granted), Some(granted));
        assert_eq!(matching.supervised.outcome, Outcome::Completed);
        assert!(statecraft_adapter::protocol::refusals(&matching.supervised.events).is_empty());
        assert_eq!(
            serde_json::to_value(&matching.permission_mode).unwrap(),
            serde_json::json!({"granted": granted, "reported": granted})
        );

        for reported in [Some("default"), Some("acceptEdits"), None] {
            let execution = granted_session(reported, Some(granted));
            assert_eq!(
                execution.supervised.outcome,
                Outcome::Refused,
                "{reported:?}"
            );
            let refusals = statecraft_adapter::protocol::refusals(&execution.supervised.events);
            assert_eq!(refusals.len(), 1, "{reported:?}");
            assert_eq!(refusals[0].guard, PERMISSION_MODE_GUARD);
            assert!(
                refusals[0].detail.contains(granted),
                "{}",
                refusals[0].detail
            );
            assert!(
                refusals[0].detail.contains(reported.unwrap_or("none")),
                "{}",
                refusals[0].detail
            );
            assert_eq!(
                serde_json::to_value(&execution.permission_mode).unwrap(),
                serde_json::json!({"granted": granted, "reported": reported})
            );
            // The refusal precedes the terminal event, which stays last.
            assert!(matches!(
                execution.supervised.events.last(),
                Some(statecraft_adapter::protocol::Event::Result { .. })
            ));
            // The provider's own claim is kept beside the decision.
            assert_eq!(execution.termination().adapter_claimed, Outcome::Completed);
            let mut accounting = statecraft_run::refusal::Accounting::default();
            for refusal in refusals {
                accounting.observe(refusal);
            }
            assert_eq!(
                statecraft_run::refusal::decide(Outcome::Completed, &accounting),
                Outcome::Refused
            );
        }

        // Nothing granted, nothing to compare: the floor alone, as an
        // unmanaged session or a qualification control is given, reports the
        // mode it ran under and is not judged by it.
        let floor = granted_session(Some("default"), None);
        assert_eq!(floor.supervised.outcome, Outcome::Completed);
        assert!(statecraft_adapter::protocol::refusals(&floor.supervised.events).is_empty());
        assert_eq!(
            serde_json::to_value(&floor.permission_mode).unwrap(),
            serde_json::json!({"granted": null, "reported": "default"})
        );
    }

    /// Spec 078 section 3.2: a launch with no admitted confinement is refused
    /// before any process is created, naming the missing boundary. The
    /// program here would leave a file behind if it ran, and no settings file
    /// is written either.
    #[test]
    fn the_grant_without_an_admitted_confinement_is_refused_before_any_process() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let ran = workspace.path().join("ran");
        let child = workspace.path().join("fixture.sh");
        statecraft_adapter::fixture::install_script(
            &child,
            format!("#!/bin/sh\n: > '{}'\n", ran.display()),
            0o700,
        )
        .unwrap();
        let invocation = Invocation::new(child.to_str().unwrap(), &[], None);
        let mut document = invocation.settings.clone();
        document["permissions"]["defaultMode"] =
            serde_json::json!(crate::spawn::GRANTED_PERMISSION_MODE);
        let invocation = invocation
            .with_settings_document(document.to_string())
            .unwrap();
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        assert!(environment.confinement.is_none());
        let error = supervise_in(
            &invocation,
            &request(workspace.path()),
            &environment,
            &[],
            temporary_root.path(),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("confinement"), "{error}");
        assert!(!ran.exists(), "the program ran without the boundary");
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
    }

    /// What the settings file held at the spawn is what the execution says was
    /// written, byte for byte, including formatting a parse would lose.
    #[test]
    fn the_settings_bytes_written_are_read_back_and_handed_over() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let child = workspace.path().join("fixture.sh");
        statecraft_adapter::fixture::install_script(
            &child,
            concat!(
                "#!/bin/sh\n",
                "/bin/cat > /dev/null\n",
                r#"echo '{"type":"system","subtype":"init","claude_code_version":"fixture","session_id":"s"}'"#,
                "\n",
                r#"echo '{"type":"result","subtype":"success","is_error":false,"num_turns":1,"permission_denials":[],"session_id":"s"}'"#,
                "\n",
            ),
            0o700,
        )
        .unwrap();
        let rules = ["Bash(cargo publish*)".to_string()];
        let invocation = Invocation::new(child.to_str().unwrap(), &rules, None);
        let document = format!(
            "{}\n",
            serde_json::to_string_pretty(&invocation.settings).unwrap()
        );
        let invocation = invocation.with_settings_document(document.clone()).unwrap();
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let mut request = request(workspace.path());
        request.deadline_seconds = 60;
        let execution = supervise_in(
            &invocation,
            &request,
            &environment,
            &[],
            temporary_root.path(),
        )
        .unwrap();
        assert_eq!(execution.settings_written, document.as_bytes());
        assert_eq!(execution.session_id.as_deref(), Some("s"));
        assert!(execution.hook_responses.is_empty());
    }

    /// Spec 089 section 3.3: a restricted request is never launched by an
    /// unrestricted invocation, nor the reverse; refused before the settings
    /// file is written or anything is spawned.
    #[test]
    fn restricted_launch_and_request_must_agree_before_spawn() {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let missing = workspace.path().join("never-spawned");
        let plain = Invocation::new(missing.to_str().unwrap(), &[], None);
        let restricted = plain
            .clone()
            .restricted_to_reading(&crate::capabilities::tool_classes());
        let request = request(workspace.path());
        for (invocation, request) in [
            (&plain, request.clone().restrict_to_reading()),
            (&restricted, request),
        ] {
            let e = supervise_in(
                invocation,
                &request,
                &environment,
                &[],
                temporary_root.path(),
            )
            .unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
            assert!(e.to_string().contains("spec 089"), "{e}");
        }
        assert_eq!(std::fs::read_dir(temporary_root.path()).unwrap().count(), 0);
    }

    /// The startup order measured on 2.1.336 (spec 092 section 5), with the
    /// fields the reader looks at verbatim: every event before `init`
    /// precedes the decision, `init` is its point, and the progress event is
    /// a `SessionStart` hook event but not a response.
    #[test]
    fn startup_event_the_measured_order_precedes_the_decision_until_init() {
        let lines = [
            r#"{"type":"system","subtype":"hook_started","hook_name":"SessionStart:startup","hook_event":"SessionStart","session_id":"s"}"#,
            r#"{"type":"system","subtype":"hook_progress","hook_name":"SessionStart:startup","hook_event":"SessionStart","stdout":"DIAG-ACK\tv1\n","stderr":"","output":"DIAG-ACK\tv1\n","session_id":"s"}"#,
            r#"{"type":"system","subtype":"hook_response","hook_name":"SessionStart:startup","hook_event":"SessionStart","stdout":"DIAG-ACK\tv1\ndone-slow\n","exit_code":0,"outcome":"success","session_id":"s"}"#,
            r#"{"type":"system","subtype":"session_title_changed","title":"t","session_id":"s"}"#,
            r#"{"type":"system","subtype":"init","claude_code_version":"2.1.336","session_id":"s"}"#,
        ];
        let events: Vec<ProviderEvent> = lines
            .iter()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let precedes: Vec<bool> = events.iter().map(precedes_startup_decision).collect();
        assert_eq!(precedes, [true, true, true, true, false]);
        let hooks: Vec<bool> = events.iter().map(is_session_start_hook).collect();
        assert_eq!(hooks, [true, true, true, false, false]);
        // Only the response is a response, and hook-enforcement's reading
        // of hook events is unchanged.
        assert!(HookResponse::of(&events[1]).is_none());
        assert!(HookResponse::of(&events[2]).is_some());
        let is_hook: Vec<bool> = events
            .iter()
            .map(|e| matches!(e, ProviderEvent::System(s) if s.is_hook()))
            .collect();
        assert_eq!(is_hook, [true, false, true, false, false]);
    }

    /// Nothing is skipped that spec 092 section 3.1 does not name: a
    /// progress event of another hook event, an unknown hook subtype and any
    /// other system event, assistant turn or result is the decision point.
    #[test]
    fn startup_event_anything_unnamed_is_the_decision_point() {
        for line in [
            r#"{"type":"system","subtype":"hook_progress","hook_name":"PreToolUse:Bash","hook_event":"PreToolUse","stdout":"x","session_id":"s"}"#,
            r#"{"type":"system","subtype":"hook_progress","stdout":"x","session_id":"s"}"#,
            r#"{"type":"system","subtype":"hook_cancelled","hook_name":"SessionStart:startup","hook_event":"SessionStart","session_id":"s"}"#,
            r#"{"type":"system","subtype":"thinking_tokens","session_id":"s"}"#,
            r#"{"type":"assistant","message":{"content":[]},"session_id":"s"}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"permission_denials":[],"session_id":"s"}"#,
        ] {
            let event: ProviderEvent = serde_json::from_str(line).unwrap();
            assert!(!precedes_startup_decision(&event), "{line}");
        }
    }

    /// A watch sees native events in order, can stop at the init event, and
    /// the execution keeps the startup hook's response and says why it
    /// stopped. Nothing after the stop is read or mapped as a completion.
    #[test]
    fn a_watch_stops_at_init_and_the_startup_evidence_before_it_survives() {
        use statecraft_adapter::supervisor::Control;
        struct AtInit(Vec<bool>);
        impl Watch<(usize, ProviderEvent)> for AtInit {
            fn spawned(&mut self, _pid: u32) -> Result<(), String> {
                Ok(())
            }
            fn event(&mut self, (_, event): &(usize, ProviderEvent)) -> Control {
                self.0.push(is_session_start_hook(event));
                if is_init(event) {
                    Control::Stop("decided at init".into())
                } else {
                    Control::Continue
                }
            }
        }

        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let child = workspace.path().join("fixture.sh");
        statecraft_adapter::fixture::install_script(
            &child,
            concat!(
                "#!/bin/sh\n",
                "/bin/cat > /dev/null\n",
                r#"echo '{"type":"system","subtype":"hook_response","hook_event":"SessionStart","hook_name":"SessionStart:startup","stdout":"ack","exit_code":0,"session_id":"s"}'"#,
                "\n",
                r#"echo '{"type":"system","subtype":"init","claude_code_version":"fixture","session_id":"s"}'"#,
                "\n",
                "sleep 30\n",
                r#"echo '{"type":"result","subtype":"success","is_error":false,"num_turns":1,"permission_denials":[],"session_id":"s"}'"#,
                "\n",
            ),
            0o700,
        )
        .unwrap();
        let invocation = Invocation::new(child.to_str().unwrap(), &[], None);
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let mut request = request(workspace.path());
        request.deadline_seconds = 60;
        let mut watch = AtInit(Vec::new());
        let started = std::time::Instant::now();
        let execution = supervise_watched_in(
            &invocation,
            &request,
            &environment,
            &[],
            temporary_root.path(),
            &mut watch,
        )
        .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!(watch.0, [true, false]);
        assert_eq!(
            execution.supervised.stopped.as_deref(),
            Some("decided at init")
        );
        assert_eq!(execution.supervised.outcome, Outcome::Interrupted);
        assert!(execution.result.is_none());
        assert_eq!(execution.session_id.as_deref(), Some("s"));
        assert_eq!(execution.hook_responses.len(), 1);
        assert_eq!(execution.hook_responses[0].stdout.as_deref(), Some("ack"));
    }

    /// Spec 099 section 5, 2026-12-06: each call carries what the stream
    /// shows about it: its result's shape, a subagent's mark and whether the
    /// init event offered its tool. Never the result's content.
    #[test]
    fn each_call_carries_what_the_stream_shows_about_its_result() {
        use serde_json::json;
        use statecraft_adapter::hook_class::{DetailShape, ErrorClass, ResultKind};
        let use_ =
            |id: &str, name: &str| json!({"type": "tool_use", "id": id, "name": name, "input": {}});
        let result = |id: &str, content: serde_json::Value, is_error: bool| json!({"type": "tool_result", "tool_use_id": id, "content": content, "is_error": is_error});
        let user =
            |block: serde_json::Value, detail: serde_json::Value, meta: serde_json::Value| {
                json!({"type": "user", "message": {"content": [block]}, "tool_use_result": detail,
                "tool_result_meta": meta})
            };
        let lines = [
            json!({"type": "system", "subtype": "init", "claude_code_version": "2.1.337",
                "tools": ["Bash", "Read"]}),
            json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [
                use_("t1", "bash_placeholder"), use_("t2", "Bash"), use_("t3", "Monitor"),
                use_("t5", "Bash"), use_("t6", "Bash")]}}),
            json!({"type": "assistant", "parent_tool_use_id": "t0",
                "message": {"content": [use_("t4", "Read")]}}),
            user(
                result(
                    "t1",
                    json!(
                        "<tool_use_error>Error: No such tool available: bash_placeholder</tool_use_error>"
                    ),
                    true,
                ),
                json!("Error: No such tool available: bash_placeholder"),
                json!([]),
            ),
            user(
                result(
                    "t2",
                    json!(
                        "<tool_use_error>Blocked: sleep 30 followed by: cat /Users/x/secret</tool_use_error>"
                    ),
                    true,
                ),
                json!("Error: Blocked"),
                json!([]),
            ),
            user(
                result(
                    "t3",
                    json!([{"type": "text", "text": "<tool_use_error>InputValidationError: Monitor did not run</tool_use_error>"}]),
                    true,
                ),
                json!("Error: x"),
                json!([]),
            ),
            user(
                result("t4", json!("one\n"), false),
                json!({"file": {}}),
                json!([{"id": "t4", "permission_decision": {"decision": "accept"}}]),
            ),
            // A command's own output that imitates the wrapper is not the
            // whole content once the harness adds its own lines.
            user(
                result(
                    "t5",
                    json!(
                        "Exit code 1\n<tool_use_error>Error: No such tool available: x</tool_use_error>"
                    ),
                    true,
                ),
                json!("Error: Exit code 1"),
                json!([{"id": "t5", "permission_decision": {"decision": "accept"}}]),
            ),
            // A second result for the same identity does not replace the first.
            user(result("t1", json!("later"), false), json!(null), json!([])),
        ];
        let events: Vec<ProviderEvent> = lines
            .iter()
            .map(|l| serde_json::from_value(l.clone()).unwrap())
            .collect();
        let calls = tool_calls(&events).unwrap();
        let by = |id: &str| {
            calls
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .seen
                .clone()
                .unwrap()
        };

        let t1 = by("t1");
        assert_eq!(t1.offered, Some(false));
        assert!(!t1.subagent);
        let r = t1.result.unwrap();
        assert!(r.is_error);
        assert_eq!(r.kind, ResultKind::ProviderError);
        assert_eq!(r.error_class, Some(ErrorClass::UnknownTool));
        assert_eq!(
            r.error_line.as_deref(),
            Some("Error: No such tool available: bash_placeholder")
        );
        assert_eq!(r.detail, DetailShape::Text);
        assert!(!r.permission_decision);

        let r = by("t2").result.unwrap();
        assert_eq!(r.error_class, Some(ErrorClass::Blocked));
        let line = r.error_line.unwrap();
        assert!(
            !line.contains("/Users") && line.contains("<path>"),
            "{line}"
        );
        assert_eq!(by("t2").offered, Some(true));

        let t3 = by("t3");
        assert_eq!(t3.offered, Some(false));
        assert_eq!(
            t3.result.unwrap().error_class,
            Some(ErrorClass::InputInvalid)
        );

        let t4 = by("t4");
        assert!(t4.subagent);
        let r = t4.result.unwrap();
        assert_eq!(
            (r.kind, r.detail, r.error_line),
            (ResultKind::Output, DetailShape::Structured, None)
        );
        assert!(r.permission_decision);

        let r = by("t5").result.unwrap();
        assert_eq!((r.kind, r.error_class), (ResultKind::Error, None));
        assert!(
            r.error_line.is_none(),
            "a command's own output is never kept"
        );
        assert!(r.permission_decision);

        assert_eq!(by("t6").result, None);

        // Without an init tool list, whether a tool was offered is unknown.
        let calls = tool_calls(&events[1..]).unwrap();
        assert!(
            calls
                .iter()
                .all(|c| c.seen.as_ref().unwrap().offered.is_none())
        );
    }
}
