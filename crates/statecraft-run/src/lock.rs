//! The repository lock (spec 003 section 3.1.4 rule 7).
//!
//! One lock file per repository in the product home, beside the run record.
//! `run` holds it exclusively from before it appends an intent until after its
//! outcome is durable; every other write this product makes to the run record
//! or the override journal takes it too, and refuses while another process
//! holds it. The operating system releases it when the holding process ends,
//! however it ends. Nothing here infers anything about an effect from that:
//! the lock says only whether a process is still holding it.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// The lock file for a repository inside a product home.
///
/// `target` is the registration's stored root ([`crate::repository`]), so every
/// spelling of one registered path takes the one lock.
pub fn lock_path(home: &Path, target: &Path) -> PathBuf {
    let key = crate::repository::key(target);
    home.join("records").join(format!("{key}.lock"))
}

/// A held lock. Dropping it releases it.
#[derive(Debug)]
pub struct Held {
    file: File,
}

/// Release explicitly, then close.
///
/// A `flock` belongs to the open file description, not to the descriptor, and
/// closing a descriptor releases it only when no other descriptor refers to that
/// description. A child this process spawns from another thread holds a copy of
/// every descriptor, close-on-exec ones included, from its creation until its
/// `exec`; that is so for `fork` and, measured on macOS, for `posix_spawn` too.
/// A lock released by closing alone could therefore outlive its holder for that
/// window, and the next taker would be told another process holds it. An
/// explicit unlock releases it for every copy at once.
impl Drop for Held {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.file, rustix::fs::FlockOperation::Unlock);
    }
}

/// Why the lock was not taken.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another process holds it: a `run` is supervising an attempt.
    #[error(
        "another process holds this repository's lock ({path}): a run is still supervising an \
         attempt here, so nothing was written"
    )]
    Busy {
        /// The lock file.
        path: String,
    },
    /// The lock file could not be opened or locked.
    #[error("the repository lock {path} could not be taken: {detail}")]
    Failed {
        /// The lock file.
        path: String,
        /// What went wrong.
        detail: String,
    },
}

/// The loop lock for a repository (spec 083 section 3.3): one per registered
/// repository, beside the repository lock, held for the life of one `loop
/// run`. It is not the repository lock: each verb the driver invokes takes
/// that one itself, for its own write.
pub fn loop_lock_path(home: &Path, target: &Path) -> PathBuf {
    let key = crate::repository::key(target);
    home.join("records").join(format!("{key}.loop.lock"))
}

/// Take the loop lock without waiting. [`LockError::Busy`] means another
/// invocation holds it.
pub fn try_acquire_loop(home: &Path, target: &Path) -> Result<Held, LockError> {
    acquire_at(loop_lock_path(home, target))
}

/// Take the lock without waiting.
pub fn try_acquire(home: &Path, target: &Path) -> Result<Held, LockError> {
    acquire_at(lock_path(home, target))
}

/// Take an exclusive lock on the file at `path` without waiting, creating
/// the file, and its directory, when absent. For a lock that is not the
/// repository's: spec 123 section 3.6 rule 7 holds one on a repository's
/// submission ledger for the length of an invocation.
pub fn try_acquire_file(path: &Path) -> Result<Held, LockError> {
    acquire_at(path.to_path_buf())
}

/// An attempt's supervision lock (spec 125 section 3.6), beside the chain
/// its intent is appended to.
///
/// # Errors
///
/// A run id that cannot name one directory.
fn supervision_path(chain: &Path, run_id: &str, attempt: u32) -> Result<PathBuf, LockError> {
    let runs = chain.with_extension("supervision");
    let mut parts = Path::new(run_id).components();
    match (parts.next(), parts.next()) {
        (Some(std::path::Component::Normal(name)), None) if name == run_id => {
            Ok(runs.join(name).join(format!("{attempt}.lock")))
        }
        _ => Err(LockError::Failed {
            path: runs.display().to_string(),
            detail: format!("the run id {run_id:?} cannot name a lock directory"),
        }),
    }
}

