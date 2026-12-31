//! The watcher that ends a provider whose supervisor is gone (spec 210 section
//! 3.1).
//!
//! It is this product's own binary, started for each provider outside the
//! confinement and in a process group of its own. It holds the read end of a
//! pipe whose write end only the supervisor holds. One byte says that the
//! supervisor has seen the provider's group end. The end of the pipe without
//! one says that the supervisor is gone, however it went: the watcher then
//! ends the group, where the group's leader is still the recorded process.
//!
//! It writes no record and decides no outcome.

use crate::identity::{ProcessIdentity, is_still};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

/// The first argument of the binary when it is to be a watcher.
pub const ARGUMENT: &str = "__provider_watcher";

/// The version of what a supervisor and its watcher say to each other. Raised
/// with any change to the arguments, the answer or the byte: the binary can be
/// replaced between the start of one and of the other.
const PROTOCOL: &str = "1";

/// How long a watcher may take to answer that it watches.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// How long a watcher tries to end the group.
const END_WITHIN: Duration = Duration::from_secs(5);

/// How long the supervisor waits for its watcher to exit: longer than a watcher
/// that works can take.
const EXIT_WITHIN: Duration = Duration::from_secs(7);

/// The supervisor's side. Dropped without [`Watcher::ended`], it has the
/// provider ended. Either way the watcher has exited and is reaped after it.
#[derive(Debug)]
pub struct Watcher {
    child: Child,
    line: Option<ChildStdin>,
}

/// Start `program` as the watcher of the process `pid`, which the caller has
/// not reaped, and wait until it says that it watches.
///
/// # Errors
///
/// Why nothing watches: the provider is then given no prompt.
pub fn start(program: &Path, pid: u32, identity: &ProcessIdentity) -> Result<Watcher, String> {
    start_within(program, pid, identity, ANSWER_WITHIN)
}

fn start_within(
    program: &Path,
    pid: u32,
    identity: &ProcessIdentity,
    within: Duration,
) -> Result<Watcher, String> {
    let mut command = Command::new(program);
    command
        .args([ARGUMENT, PROTOCOL, &pid.to_string()])
        .args([&identity.started, &identity.boot])
        .current_dir("/")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = crate::groups::spawn_apart(&mut command)
        .map_err(|e| format!("{} could not be started: {e}", program.display()))?;
    let line = child.stdin.take();
    let mut answers = child.stdout.take().expect("stdout was piped");
    let (sent, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut said = [0_u8; ANSWER.len()];
        let _ = sent.send(answers.read_exact(&mut said).is_ok() && said == *ANSWER);
    });
    if answered.recv_timeout(within) == Ok(true) {
        return Ok(Watcher { child, line });
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(format!(
        "{} did not answer as a watcher of version {PROTOCOL} within {} seconds; the binary may \
         have been replaced",
        program.display(),
        within.as_secs()
    ))
}

/// What a watcher of [`PROTOCOL`] says once it watches.
const ANSWER: &[u8; 13] = b"watching v1.\n";

impl Watcher {
    /// The supervisor has seen the provider's group end. The watcher exits and
    /// signals nothing.
    pub fn ended(mut self) {
        if let Some(line) = &mut self.line {
            let _ = line.write_all(b".");
        }
    }

