//! The candidate build at an attempt's conclusion, and the one reading of
//! the workspace that it and `accept` share.
//!
//! Spec 084. [`read`] decides what of a workspace is in a candidate (spec
//! 081 sections 3.1 to 3.3): a path that is tracked, and every other path
//! the base's committed ignore rules do not ignore. The build calls it with
//! the base commit's paths as tracked (section 3.2), `accept` with the
//! candidate commit's (spec 081 section 3.1), so the two can never disagree
//! about a rule. [`build`] turns that reading into the commit
//! [`statecraft_run::candidate`] writes.

use statecraft_adapter::boundary::{DataRoot, Excluded, Snapshot};
use statecraft_run::candidate::{Exclusions, Record, State};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Read the candidate's paths from a held workspace.
///
/// `tracked` is read whatever rule matches it, and a directory holding a
/// tracked path is entered. `skipped` is left out without asking a rule.
/// Every other entry is put to the `.gitignore` files of `base_tree`, an
/// export of the base commit, before anything of it is opened.
///
/// # Errors
///
/// What ended the read: a bound, an entry of a kind that is not read, or a
/// rule question that had no answer.
pub fn read(
    workspace: &DataRoot,
    tracked: &BTreeSet<PathBuf>,
    skipped: &BTreeSet<PathBuf>,
    base_tree: &Path,
) -> Result<(Snapshot, Excluded), String> {
    let holds_tracked: BTreeSet<&Path> = tracked
        .iter()
        .flat_map(|path| path.ancestors().skip(1))
        .collect();
    // Spec 081 section 3.2: the rules are the base export's `.gitignore`
    // files, read through a Git directory that carries nothing of the
    // target's or the workspace's.
    let scratch = tempfile::Builder::new()
        .prefix("statecraft-base-ignore-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let mut rules = statecraft_run::trusted_git::BaseIgnore::open(base_tree, scratch.path())
        .map_err(|e| e.to_string())?;
    // Tracked wins: a tracked path, and a directory that holds one, is never
    // put to the rules. Everything else is, before anything of it is opened.
    workspace
        .snapshot_excluding(&mut |path, directory| {
            if skipped.contains(path) {
                return Ok(true);
            }
            if tracked.contains(path) || (directory && holds_tracked.contains(path)) {
                return Ok(false);
            }
            rules
                .ignores(path, directory)
                .map_err(|e| std::io::Error::other(format!("base ignore rules: {e}")))
        })
        .map_err(|e| e.to_string())
}

/// What the build is told about the attempt.
pub struct Attempt<'a> {
    /// The operator's target.
    pub target: &'a Path,
    /// The attempt's workspace.
    pub workspace: &'a Path,
    /// The run.
    pub run_id: &'a str,
    /// The attempt number.
    pub number: u32,
    /// The base commit the attempt's intent records.
    pub base: &'a str,
    /// The base commit recorded by the attempt the workspace was prepared
    /// for.
    pub prepared_base: &'a str,
    /// What the supervisor knows of a process that outlived the attempt.
    pub survivors: Option<String>,
}

/// Build a completed attempt's candidate (spec 084 sections 3.1 to 3.5).
pub fn build(attempt: &Attempt<'_>) -> Record {
    let none = |state, detail: String| Record::without_commit(state, attempt.base, detail);
    // Section 3.1: only after every supervised process has ended.
    if let Some(survivors) = &attempt.survivors {
        return none(
            State::NotBuilt,
            format!("a supervised process had not ended: {survivors}"),
        );
    }
    // Section 3.5: files that descend from another commit are not a change
    // against this one.
    if attempt.base != attempt.prepared_base {
        return none(
            State::BaseDiffers,
            format!(
                "the workspace was prepared from {}, and this attempt's base is {}",
                attempt.prepared_base, attempt.base
            ),
        );
    }
    let base = match statecraft_run::candidate::base_tree(attempt.target, attempt.base) {
        Ok(base) => base,
        Err(e) => return none(State::NotBuilt, e.to_string()),
    };
    let export = match crate::coverage::export(attempt.target, attempt.base) {
        Ok(export) => export,
        Err(e) => return none(State::NotBuilt, e),
    };
    let skipped: BTreeSet<PathBuf> = base.gitlinks.keys().cloned().collect();
    let read = DataRoot::open(attempt.workspace)
        .map_err(|e| e.to_string())
        .and_then(|workspace| read(&workspace, &base.paths, &skipped, &export.tree()));
    let (files, excluded) = match read {
        Ok(read) => read,
        Err(detail) => return none(State::Unreadable, detail),
    };
    if let Some(detail) = refused(&files) {
        return none(State::Unreadable, detail);
    }
    let mut record = statecraft_run::candidate::build(
        attempt.target,
        attempt.base,
        attempt.run_id,
        attempt.number,
        &files,
        &base.gitlinks,
    );
    record.exclusions = Some(exclusions(&excluded));
    record
}

