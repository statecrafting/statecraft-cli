//! The completion commit of `land open` (spec 085 section 3.4): the one edit
//! to a spec's front matter, the bound on what a refreshed tree may change,
//! and the tree and commit built from what is inside it.
//!
//! The producer run that refreshes the derived shards is not here: it is
//! confined, and the confinement is the product home's. This module is given
//! the tree before and after that run, read as data, and decides from them
//! alone. Git is the operator's own, as for the delivered commit.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A tree read as data: each path with its Git mode and its bytes (a link's
/// bytes are its text).
pub type Files = BTreeMap<PathBuf, (u32, Vec<u8>)>;

/// Why delivery did not complete the spec: the closed set of section 3.5, in
/// the order section 3.3 decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The policy at the base is not `delivery`.
    NotConfigured,
    /// The spec is not `approved` and pending or in progress at the base, or
    /// its front matter has no single `implementation:` line.
    SpecNotPending,
    /// The acceptance did not run the spec's whole suite.
    SuiteIncomplete,
    /// The refresh did not run, failed, or left the tree stale.
    RefreshFailed,
    /// The refresh changed a path outside the bound.
    OutOfBounds,
}

impl Reason {
    /// The word the record and the pull request carry.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::NotConfigured => "not-configured",
            Self::SpecNotPending => "spec-not-pending",
            Self::SuiteIncomplete => "suite-incomplete",
            Self::RefreshFailed => "refresh-failed",
            Self::OutOfBounds => "out-of-bounds",
        }
    }
}

/// Where the run's spec lives in a tree.
#[must_use]
pub fn spec_path(spec_id: &str) -> PathBuf {
    PathBuf::from(format!("specs/{spec_id}/spec.md"))
}

/// The completion commit's message.
#[must_use]
pub fn message(spec_id: &str) -> String {
    format!("statecraft: {spec_id} implementation complete\n")
}

/// Step 2: the spec's bytes with the one `implementation:` line of its front
/// matter (between its first two `---` lines) replaced by `implementation:
/// complete`, its line ending kept. `None` when there is no front matter, or
/// no such line in it, or more than one.
#[must_use]
pub fn edit(spec: &[u8]) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = spec.split_inclusive(|b| *b == b'\n').collect();
    let bare = |line: &[u8]| -> Vec<u8> {
        line.strip_suffix(b"\n")
            .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
            .unwrap_or(line)
            .to_vec()
    };
    let mut fences = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| bare(l) == b"---")
        .map(|(i, _)| i);
    let (open, close) = (fences.next()?, fences.next()?);
    if lines[..open].iter().any(|l| !bare(l).is_empty()) {
        return None;
    }
    let mut found = (open + 1..close).filter(|i| lines[*i].starts_with(b"implementation:"));
    let at = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let ending = &lines[at][bare(lines[at]).len()..];
    let mut out = Vec::with_capacity(spec.len());
    for (i, line) in lines.iter().enumerate() {
        if i == at {
            out.extend_from_slice(b"implementation: complete");
            out.extend_from_slice(ending);
        } else {
            out.extend_from_slice(line);
        }
    }
    Some(out)
}

/// One path the completion commit changes: its new mode and bytes, or
/// `None` where the refresh removed it.
pub type Change = (PathBuf, Option<(u32, Vec<u8>)>);

/// Step 4: compare the tree after the refresh with the delivered commit's.
/// The only paths that may differ are `spec`, whose bytes must be exactly
/// `edited` at its delivered mode, and paths under `derived`. Answers the
/// changes in path order.
///
/// # Errors
///
/// The first path, in path order, that differs outside the bound; the spec
/// itself when it does not hold exactly the edit.
pub fn bound(
    before: &Files,
    after: &Files,
    spec: &Path,
    edited: &[u8],
    derived: &Path,
) -> Result<Vec<Change>, PathBuf> {
    let derived = (!derived.as_os_str().is_empty()
        && derived.is_relative()
        && derived
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_))))
    .then_some(derived);
    let mut paths: Vec<&PathBuf> = before.keys().chain(after.keys()).collect();
    paths.sort();
    paths.dedup();
    let mut changes = Vec::new();
    for path in paths {
        let (was, now) = (before.get(path), after.get(path));
        if path == spec {
            let mode = was.map(|(mode, _)| *mode);
            if now.map(|(m, b)| (Some(*m), b.as_slice())) != Some((mode, edited)) {
                return Err(path.clone());
            }
        } else if was == now {
            continue;
        } else if !derived.is_some_and(|d| path.starts_with(d) && path != d) {
            return Err(path.clone());
        }
        changes.push((path.clone(), now.cloned()));
    }
    Ok(changes)
}

