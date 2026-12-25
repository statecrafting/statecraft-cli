//! One worker per host user (spec 121 section 3.4 rule 1): an exclusive lock
//! on `worker.lock` in the host directory, held for the worker's life. The
//! lock belongs to the open file, so it ends when the worker does, however
//! it ends; a stale file is never a held lock. The file's content is the
//! process id of the worker that took the lock last (spec 180 section 3.7):
//! it says which process only while the lock is held.

use crate::dir::{HostDir, WORKER_LOCK};
use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::time::Duration;

/// How often and how far apart [`acquire`] tries: a reader in [`held`] has the
/// lock for an instant, and a starting worker must not take it for a worker.
const TRIES: u32 = 10;
const BETWEEN: Duration = Duration::from_millis(20);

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

fn failed(e: &std::io::Error) -> LockError {
    LockError::Io(format!("{WORKER_LOCK}: {}", e.kind()))
}

/// Take the worker lock and record this process's id in it, or answer
/// [`LockError::Held`]. The id an ended worker left is cleared first; when it
/// cannot be replaced the lock is not taken, so a held lock never names
/// another process for longer than this takes.
pub fn acquire(dir: &HostDir) -> Result<WorkerLock, LockError> {
    let mut file = open(dir)?;
    let mut tries = 1;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) if tries < TRIES => {
                tries += 1;
                std::thread::sleep(BETWEEN);
            }
            Err(TryLockError::WouldBlock) => return Err(LockError::Held),
            Err(TryLockError::Error(e)) => return Err(failed(&e)),
        }
    }
    file.set_len(0).map_err(|e| failed(&e))?;
    file.write_all(format!("{}\n", std::process::id()).as_bytes())
        .map_err(|e| failed(&e))?;
    Ok(WorkerLock { _file: file })
}

/// Whether a worker holds the lock now, read without keeping it. `None`
/// when that cannot be told. The lock is tried shared, so two readers never
/// take each other for a worker, and the recorded id is left as it is.
pub fn held(dir: &HostDir) -> Option<bool> {
    if !dir.file(WORKER_LOCK).exists() {
        return Some(false);
    }
    match open(dir).ok()?.try_lock_shared() {
        Ok(()) => Some(false),
        Err(TryLockError::WouldBlock) => Some(true),
        Err(TryLockError::Error(_)) => None,
    }
}

/// The process id recorded in the lock file: that of the running worker while
/// [`held`] answers true, and of an ended one otherwise. `None` when the
/// record is empty, incomplete or not a process id.
pub fn recorded_pid(dir: &HostDir) -> Option<u32> {
    // Longer than any record, and bounded whatever the file holds.
    let mut record = String::new();
    File::open(dir.file(WORKER_LOCK))
        .ok()?
        .take(32)
        .read_to_string(&mut record)
        .ok()?;
    let digits = record.strip_suffix('\n')?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|pid| *pid != 0)
}
