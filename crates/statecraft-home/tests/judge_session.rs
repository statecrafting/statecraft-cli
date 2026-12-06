//! Spec 082 section 3.3: a judge session's settings document and exchange
//! directory, and the refusals that start nothing.
//!
//! The launch itself, inside the reading confinement whose self-test
//! re-executes the product binary, is exercised through that binary by
//! `statecraft-cli`'s `review_run` suite; this suite holds what the home
//! crate decides before any confinement is admitted.

use statecraft_adapter::capabilities::ToolClasses;
use statecraft_adapter::capability::Capability;
use statecraft_adapter::environment::{Blueprint, CheckSuiteCommands, construct};
use statecraft_adapter_claude_code::spawn::Invocation;
use statecraft_home::judge::{Judge, NotLaunched, launch, session_directory, settings_document};
use std::path::Path;

fn classes() -> ToolClasses {
    let list = |tools: &[&str]| tools.iter().map(|t| (*t).to_string()).collect();
    ToolClasses {
        reading: list(&["Read", "Glob", "Grep"]),
        writing: list(&["Edit", "Write"]),
        executing: list(&["Bash"]),
    }
}

fn hooks() -> serde_json::Value {
    serde_json::json!({"PreToolUse": [{"matcher": "*",
        "hooks": [{"type": "command", "command": "/gate"}]}]})
}

/// Section 3.3, third row: the floor and the run's hooks, and no permission
/// mode; the document is one a restricted invocation carrying those hooks
/// accepts, and it grants nothing.
#[test]
fn judge_session_settings_document_carries_the_floor_and_hooks_and_no_mode() {
    let document: serde_json::Value =
        serde_json::from_str(&settings_document(Some(hooks()))).unwrap();
    assert_eq!(
        document["permissions"]["deny"],
        serde_json::json!(statecraft_home::settings::DENY_FLOOR)
    );
    assert!(document["permissions"].get("defaultMode").is_none());
    assert_eq!(document["hooks"], hooks());
    let bare: serde_json::Value = serde_json::from_str(&settings_document(None)).unwrap();
    assert_eq!(bare, statecraft_home::session::payload());

    let floor: Vec<String> = statecraft_home::settings::DENY_FLOOR
        .iter()
        .map(|r| (*r).to_string())
        .collect();
    let invocation = Invocation::new("/bin/true", &floor, None)
        .restricted_to_reading(&classes())
        .with_hooks(hooks())
        .with_settings_document(settings_document(Some(hooks())))
        .unwrap();
    assert_eq!(invocation.granted_mode(), None);
    assert!(invocation.is_restricted());
}

struct Places {
    root: tempfile::TempDir,
}

impl Places {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for d in ["home", "target/workspace", "exchange", "records"] {
            std::fs::create_dir_all(root.path().join(d)).unwrap();
        }
        Self { root }
    }

    fn at(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join(name)
    }
}

/// Launch with `manifest`'s tokens and the given session directory name.
fn attempt(places: &Places, supports: Vec<Capability>, name: &str) -> Result<(), NotLaunched> {
    let mut manifest = statecraft_adapter_claude_code::manifest();
    manifest.supports = supports;
    let inputs = vec![
        ("frame.md".to_string(), b"frame".to_vec()),
        ("candidate.diff".to_string(), b"diff".to_vec()),
    ];
    let exchange = places.at("exchange");
    launch(Judge {
        home: &places.at("home"),
        target: &places.at("target"),
        workspace: &places.at("target/workspace"),
        base_commit: &"0".repeat(40),
        attempt_exchange: &exchange,
        records: &places.at("records"),
        name,
        inputs: &inputs,
        prompt: b"judge".to_vec(),
        hooks: None,
        gate: None,
        environment: construct(&Blueprint::empty(), &CheckSuiteCommands::default()),
        program: Path::new("/bin/sh"),
        path: "/usr/bin:/bin",
        probe_executable: Path::new("/bin/sh"),
        manifest: &manifest,
        classes: &classes(),
        per_run_config_dir: false,
        deadline_seconds: 5,
        run_id: "082-x",
        attempt: 1,
        cancel: None,
    })
    .map(|_| ())
}

/// Section 3.3, second row, and spec 089 section 3.3 rule 3: an adapter
/// whose manifest cannot restrict a tool set is refused before any process,
/// after the inputs are written where the session would read them.
#[test]
fn judge_session_without_tool_allowlist_is_refused_before_spawn() {
    let places = Places::new();
    let without: Vec<Capability> = statecraft_adapter_claude_code::manifest()
        .supports
        .into_iter()
        .filter(|c| *c != Capability::ToolAllowlist)
        .collect();
    let refused = attempt(&places, without, "spec-conformance.1.1").unwrap_err();
    assert_eq!(refused.reason, "adapter-preflight", "{refused:?}");
    let directory = session_directory(&places.at("exchange"), "spec-conformance.1.1");
    assert_eq!(std::fs::read(directory.join("frame.md")).unwrap(), b"frame");
    assert_eq!(
        std::fs::read(directory.join("candidate.diff")).unwrap(),
        b"diff"
    );
    assert_eq!(
        std::fs::read_dir(places.at("target/workspace"))
            .unwrap()
            .count(),
        0
    );
}

/// A session's exchange directory is fresh: one that exists already is
/// not reused, and nothing is started.
#[test]
fn judge_session_directory_that_exists_is_not_reused() {
    let places = Places::new();
    let directory = session_directory(&places.at("exchange"), "coverage.1.7");
    std::fs::create_dir_all(&directory).unwrap();
    let supports = statecraft_adapter_claude_code::manifest().supports;
    let refused = attempt(&places, supports, "coverage.1.7").unwrap_err();
    assert_eq!(refused.reason, "boundary-unavailable", "{refused:?}");
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
}
