//! The candidate the supervisor builds when an attempt completes.
//!
//! Spec 084. Acceptance judges a commit, and until that spec nothing made
//! one. [`build`] writes one commit from files the caller read as data: its
//! tree is exactly those files (and the base's submodule entries), its only
//! parent is the attempt's base commit, and its author, dates and message are
//! fixed here, so the commit's identity is a function of the base, the bytes,
//! the run and the attempt number (I-1). It is named by a reference no
//! confined process can write (section 3.4).
//!
//! Nothing here reads the workspace. Which paths are in the tree is the
//! caller's reading (section 3.2); this module turns that reading into
//! objects with the trusted Git of spec 004 section 3.18 rule 4, through one
//! `fast-import` stream that carries the bytes, the identity and the dates.
//! No hook runs for it and nothing in it is signed, whatever any
//! configuration says.

use crate::trusted_git;
use crate::workspace::WorkspaceError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The author and the committer of every candidate (section 3.3).
pub const IDENTITY: &str = "statecraft <candidate@statecraft.invalid>";

/// The mode of a tree entry that is another repository's commit.
pub const GITLINK: u32 = 0o160000;

/// The reference that names an attempt's candidate (section 3.4).
pub fn reference(run_id: &str, attempt: u32) -> String {
    format!("refs/statecraft/candidates/{run_id}/{attempt}")
}

/// The commit message (section 3.3).
pub fn message(run_id: &str, attempt: u32) -> String {
    format!("statecraft candidate {run_id} attempt {attempt}\n")
}

/// How a build ended (section 3.5). Exactly one, and none of them changes
/// the attempt's outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// The tree differs from the base's, and the commit and reference exist.
    Committed,
    /// The tree equals the base's. No commit and no reference.
    Empty,
    /// The workspace could not be read as section 3.2 requires.
    Unreadable,
    /// The workspace was prepared from another base commit.
    BaseDiffers,
    /// Anything else. Nothing the build wrote is relied on.
    NotBuilt,
}

impl State {
    /// The state as it is written.
    pub fn word(self) -> &'static str {
        match self {
            State::Committed => "committed",
            State::Empty => "empty",
            State::Unreadable => "unreadable",
            State::BaseDiffers => "base-differs",
            State::NotBuilt => "not-built",
        }
    }
}

/// What a read of the workspace left out as ignored at the base (spec 081
/// section 3.5): the build's, in the outcome's `candidate` member, and
/// candidate identification's, in `accept`'s answer. Evidence that exclusion
/// happened and how much; never part of the receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exclusions {
    /// Excluded entries that are not directories.
    pub entries: u64,
    /// The sizes of the excluded regular files, read without opening them.
    pub bytes: u64,
    /// `false` when the measurement stopped early and the figures are lower
    /// bounds.
    pub complete: bool,
}

impl Exclusions {
    /// The one line the text output carries.
    pub fn describe(&self) -> String {
        format!(
            "  excluded as ignored at the base: {} entr{}, {} byte(s), measurement {}\n",
            self.entries,
            if self.entries == 1 { "y" } else { "ies" },
            self.bytes,
            if self.complete {
                "complete"
            } else {
                "incomplete (lower bounds)"
            }
        )
    }
}

/// The `candidate` member of an attempt's outcome (section 3.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// How the build ended.
    pub state: State,
    /// The commit, when `committed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Its tree, when `committed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// The base commit the candidate was built on.
    pub parent: String,
    /// The reference of section 3.4, when `committed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Blobs written into the tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<u64>,
    /// Their total size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// What the read excluded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusions: Option<Exclusions>,
    /// For a state that built nothing: what was met, in one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Record {
    /// A build that wrote nothing, and why.
    pub fn without_commit(state: State, parent: &str, detail: impl ToString) -> Self {
        Self {
            state,
            commit: None,
            tree: None,
            parent: parent.to_string(),
            reference: None,
            entries: None,
            bytes: None,
            exclusions: None,
            detail: Some(detail.to_string()),
        }
    }

    /// The member as an attempt's outcome detail holds it, when it reads.
    pub fn from_detail(detail: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(detail.get("candidate")?.clone()).ok()
    }

    /// One line for `run show` and for `accept`.
    pub fn describe(&self) -> String {
        match (&self.commit, &self.detail) {
            (Some(commit), _) => format!("{} {commit}", self.state.word()),
            (None, Some(detail)) => format!("{}: {detail}", self.state.word()),
            (None, None) => self.state.word().to_string(),
        }
    }
}

