//! A session restricted to its adapter's reading tools, checked against the
//! tools its init event says it was given (spec 089 section 3.3).
//!
//! The adapter expresses the restriction by a mechanism the init event shows
//! ([`Invocation::restricted_to_reading`]). The supervisor reads the init
//! event's tool set before anything else of the session: when every tool in
//! it is in the reading class the session continues, and when one is not, or
//! the init event carries no tool set, the session is stopped with its
//! descendants as a deadline stop is, and the launch fails
//! [`TOOL_SET_EXCEEDED`]. A session so stopped has no result: the failure
//! carries what the init event showed and why it stopped, never the
//! execution.
//!
//! The restriction is not the boundary. The confinement is what keeps a
//! workspace from changing; this keeps a tool that could try from being
//! offered, and makes that checkable.

use statecraft_adapter::capabilities::{TOOL_SET_EXCEEDED, ToolClasses, ToolSetExceeded};
use statecraft_adapter::capability::Capability;
use statecraft_adapter::environment::ChildEnvironment;
use statecraft_adapter::protocol::Request;
use statecraft_adapter::supervisor::{Control, Watch};
use statecraft_adapter_claude_code::ProviderEvent;
use statecraft_adapter_claude_code::denial::{
    ToolRestriction, check_restricted_init, restricted_applied,
};
use statecraft_adapter_claude_code::execution::{Execution, supervise_with_in};
use statecraft_adapter_claude_code::spawn::{Invocation, TOOLS_FLAG};
use std::path::Path;

/// A restricted session whose init event showed only reading tools.
#[derive(Debug)]
pub struct RestrictedSession {
    /// The session, read as any session is.
    pub execution: Execution,
    /// The tool set it was given, as its init event gave it.
    pub applied: ToolRestriction,
}

/// Why a restricted session yielded nothing.
#[derive(Debug)]
pub enum RestrictedFailure {
    /// Refused before spawn, or the supervision itself failed.
    Launch(std::io::Error),
    /// The init event showed a tool outside the reading class, or no tool
    /// set, or the session said something else first; it was stopped.
    Exceeded {
        /// The offending names, or that the tool set was absent.
        exceeded: ToolSetExceeded,
        /// The tool set as the init event gave it, when one was read.
        applied: Option<ToolRestriction>,
        /// Why the supervisor stopped, when it stopped the session.
        stopped: Option<String>,
    },
}

impl std::fmt::Display for RestrictedFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RestrictedFailure::Launch(e) => write!(f, "{e}"),
            RestrictedFailure::Exceeded { exceeded, .. } => write!(f, "{exceeded}"),
        }
    }
}

impl std::error::Error for RestrictedFailure {}

impl RestrictedFailure {
    /// The stable reason: [`TOOL_SET_EXCEEDED`] for a session stopped by
    /// the check, `None` for a launch that failed otherwise.
    pub fn reason(&self) -> Option<&'static str> {
        matches!(self, RestrictedFailure::Exceeded { .. }).then_some(TOOL_SET_EXCEEDED)
    }
}

/// The watch that performs the check, around the caller's own watch. Every
/// event the session sends after an init event that passes, and every system
/// event before it, reaches the caller's watch; an event of any other kind
/// before the init event stops the session as an absent tool set does,
/// because the session did something before showing what it was given.
pub struct RestrictedWatch<'a> {
    classes: &'a ToolClasses,
    inner: &'a mut dyn Watch<(usize, ProviderEvent)>,
    verdict: Option<Result<(), ToolSetExceeded>>,
    applied: Option<ToolRestriction>,
}

impl<'a> RestrictedWatch<'a> {
    /// Check against `classes`' reading class, then defer to `inner`.
    pub fn new(classes: &'a ToolClasses, inner: &'a mut dyn Watch<(usize, ProviderEvent)>) -> Self {
        Self {
            classes,
            inner,
            verdict: None,
            applied: None,
        }
    }

    fn stop(&mut self, exceeded: ToolSetExceeded) -> Control {
        let reason = exceeded.to_string();
        self.verdict = Some(Err(exceeded));
        Control::Stop(reason)
    }
}

impl Watch<(usize, ProviderEvent)> for RestrictedWatch<'_> {
    fn spawned(&mut self, pid: u32) -> Result<(), String> {
        self.inner.spawned(pid)
    }

    fn event(&mut self, event: &(usize, ProviderEvent)) -> Control {
        match &self.verdict {
            Some(Err(_)) => return Control::Stop(TOOL_SET_EXCEEDED.to_string()),
            Some(Ok(())) => return self.inner.event(event),
            None => {}
        }
        match &event.1 {
            ProviderEvent::System(system) if system.is_init() => {
                self.applied = Some(restricted_applied(system, self.classes));
                match check_restricted_init(system, self.classes) {
                    Ok(()) => {
                        self.verdict = Some(Ok(()));
                        self.inner.event(event)
                    }
                    Err(exceeded) => self.stop(exceeded),
                }
            }
            ProviderEvent::System(_) => self.inner.event(event),
            _ => self.stop(ToolSetExceeded {
                offending: Vec::new(),
                omitted: 0,
                absent: true,
            }),
        }
    }

    fn poll(&mut self) -> Control {
        self.inner.poll()
    }
}

