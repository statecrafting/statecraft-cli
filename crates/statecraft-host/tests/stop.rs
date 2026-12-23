//! Spec 176: the worker's stop, below the binary: what does not start after
//! a request, a child that ignores SIGTERM, and a panic that stays a crash.

#![cfg(unix)]

use serde_json::Value;
use statecraft_host::dir::HostDir;
use statecraft_host::relay::Reply;
use statecraft_host::state::{Reader, Reason};
use statecraft_host::stop::{BOUND, EndsOn, GRACE, Signal, Signals, Stopper, supervise};
use statecraft_host::worker::{self, Answerer, Asked, Stop, Worker};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::Delivery;
use statecraft_hosted::{Clock, Origin};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

fn terminate(pid: u32) {
    let _ = Command::new("/bin/kill").arg(pid.to_string()).status();
}

/// Never asked: a stop came first.
struct Untouched;

impl Reader for Untouched {
    fn idle(&self) -> Result<Duration, Reason> {
        panic!("the last input was read after the stop")
    }
    fn report(&self, _: &[&str]) -> Result<Value, Reason> {
        panic!("a verb was read after the stop")
    }
    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        panic!("a declaration was read after the stop")
    }
}

impl Answerer for Untouched {
    fn answer(&self, _: &Delivery) -> Reply {
        panic!("a delivery was answered after the stop")
    }
}

impl Clock for Untouched {
    fn now(&self) -> u64 {
        1_000_000
    }
    fn sleep(&self, _: u64) {
        panic!("the worker waited after the stop")
    }
}

#[test]
fn after_a_request_nothing_is_read_renewed_or_sent() {
    let (tell, told) = mpsc::channel();
    let stopper = Arc::new(Stopper::default());
    let shared = Arc::clone(&stopper);
    let signals = Signals::default();
    signals.sink()(Signal::Terminate);
    let stop = supervise(&stopper, signals, terminate, BOUND, move || {
        while shared.requested().is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }
        // An expired credential, which a running worker would renew, at a
        // port nothing listens on, which it would wait and try again.
        let t = tempfile::tempdir().unwrap();
        let dir = HostDir::new(t.path().join("host"));
        dir.ensure().unwrap();
        let origin = Origin::parse("http://127.0.0.1:9").unwrap();
        let expired: Credential = serde_json::from_value(serde_json::json!({
            "origin": origin.as_str(), "accessToken": "a", "refreshToken": "r",
            "expiresIn": 1, "issuedAt": 1, "scope": "hub:host",
        }))
        .unwrap();
        let store = Store::at(&dir.hub_credentials());
        store.save(&origin, &expired).unwrap();
        let stop = Worker {
            dir: &dir,
            http: &Http::new(),
            origin: &origin,
            host_id: "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab",
            version: "0",
            heartbeat_secs: 15,
            clock: &Untouched,
            reader: &Untouched,
            answerer: &Untouched,
            updater: None,
            cycles: None,
            stopper: &shared,
        }
        .cycle_until_stopped();
        tell.send(stop.clone()).unwrap();
        stop
    });
    let asked = Stop::Requested(Asked {
        signal: Signal::Terminate,
        unacked: 0,
    });
    assert_eq!(stop, asked);
    assert_eq!(told.recv_timeout(Duration::from_secs(30)).unwrap(), asked);
    assert!(stopper.begin_act().is_err());
    assert!(stopper.keep_heartbeat(|| ()).is_err());
    let refused = stopper.run(&mut Command::new("/usr/bin/true"), EndsOn::Requested);
    assert!(refused.is_err());
}

#[test]
fn a_signal_while_an_answer_is_kept_is_recorded_after_it() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let stopper = Arc::new(Stopper::default());
    let shared = Arc::clone(&stopper);
    let whole = Arc::new(AtomicBool::new(false));
    let kept = Arc::clone(&whole);
    let signals = Signals::default();
    let ask = signals.sink();
    let stop = supervise(&stopper, signals, terminate, BOUND, move || {
        // An answer the heartbeat carried, so the hub has it.
        shared.answered();
        shared
            .keep_heartbeat(|| {
                ask(Signal::Terminate);
                // Long enough for the signal to be taken up in the middle.
                std::thread::sleep(Duration::from_millis(300));
                kept.store(true, Ordering::SeqCst);
            })
            .unwrap();
        std::thread::park();
        unreachable!()
    });
    // The stop was concluded only once the keeping was whole, and it does not
    // count the answer the hub took.
    assert!(whole.load(Ordering::SeqCst));
    let signal = Signal::Terminate;
    assert_eq!(stop, Stop::Requested(Asked { signal, unacked: 0 }));
    // Nothing is kept afterwards.
    let later = stopper.keep_heartbeat(|| panic!("an answer was kept after the stop"));
    assert!(later.is_err());
}

