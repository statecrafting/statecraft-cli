//! Qualification binds to a **pair** of versions.
//!
//! Spec 004 section 3.16. Spec 004 section 3.4 already says an adapter binary
//! version is qualified only by a recorded pass of the negative suite, and that
//! an adapter with no record **runs** and is labelled `unqualified` everywhere
//! it appears.
//!
//! For this adapter the record names two versions, not one: this crate's own
//! build and the **provider** binary it was measured against. Every finding in
//! spec 004 sections 3.9 to 3.14 is a fact about Claude Code
//! [`crate::capabilities::MEASURED_PROVIDER_VERSION`]. A provider upgrade
//! invalidates the qualification even when this crate is byte-identical, because
//! what was qualified was the pair.
//!
//! The seam's [`statecraft_adapter::manifest::qualification`] matches on adapter
//! name and binary version, which is one half. [`qualification_for_pair`] is the
//! other half, and it is here rather than in the seam because only a spec that
//! names a provider can say that a provider version is part of the record.

use crate::capabilities::{ADAPTER_NAME, MEASURED_PROVIDER_VERSION};
use crate::golden::Comparison;
use serde::{Deserialize, Serialize};
use statecraft_adapter::manifest::{Manifest, Qualification, QualificationRecord, qualification};

/// The two versions a qualification record binds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderPair {
    /// This adapter's build.
    pub adapter_version: String,
    /// The provider binary the suite was run against.
    pub provider_version: String,
}

impl ProviderPair {
    /// The pair the provider measurements were taken against.
    pub fn measured() -> Self {
        Self {
            adapter_version: env!("CARGO_PKG_VERSION").to_string(),
            provider_version: MEASURED_PROVIDER_VERSION.to_string(),
        }
    }
}

/// A recorded pass, for this adapter, naming both versions.
///
/// The seam's record has one `binary_version` field, so the pair is encoded as
/// the adapter version there and the provider version in `suite_version`'s
/// company: rather than overload a field, the pair is carried separately and
/// [`qualification_for_pair`] reads both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedRecord {
    /// The seam's own record, which qualifies the adapter binary.
    pub adapter: QualificationRecord,
    /// The provider binary that record was earned against.
    pub provider_version: String,
}

/// The record this adapter's build would write on a suite pass.
///
/// `date` is a parameter rather than a clock read: a record is written by the
/// operator performing a qualification act (section 3.8), and a library that
/// stamped it with its own clock would let a record appear without one.
pub fn record(provider_version: &str, suite_version: &str, date: &str) -> PairedRecord {
    PairedRecord {
        adapter: QualificationRecord {
            adapter: ADAPTER_NAME.to_string(),
            binary_version: env!("CARGO_PKG_VERSION").to_string(),
            suite_version: suite_version.to_string(),
            date: date.to_string(),
        },
        provider_version: provider_version.to_string(),
    }
}

/// Why a provider version's record is refused (spec 052 section 3.4, I-1).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "provider {provider_version} is not qualifiable: scenario(s) {} diverge unreviewed from \
     their goldens or were not captured",
    .scenarios.join(", ")
)]
pub struct NotQualifiable {
    /// The version whose record is refused.
    pub provider_version: String,
    /// The `diverges-unreviewed` and `missing` scenarios.
    pub scenarios: Vec<String>,
}

/// The record a suite pass would write for the compared provider version,
/// refused while any scenario diverges unreviewed or is missing.
///
/// Spec 052 section 3.4 makes the golden comparison a precondition of spec
/// 004 section 3.4's record: the version recorded is the one compared, so a
/// record cannot name a version the comparison did not judge.
pub fn record_compared(
    comparison: &Comparison,
    suite_version: &str,
    date: &str,
) -> Result<PairedRecord, NotQualifiable> {
    if !comparison.qualifiable {
        return Err(NotQualifiable {
            provider_version: comparison.provider_version.clone(),
            scenarios: comparison.blocking.clone(),
        });
    }
    Ok(record(&comparison.provider_version, suite_version, date))
}

/// The file the records live in, under the product home.
pub const QUALIFICATIONS_FILE: &str = "qualifications.json";
/// The lock beside it (spec 091 section 3.4).
pub const QUALIFICATIONS_LOCK: &str = "qualifications.lock";

/// What an append found or did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Appended {
    /// The record was appended after every existing one.
    Qualified(PairedRecord),
    /// An identical pair was present; the file is untouched and this is the
    /// first qualification's record.
    AlreadyQualified(PairedRecord),
}