fn git_with(root: &Path, index: &Path, args: &[&str], input: &[u8]) -> Result<String, String> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_INDEX_FILE", index)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "could not execute git".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input).map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("git {} failed", args[0]));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// The completion commit's tree: the delivered commit's with `changes`
/// applied, built in a private index at `index` from the bytes given and
/// never from a work tree.
///
/// # Errors
///
/// A Git step failed.
pub fn tree(
    root: &Path,
    delivered: &str,
    changes: &[Change],
    index: &Path,
) -> Result<String, String> {
    use std::os::unix::ffi::OsStrExt;
    git_with(root, index, &["read-tree", delivered], b"")?;
    let (mut info, mut removed) = (Vec::new(), Vec::new());
    for (path, now) in changes {
        let path = path.as_os_str().as_bytes();
        match now {
            Some((mode, bytes)) => {
                let blob = git_with(
                    root,
                    index,
                    &["hash-object", "-w", "--no-filters", "--stdin"],
                    bytes,
                )?;
                info.extend_from_slice(format!("{mode:o} {blob}\t").as_bytes());
                info.extend_from_slice(path);
                info.push(0);
            }
            None => {
                removed.extend_from_slice(path);
                removed.push(0);
            }
        }
    }
    git_with(root, index, &["update-index", "-z", "--index-info"], &info)?;
    git_with(
        root,
        index,
        &["update-index", "-z", "--force-remove", "--stdin"],
        &removed,
    )?;
    git_with(root, index, &["write-tree"], b"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edit_replaces_the_one_implementation_line_and_nothing_else() {
        let spec = b"---\nid: x\nimplementation: pending\nstatus: approved\n---\n\nimplementation: prose\n";
        assert_eq!(
            edit(spec).unwrap(),
            b"---\nid: x\nimplementation: complete\nstatus: approved\n---\n\nimplementation: prose\n"
        );
        let crlf = b"---\r\nimplementation: in-progress\r\n---\r\n";
        assert_eq!(
            edit(crlf).unwrap(),
            b"---\r\nimplementation: complete\r\n---\r\n"
        );
        for refused in [
            &b"---\nid: x\n---\nimplementation: pending\n"[..],
            b"---\nimplementation: pending\nimplementation: pending\n---\n",
            b"no front matter\n---\nimplementation: pending\n---\n",
            b"---\nimplementation: pending\n",
        ] {
            assert_eq!(edit(refused), None, "{}", String::from_utf8_lossy(refused));
        }
    }

    #[test]
    fn the_bound_admits_the_edit_and_derived_paths_and_names_the_first_other() {
        let file = |bytes: &[u8]| (0o100644, bytes.to_vec());
        let spec = PathBuf::from("specs/x/spec.md");
        let before: Files = [
            (spec.clone(), file(b"old")),
            ("a.txt".into(), file(b"a")),
            ("d/gone.json".into(), file(b"g")),
        ]
        .into();
        let mut after = before.clone();
        after.insert(spec.clone(), file(b"new"));
        after.insert("d/new.json".into(), file(b"n"));
        after.remove(Path::new("d/gone.json"));
        let changes = bound(&before, &after, &spec, b"new", Path::new("d")).unwrap();
        let paths: Vec<_> = changes
            .iter()
            .map(|(p, _)| p.display().to_string())
            .collect();
        assert_eq!(paths, ["d/gone.json", "d/new.json", "specs/x/spec.md"]);
        assert_eq!(changes[0].1, None);

        let mut stray = after.clone();
        stray.insert("b.txt".into(), file(b"b"));
        stray.insert("z.txt".into(), file(b"z"));
        assert_eq!(
            bound(&before, &stray, &spec, b"new", Path::new("d")),
            Err(PathBuf::from("b.txt"))
        );
        // The spec must hold exactly the edit.
        let mut other = after.clone();
        other.insert(spec.clone(), file(b"new, and more"));
        assert_eq!(
            bound(&before, &other, &spec, b"new", Path::new("d")),
            Err(spec.clone())
        );
        // A derived directory that is not a plain relative path bounds nothing.
        for derived in ["", "/d", "../d"] {
            assert!(bound(&before, &after, &spec, b"new", Path::new(derived)).is_err());
        }
    }
}
