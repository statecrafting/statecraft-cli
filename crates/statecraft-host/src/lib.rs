//! Host mode (spec 121).
//!
//! A host is one user account on one machine running this product. This
//! crate holds what is host-scoped and nothing a verb records: run, loop,
//! halt and review records stay in the product home, where their own specs
//! put them (section 3.1).
//!
//! - [`dir`]: the host directory, `~/.statecraft-host/`, and the owner-only
//!   rule every file in it keeps;
//! - [`pin`]: the platform issuer's root set the person names at login, read
//!   under spec 036's independent-pin rule (section 3.2 rule 7);
//! - [`enrolment`]: which cell this host is enrolled with, and as whom;
//! - [`service`]: service preconditions and registration text (spec 175 sections 3.4 and 3.6);
//! - [`registration`]: the service's registration and what its manager answers;
//! - [`prototype`]: whether the prototype's worker is still on this Mac (spec 193);
//! - [`lock`]: the one-worker-per-user lock (section 3.4 rule 1);
//! - [`notify`]: whether this host's items may buzz a phone (spec 181);
//! - [`pane`]: the `tmux` sessions a person starts (spec 194);
//! - [`pane_settings`]: the settings file each of those sessions starts with (spec 194);
//! - [`questions`]: the permission questions of those sessions (spec 194);
//! - [`publish`]: the inbox publisher's derivation and ledger (spec 129);
//! - [`reviews`]: the reviews that wait for a person (spec 183);
//! - [`stop`]: the requested and the forced stop of the worker (spec 176);
//! - [`update`]: the signed update's fetch, staging and swap (section 3.8).
//!
//! Nothing here speaks HTTP to a cell, reads a project or chooses a program;
//! [`stop`] holds the child a caller built so that a stop can end it, and
//! [`update`] fetches from the release channel alone.
#![cfg(unix)]
#![forbid(unsafe_code)]

pub mod dir;
pub mod enrolment;
pub mod lock;
pub mod notify;
pub mod owed;
pub mod pane;
pub mod pane_settings;
pub mod pin;
pub mod prototype;
pub mod publish;
pub mod questions;
pub mod registration;
pub mod relay;
pub mod reviews;
pub mod service;
pub mod state;
pub mod stop;
pub mod update;
pub mod worker;

/// Write `bytes` to `path` owner-only (`0600`), through a staged file in the
/// same directory and a rename, so a reader never sees half of one.
pub(crate) fn write_owner_only(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("the path has no directory"))?;
    let mut staged = tempfile::Builder::new()
        .prefix(".staged.")
        .permissions(std::fs::Permissions::from_mode(0o600))
        .tempfile_in(parent)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    staged.persist(path).map(|_| ()).map_err(|e| e.error)
}

/// Remove `path`; whether there was one.
pub(crate) fn remove(path: &std::path::Path) -> std::io::Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Read a regular, owner-only file of at most `max` bytes, refusing a link,
/// anything not regular, a file another user could read or write, and a
/// larger one. `Ok(None)` when it is absent.
pub(crate) fn read_owner_only(path: &std::path::Path, max: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let name = path.display();
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{name}: {}", e.kind())),
        Ok(m) if !m.file_type().is_file() => {
            return Err(format!("{name} is not a regular file"));
        }
        Ok(_) => {}
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {}", e.kind()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("{name}: {}", e.kind()))?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err(format!("{name} is not an owner-only regular file"));
    }
    if meta.len() > max {
        return Err(format!("{name} is larger than {max} bytes"));
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {}", e.kind()))?;
    if bytes.len() as u64 > max {
        return Err(format!("{name} is larger than {max} bytes"));
    }
    Ok(Some(bytes))
}
