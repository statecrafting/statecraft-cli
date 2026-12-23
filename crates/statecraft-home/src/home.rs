//! The one Statecraft-managed global environment.
//!
//! Spec 002 section 3.11. `~/.statecraft/`, overridden by `STATECRAFT_HOME`.
//! The override is not new: spec 006 section 5 recorded it, and the resolution
//! moves here so one function answers "where is the home" for the binary, the
//! library and every test.
//!
//! Three rules the shape keeps, and each is a property a test can hold:
//!
//! 1. **Extend, never replace.** This module reads and writes only the files it
//!    owns. `projects.json` and `qualifications.json` belong to specs 002 and
//!    004 and are never rewritten here, so adopting this shape loses no record.
//! 2. **An absent home is an empty home.** Every read answers without one.
//! 3. **No credential lives here.** Nothing in this module reads, writes or
//!    relocates a provider credential or a platform token.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The environment variable that relocates the product home.
pub const HOME_ENV: &str = "STATECRAFT_HOME";

/// The directory name under a user's home.
pub const HOME_DIR: &str = ".statecraft";

/// The schema version of the files this module owns.
///
/// Spec 002 section 5, 2026-09-25, on spec 006's JSON convention: `home.json`
/// and `tools.json` are **strict within this version**. A member this build
/// does not know is refused under version 1, naming the member; a file that
/// declares another version is refused by that version before any member is
/// read, so a newer file never reads as a malformed one.
pub const HOME_VERSION: u32 = 1;

/// Where the product home is for this process.
///
/// `STATECRAFT_HOME` wins. Otherwise `$HOME/.statecraft`, and with no `HOME`
/// either, `./.statecraft`, which keeps a process in a stripped environment
/// answering rather than panicking.
pub fn resolve() -> PathBuf {
    if let Ok(explicit) = std::env::var(HOME_ENV)
        && !explicit.is_empty()
    {
        return PathBuf::from(explicit);
    }
    let base = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    Path::new(&base).join(HOME_DIR)
}

/// The declared shape of a product home.
///
/// A type rather than a set of free functions so a caller cannot half-name a
/// home: every path below is derived from one root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    /// A layout rooted at an explicit directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The layout for this process's resolved home.
    pub fn resolved() -> Self {
        Self::new(resolve())
    }

    /// The home's root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Personal defaults and the operator's name.
    pub fn personal_file(&self) -> PathBuf {
        self.root.join("home.json")
    }

    /// Installed tools and harness revisions.
    pub fn tools_file(&self) -> PathBuf {
        self.root.join("tools.json")
    }

    /// What each native-discovery adapter was delivered.
    pub fn delivery_file(&self) -> PathBuf {
        self.root.join("delivery.json")
    }

    /// Modifications of files this product does not own.
    ///
    /// Spec 002 sections 3.13 and 3.24: a modification records the path, the
    /// exact content and the digest either side. It is never a managed entry
    /// and never ownership of the file, which is why it lives in the product's
    /// own home rather than in the file it describes.
    pub fn modifications_file(&self) -> PathBuf {
        self.root.join("modifications.json")
    }

    /// The canonical harness source.
    pub fn harness_dir(&self) -> PathBuf {
        self.root.join("harness")
    }

    /// One harness revision's directory.
    pub fn harness_revision_dir(&self, revision: &str) -> PathBuf {
        self.harness_dir().join(revision)
    }

    /// Local approval records, one file per project.
    pub fn approvals_dir(&self) -> PathBuf {
        self.root.join("approvals")
    }

    /// The register. Spec 002's file, named here and never rewritten here.
    pub fn registry_file(&self) -> PathBuf {
        self.root.join("projects.json")
    }

    /// Provider qualification records. Spec 004's file, same rule.
    pub fn qualifications_file(&self) -> PathBuf {
        self.root.join("qualifications.json")
    }

    /// The operator-provisioned provider token (spec 042 section 3.2):
    /// owner-only, inside the protected set, read only by the supervisor.
    pub fn provider_token_file(&self) -> PathBuf {
        self.root.join("credentials").join("claude-code-token")
    }

    /// The operator's provider token helper document (spec 101 section
    /// 3.1): beside the token file, under the same rules, and the one place
    /// a helper is named.
    pub fn provider_token_helper_file(&self) -> PathBuf {
        self.root
            .join("credentials")
            .join("claude-code-token-helper.json")
    }

    /// The supervisor's provider account pool (spec 168).
    pub fn provider_accounts_dir(&self) -> PathBuf {
        self.root.join("credentials/accounts")
    }

    /// An account directory. Callers validate the label before using it.
    pub fn provider_account_dir(&self, label: &str) -> PathBuf {
        self.provider_accounts_dir().join(label)
    }

    /// Every directory a complete home has.
    pub fn directories(&self) -> Vec<PathBuf> {
        vec![self.root.clone(), self.harness_dir(), self.approvals_dir()]
    }

    /// The files this module owns, in a stable order.
    ///
    /// Deliberately not the register or the qualification records: naming them
    /// here is how a later "repair the home" would start rewriting them.
    pub fn owned_files(&self) -> Vec<PathBuf> {
        vec![
            self.personal_file(),
            self.tools_file(),
            self.delivery_file(),
            self.modifications_file(),
        ]
    }
}