#[test]
fn a_child_that_ignores_sigterm_is_killed_after_the_grace() {
    let stopper = Arc::new(Stopper::default());
    let shared = Arc::clone(&stopper);
    let signals = Signals::default();
    let ask = signals.sink();
    let (tell, told) = mpsc::channel();
    let t = tempfile::tempdir().unwrap();
    let ready = t.path().join("ready");
    let script = format!(
        "trap '' TERM; : > '{}'; while :; do sleep 0.1; done",
        ready.display()
    );
    std::thread::spawn(move || {
        while !ready.exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        ask(Signal::Interrupt);
        ask(Signal::Interrupt);
    });
    let started = Instant::now();
    let stop = supervise(&stopper, signals, terminate, BOUND, move || {
        shared.begin_act().unwrap();
        let ran = shared.run(
            Command::new("/bin/sh").args(["-c", &script]),
            EndsOn::Forced,
        );
        let _ = tell.send(ran.is_err());
        shared.answered();
        assert!(!shared.may_offer());
        std::thread::park();
        unreachable!()
    });
    assert!(started.elapsed() >= GRACE);
    assert!(matches!(
        stop,
        Stop::Forced(Asked {
            signal: Signal::Interrupt,
            ..
        })
    ));
    // The killed child ended the read the worker was waiting on.
    assert!(told.recv_timeout(Duration::from_secs(30)).unwrap());
    assert!(BOUND + GRACE < Duration::from_secs(20));
}

#[test]
fn a_panic_of_the_worker_is_the_callers_panic() {
    let ended = std::panic::catch_unwind(|| {
        supervise(
            &Arc::new(Stopper::default()),
            Signals::default(),
            terminate,
            BOUND,
            || panic!("the worker broke"),
        )
    });
    assert!(ended.is_err());
}

#[test]
fn a_worker_takes_the_lock_and_reads_running_until_its_stop_word() {
    use statecraft_host::enrolment::WorkerState;
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join("host"));
    dir.ensure().unwrap();
    let last = || WorkerState::read(&dir).unwrap().unwrap().last_stop.unwrap();
    let lock = worker::begin(&dir).unwrap();
    assert_eq!(last(), "running");
    WorkerState::record_stop(&dir, "requested").unwrap();
    // A second worker is refused before it records anything.
    assert!(matches!(worker::begin(&dir), Err(worker::Refusal::Running)));
    assert_eq!(last(), "requested");
    drop(lock);
    // A child another test spawns holds a copy of the open file from its fork
    // to its exec, so the lock may outlive the drop by that much.
    let deadline = Instant::now() + Duration::from_secs(30);
    let _lock = loop {
        match worker::begin(&dir) {
            Err(worker::Refusal::Running) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            taken => break taken.unwrap(),
        }
    };
    assert_eq!(last(), "running");
}

#[test]
fn a_verb_a_forced_stop_interrupts_leaves_no_answer_to_count() {
    static STOPPER: std::sync::OnceLock<Arc<Stopper>> = std::sync::OnceLock::new();
    let stopper = STOPPER.get_or_init(Arc::default);
    // The worker's half of the race, at its worst: the interrupted verb is
    // answered for while the stop is still ending the child.
    fn answer_then_terminate(pid: u32) {
        std::thread::spawn(|| STOPPER.get().unwrap().answered());
        terminate(pid);
    }
    let signals = Signals::default();
    let ask = signals.sink();
    let shared = Arc::clone(stopper);
    let stop = supervise(stopper, signals, answer_then_terminate, BOUND, move || {
        shared.begin_act().unwrap();
        // One earlier answer the hub did not take.
        shared.answered();
        let mut sleeper = Command::new("/bin/sleep");
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            ask(Signal::Terminate);
            ask(Signal::Terminate);
        });
        let _ = shared.run(sleeper.arg("60"), EndsOn::Forced);
        std::thread::park();
        unreachable!()
    });
    let signal = Signal::Terminate;
    assert_eq!(stop, Stop::Forced(Asked { signal, unacked: 1 }));
}