/// Take an attempt's supervision lock, waiting out a reader's brief shared
/// hold. The supervisor takes it before the attempt's intent and keeps it
/// until the outcome is durable; nothing else takes it exclusively, so a
/// wait is never on another supervisor.
pub(crate) fn acquire_supervision(
    chain: &Path,
    run_id: &str,
    attempt: u32,
) -> Result<Held, LockError> {
    let path = supervision_path(chain, run_id, attempt)?;
    let file = open_at(&path)?;
    loop {
        match rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive) {
            Ok(()) => return Ok(Held { file }),
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => {
                return Err(LockError::Failed {
                    path: path.display().to_string(),
                    detail: e.to_string(),
                });
            }
        }
    }
}

/// What a reader observed of a live attempt's supervision lock (spec 125
/// section 3.6). That some process holds it, never that the holder is well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Supervisor {
    /// A process holds the lock.
    Running,
    /// No process does, and the attempt has no outcome.
    Ended,
    /// There is no lock file: the attempt began under a build without one.
    NotRecorded,
    /// The file could not be opened or locked, and why.
    Unreadable(String),
}

impl Supervisor {
    /// The word.
    pub fn word(&self) -> &'static str {
        match self {
            Supervisor::Running => "running",
            Supervisor::Ended => "ended",
            Supervisor::NotRecorded => "not-recorded",
            Supervisor::Unreadable(_) => "unreadable",
        }
    }
}

/// Observe an attempt's supervision lock, creating nothing. The shared hold
/// a free lock gives is released at once.
pub fn supervisor(chain: &Path, run_id: &str, attempt: u32) -> Supervisor {
    let path = match supervision_path(chain, run_id, attempt) {
        Ok(path) => path,
        Err(e) => return Supervisor::Unreadable(e.to_string()),
    };
    let unreadable = |e: &dyn std::fmt::Display| {
        Supervisor::Unreadable(format!("the lock {} did not read: {e}", path.display()))
    };
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Supervisor::NotRecorded,
        Err(e) => return unreadable(&e),
    };
    match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockShared) {
        Ok(()) => {
            drop(Held { file });
            Supervisor::Ended
        }
        Err(rustix::io::Errno::WOULDBLOCK) => Supervisor::Running,
        Err(e) => unreadable(&e),
    }
}

