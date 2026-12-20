//! The confined producer run of `land open`'s completion commit (spec 085
//! section 3.4 step 3).
//!
//! `compile` and `index` parse every spec and hash every file of a tree a
//! session wrote, so they run inside the protected evidence boundary of spec
//! 004 section 3.18: the scratch tree and the admission's own temporary
//! directory are the only writable roots, and nothing else of the home, the
//! records or the operator's checkout is writable. The producer is asked in
//! the same confinement whether the tree is fresh and the spec complete.
//!
//! `land ratify`'s ratification commit (spec 130 section 3.6 step 3) runs
//! the same refresh in the same confinement, and asks instead whether the
//! producer reports the spec `approved`.

use crate::confinement::{Roots, admit};
use statecraft_adapter::supervisor::capture_confined;
use std::path::Path;
use std::time::{Duration, Instant};

/// The most one refresh may take, every producer process together.
pub const DEADLINE: Duration = Duration::from_secs(300);

/// What the producer must report of the spec once the tree is fresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// `implementation: complete` (spec 085 section 3.4 step 3).
    Complete,
    /// `status: approved` (spec 130 section 3.6 step 3).
    Approved,
}

/// What one refresh is given.
pub struct Refresh<'a> {
    /// The protected product home.
    pub home: &'a Path,
    /// The operator's checkout, read-only.
    pub target: &'a Path,
    /// The exchange area the scratch tree lies in.
    pub exchange: &'a Path,
    /// The protected launch records.
    pub records: &'a Path,
    /// The scratch tree: the one writable root besides the temporary
    /// directory.
    pub tree: &'a Path,
    /// The producer the base pins, as the caller resolved it.
    pub program: &'a Path,
    /// The executable the boundary's self-test runs.
    pub probe: &'a Path,
    /// The search path the producer is given.
    pub path: &'a str,
    /// The spec the refresh must report as [`Refresh::expect`] says.
    pub spec_id: &'a str,
    /// What the producer must report of it.
    pub expect: Expect,
}

/// Run `compile` and `index` over the scratch tree, then ask `check` and
/// `registry list --json` in the same confinement.
///
/// # Errors
///
/// In words: the boundary could not be established, a process failed or
/// exceeded [`DEADLINE`], the tree is not fresh, or the spec is not reported
/// as expected.
pub fn refresh(r: &Refresh<'_>) -> Result<(), String> {
    let started = Instant::now();
    let admitted = admit(
        Roots {
            home: r.home,
            target: r.target,
            workspace: r.tree,
            exchange: r.exchange,
            records: r.records,
            gate: None,
            questions: None,
            git_writes: vec![],
            provider: false,
            authenticated: false,
            credential: None,
            witness: false,
        },
        r.probe,
        r.path,
    )
    .map_err(|e| format!("the boundary could not be established: {e}"))?;
    let program = admitted
        .boundary
        .resolve(r.program, r.path)
        .map_err(|e| format!("the producer cannot run confined: {e}"))?;
    let mut variables = admitted.variables.clone();
    variables.insert("PATH".into(), r.path.to_string());
    if let Some(scratch) = variables.get("TMPDIR").cloned() {
        variables.insert("HOME".into(), scratch);
    }
    let mut last = Vec::new();
    for args in [
        &["compile"][..],
        &["index"],
        &["check"],
        &["registry", "list", "--json"],
    ] {
        admitted
            .retest(r.probe)
            .map_err(|e| format!("the boundary self-test failed: {e}"))?;
        let left = DEADLINE.saturating_sub(started.elapsed());
        let captured = capture_confined(
            &program,
            args,
            r.tree,
            &variables,
            b"",
            left,
            &admitted.boundary,
        )
        .map_err(|e| format!("`{}` could not run: {e}", args.join(" ")))?;
        if captured.timed_out {
            return Err(format!(
                "the refresh exceeded {} seconds",
                DEADLINE.as_secs()
            ));
        }
        if captured.code != Some(0) || captured.surviving_processes.is_some() {
            return Err(format!(
                "`{}` ended {}",
                args.join(" "),
                captured
                    .code
                    .map_or_else(|| "by a signal".to_string(), |c| format!("with exit {c}"))
            ));
        }
        last = captured.stdout;
    }
    let listed: serde_json::Value = serde_json::from_slice(&last)
        .map_err(|e| format!("`registry list --json` is not JSON: {e}"))?;
    let rows = statecraft_run::report::parse_lifecycle(&listed, "")
        .map_err(|e| format!("`registry list --json`: {e}"))?;
    let row = rows.into_iter().find(|row| row.id == r.spec_id);
    let (reported, wanted) = match r.expect {
        Expect::Complete => (row.and_then(|row| row.implementation), "complete"),
        Expect::Approved => (row.map(|row| row.status), "approved"),
    };
    if reported.as_deref() == Some(wanted) {
        Ok(())
    } else {
        Err(format!(
            "after the refresh the producer reports {} as {}",
            r.spec_id,
            reported.as_deref().unwrap_or("absent")
        ))
    }
}