/// The first entry of a reading that no candidate may hold, as the build's
/// one-line detail, or `None`.
///
/// `accept` judges a committed candidate from an export of its commit (spec
/// 084 section 3.7), and that export refuses some entries a tree can hold: a
/// name that is not UTF-8, a `.git` component in any case (section 3.2:
/// another repository's, and Git itself rejects such a tree), and a symbolic
/// link whose text leaves the tree. A candidate holding one would be
/// recorded `committed` and could never be judged, so the build ends
/// `unreadable` on it (section 3.5). The rule is the export's own,
/// [`statecraft_run::trusted_git::export_refusal`], asked here before
/// anything is written.
fn refused(files: &Snapshot) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    files.iter().find_map(|(path, (mode, bytes))| {
        let link = (*mode == 0o120000).then_some(bytes.as_slice());
        statecraft_run::trusted_git::export_refusal(path.as_os_str().as_bytes(), link).map(
            |refusal| {
                format!(
                    "the workspace holds an entry no candidate can hold, at {}: {refusal}",
                    path.display()
                )
            },
        )
    })
}

/// A read's measurement of what it excluded, as the records carry it.
pub fn exclusions(excluded: &Excluded) -> Exclusions {
    Exclusions {
        entries: excluded.entries,
        bytes: excluded.bytes,
        complete: excluded.complete,
    }
}

/// The paragraph a `run` attempt's prompt carries after its first sentence
/// (spec 084 section 3.8). Advice to the session, and evidence of nothing.
pub const PROMPT: &str = "Leave your work in the work tree. When you finish, the run records every\n\
file there that the repository does not ignore as the change: do not commit,\n\
and remove any scratch file you do not want in it.";

/// The prompt of a `run` attempt: its one sentence, then [`PROMPT`].
pub fn prompt(spec_id: &str) -> String {
    format!("Implement {spec_id} in this workspace.\n\n{PROMPT}\n")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    fn reading(entries: &[(&[u8], u32, &[u8])]) -> super::Snapshot {
        use std::os::unix::ffi::OsStrExt;
        entries
            .iter()
            .map(|(path, mode, bytes)| {
                (
                    PathBuf::from(std::ffi::OsStr::from_bytes(path)),
                    (*mode, bytes.to_vec()),
                )
            })
            .collect()
    }

    /// Spec 084 section 3.5: what the export `accept` judges from refuses,
    /// the build refuses first, naming the path. The name that is not UTF-8
    /// is tested here on a reading held in memory, because not every
    /// filesystem will create one.
    #[test]
    fn the_build_refuses_what_the_export_refuses_and_names_the_path() {
        let kept = reading(&[
            (b"a.txt", 0o100644, b"x"),
            (b"bin/tool", 0o100755, b"x"),
            (b"docs/alias", 0o120000, b"../a.txt"),
            (b".gitignore", 0o100644, b"target/\n"),
            // Link-shaped bytes in a regular file are content, not a link.
            (b"notes/path.txt", 0o100644, b"/usr/bin/python3"),
        ]);
        assert_eq!(super::refused(&kept), None);
        for (path, mode, bytes, named, why) in [
            (
                &b".venv/bin/python"[..],
                0o120000,
                &b"/usr/bin/python3"[..],
                ".venv/bin/python",
                "leaves the tree",
            ),
            (
                b"docs/shared",
                0o120000,
                b"../../x",
                "docs/shared",
                "leaves the tree",
            ),
            (
                b"sub/.GIT/config",
                0o100644,
                b"x",
                "sub/.GIT/config",
                ".git",
            ),
            (b"sub/.git", 0o100644, b"x", "sub/.git", ".git"),
            (b"sub/caf\xe9.txt", 0o100644, b"x", "sub/caf", "not UTF-8"),
        ] {
            let detail =
                super::refused(&reading(&[(b"a.txt", 0o100644, b"x"), (path, mode, bytes)]))
                    .unwrap_or_else(|| panic!("{named} was not refused"));
            assert!(detail.contains(named), "{detail}");
            assert!(detail.contains(why), "{detail}");
        }
    }

    /// Spec 084 section 3.1 rule 1: whatever the supervisor reports of a
    /// process it could not end, or of a group it could not establish had
    /// ended, withholds the build before anything is read or written.
    #[test]
    fn a_reported_survivor_or_an_unanswered_probe_ends_the_build_not_built() {
        let target = tempfile::tempdir().unwrap();
        for survivors in [
            "process group 42 still had members after the kill",
            "could not establish that process group 42 has ended: Operation not permitted",
        ] {
            let record = super::build(&super::Attempt {
                target: target.path(),
                workspace: &target.path().join("workspace"),
                run_id: "107-x",
                number: 1,
                base: "abc",
                prepared_base: "abc",
                survivors: Some(survivors.to_string()),
            });
            assert_eq!(record.state, super::State::NotBuilt, "{record:?}");
            assert!(record.detail.unwrap().contains(survivors));
            assert_eq!(record.commit, None);
        }
    }

    #[test]
    fn the_prompt_is_the_sentence_and_then_the_fixed_paragraph() {
        assert_eq!(
            super::prompt("107-x"),
            "Implement 107-x in this workspace.\n\n\
             Leave your work in the work tree. When you finish, the run records every\n\
             file there that the repository does not ignore as the change: do not commit,\n\
             and remove any scratch file you do not want in it.\n"
        );
    }
}