/// Open the lock file at `path`, creating it and its directory when absent.
fn open_at(path: &Path) -> Result<File, LockError> {
    let failed = |e: std::io::Error| LockError::Failed {
        path: path.display().to_string(),
        detail: e.to_string(),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(failed)?;
    Ok(file)
}

fn acquire_at(path: PathBuf) -> Result<Held, LockError> {
    let file = open_at(&path)?;
    match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Held { file }),
        Err(rustix::io::Errno::WOULDBLOCK) => Err(LockError::Busy {
            path: path.display().to_string(),
        }),
        Err(e) => Err(LockError::Failed {
            path: path.display().to_string(),
            detail: e.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_holder_is_refused_until_the_first_drops() {
        let home = tempfile::tempdir().unwrap();
        let target = Path::new("/fixture/a");
        let first = try_acquire(home.path(), target).unwrap();
        assert!(matches!(
            try_acquire(home.path(), target),
            Err(LockError::Busy { .. })
        ));
        // Another repository's lock is independent.
        assert!(try_acquire(home.path(), Path::new("/fixture/b")).is_ok());
        drop(first);
        assert!(try_acquire(home.path(), target).is_ok());
    }

    /// Spec 123 section 3.6 rule 7: a named file is locked like the
    /// repository's, its directory is created, and its content is kept.
    #[test]
    fn a_named_file_is_locked_exclusively_and_keeps_its_content() {
        let home = tempfile::tempdir().unwrap();
        let ledger = home.path().join("hosted/run-records/key.jsonl");
        let first = try_acquire_file(&ledger).unwrap();
        assert!(matches!(
            try_acquire_file(&ledger),
            Err(LockError::Busy { .. })
        ));
        drop(first);
        std::fs::write(&ledger, "one line\n").unwrap();
        let _again = try_acquire_file(&ledger).unwrap();
        assert_eq!(std::fs::read_to_string(&ledger).unwrap(), "one line\n");
    }

    #[test]
    fn the_loop_lock_is_its_own_and_does_not_hold_the_repository_lock() {
        let home = tempfile::tempdir().unwrap();
        let target = Path::new("/fixture/a");
        let held = try_acquire_loop(home.path(), target).unwrap();
        assert!(matches!(
            try_acquire_loop(home.path(), target),
            Err(LockError::Busy { .. })
        ));
        // The verbs the driver invokes still take the repository lock.
        assert!(try_acquire(home.path(), target).is_ok());
        drop(held);
        assert!(try_acquire_loop(home.path(), target).is_ok());
    }

    /// Spec 125 section 3.6: each word, a reader that creates nothing, and a
    /// supervisor that waits for a reader rather than failing.
    #[test]
    fn a_supervision_lock_reads_as_what_holds_it() {
        let home = tempfile::tempdir().unwrap();
        let chain = home.path().join("records/k.jsonl");
        let read = |run: &str| supervisor(&chain, run, 1);
        assert_eq!(read("r"), Supervisor::NotRecorded);
        assert!(!home.path().join("records").exists());
        let held = acquire_supervision(&chain, "r", 1).unwrap();
        assert!(home.path().join("records/k.supervision/r/1.lock").is_file());
        assert_eq!(read("r"), Supervisor::Running);
        assert_eq!(supervisor(&chain, "r", 2), Supervisor::NotRecorded);
        drop(held);
        assert_eq!(read("r"), Supervisor::Ended);

        let file = File::open(home.path().join("records/k.supervision/r/1.lock")).unwrap();
        rustix::fs::flock(&file, rustix::fs::FlockOperation::LockShared).unwrap();
        let reader = Held { file };
        let taker = {
            let chain = chain.clone();
            std::thread::spawn(move || acquire_supervision(&chain, "r", 1).map(drop))
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            !taker.is_finished(),
            "the shared hold delays the supervisor"
        );
        drop(reader);
        taker.join().unwrap().unwrap();

        for run in ["", "..", "a/b", "/a", "a/"] {
            assert!(acquire_supervision(&chain, run, 1).is_err(), "{run:?}");
            assert!(matches!(read(run), Supervisor::Unreadable(_)), "{run:?}");
        }
    }

    /// The copy a spawned child holds between its creation and its `exec` is
    /// a second descriptor on the same open file description. Held here
    /// deterministically, as a duplicate that outlives the holder.
    #[test]
    fn a_copy_of_the_descriptor_does_not_keep_a_released_lock() {
        let home = tempfile::tempdir().unwrap();
        let target = Path::new("/fixture/a");
        let held = try_acquire(home.path(), target).unwrap();
        let copy = held.file.try_clone().unwrap();
        drop(held);
        assert!(try_acquire(home.path(), target).is_ok());
        drop(copy);
    }

    /// The measured failure, as it occurred: processes spawned from other
    /// threads while this one takes and releases the lock.
    #[test]
    fn spawning_on_other_threads_never_makes_a_released_lock_busy() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let home = tempfile::tempdir().unwrap();
        let target = Path::new("/fixture/a");
        let stop = Arc::new(AtomicBool::new(false));
        let spawners: Vec<_> = (0..4)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").output();
                    }
                })
            })
            .collect();
        let mut busy = 0;
        for _ in 0..2000 {
            match try_acquire(home.path(), target) {
                Ok(held) => drop(held),
                Err(LockError::Busy { .. }) => busy += 1,
                Err(e) => panic!("{e}"),
            }
        }
        stop.store(true, Ordering::Relaxed);
        for s in spawners {
            s.join().unwrap();
        }
        assert_eq!(busy, 0, "a released lock was reported held {busy} times");
    }
}
