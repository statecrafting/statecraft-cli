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

/// The process group `run` started for the process whose arguments hold
/// `mark`, once that process exists: its leader is a child of `run`, in a
/// group of its own.
pub fn group_of(run: &mut Child, mark: &str) -> u32 {
    let started = Instant::now();
    loop {
        let out = Command::new("/bin/ps")
            .args(["-axo", "pid=,ppid=,pgid=,args="])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let rows: Vec<(u32, u32, u32, &str)> = text
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let mut number = || words.next()?.parse().ok();
                Some((number()?, number()?, number()?, line))
            })
            .collect();
        let group = rows
            .iter()
            .filter(|(.., args)| args.contains(mark))
            .map(|(_, _, group, _)| *group)
            .find(|g| rows.iter().any(|(p, pp, ..)| p == g && *pp == run.id()));
        if let Some(group) = group {
            return group;
        }
        if let Some(status) = run.try_wait().unwrap() {
            panic!("the process ended first: {status}");
        }
        if started.elapsed() > Duration::from_secs(90) {
            let _ = run.kill();
            panic!("nothing held {mark}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Send `signal` to `run`, which holds a process marked `mark`: `run` ends by
/// that signal and the process's group is gone with it.
pub fn assert_ends_what_it_holds(mut run: Child, mark: &str, signal: &str, number: i32) {
    use std::os::unix::process::ExitStatusExt;
    let group = group_of(&mut run, mark);
    send(run.id(), signal);
    // One that follows it changes nothing, if it still finds the process. The
    // same one: of two different signals that both wait for the process, the
    // kernel may give it the later first, and then neither is the first.
    try_send(run.id(), signal);
    // Until `run` has gone, and then its group: one that was killed is a
    // zombie until it is reaped. A process left behind can hold `run`'s own
    // standard error, so nothing is read before it is ended here.
    let asked = Instant::now();
    while run.try_wait().unwrap().is_none() && asked.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = Instant::now();
    while group_lives(group) && asked.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let lives = group_lives(group);
    end_group(group);
    let out = ended(run, group);
    assert!(!lives, "SIG{signal} left {mark} running");
    assert_eq!(out.status.signal(), Some(number), "SIG{signal}: {out:?}");
}