/// Launch and supervise a session restricted to `classes`' reading tools
/// (spec 089 section 3.3).
///
/// `request` must be [`Request::restrict_to_reading`]'s and `invocation`
/// [`Invocation::restricted_to_reading`]'s for the same `classes`; the
/// caller has run the adapter's preflight, which refuses a manifest without
/// `tool-allowlist`. The settings file is written in `temporary_root`, as
/// [`supervise_with_in`] writes it, and `watch` sees what a launch's watch
/// sees once the init event has passed the check.
///
/// # Errors
///
/// [`RestrictedFailure::Launch`] when the request or the invocation is not
/// restricted to these classes, or the supervision fails;
/// [`RestrictedFailure::Exceeded`] when the session was stopped by the check
/// or ended without an init event.
pub fn supervise_restricted(
    invocation: &Invocation,
    request: &Request,
    environment: &ChildEnvironment,
    granted: &[Capability],
    classes: &ToolClasses,
    temporary_root: &Path,
    watch: &mut dyn Watch<(usize, ProviderEvent)>,
) -> Result<RestrictedSession, RestrictedFailure> {
    let reading = classes.reading.join(",");
    let restricted_to_these = invocation
        .args
        .windows(2)
        .any(|pair| pair[0] == TOOLS_FLAG && pair[1] == reading);
    if !request.restricted_to_reading || !restricted_to_these {
        return Err(RestrictedFailure::Launch(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a restricted session is launched by a request and an invocation both restricted to \
             the reading class it is checked against (spec 089 section 3.3)",
        )));
    }
    let mut restricted = RestrictedWatch::new(classes, watch);
    let execution = supervise_with_in(
        invocation,
        request,
        environment,
        granted,
        temporary_root,
        &mut restricted,
    )
    .map_err(RestrictedFailure::Launch)?;
    let applied = restricted.applied.take();
    match (restricted.verdict.take(), applied) {
        (Some(Ok(())), Some(applied)) => Ok(RestrictedSession { execution, applied }),
        (Some(Err(exceeded)), applied) => Err(RestrictedFailure::Exceeded {
            exceeded,
            applied,
            stopped: execution.supervised.stopped,
        }),
        (_, applied) => Err(RestrictedFailure::Exceeded {
            exceeded: ToolSetExceeded {
                offending: Vec::new(),
                omitted: 0,
                absent: true,
            },
            applied,
            stopped: execution.supervised.stopped,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_adapter::capability::Requested;
    use statecraft_adapter::environment::{Blueprint, CheckSuiteCommands, construct};
    use statecraft_adapter::protocol::AttemptIdentity;
    use statecraft_adapter::supervisor::Unwatched;

    const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"permission_denials":[],"session_id":"s"}"#;

    fn init(tools: Option<&[&str]>) -> String {
        let mut event = serde_json::json!({"type": "system", "subtype": "init",
            "claude_code_version": "fixture", "session_id": "s"});
        if let Some(tools) = tools {
            event["tools"] = serde_json::json!(tools);
        }
        event.to_string()
    }

    fn classes() -> ToolClasses {
        let list = |tools: &[&str]| tools.iter().map(|t| (*t).to_string()).collect();
        ToolClasses {
            reading: list(&["Read", "Glob", "Grep"]),
            writing: list(&["Edit", "Write"]),
            executing: list(&["Bash"]),
        }
    }

    struct Session {
        workspace: tempfile::TempDir,
        temporary_root: tempfile::TempDir,
        invocation: Invocation,
        request: Request,
    }

    /// A fake provider that starts a descendant, prints `lines`, then sleeps
    /// before printing a result. The descendant writes `late` after two
    /// seconds unless it was stopped with the session.
    fn session(lines: &[String]) -> Session {
        let mut body = String::from("(/bin/sleep 2; /usr/bin/touch late) &\n");
        for line in lines {
            body.push_str(&format!("echo '{line}'\n"));
        }
        body.push_str(&format!("/bin/sleep 30\necho '{RESULT}'\n"));
        provider(&body)
    }

    /// A fake provider that reads its input and then runs `body`.
    fn provider(body: &str) -> Session {
        let workspace = tempfile::tempdir().unwrap();
        let temporary_root = tempfile::tempdir().unwrap();
        let program = workspace.path().join("provider.sh");
        let script = format!("#!/bin/sh\n/bin/cat > /dev/null\n{body}");
        statecraft_adapter::fixture::install_script(&program, &script, 0o700).unwrap();
        let invocation =
            Invocation::new(program.to_str().unwrap(), &[], None).restricted_to_reading(&classes());
        let request = Request {
            workspace: workspace.path().to_path_buf(),
            base_commit: "0".repeat(40),
            prompt: b"judge".to_vec(),
            capabilities: Requested::none(),
            deadline_seconds: 60,
            attempt: AttemptIdentity {
                run_id: "089-x".into(),
                number: 1,
            },
            context: None,
            documentation: None,
            restricted_to_reading: false,
        }
        .restrict_to_reading();
        Session {
            workspace,
            temporary_root,
            invocation,
            request,
        }
    }

    fn run(s: &Session) -> Result<RestrictedSession, RestrictedFailure> {
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        supervise_restricted(
            &s.invocation,
            &s.request,
            &environment,
            &[],
            &classes(),
            s.temporary_root.path(),
            &mut Unwatched,
        )
    }

    /// The session was stopped at the check, with its descendant: nothing
    /// after the stop ran, and the descendant never wrote.
    fn assert_stopped(s: &Session, started: std::time::Instant, failure: RestrictedFailure) {
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!(failure.reason(), Some(TOOL_SET_EXCEEDED));
        let RestrictedFailure::Exceeded { stopped, .. } = &failure else {
            panic!("{failure:?}");
        };
        assert!(
            stopped.as_deref().unwrap().starts_with(TOOL_SET_EXCEEDED),
            "{stopped:?}"
        );
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(!s.workspace.path().join("late").exists());
    }

    /// Spec 089 V-1: an init event listing exactly the reading class is
    /// admitted, and its tool set is recorded as the init event gave it.
    #[test]
    fn restricted_session_listing_exactly_the_reading_class_is_admitted() {
        let s = provider(&format!(
            "echo '{}'\necho '{RESULT}'\n",
            init(Some(&["Glob", "Grep", "Read"]))
        ));
        let admitted = run(&s).expect("admitted");
        assert_eq!(
            serde_json::to_value(&admitted.applied.applied).unwrap(),
            serde_json::json!(["Glob", "Grep", "Read"])
        );
        assert_eq!(admitted.applied.requested, ["Read", "Glob", "Grep"]);
        assert!(admitted.execution.result.is_some());
        assert!(admitted.execution.supervised.stopped.is_none());
    }

    /// Spec 089 V-1 and R-3: a writing tool in the init event's tool set
    /// stops the session with its descendants, and nothing is read as its
    /// result.
    #[test]
    fn restricted_session_given_a_writing_tool_is_stopped_with_its_descendants() {
        let s = session(&[init(Some(&["Read", "Write", "Glob"]))]);
        let started = std::time::Instant::now();
        let failure = run(&s).unwrap_err();
        let RestrictedFailure::Exceeded {
            exceeded, applied, ..
        } = &failure
        else {
            panic!("{failure:?}");
        };
        assert_eq!(exceeded.offending, ["Write"]);
        assert_eq!(
            serde_json::to_value(&applied.as_ref().unwrap().applied).unwrap(),
            serde_json::json!(["Read", "Write", "Glob"])
        );
        assert_stopped(&s, started, failure);
    }

    /// Spec 089 I-1: a tool the declaration names in no class is not
    /// reading.
    #[test]
    fn restricted_session_given_an_unnamed_tool_is_stopped() {
        let s = session(&[init(Some(&["Read", "mcp__server__tool"]))]);
        let started = std::time::Instant::now();
        let failure = run(&s).unwrap_err();
        let RestrictedFailure::Exceeded { exceeded, .. } = &failure else {
            panic!("{failure:?}");
        };
        assert_eq!(exceeded.offending, ["mcp__server__tool"]);
        assert_stopped(&s, started, failure);
    }

    /// Spec 089 V-1: an init event with no tool set fails, as does a session
    /// that says anything but a system event before its init event.
    #[test]
    fn restricted_session_with_no_tool_set_is_stopped() {
        for lines in [vec![init(None)], vec![RESULT.to_string()]] {
            let s = session(&lines);
            let started = std::time::Instant::now();
            let failure = run(&s).unwrap_err();
            let RestrictedFailure::Exceeded { exceeded, .. } = &failure else {
                panic!("{failure:?}");
            };
            assert!(exceeded.absent, "{exceeded:?}");
            assert_stopped(&s, started, failure);
        }
    }

    /// A request and an invocation that are not both restricted to the
    /// classes checked are refused before spawn.
    #[test]
    fn restricted_session_is_refused_unless_request_and_invocation_are_restricted() {
        let s = session(&[init(Some(&["Read"]))]);
        let environment = construct(&Blueprint::empty(), &CheckSuiteCommands::default());
        let mut unrestricted = s.request.clone();
        unrestricted.restricted_to_reading = false;
        let mut other = classes();
        other.reading.push("LSP".into());
        for (request, classes) in [(&unrestricted, classes()), (&s.request, other)] {
            let failure = supervise_restricted(
                &s.invocation,
                request,
                &environment,
                &[],
                &classes,
                s.temporary_root.path(),
                &mut Unwatched,
            )
            .unwrap_err();
            assert!(
                matches!(failure, RestrictedFailure::Launch(_)),
                "{failure:?}"
            );
            assert_eq!(failure.reason(), None);
        }
        assert_eq!(
            std::fs::read_dir(s.temporary_root.path()).unwrap().count(),
            0
        );
    }
}