/// The top-level entries of a product home that are the operator's and not
/// the product's, and so are outside spec 004 section 3.18's protected set
/// (spec 064 section 3.1): `worktrees/`, where task worktrees and their
/// build directories live, and Finder's `.DS_Store`. Closed: anything else in
/// the home is protected whether or not this product knows its name.
pub const OPERATOR_ENTRIES: [&str; 2] = ["worktrees", ".DS_Store"];

/// Where a confinement keeps the sentinel and the socket directory its
/// self-test probes, inside the home so they are protected, and under one
/// fixed name so the protected roots a record names do not vary by launch.
pub const BOUNDARY_DIR: &str = "boundary";

/// The protected roots a product home contributes to a confinement: every
/// top-level entry except [`OPERATOR_ENTRIES`], in name order.
///
/// Protecting the entries rather than the home is what keeps an operator's
/// build directories, whose files cargo links many times over, out of the
/// boundary's hard-link scan. It fails closed: an entry this product adds
/// later, or one it never wrote, is protected without being listed. Call it
/// after creating every entry the confinement itself needs, so they are
/// among the roots.
pub fn protected_entries(home: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut roots = Vec::new();
    for entry in std::fs::read_dir(home)? {
        let entry = entry?;
        let name = entry.file_name();
        if OPERATOR_ENTRIES.iter().any(|o| name.to_str() == Some(*o)) {
            continue;
        }
        roots.push(entry.path());
    }
    roots.sort();
    Ok(roots)
}

/// The host directory's name under the user's home (spec 127 section 3.1).
pub const HOST_DIR: &str = ".statecraft-host";

/// Where the host directory is for this process: `$HOME/.statecraft-host`.
/// The one function that resolves it. With no `HOME` there is none.
pub fn host_directory() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    if home.is_empty() {
        return None;
    }
    Some(Path::new(&home).join(HOST_DIR))
}

/// The protected roots a launch's confinement names for this host: every
/// entry [`protected_entries`] answers for the product home, and the host
/// directory when it exists (spec 127 section 3.2 rule 4, amending spec 004
/// section 3.18 rule 2), so the host key's seed and whatever else the host
/// directory holds are neither readable nor writable by a supervised process.
///
/// On a host that has a host directory, the home's signature directory is
/// created first. A run's first signed append may come after its
/// confinement is prepared, and an entry created then would not be among the
/// roots; created here, it is. A host with no host directory signs nothing,
/// and its home is left as it was.
pub fn protected_roots(home: &Path) -> std::io::Result<Vec<PathBuf>> {
    protected_roots_with(home, host_directory().as_deref())
}

/// [`protected_roots`] over an explicit host directory, or none.
pub fn protected_roots_with(home: &Path, host: Option<&Path>) -> std::io::Result<Vec<PathBuf>> {
    let host = host.filter(|h| std::fs::symlink_metadata(h).is_ok());
    if host.is_some() {
        std::fs::create_dir_all(home.join(statecraft_run::host_signature::SIGNATURES_DIR))?;
    }
    let mut roots = protected_entries(home)?;
    roots.extend(host.map(Path::to_path_buf));
    Ok(roots)
}