/// Why an append wrote nothing (spec 091 section 3.3).
#[derive(Debug, thiserror::Error)]
pub enum AppendError {
    /// The comparison is not qualifiable.
    #[error(transparent)]
    NotQualifiable(#[from] NotQualifiable),
    /// Another process holds the qualification lock.
    #[error("the qualification lock {0} is held by another process")]
    Busy(String),
    /// The file is a symbolic link, unreadable, or not a list of records.
    #[error("{path} cannot be read as a list of qualification records: {reason}")]
    Unreadable {
        /// The file.
        path: String,
        /// What was wrong.
        reason: String,
    },
    /// The lock, the write or the rename failed; the old file is in force.
    #[error("the qualification record was not written: {0}")]
    NotWritten(String),
}

/// Append the record for a qualifiable `comparison` to the product home's
/// qualification file, under the lock and by atomic rename (spec 091
/// sections 3.2 and 3.4). Never removes, reorders or rewrites a record, and
/// leaves the file alone when an identical pair is already present.
pub fn append(
    home: &std::path::Path,
    comparison: &Comparison,
    suite_version: &str,
    date: &str,
) -> Result<Appended, AppendError> {
    use std::io::Write;
    let wanted = record_compared(comparison, suite_version, date)?;
    let not_written = |e: &dyn std::fmt::Display| AppendError::NotWritten(e.to_string());
    std::fs::create_dir_all(home).map_err(|e| not_written(&e))?;
    let lock_path = home.join(QUALIFICATIONS_LOCK);
    let lock = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&lock_path)
            .map_err(|e| not_written(&e))?
    };
    match rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => {}
        Err(rustix::io::Errno::WOULDBLOCK) => {
            return Err(AppendError::Busy(lock_path.display().to_string()));
        }
        Err(e) => return Err(not_written(&e)),
    }
    struct Unlock(std::fs::File);
    impl Drop for Unlock {
        fn drop(&mut self) {
            let _ = rustix::fs::flock(&self.0, rustix::fs::FlockOperation::Unlock);
        }
    }
    let _held = Unlock(lock);

    let path = home.join(QUALIFICATIONS_FILE);
    let unreadable = |reason: String| AppendError::Unreadable {
        path: path.display().to_string(),
        reason,
    };
    // Opened without following a link and read from that handle, so the
    // refusal of a symbolic link and the read are one act: a link put there
    // after a separate check could not redirect the read.
    let opened = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&path)
    };
    let mut records: Vec<PairedRecord> = match opened {
        Ok(mut file) => {
            use std::io::Read;
            let mut text = String::new();
            file.read_to_string(&mut text)
                .map_err(|e| unreadable(e.to_string()))?;
            serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) if e.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) => {
            return Err(unreadable("it is a symbolic link".to_string()));
        }
        Err(e) => return Err(unreadable(e.to_string())),
    };
    if let Some(found) = records.iter().find(|r| {
        r.adapter.adapter == wanted.adapter.adapter
            && r.adapter.binary_version == wanted.adapter.binary_version
            && r.provider_version == wanted.provider_version
            && r.adapter.suite_version == wanted.adapter.suite_version
    }) {
        return Ok(Appended::AlreadyQualified(found.clone()));
    }
    records.push(wanted.clone());
    let mut body = serde_json::to_string_pretty(&records).map_err(|e| not_written(&e))?;
    body.push('\n');
    let mut tmp = tempfile::NamedTempFile::new_in(home).map_err(|e| not_written(&e))?;
    tmp.write_all(body.as_bytes())
        .map_err(|e| not_written(&e))?;
    tmp.as_file().sync_all().map_err(|e| not_written(&e))?;
    tmp.persist(&path).map_err(|e| not_written(&e.error))?;
    if let Ok(dir) = std::fs::File::open(home) {
        let _ = dir.sync_all();
    }
    Ok(Appended::Qualified(wanted))
}

