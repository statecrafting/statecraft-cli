//! One worker per host user (spec 121 section 3.4 rule 1): an exclusive lock
//! on `worker.lock` in the host directory, held for the worker's life. The
//! lock belongs to the open file, so it ends when the worker does, however
//! it ends; a stale file is never a held lock.

use crate::dir::{HostDir, WORKER_LOCK};
use std::fs::{File, TryLockError};

/// Why the lock was not taken.
#[derive(Debug)]
pub enum LockError {
    /// Another worker holds it (`worker-running`).
    Held,
    /// The lock file could not be opened or locked.
    Io(String),
}

/// The held lock; dropping it releases it.
#[derive(Debug)]
pub struct WorkerLock {
    _file: File,
}

fn open(dir: &HostDir) -> Result<File, LockError> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = dir.file(WORKER_LOCK);
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)
        .map_err(|e| LockError::Io(format!("{}: {}", path.display(), e.kind())))
}

/// Take the worker lock, or answer [`LockError::Held`].
pub fn acquire(dir: &HostDir) -> Result<WorkerLock, LockError> {
    let file = open(dir)?;
    match file.try_lock() {
        Ok(()) => Ok(WorkerLock { _file: file }),
        Err(TryLockError::WouldBlock) => Err(LockError::Held),
        Err(TryLockError::Error(e)) => Err(LockError::Io(format!("{WORKER_LOCK}: {}", e.kind()))),
    }
}

/// Whether a worker holds the lock now, read without keeping it. `None`
/// when that cannot be told.
pub fn held(dir: &HostDir) -> Option<bool> {
    if !dir.file(WORKER_LOCK).exists() {
        return Some(false);
    }
    match acquire(dir) {
        Ok(_) => Some(false),
        Err(LockError::Held) => Some(true),
        Err(LockError::Io(_)) => None,
    }
}
