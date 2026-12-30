//! Signals to a `run` under test, and whether its provider's process group
//! still exists. Shared by `run_interrupted` and `loop_run`.

#![allow(dead_code)]

use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

fn kill(args: &[&str]) -> bool {
    Command::new("/bin/kill")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Send `signal`, by its short name, to `pid`, which must exist.
pub fn send(pid: u32, signal: &str) {
    assert!(try_send(pid, signal), "SIG{signal} to {pid}");
}

/// [`send`], where the process may already have ended.
pub fn try_send(pid: u32, signal: &str) -> bool {
    kill(&["-s", signal, &pid.to_string()])
}

/// Send `signal` to every process of the group, as a terminal does.
pub fn try_send_group(group: u32, signal: &str) -> bool {
    kill(&["-s", signal, "--", &format!("-{group}")])
}

/// Whether any process of the group can be signalled.
pub fn group_lives(group: u32) -> bool {
    kill(&["-s", "0", "--", &format!("-{group}")])
}

/// End what a failing test would leave behind.
pub fn end_group(group: u32) {
    kill(&["-s", "KILL", "--", &format!("-{group}")]);
}

/// The process's output once it ended; one that does not end is killed, and
/// its provider with it, and the test fails.
pub fn ended(mut run: Child, group: u32) -> Output {
    let started = Instant::now();
    while run.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = run.kill();
            end_group(group);
            panic!("the signalled process did not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    run.wait_with_output().unwrap()
}