/// Whether this adapter is qualified against the provider in front of it.
///
/// Both halves must match. A record for this adapter build earned against a
/// different provider version does **not** transfer, which is the whole content
/// of section 3.8, and the adapter still runs: spec 004 section 3.8's last row
/// but one says it is labelled `unqualified` in the posture, the attempt record
/// and the outcome, and that it still runs.
pub fn qualification_for_pair(
    manifest: &Manifest,
    observed_provider_version: &str,
    records: &[PairedRecord],
) -> Qualification {
    let matching: Vec<QualificationRecord> = records
        .iter()
        .filter(|r| r.provider_version == observed_provider_version)
        .map(|r| r.adapter.clone())
        .collect();
    qualification(manifest, &matching)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::manifest as adapter_manifest;
    use statecraft_adapter::manifest::SUITE_VERSION;

    fn measured_record() -> PairedRecord {
        record(
            MEASURED_PROVIDER_VERSION,
            SUITE_VERSION,
            "2026-09-17T00:00:00Z",
        )
    }

    #[test]
    fn a_record_for_the_measured_pair_qualifies() {
        assert_eq!(
            qualification_for_pair(
                &adapter_manifest(),
                MEASURED_PROVIDER_VERSION,
                &[measured_record()]
            ),
            Qualification::Qualified
        );
    }

    #[test]
    fn the_same_adapter_against_a_newer_provider_is_unqualified_and_still_runs() {
        let q = qualification_for_pair(&adapter_manifest(), "2.1.268", &[measured_record()]);
        assert_eq!(q, Qualification::Unqualified);
        assert_eq!(q.word(), "unqualified");
        // "Still runs" is the absence of a refusal: nothing in this module can
        // refuse, which is how spec 004 section 3.4 is implemented.
    }

    #[test]
    fn no_record_at_all_is_unqualified() {
        assert_eq!(
            qualification_for_pair(&adapter_manifest(), MEASURED_PROVIDER_VERSION, &[]),
            Qualification::Unqualified
        );
    }

    #[test]
    fn the_measured_pair_names_the_version_every_finding_binds_to() {
        assert_eq!(ProviderPair::measured().provider_version, "2.1.267");
    }
}

#[cfg(test)]
mod append_tests {
    use super::*;

    fn comparison(qualifiable: bool) -> Comparison {
        Comparison {
            provider_version: "2.1.308".to_string(),
            rows: Vec::new(),
            qualifiable,
            blocking: if qualifiable {
                Vec::new()
            } else {
                vec!["denied".to_string()]
            },
            ignored: Vec::new(),
        }
    }

    fn read(home: &std::path::Path) -> Vec<PairedRecord> {
        serde_json::from_str(&std::fs::read_to_string(home.join(QUALIFICATIONS_FILE)).unwrap())
            .unwrap()
    }

    #[test]
    fn appends_beside_existing_then_is_already_qualified() {
        let home = tempfile::tempdir().unwrap();
        let old = record("2.1.267", "025.3.5", "2026-09-17T00:00:00Z");
        std::fs::write(
            home.path().join(QUALIFICATIONS_FILE),
            serde_json::to_string(&[&old]).unwrap(),
        )
        .unwrap();
        let c = comparison(true);
        let first = append(home.path(), &c, "025.3.5", "2026-12-04T00:00:00Z").unwrap();
        assert!(matches!(first, Appended::Qualified(_)));
        assert_eq!(read(home.path()).len(), 2);
        assert_eq!(read(home.path())[0], old);
        let before = std::fs::read(home.path().join(QUALIFICATIONS_FILE)).unwrap();
        let second = append(home.path(), &c, "025.3.5", "2027-01-01T00:00:00Z").unwrap();
        let Appended::AlreadyQualified(r) = second else {
            panic!("expected already-qualified")
        };
        assert_eq!(r.adapter.date, "2026-12-04T00:00:00Z");
        assert_eq!(
            std::fs::read(home.path().join(QUALIFICATIONS_FILE)).unwrap(),
            before
        );
    }

    #[test]
    fn a_blocked_comparison_creates_nothing() {
        let parent = tempfile::tempdir().unwrap();
        let home = parent.path().join("home");
        let e = append(&home, &comparison(false), "025.3.5", "d").unwrap_err();
        assert!(matches!(e, AppendError::NotQualifiable(_)));
        assert!(!home.exists());
    }

    #[test]
    fn a_malformed_file_is_refused_untouched() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(QUALIFICATIONS_FILE);
        std::fs::write(&file, "{\"not\": \"a list\"}").unwrap();
        let e = append(home.path(), &comparison(true), "025.3.5", "d").unwrap_err();
        assert!(matches!(e, AppendError::Unreadable { .. }));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\"not\": \"a list\"}"
        );
    }

    #[test]
    fn a_symbolic_link_is_refused_and_its_target_untouched() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("records.json");
        std::fs::write(&target, "[]\n").unwrap();
        let file = home.path().join(QUALIFICATIONS_FILE);
        std::os::unix::fs::symlink(&target, &file).unwrap();
        let e = append(home.path(), &comparison(true), "025.3.5", "d").unwrap_err();
        match e {
            AppendError::Unreadable { reason, .. } => assert_eq!(reason, "it is a symbolic link"),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "[]\n");
        assert!(
            std::fs::symlink_metadata(&file)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn a_held_lock_is_busy() {
        let home = tempfile::tempdir().unwrap();
        let f = std::fs::File::create(home.path().join(QUALIFICATIONS_LOCK)).unwrap();
        rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive).unwrap();
        let e = append(home.path(), &comparison(true), "025.3.5", "d").unwrap_err();
        assert!(matches!(e, AppendError::Busy(_)));
        assert!(!home.path().join(QUALIFICATIONS_FILE).exists());
    }
}
