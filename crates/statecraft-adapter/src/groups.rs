//! The process groups this process has started and must not leave behind (spec
//! 004 section 5, 2026-12-31).
//!
//! What a supervisor starts runs in a group of its own, so a signal that ends
//! this process does not reach it, and the deadline it had is kept by nobody.
//! While an attempt is held its supervisor reads the signal and ends the
//! group. For every other group the binary ends what is listed here before the
//! signal ends the process.
//!
//! A group is listed from its start until its leader is reaped, and no longer:
//! an unreaped leader keeps its number, so a listed number is never another
//! process's. Each start and each reaping therefore holds the list's lock, and
//! a child from [`spawn`] is reaped through [`try_wait`] or [`wait`] alone.

use std::collections::BTreeSet;
use std::io::Result;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The leader of each group, which is the group's number too.
static STARTED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

fn started() -> MutexGuard<'static, BTreeSet<u32>> {
    STARTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Start `command` in a process group of its own and list the group.
pub fn spawn(command: &mut Command) -> Result<Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut groups = started();
    let child = command.spawn()?;
    groups.insert(child.id());
    Ok(child)
}

/// Start `command` in a process group of its own and do not list it: a watcher
/// outlives this process on purpose. The lock keeps a group that is started at
/// the same time from inheriting an end of its pipes.
pub fn spawn_apart(command: &mut Command) -> Result<Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let _groups = started();
    command.spawn()
}

/// [`Child::try_wait`]; a child that was reaped is off the list.
pub fn try_wait(child: &mut Child) -> Result<Option<ExitStatus>> {
    let mut groups = started();
    let status = child.try_wait();
    // An error says the child is not there to be waited for.
    if !matches!(status, Ok(None)) {
        groups.remove(&child.id());
    }
    status
}

/// [`Child::wait`], without holding the lock while the child runs.
pub fn wait(child: &mut Child) -> Result<ExitStatus> {
    loop {
        if let Some(status) = try_wait(child)? {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Give every listed group to `end`. This process is about to end: the lock is
/// kept, so nothing more is started, reaped or recorded as ended after this.
pub fn end_all(end: impl Fn(u32)) {
    let groups = started();
    groups.iter().copied().for_each(end);
    std::mem::forget(groups);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Child {
        spawn(Command::new("/bin/sh").args(["-c", script])).unwrap()
    }

    #[test]
    fn a_group_is_listed_until_its_leader_is_reaped() {
        let mut child = sh("exec /bin/sleep 300");
        assert!(try_wait(&mut child).unwrap().is_none());
        assert!(started().contains(&child.id()));
        child.kill().unwrap();
        // Ended and not reaped: the number is still this child's.
        std::thread::sleep(Duration::from_millis(100));
        assert!(started().contains(&child.id()));
        wait(&mut child).unwrap();
        assert!(!started().contains(&child.id()));
        assert!(!wait(&mut child).unwrap().success(), "the status is kept");
    }
}