/// What the base commit's tree holds: every path it tracks, and which of
/// them are another repository's commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseTree {
    /// Every tracked path that is a file or a link.
    pub paths: std::collections::BTreeSet<PathBuf>,
    /// Each submodule entry, with the commit the base records for it.
    pub gitlinks: BTreeMap<PathBuf, String>,
}

/// Read the base commit's tree, without touching any work tree.
pub fn base_tree(target: &Path, base: &str) -> Result<BaseTree, WorkspaceError> {
    use std::os::unix::ffi::OsStrExt;
    let listed = trusted_git::output(target, &["ls-tree", "-r", "-z", "--full-tree", base])?;
    let mut tree = BaseTree::default();
    for line in listed.stdout.split(|b| *b == 0).filter(|l| !l.is_empty()) {
        let malformed = || WorkspaceError::Git {
            args: "ls-tree".into(),
            dir: target.display().to_string(),
            detail: "the base tree listing does not read".into(),
        };
        let tab = line
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(malformed)?;
        let path = PathBuf::from(std::ffi::OsStr::from_bytes(&line[tab + 1..]));
        let mut fields = line[..tab].split(|b| *b == b' ');
        let (Some(mode), Some(_), Some(identity)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(malformed());
        };
        if mode == b"160000" {
            tree.gitlinks
                .insert(path, String::from_utf8_lossy(identity).into_owned());
        } else {
            tree.paths.insert(path);
        }
    }
    Ok(tree)
}

/// A path as a `fast-import` command names it: quoted only when it must be.
fn stream_path(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    if !bytes.starts_with(b"\"") && !bytes.contains(&b'\n') {
        return bytes.to_vec();
    }
    let mut quoted = vec![b'"'];
    for byte in bytes {
        match byte {
            b'"' => quoted.extend_from_slice(b"\\\""),
            b'\\' => quoted.extend_from_slice(b"\\\\"),
            b'\n' => quoted.extend_from_slice(b"\\n"),
            other => quoted.push(*other),
        }
    }
    quoted.push(b'"');
    quoted
}

fn identity_of(target: &Path, revision: &str) -> Result<String, String> {
    trusted_git::output(target, &["rev-parse", "--verify", "--quiet", revision])
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .map_err(|e| e.to_string())
}

/// Build an attempt's candidate from files read as data (sections 3.3 to
/// 3.5).
///
/// `files` is every blob of the tree by path, each with its tree mode
/// (`100644`, `100755` or `120000`) and its bytes or link text. `gitlinks`
/// are carried over from the base unchanged. The result is `committed`,
/// `empty` or `not-built`; the two states that concern the read are the
/// caller's.
pub fn build(
    target: &Path,
    base: &str,
    run_id: &str,
    attempt: u32,
    files: &BTreeMap<PathBuf, (u32, Vec<u8>)>,
    gitlinks: &BTreeMap<PathBuf, String>,
) -> Record {
    let bytes: u64 = files.values().map(|(_, b)| b.len() as u64).sum();
    let counted = |mut record: Record| {
        record.entries = Some(files.len() as u64);
        record.bytes = Some(bytes);
        record
    };
    match write(target, base, run_id, attempt, files, gitlinks) {
        Ok(Some((commit, tree))) => counted(Record {
            state: State::Committed,
            commit: Some(commit),
            tree: Some(tree),
            parent: base.to_string(),
            reference: Some(reference(run_id, attempt)),
            entries: None,
            bytes: None,
            exclusions: None,
            detail: None,
        }),
        Ok(None) => {
            let mut record = counted(Record::without_commit(State::Empty, base, ""));
            record.detail = None;
            record
        }
        Err(detail) => counted(Record::without_commit(State::NotBuilt, base, detail)),
    }
}