/// The operator's personal defaults.
///
/// A default is the weakest layer in section 3.6: it supplies a value for a key
/// the project does not require and no team constrains, and it supplies nothing
/// else. It is deliberately a flat map of strings, because a richer shape here
/// would be a second settings engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Personal {
    /// Schema version.
    pub version: u32,
    /// Who this operator is, for an approval record to name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    /// Defaults, keyed the same way a project's overrides are.
    #[serde(default)]
    pub defaults: BTreeMap<String, String>,
    /// Spec 097 section 3.1: where spans are exported, the operator's consent
    /// alone. Kept as written; [`crate::telemetry::configured`] validates it.
    /// Absent stays absent on write, so a file written before it existed is
    /// byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<serde_json::Value>,
    /// Spec 182 section 3.1: where plain session events are sent, and for
    /// which repositories. Kept as written; the hosted crate's
    /// `session_events` validates it. Absent stays absent on write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_events: Option<serde_json::Value>,
}

impl Default for Personal {
    fn default() -> Self {
        Self {
            version: HOME_VERSION,
            operator: None,
            defaults: BTreeMap::new(),
            telemetry: None,
            session_events: None,
        }
    }
}

/// What a tool's identity was asked to be, and what it turned out to be.
///
/// Spec 002 section 3.16: a run records the requested identity **and** the
/// identity that actually resolved. Recording only the request is how a report
/// says `=0.20.0` about a machine running something else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolRecord {
    /// The tool's name, for example `spec-spine`.
    pub name: String,
    /// What was asked for, verbatim.
    pub requested: String,
    /// What actually answered, or the reserved absence word when nothing did.
    pub resolved: String,
    /// Where the resolved identity was observed, for example a path or `path`.
    pub observed_from: String,
    /// When, RFC 3339 UTC.
    pub recorded_at: String,
}

/// The word recorded when nothing answered.
///
/// The same word spec 005 section 3.8 uses for "no record of this kind exists".
/// An empty string or a zero would read as a version.
pub const NOT_RECORDED: &str = "not-recorded";

/// Installed tools and the harness revisions present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tools {
    /// Schema version.
    pub version: u32,
    /// One record per tool, ordered by name so the file is stable.
    #[serde(default)]
    pub tools: Vec<ToolRecord>,
    /// Harness revision identities present under `harness/`, ordered.
    #[serde(default)]
    pub harness_revisions: Vec<String>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            version: HOME_VERSION,
            tools: Vec::new(),
            harness_revisions: Vec::new(),
        }
    }
}

impl Tools {
    /// Insert or replace a tool record, keeping records ordered by name.
    pub fn upsert(&mut self, record: ToolRecord) {
        match self.tools.binary_search_by(|t| t.name.cmp(&record.name)) {
            Ok(i) => self.tools[i] = record,
            Err(i) => self.tools.insert(i, record),
        }
    }

    /// The record for a tool, if there is one.
    pub fn get(&self, name: &str) -> Option<&ToolRecord> {
        self.tools.iter().find(|t| t.name == name)
    }

    /// Record a harness revision as present, without duplicating it.
    pub fn record_revision(&mut self, revision: &str) {
        if let Err(i) = self
            .harness_revisions
            .binary_search_by(|r| r.as_str().cmp(revision))
        {
            self.harness_revisions.insert(i, revision.to_string());
        }
    }
}