    /// The watcher's process id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Close the line and reap the watcher. One that does not exit `within`
    /// this time is killed, so it cannot hold the supervisor.
    fn release(&mut self, within: Duration) {
        drop(self.line.take());
        let since = Instant::now();
        while let Ok(None) = self.child.try_wait() {
            if since.elapsed() > within {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.release(EXIT_WITHIN);
    }
}

/// Be the watcher, with the arguments after [`ARGUMENT`]. Returns the exit
/// code.
#[must_use]
pub fn watch(args: &[String]) -> i32 {
    let [protocol, pid, started, boot] = args else {
        return 3;
    };
    let (PROTOCOL, Ok(pid)) = (protocol.as_str(), pid.parse::<u32>()) else {
        return 3;
    };
    // 0 and 1 name no provider: a signal to their groups goes elsewhere.
    if pid < 2 {
        return 3;
    }
    let provider = ProcessIdentity {
        started: started.clone(),
        boot: boot.clone(),
    };
    let mut out = std::io::stdout();
    if out.write_all(ANSWER).and_then(|()| out.flush()).is_err() {
        // Nobody reads: the supervisor went before it had an answer.
        return end(pid, &provider);
    }
    let mut byte = [0_u8];
    match std::io::stdin().read_exact(&mut byte) {
        Ok(()) => 0,
        Err(_) => end(pid, &provider),
    }
}

/// End the group of `pid`, for as long as `pid` is `provider`. Where it is
/// not, or that cannot be read, the id may be another's: nothing is signalled.
fn end(pid: u32, provider: &ProcessIdentity) -> i32 {
    let since = Instant::now();
    while is_still(pid, provider) {
        if since.elapsed() > END_WITHIN {
            return 1;
        }
        // A refused signal is tried again until the time is up.
        let _ = statecraft_run::reconcile::kill_group(pid);
        std::thread::sleep(Duration::from_millis(20));
    }
    0
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use crate::identity::of;

    fn provider() -> (Child, ProcessIdentity) {
        let child = crate::groups::spawn(Command::new("/bin/sleep").arg("300")).unwrap();
        let identity = of(child.id()).unwrap();
        (child, identity)
    }

    fn lives(child: &mut Child) -> bool {
        crate::groups::try_wait(child).unwrap().is_none()
    }

    fn end_it(mut child: Child) {
        child.kill().unwrap();
        crate::groups::wait(&mut child).unwrap();
    }

    #[test]
    fn only_the_recorded_process_is_ended() {
        let (mut child, own) = provider();
        for other in [
            ProcessIdentity {
                started: "1".into(),
                ..own.clone()
            },
            ProcessIdentity {
                boot: "another".into(),
                ..own.clone()
            },
        ] {
            assert_eq!(end(child.id(), &other), 0);
            assert!(lives(&mut child), "another's group was signalled");
        }
        let pid = child.id();
        let ending = std::thread::spawn(move || end(pid, &own));
        assert!(!crate::groups::wait(&mut child).unwrap().success());
        assert_eq!(ending.join().unwrap(), 0);
    }

    #[test]
    fn what_does_not_answer_as_this_version_is_refused_and_ended() {
        let dir = tempfile::tempdir().unwrap();
        let (child, own) = provider();
        let program = dir.path().join("another");
        let refused = |script: &str| {
            crate::fixture::install_script(&program, script, 0o755).unwrap();
            start_within(&program, child.id(), &own, Duration::from_secs(2)).unwrap_err()
        };
        for script in [
            "#!/bin/sh\nexit 3\n",
            "#!/bin/sh\necho 'watching v2.'\nexec /bin/sleep 300\n",
            "#!/bin/sh\nexec /bin/sleep 300\n",
        ] {
            let why = refused(script);
            assert!(why.contains("did not answer"), "{why}");
        }
        let absent = start(&dir.path().join("absent"), child.id(), &own).unwrap_err();
        assert!(absent.contains("could not be started"), "{absent}");
        end_it(child);
    }

    #[test]
    fn a_watcher_that_does_not_exit_is_killed_and_reaped() {
        let dir = tempfile::tempdir().unwrap();
        let (child, own) = provider();
        let program = dir.path().join("stuck");
        let script = "#!/bin/sh\necho 'watching v1.'\nexec /bin/sleep 300\n";
        crate::fixture::install_script(&program, script, 0o755).unwrap();
        let mut watcher = start(&program, child.id(), &own).unwrap();
        watcher.release(Duration::from_millis(100));
        assert!(!statecraft_run::reconcile::process_exists(watcher.id()));
        end_it(child);
    }

    #[test]
    fn arguments_of_another_version_or_of_no_provider_are_not_served() {
        let args = |words: &[&str]| words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>();
        for words in [
            &["2", "4242", "1", "b"][..],
            &["1", "1", "1", "b"],
            &["1", "0", "1", "b"],
            &["1", "x", "1", "b"],
            &["1", "4242", "1"],
        ] {
            assert_eq!(watch(&args(words)), 3, "{words:?}");
        }
    }
}