/// The commit and its tree, or `None` when the tree is the base's.
fn write(
    target: &Path,
    base: &str,
    run_id: &str,
    attempt: u32,
    files: &BTreeMap<PathBuf, (u32, Vec<u8>)>,
    gitlinks: &BTreeMap<PathBuf, String>,
) -> Result<Option<(String, String)>, String> {
    use std::io::Write;
    use std::process::Stdio;
    let base = identity_of(target, &format!("{base}^{{commit}}"))?;
    // Section 3.3: the dates are the base commit's committer date, in UTC,
    // so two builds of the same bytes are one commit.
    let when = trusted_git::output(target, &["show", "-s", "--format=%ct", &base])
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .map_err(|e| e.to_string())?;
    if when.is_empty() || !when.bytes().all(|b| b.is_ascii_digit()) {
        return Err("the base commit's committer date does not read".into());
    }
    let named = reference(run_id, attempt);
    // The stream needs a reference to commit to. This one is the build's
    // own, overwritten by the next build and removed below; the candidate's
    // reference is created only once the tree is known to differ.
    let building = format!("refs/statecraft/building/{run_id}/{attempt}");
    let text = message(run_id, attempt);
    let mut head = Vec::new();
    write!(
        head,
        "commit {building}\nauthor {IDENTITY} {when} +0000\ncommitter {IDENTITY} {when} +0000\n\
         data {}\n{text}from {base}\ndeleteall\n",
        text.len()
    )
    .map_err(|e| e.to_string())?;
    let mut child = trusted_git::command(target)
        .map_err(|e| e.to_string())?
        .args([
            "fast-import",
            "--quiet",
            "--done",
            "--force",
            "--date-format=raw",
        ])
        .current_dir(target)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Buffered: the stream is a few short writes per file, and each would
    // otherwise be a system call on the pipe. A blob larger than the buffer
    // still goes through in one write.
    let mut input =
        std::io::BufWriter::new(child.stdin.take().ok_or("the object writer has no input")?);
    let (wrote, output) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> std::io::Result<()> {
            input.write_all(&head)?;
            for (path, (mode, bytes)) in files {
                input.write_all(format!("M {mode:o} inline ").as_bytes())?;
                input.write_all(&stream_path(path))?;
                input.write_all(format!("\ndata {}\n", bytes.len()).as_bytes())?;
                input.write_all(bytes)?;
                input.write_all(b"\n")?;
            }
            for (path, commit) in gitlinks {
                input.write_all(format!("M {GITLINK:o} {commit} ").as_bytes())?;
                input.write_all(&stream_path(path))?;
                input.write_all(b"\n")?;
            }
            input.write_all(b"done\n")?;
            // Flushed here so a failed write is reported; the pipe closes
            // when the closure drops the writer.
            input.flush()
        });
        let output = child.wait_with_output();
        (writer.join(), output)
    });
    let output = output.map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "the candidate's objects could not be written: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    match wrote {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(format!("the candidate's objects could not be written: {e}")),
        Err(_) => return Err("the candidate's objects could not be written".into()),
    }
    let discard = || {
        let _ = trusted_git::output(target, &["update-ref", "-d", &building]);
    };
    // A read that fails after the stream succeeded must not leave the
    // building reference behind: it is discarded on every way out.
    let read = || -> Result<(String, String, String), String> {
        let commit = identity_of(target, &format!("{building}^{{commit}}"))?;
        let tree = identity_of(target, &format!("{commit}^{{tree}}"))?;
        let base_tree = identity_of(target, &format!("{base}^{{tree}}"))?;
        Ok((commit, tree, base_tree))
    };
    let (commit, tree, base_tree) = match read() {
        Ok(read) => read,
        Err(e) => {
            discard();
            return Err(e);
        }
    };
    if tree == base_tree {
        // Section 3.5: an empty candidate is a state, never a commit.
        discard();
        return Ok(None);
    }
    // Section 3.4: created once, only if it does not exist. One that already
    // holds this commit is a build repeated; one that holds another is not
    // moved.
    let created = trusted_git::output(target, &["update-ref", &named, &commit, ""]);
    discard();
    if created.is_err() {
        match identity_of(target, &format!("{named}^{{commit}}")) {
            Ok(held) if held == commit => {}
            Ok(held) => {
                return Err(format!(
                    "{named} already holds {held}, not the commit built now, {commit}"
                ));
            }
            Err(_) => return Err(format!("{named} could not be created")),
        }
    }
    Ok(Some((commit, tree)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_quoted_only_when_the_stream_needs_it() {
        assert_eq!(stream_path(Path::new("a b/c.txt")), b"a b/c.txt");
        assert_eq!(stream_path(Path::new("\"q\".txt")), b"\"\\\"q\\\".txt\"");
        assert_eq!(stream_path(Path::new("a\nb\\c")), b"\"a\\nb\\\\c\"");
    }

    #[test]
    fn the_member_reads_back_and_an_older_outcome_has_none() {
        let record = Record::without_commit(State::BaseDiffers, "abc", "why");
        let detail = serde_json::json!({ "candidate": record });
        assert_eq!(detail["candidate"]["state"], "base-differs");
        assert_eq!(Record::from_detail(&detail), Some(record));
        assert_eq!(Record::from_detail(&serde_json::json!({})), None);
    }
}