/// What went wrong reading or writing a file this module owns.
#[derive(Debug, thiserror::Error)]
pub enum HomeError {
    /// The file could not be read or written.
    #[error("home i/o at {path}: {source}")]
    Io {
        /// The file involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The file exists and is not readable as this schema.
    #[error("{path} is not readable as version {HOME_VERSION}: {source}")]
    Malformed {
        /// The file involved.
        path: PathBuf,
        /// The underlying error.
        source: serde_json::Error,
    },
    /// The file declares a schema version this build does not know.
    #[error("{path} declares version {found}, this build understands {HOME_VERSION}")]
    UnknownVersion {
        /// The file involved.
        path: PathBuf,
        /// The version it declares.
        found: u32,
    },
}

/// Only the version member, read tolerantly, so the version is known before
/// the strict reading of the rest.
#[derive(Deserialize)]
struct Declared {
    version: u32,
}

/// Read a JSON document this module owns, defaulting when it is absent.
///
/// The version is read first and tolerantly: a file written by a newer build
/// is refused as [`HomeError::UnknownVersion`], naming the version it
/// declares, and never as [`HomeError::Malformed`] for a member that version
/// added. Only a file that declares this build's version is read strictly.
fn read_versioned<T>(path: &Path) -> Result<T, HomeError>
where
    T: serde::de::DeserializeOwned + Default,
{
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(source) => {
            return Err(HomeError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    // Taken by reference at each use, so neither use depends on the closure
    // being `Copy`.
    let malformed = |source| HomeError::Malformed {
        path: path.to_path_buf(),
        source,
    };
    let found = serde_json::from_slice::<Declared>(&bytes)
        .map_err(&malformed)?
        .version;
    if found != HOME_VERSION {
        return Err(HomeError::UnknownVersion {
            path: path.to_path_buf(),
            found,
        });
    }
    serde_json::from_slice(&bytes).map_err(&malformed)
}

/// Write a JSON document this module owns, pretty and newline-terminated.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), HomeError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| HomeError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    let mut json = serde_json::to_string_pretty(value).map_err(|source| HomeError::Malformed {
        path: path.to_path_buf(),
        source,
    })?;
    json.push('\n');
    std::fs::write(path, json).map_err(|source| HomeError::Io {
        path: path.to_path_buf(),
        source,
    })
}

impl Personal {
    /// Read the personal defaults, or the empty set when there are none.
    pub fn read(layout: &Layout) -> Result<Self, HomeError> {
        read_versioned(&layout.personal_file())
    }

    /// Write the personal defaults.
    pub fn write(&self, layout: &Layout) -> Result<(), HomeError> {
        write_json(&layout.personal_file(), self)
    }
}

impl Tools {
    /// Read the tools record, or the empty one when there is none.
    pub fn read(layout: &Layout) -> Result<Self, HomeError> {
        read_versioned(&layout.tools_file())
    }

    /// Write the tools record.
    pub fn write(&self, layout: &Layout) -> Result<(), HomeError> {
        write_json(&layout.tools_file(), self)
    }
}

/// What a read of the home found, without writing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    /// The home's root.
    pub root: PathBuf,
    /// True when the root exists.
    pub exists: bool,
    /// Directories a complete home has and this one does not.
    pub missing_directories: Vec<String>,
    /// Files this module owns and this home does not have.
    pub missing_files: Vec<String>,
}

impl Presence {
    /// True when the home is complete.
    pub fn complete(&self) -> bool {
        self.exists && self.missing_directories.is_empty() && self.missing_files.is_empty()
    }
}

/// Look at a home. Reads only.
pub fn presence(layout: &Layout) -> Presence {
    let name = |p: &Path| {
        p.strip_prefix(layout.root())
            .unwrap_or(p)
            .display()
            .to_string()
    };
    Presence {
        root: layout.root().to_path_buf(),
        exists: layout.root().is_dir(),
        missing_directories: layout
            .directories()
            .iter()
            .filter(|d| !d.is_dir())
            .map(|d| name(d))
            .collect(),
        missing_files: layout
            .owned_files()
            .iter()
            .filter(|f| !f.is_file())
            .map(|f| name(f))
            .collect(),
    }
}

/// The host's name as the product home reports it (spec 080 section 3.1):
/// what the operating system says it is, trimmed, or [`HOST_NOT_RECORDED`]
/// when nothing answers. The kernel's own record is read where the platform
/// exposes one as a file; otherwise the first of `hostname` and `uname -n`
/// that answers, each tried at the fixed system paths and never through the
/// operator's `PATH`. The work order records it and chooses nothing by it.
#[must_use]
pub fn host_name() -> String {
    const KERNEL_RECORD: &str = "/proc/sys/kernel/hostname";
    const PROGRAMS: [(&str, &[&str]); 6] = [
        ("/bin/hostname", &[]),
        ("/usr/bin/hostname", &[]),
        ("/sbin/hostname", &[]),
        ("/usr/sbin/hostname", &[]),
        ("/usr/bin/uname", &["-n"]),
        ("/bin/uname", &["-n"]),
    ];
    let named = |text: &str| {
        let name = text.trim();
        (!name.is_empty()).then(|| name.to_string())
    };
    std::fs::read_to_string(KERNEL_RECORD)
        .ok()
        .and_then(|text| named(&text))
        .or_else(|| {
            PROGRAMS.iter().find_map(|(program, args)| {
                let out = std::process::Command::new(program)
                    .args(*args)
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output()
                    .ok()?;
                out.status
                    .success()
                    .then(|| named(&String::from_utf8_lossy(&out.stdout)))
                    .flatten()
            })
        })
        .unwrap_or_else(|| HOST_NOT_RECORDED.to_string())
}

