//! What `accept` observes for spec 128: the changed paths, the shared outputs
//! the base declares, and the owners `spec-spine scope evaluate` answers over
//! an export. The classes and what they do are `statecraft_acceptance`'s.
//!
//! Every read that fails is an `unknown` scope, which refuses: a diff or a
//! declaration that did not read is never an empty one.

use serde_json::{Value, json};
use statecraft_acceptance::scope::{Evaluation, Observed, classify, unknown};
use statecraft_run::review::{NotDeclared, Scope, ScopeChange, SharedOutputs};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The candidate whose scope is asked for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    pub target: &'a Path,
    pub base: &'a str,
    /// The export of the base `accept` already holds.
    pub base_tree: &'a Path,
    pub candidate: &'a str,
    /// `<run>/<attempt>`.
    pub attempt: &'a str,
    pub spec: &'a str,
    /// The spec-spine the target's judge resolves to, never the candidate's.
    pub program: &'a str,
    pub version: &'a str,
}

/// Whether the candidate stayed in its spec's territory.
pub(crate) fn of(asked: Asked<'_>) -> Scope {
    read(asked).unwrap_or_else(|reason| unknown(asked.base, asked.version, reason))
}

fn read(asked: Asked<'_>) -> Result<Scope, String> {
    let changes = changes(asked)?;
    let shared_outputs = shared_outputs(asked.target, asked.base)?;
    let shared = match &shared_outputs {
        SharedOutputs::Patterns(patterns) => matched(asked, patterns)?,
        SharedOutputs::Undeclared(_) => BTreeSet::new(),
    };
    let evaluated = |tree: &Path| {
        let paths: Vec<&String> = changes.keys().collect();
        evaluate(asked, tree, &paths)
    };
    classify(
        Observed {
            base: asked.base,
            spec_spine: asked.version,
            changes: &changes,
            shared_outputs: &shared_outputs,
            shared: &shared,
        },
        &evaluated(asked.base_tree)?,
        || evaluated(&crate::coverage::export(asked.target, asked.candidate)?.tree()),
    )
}

/// Section 3.3: the owners of `paths` in the committed index of `tree`.
fn evaluate(asked: Asked<'_>, tree: &Path, paths: &[&String]) -> Result<Evaluation, String> {
    let document = json!({"id": asked.attempt, "ownSpec": asked.spec, "mutable": paths});
    let failed = |e: std::io::Error| format!("`scope evaluate` could not run: {e}");
    let mut child = Command::new(asked.program)
        .args(["scope", "evaluate", "--repo"])
        .arg(tree)
        .args(["--scope", "-", "--json"])
        .current_dir(asked.target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    // A child that ends without reading its input closes the pipe; its output
    // then says what happened, so that error is not the answer.
    let written = child.stdin.take().map_or(Ok(()), |mut to| {
        to.write_all(document.to_string().as_bytes())
    });
    let output = child.wait_with_output().map_err(failed)?;
    match written {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => return Err(failed(e)),
        _ => {}
    }
    let evaluation = Evaluation::from_json(&output.stdout)?;
    if !output.status.success() {
        return Err(format!("`scope evaluate` ended with {}", output.status));
    }
    Ok(evaluation)
}

const DIFF: [&str; 5] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-renames",
    "-z",
];

/// The parts of a NUL-separated answer from git about the candidate's diff.
fn diff(asked: Asked<'_>, args: &[&str], pathspecs: &[String]) -> Result<Vec<String>, String> {
    let range = format!("{}..{}", asked.base, asked.candidate);
    let mut all = DIFF.to_vec();
    all.extend(args);
    all.extend([range.as_str(), "--"]);
    all.extend(pathspecs.iter().map(String::as_str));
    let output = statecraft_run::trusted_git::output(asked.target, &all)
        .map_err(|e| format!("the candidate's changed paths could not be read: {e}"))?;
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| {
            String::from_utf8(part.to_vec()).map_err(|_| "a changed path is not UTF-8".to_string())
        })
        .collect()
}

/// Section 3.2: every changed path and how it changed, rename detection off.
fn changes(asked: Asked<'_>) -> Result<BTreeMap<String, ScopeChange>, String> {
    diff(asked, &["--name-status"], &[])?
        .chunks(2)
        .map(|pair| match pair {
            [status, path] => {
                let change = match status.as_str() {
                    "A" => ScopeChange::Added,
                    "M" | "T" => ScopeChange::Modified,
                    "D" => ScopeChange::Removed,
                    other => return Err(format!("git answered status {other} for {path}")),
                };
                Ok((path.clone(), change))
            }
            _ => Err("git answered a status with no path".to_string()),
        })
        .collect()
}

/// The changed paths a `generated` pattern matches, by git's `:(glob)` as
/// `land restack` matches them.
fn matched(asked: Asked<'_>, patterns: &[String]) -> Result<BTreeSet<String>, String> {
    // Without a pathspec git would list every path.
    if patterns.is_empty() {
        return Ok(BTreeSet::new());
    }
    let pathspecs: Vec<String> = patterns.iter().map(|p| format!(":(glob){p}")).collect();
    Ok(diff(asked, &["--name-only"], &pathspecs)?
        .into_iter()
        .collect())
}

/// The `generated` patterns of the landing policy committed at the base.
fn shared_outputs(target: &Path, base: &str) -> Result<SharedOutputs, String> {
    let undeclared = SharedOutputs::Undeclared(NotDeclared::NotDeclared);
    if crate::coverage::declaration_at(target, base)?.is_none() {
        return Ok(undeclared);
    }
    let (policy, _) = statecraft_land::deliver::policy_at(target, base)
        .map_err(|e| format!("the landing policy at the base: {e}"))?;
    let Some(supplied) = policy
        .require(&["generated"])
        .ok()
        .and_then(|mut used| used.remove("generated"))
    else {
        return Ok(undeclared);
    };
    Ok(SharedOutputs::Patterns(
        supplied
            .value
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|group| group["paths"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    ))
}
