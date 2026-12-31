//! Spec 210 section 3.2: the admission gate admits a call only while it sees a
//! supervisor. The shipped gate is run as a program over an exchange directory
//! whose sign each test writes, or leaves to a kept one.
#![cfg(unix)]

use statecraft_home::launch::{GATE_HOOK_TIMEOUT_SECONDS, GATE_SCRIPT, GATE_WAIT_TENTHS, files};
use statecraft_home::question::HOLD_MARGIN_SECONDS;
use statecraft_home::sign::{SIGN, SIGN_WAIT_SECONDS, Sign};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn exchange() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(files::GATE), GATE_SCRIPT).unwrap();
    std::fs::write(
        dir.path().join(files::ADMISSION),
        "{\"decision\":\"admitted\"}\n",
    )
    .unwrap();
    dir
}

/// Replace the sign whole, as a supervisor does.
fn sign(dir: &Path, text: &str) {
    let next = dir.join("next");
    std::fs::write(&next, text).unwrap();
    std::fs::rename(next, dir.join(SIGN)).unwrap();
}

/// One call: the exit code, the log's words and how long the gate took.
fn call(dir: &Path, hold: Option<&str>) -> (Option<i32>, String, Duration) {
    let since = Instant::now();
    let mut gate = Command::new("/bin/sh")
        .arg(dir.join(files::GATE))
        .arg(GATE_WAIT_TENTHS.to_string())
        .args(hold)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    gate.stdin
        .take()
        .unwrap()
        .write_all(br#"{"tool_name":"Bash","tool_use_id":"t1","tool_input":{}}"#)
        .unwrap();
    let code = gate.wait().unwrap().code();
    let log = std::fs::read_to_string(dir.join(files::GATE_LOG)).unwrap_or_default();
    (code, log, since.elapsed())
}

const WAIT: Duration = Duration::from_secs(SIGN_WAIT_SECONDS as u64);

/// Call while `text` is the sign and nobody replaces it.
fn without_a_supervisor(text: Option<String>) -> (Option<i32>, String, Duration) {
    let dir = exchange();
    if let Some(text) = text {
        sign(dir.path(), &text);
    }
    call(dir.path(), None)
}

#[test]
fn a_call_with_no_supervisor_is_refused_after_the_wait() {
    // Together, for each takes the whole wait.
    let signs = [
        None,
        Some(String::new()),
        Some("7\n".to_string()),
        Some("x y\n".to_string()),
        Some(format!("7 {}\n", now() - 60)),
        // From the future, and its time comes while the gate watches: a sign
        // whose count stays is a dead supervisor's all the same.
        Some(format!("7 {}\n", now() + 4)),
        Some(format!("7 {}\n", now() + 3600)),
    ];
    let calls: Vec<_> = signs
        .map(|s| (s.clone(), std::thread::spawn(|| without_a_supervisor(s))))
        .into_iter()
        .collect();
    for (sign, call) in calls {
        let (code, log, took) = call.join().unwrap();
        assert_eq!(code, Some(2), "{sign:?}");
        assert_eq!(
            log, "withheld: no supervisor\ncall t1 refused\n",
            "{sign:?}"
        );
        assert!(took >= WAIT - Duration::from_millis(500), "{took:?}");
    }
}

#[test]
fn a_fresh_sign_admits_at_once_and_an_old_one_when_its_count_changes() {
    let dir = exchange();
    sign(dir.path(), &format!("7 {}\n", now() - 2));
    let (code, log, took) = call(dir.path(), None);
    assert_eq!((code, log.lines().next()), (Some(0), Some("admitted")));
    assert!(took < WAIT, "{took:?}");

    // Old, or from the future after the clock was set back: the supervisor
    // lives, so its count changes, whatever time it says.
    for at in [now() - 60, now() + 3600] {
        let dir = exchange();
        sign(dir.path(), &format!("7 {at}\n"));
        let path = dir.path().to_path_buf();
        let supervisor = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            sign(&path, &format!("8 {at}\n"));
        });
        let (code, log, took) = call(dir.path(), None);
        supervisor.join().unwrap();
        assert_eq!((code, log.lines().next()), (Some(0), Some("admitted")));
        assert!(took >= Duration::from_millis(1500), "{took:?}");
    }
}

/// In an attempt that asks, the supervisor is asked for after the answer: one
/// that answered and then went admits nothing.
#[test]
fn an_answered_call_is_refused_when_its_supervisor_went() {
    for (kept, expected) in [(false, Some(2)), (true, Some(0))] {
        let dir = exchange();
        statecraft_home::question::Exchange::create(dir.path()).unwrap();
        let _supervisor = kept.then(|| Sign::keep(dir.path()).unwrap());
        let path: PathBuf = dir.path().to_path_buf();
        let answers = std::thread::spawn(move || {
            let held = loop {
                let found = std::fs::read_dir(path.join("questions"))
                    .unwrap()
                    .filter_map(|e| e.unwrap().file_name().into_string().ok())
                    .find_map(|n| n.strip_suffix(".call").map(str::to_string));
                match found {
                    Some(name) => break name,
                    None => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            let digest = held.split('.').next().unwrap().to_string();
            let next = path.join("next-answer");
            std::fs::write(&next, format!("allow {digest} t1\n")).unwrap();
            std::fs::rename(next, path.join("answers").join(format!("{held}.answer"))).unwrap();
        });
        let (code, log, _) = call(dir.path(), Some("60"));
        answers.join().unwrap();
        assert_eq!(code, expected, "{log}");
        assert_eq!(log.contains("withheld: no supervisor"), !kept, "{log}");
        // The answer is recorded as delivered only where the call was.
        assert_eq!(log.contains(" allow\n"), kept, "{log}");
    }
}

#[test]
fn a_kept_sign_is_replaced_within_two_seconds_and_removed_at_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let read = || {
        let text = std::fs::read_to_string(dir.path().join(SIGN)).unwrap();
        let (count, at) = text.trim_end().split_once(' ').unwrap();
        (count.parse::<u64>().unwrap(), at.parse::<u64>().unwrap())
    };
    let kept = Sign::keep(dir.path()).unwrap();
    let first = read();
    assert!(now() - first.1 < SIGN_WAIT_SECONDS.into());
    // Longer than two seconds, for a loaded machine: a gate waits ten.
    let since = Instant::now();
    while read().0 == first.0 {
        assert!(since.elapsed() < WAIT / 2, "the count did not change");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(kept);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// I-2: the gate answers before the hook it is registered as is ended.
#[test]
fn the_longest_wait_is_shorter_than_the_hooks_limit_in_every_mode() {
    assert!(GATE_SCRIPT.contains(&format!("\nsign_wait={SIGN_WAIT_SECONDS}\n")));
    let asks_nothing = GATE_WAIT_TENTHS / 10 + SIGN_WAIT_SECONDS;
    assert!(asks_nothing < GATE_HOOK_TIMEOUT_SECONDS, "{asks_nothing}");
    // What an attempt that asks adds, its expiry and that margin, is added to
    // its hook's limit as well.
    let asks = |expiry: u64| u64::from(asks_nothing) + expiry + HOLD_MARGIN_SECONDS;
    let limit = |expiry: u64| expiry + HOLD_MARGIN_SECONDS + u64::from(GATE_HOOK_TIMEOUT_SECONDS);
    assert_eq!((asks(0), limit(0)), (70, 90), "section 3.2's figures");
    assert!(asks(1800) < limit(1800));
}