/// What [`host_name`] answers when the host reports no name.
pub const HOST_NOT_RECORDED: &str = "not-recorded";

#[cfg(test)]
mod tests {
    use super::*;

    // Spec 080 section 3.1: the host's name is one trimmed line, and the
    // record says so when the host reports none.
    #[test]
    fn the_host_name_is_one_trimmed_line() {
        let name = host_name();
        assert!(!name.is_empty());
        assert_eq!(name, name.trim());
        assert!(!name.contains('\n'), "{name:?}");
    }

    // Spec 064 section 3.1, amending spec 004 section 3.18 rule 2: every entry is
    // protected except the operator's worktrees and Finder's metadata, and an
    // entry this product never named is protected too.
    #[test]
    fn every_home_entry_but_the_operators_is_protected() {
        let home = tempfile::tempdir().unwrap();
        for d in ["records", "worktrees", "sealed", "an-unknown-entry"] {
            std::fs::create_dir(home.path().join(d)).unwrap();
        }
        for f in ["home.json", ".DS_Store"] {
            std::fs::write(home.path().join(f), b"{}").unwrap();
        }
        let names: Vec<String> = protected_entries(home.path())
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["an-unknown-entry", "home.json", "records", "sealed"]
        );
    }

    // Spec 127 section 3.2 rule 4: a host directory that exists is a
    // protected root, and the home's signature directory is created before
    // the roots are listed so it is among them. With no host directory the
    // roots are the home's entries and the home is left as it was.
    #[test]
    fn the_host_directory_joins_the_protected_roots_when_it_exists() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join("records")).unwrap();
        let host = dir.path().join(HOST_DIR);

        for absent in [None, Some(host.as_path())] {
            assert_eq!(
                protected_roots_with(&home, absent).unwrap(),
                vec![home.join("records")]
            );
            assert!(!home.join("record-signatures").exists());
        }

        std::fs::create_dir(&host).unwrap();
        assert_eq!(
            protected_roots_with(&home, Some(&host)).unwrap(),
            vec![
                home.join("record-signatures"),
                home.join("records"),
                host.clone()
            ]
        );
    }

    #[test]
    fn an_absent_home_reads_as_empty_rather_than_failing() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path().join("nothing-here"));
        assert_eq!(Personal::read(&layout).unwrap(), Personal::default());
        assert_eq!(Tools::read(&layout).unwrap(), Tools::default());
        assert!(!presence(&layout).exists);
    }

    #[test]
    fn the_layout_never_names_the_register_among_the_files_it_owns() {
        let layout = Layout::new("/home");
        assert!(!layout.owned_files().contains(&layout.registry_file()));
        assert!(!layout.owned_files().contains(&layout.qualifications_file()));
    }

    #[test]
    fn personal_defaults_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let mut p = Personal {
            operator: Some("bart".into()),
            ..Personal::default()
        };
        p.defaults.insert("harness".into(), "h-abc".into());
        p.write(&layout).unwrap();
        assert_eq!(Personal::read(&layout).unwrap(), p);
        let read = || std::fs::read_to_string(layout.personal_file()).unwrap();
        assert!(!read().contains("sessionEvents"));
        // Spec 182: kept as written, whatever it holds.
        p.session_events = Some(serde_json::json!({ "origin": 1 }));
        p.write(&layout).unwrap();
        assert!(read().contains("sessionEvents"));
        assert_eq!(Personal::read(&layout).unwrap(), p);
    }

    #[test]
    fn a_tool_record_carries_both_the_request_and_what_resolved() {
        let mut t = Tools::default();
        t.upsert(ToolRecord {
            name: "spec-spine".into(),
            requested: "=0.20.0".into(),
            resolved: "0.20.0".into(),
            observed_from: "/usr/local/bin/spec-spine".into(),
            recorded_at: "1970-01-01T00:00:00Z".into(),
        });
        let r = t.get("spec-spine").unwrap();
        assert_eq!(r.requested, "=0.20.0");
        assert_eq!(r.resolved, "0.20.0");
    }

    #[test]
    fn nothing_that_resolved_is_recorded_as_a_version_of_zero() {
        let mut t = Tools::default();
        t.upsert(ToolRecord {
            name: "absent-tool".into(),
            requested: "any".into(),
            resolved: NOT_RECORDED.into(),
            observed_from: NOT_RECORDED.into(),
            recorded_at: "1970-01-01T00:00:00Z".into(),
        });
        assert_eq!(t.get("absent-tool").unwrap().resolved, "not-recorded");
    }

    #[test]
    fn tool_records_and_revisions_stay_ordered_and_unique() {
        let mut t = Tools::default();
        for name in ["z", "a", "a"] {
            t.upsert(ToolRecord {
                name: name.into(),
                requested: "1".into(),
                resolved: "1".into(),
                observed_from: "x".into(),
                recorded_at: "1970-01-01T00:00:00Z".into(),
            });
        }
        assert_eq!(
            t.tools.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["a", "z"]
        );
        t.record_revision("h-2");
        t.record_revision("h-1");
        t.record_revision("h-1");
        assert_eq!(t.harness_revisions, ["h-1", "h-2"]);
    }

    #[test]
    fn a_future_schema_version_names_the_version_it_found() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        std::fs::write(layout.personal_file(), r#"{"version":99,"defaults":{}}"#).unwrap();
        match Personal::read(&layout) {
            Err(HomeError::UnknownVersion { found, .. }) => assert_eq!(found, 99),
            other => panic!("expected UnknownVersion, got {other:?}"),
        }
    }

    #[test]
    fn an_unknown_member_under_the_current_version_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        std::fs::write(
            layout.personal_file(),
            r#"{"version":1,"defaults":{},"theme":"dark"}"#,
        )
        .unwrap();
        match Personal::read(&layout) {
            Err(HomeError::Malformed { source, .. }) => {
                assert!(source.to_string().contains("`theme`"), "{source}")
            }
            other => panic!("expected Malformed naming the member, got {other:?}"),
        }
        std::fs::write(
            layout.tools_file(),
            r#"{"version":1,"tools":[{"name":"a","requested":"1","resolved":"1","observedFrom":"x","recordedAt":"t","extra":1}],"harnessRevisions":[]}"#,
        )
        .unwrap();
        match Tools::read(&layout) {
            Err(HomeError::Malformed { source, .. }) => {
                assert!(source.to_string().contains("`extra`"), "{source}")
            }
            other => panic!("expected Malformed naming the member, got {other:?}"),
        }
    }

    #[test]
    fn a_newer_version_is_refused_by_its_version_not_by_its_new_members() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        std::fs::write(
            layout.tools_file(),
            r#"{"version":2,"tools":[],"harnessRevisions":[],"addedInTwo":true}"#,
        )
        .unwrap();
        match Tools::read(&layout) {
            Err(e @ HomeError::UnknownVersion { found: 2, .. }) => {
                assert!(e.to_string().contains("declares version 2"), "{e}")
            }
            other => panic!("expected UnknownVersion 2, got {other:?}"),
        }
    }

    #[test]
    fn what_this_build_writes_reads_back_strictly() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let mut t = Tools::default();
        t.upsert(ToolRecord {
            name: "spec-spine".into(),
            requested: "any".into(),
            resolved: "0.25.0".into(),
            observed_from: "path".into(),
            recorded_at: "2026-09-25T00:00:00Z".into(),
        });
        t.record_revision("h-1");
        t.write(&layout).unwrap();
        assert_eq!(Tools::read(&layout).unwrap(), t);
    }

    #[test]
    fn a_complete_home_reports_nothing_missing() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        for d in layout.directories() {
            std::fs::create_dir_all(d).unwrap();
        }
        Personal::default().write(&layout).unwrap();
        Tools::default().write(&layout).unwrap();
        std::fs::write(layout.delivery_file(), "[]\n").unwrap();
        std::fs::write(layout.modifications_file(), "[]\n").unwrap();
        assert!(presence(&layout).complete());
    }
}
