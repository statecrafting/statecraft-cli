//! The host directory (spec 121 section 3.1): `~/.statecraft-host/`, mode
//! `0700`, resolved by spec 127's one function and handed in here, so a test
//! names its own.
//!
//! What it holds for host mode, each owner-only:
//!
//! | Name | What |
//! |---|---|
//! | `credentials/hub/<origin digest>.json` | the host's credential (section 3.3) |
//! | `enrolment.json` | the enrolled cell and person |
//! | `issuer-root.json` | the pinned issuer root set (section 3.2 rule 7) |
//! | `worker.lock` | the one-worker lock (section 3.4 rule 1) |
//! | `worker.json` | the worker's last contact and applied generation |
//! | `notify` | whether this host's items may buzz a phone (spec 181) |

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The credentials directory's name.
pub const CREDENTIALS: &str = "credentials";
/// The hub's credentials, under [`CREDENTIALS`].
pub const HUB: &str = "hub";
/// The pinned issuer root set's copy.
pub const ISSUER_ROOT: &str = "issuer-root.json";
/// The enrolment.
pub const ENROLMENT: &str = "enrolment.json";
/// The worker lock.
pub const WORKER_LOCK: &str = "worker.lock";
/// The worker's report of its last contact.
pub const WORKER_STATE: &str = "worker.json";
/// The person's choice of push mode.
pub const NOTIFY: &str = "notify";

/// A host directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDir {
    root: PathBuf,
}

impl HostDir {
    /// The host directory at `root`.
    pub fn new(root: impl Into<PathBuf>) -> HostDir {
        HostDir { root: root.into() }
    }

    /// Its path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The directory the host's hub credentials are held in.
    pub fn hub_credentials(&self) -> PathBuf {
        self.root.join(CREDENTIALS).join(HUB)
    }

    /// A file of the host directory by name.
    pub fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Create the host directory and `credentials/` owner-only where absent.
    /// One that exists and is not an owner-only directory is refused, never
    /// changed.
    pub fn ensure(&self) -> Result<(), String> {
        for dir in [self.root.clone(), self.root.join(CREDENTIALS)] {
            match std::fs::symlink_metadata(&dir) {
                Ok(_) => owner_only_dir(&dir)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    std::fs::DirBuilder::new()
                        .mode(0o700)
                        .create(&dir)
                        .map_err(|e| format!("{}: {}", dir.display(), e.kind()))?;
                    owner_only_dir(&dir)?;
                }
                Err(e) => return Err(format!("{}: {}", dir.display(), e.kind())),
            }
        }
        Ok(())
    }

    /// Section 3.3 rule 1: the host directory and `credentials/` are each an
    /// owner-only directory, readable by neither group nor others. An absent
    /// `credentials/` is not a defect here; nothing is held in it.
    pub fn check_owner_only(&self) -> Result<(), String> {
        owner_only_dir(&self.root)?;
        let credentials = self.root.join(CREDENTIALS);
        match std::fs::symlink_metadata(&credentials) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => owner_only_dir(&credentials),
        }
    }
}

/// `path` is a directory, not a link, with no group or other permission bit.
pub fn owner_only_dir(path: &Path) -> Result<(), String> {
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("{}: {}", path.display(), e.kind()))?;
    if !meta.file_type().is_dir() {
        return Err(format!("{} is not a directory", path.display()));
    }
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(format!(
            "{} is mode {mode:04o}; it must be readable by its owner only (0700)",
            path.display()
        ));
    }
    Ok(())
}
