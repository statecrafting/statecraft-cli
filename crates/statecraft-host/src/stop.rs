//! The worker's stop on request (spec 176): the first SIGINT or SIGTERM asks
//! for a stop, a second one or [`BOUND`] forces it.
//!
//! The worker runs on a thread of its own, because it blocks: on the hub, on
//! a child, on its period. [`supervise`] waits beside it for the first of the
//! worker's own stop and a signal. When no act is in flight a requested stop
//! is answered at once and whatever the worker was waiting for is abandoned;
//! when one is, the worker finishes it and answers. [`Stopper`] is the one
//! state both threads read, under one lock, so nothing starts after a stop.

use crate::worker::{Asked, Stop};
use std::any::Any;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a requested stop may take before it is forced (section 3.4).
pub const BOUND: Duration = Duration::from_secs(10);

/// How long a child sent SIGTERM may take to end before SIGKILL (section 5,
/// 2026-12-22). With [`BOUND`] it stays under launchd's 20 seconds.
pub const GRACE: Duration = Duration::from_secs(3);

/// A signal that asks for a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// `SIGINT`.
    Interrupt,
    /// `SIGTERM`.
    Terminate,
}

impl Signal {
    /// The signal's name, as the envelope carries it.
    pub fn name(self) -> &'static str {
        match self {
            Signal::Interrupt => "SIGINT",
            Signal::Terminate => "SIGTERM",
        }
    }
}

/// Which stop ends a child early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndsOn {
    /// Any stop: the child only reads the host, for a heartbeat or a publish.
    Requested,
    /// A forced stop alone: the child belongs to an act in flight.
    Forced,
}

#[derive(Default)]
struct State {
    first: Option<Signal>,
    forced: bool,
    acting: bool,
    unacked: usize,
    /// The one child running. It is reaped only under the lock, so a signal
    /// sent under the lock never reaches a reused process id.
    child: Option<Child>,
}

impl State {
    fn asked(&self) -> Option<Asked> {
        self.first.map(|signal| Asked {
            signal,
            unacked: self.unacked,
        })
    }

    fn requested(&self) -> Option<Stop> {
        self.asked().map(Stop::Requested)
    }
}

/// What the worker and [`supervise`] share. The default is a worker nothing
/// has asked to stop.
#[derive(Default)]
pub struct Stopper {
    state: Mutex<State>,
}

impl Stopper {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The requested stop, once a signal has asked for one.
    pub fn requested(&self) -> Option<Stop> {
        self.lock().requested()
    }

    /// Keep a heartbeat's answer, which says the hub took every answer the
    /// heartbeat carried, unless a stop was requested.
    ///
    /// The lock is held while `keep` writes, on purpose: a signal that lands
    /// then is recorded after it. Were the lock dropped first, the stop could
    /// be answered in the middle of the write, and the process could exit or
    /// write `lastStop` to the same `worker.json` under it. `keep` only
    /// touches local files and must not call this `Stopper`.
    pub fn keep_heartbeat<T>(&self, keep: impl FnOnce() -> T) -> Result<T, Stop> {
        let mut state = self.lock();
        match state.requested() {
            Some(stop) => Err(stop),
            None => {
                let kept = keep();
                state.unacked = 0;
                Ok(kept)
            }
        }
    }

    /// Start an act, unless a stop was requested.
    pub fn begin_act(&self) -> Result<(), Stop> {
        let mut state = self.lock();
        match state.requested() {
            Some(stop) => Err(stop),
            None => {
                state.acting = true;
                Ok(())
            }
        }
    }

    /// The act has an answer, which the hub has not taken yet.
    pub fn answered(&self) {
        self.lock().unacked += 1;
    }

    /// Whether an answer may still be offered to the hub.
    pub fn may_offer(&self) -> bool {
        !self.lock().forced
    }

    /// The hub took one answer.
    pub fn taken(&self) {
        let mut state = self.lock();
        state.unacked = state.unacked.saturating_sub(1);
    }

    /// The act ran to its end and its answer was offered.
    pub fn end_act(&self) {
        self.lock().acting = false;
    }

    /// Run a child to its end and answer its standard output and status, or
    /// an error when a stop ended it or came before it. It leads its own
    /// process group, so a terminal's interrupt reaches the worker alone and
    /// the act in flight runs to its end (section 3.2 rule 1).
    pub fn run(&self, command: &mut Command, ends_on: EndsOn) -> io::Result<Output> {
        let stopped = || io::Error::new(io::ErrorKind::Interrupted, "the worker stopped");
        let mut out = {
            let mut state = self.lock();
            if state.forced || (ends_on == EndsOn::Requested && state.first.is_some()) {
                return Err(stopped());
            }
            let mut child = command
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()?;
            let out = child.stdout.take().expect("piped");
            state.child = Some(child);
            out
        };
        let mut stdout = Vec::new();
        let read = out.read_to_end(&mut stdout);
        loop {
            {
                let mut state = self.lock();
                let child = state.child.as_mut().ok_or_else(stopped)?;
                let ended = child.try_wait();
                // Ended, or no longer this process's to wait for: either way
                // a later stop has no child to signal.
                if !matches!(ended, Ok(None)) {
                    state.child = None;
                }
                if let Some(status) = ended? {
                    read?;
                    return Ok(Output {
                        status,
                        stdout,
                        stderr: Vec::new(),
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Record the first signal. The requested stop is answered at once unless
    /// an act is in flight.
    fn request(&self, signal: Signal, terminate: fn(u32)) -> Option<Stop> {
        let stop = {
            let mut state = self.lock();
            state.first = Some(signal);
            if state.acting {
                return None;
            }
            state.requested()
        };
        self.end_child(terminate);
        stop
    }

    fn force(&self, signal: Signal, terminate: fn(u32)) -> Stop {
        // Counted before the child is ended: what the worker makes of a verb
        // this stop interrupts is not an answer the act gave.
        let unacked = {
            let mut state = self.lock();
            state.forced = true;
            state.unacked
        };
        self.end_child(terminate);
        Stop::Forced(Asked { signal, unacked })
    }

    /// Send the running child SIGTERM and reap it; one that has not ended
    /// after [`GRACE`] is killed.
    fn end_child(&self, terminate: fn(u32)) {
        if let Some(child) = &self.lock().child {
            terminate(child.id());
        }
        let deadline = Instant::now() + GRACE;
        loop {
            {
                let mut state = self.lock();
                let Some(child) = state.child.as_mut() else {
                    return;
                };
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    state.child = None;
                    return;
                }
                if !matches!(child.try_wait(), Ok(None)) {
                    state.child = None;
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

enum Event {
    Signal(Signal),
    Ended(Result<Stop, Box<dyn Any + Send>>),
}

/// What a signal source calls with each signal it receives.
pub type Sink = Box<dyn Fn(Signal) + Send>;

/// The signals a running worker is asked to stop by.
pub struct Signals {
    events: (Sender<Event>, Receiver<Event>),
}

impl Default for Signals {
    fn default() -> Self {
        Signals {
            events: mpsc::channel(),
        }
    }
}

impl Signals {
    /// The sink that asks this worker to stop.
    pub fn sink(&self) -> Sink {
        let events = self.events.0.clone();
        Box::new(move |signal| {
            let _ = events.send(Event::Signal(signal));
        })
    }
}

/// Run `work`, the worker's cycle, on a thread of its own until it stops or a
/// signal stops it. `terminate` sends a child SIGTERM. A panic of the worker
/// is this thread's panic, so it stays a crash.
///
/// The worker's thread may still be waiting when this answers: the caller
/// writes its envelope and exits, which ends it.
pub fn supervise(
    stopper: &Arc<Stopper>,
    signals: Signals,
    terminate: fn(u32),
    bound: Duration,
    work: impl FnOnce() -> Stop + Send + 'static,
) -> Stop {
    let (events, received) = signals.events;
    std::thread::spawn(move || {
        let ended = catch_unwind(AssertUnwindSafe(work));
        let _ = events.send(Event::Ended(ended));
    });
    let mut first: Option<(Signal, Instant)> = None;
    loop {
        let event = match first {
            None => received.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((_, deadline)) => {
                received.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
        };
        match (event, first) {
            (Ok(Event::Ended(Ok(stop))), _) => return stop,
            (Ok(Event::Ended(Err(panic))), _) => resume_unwind(panic),
            (Ok(Event::Signal(signal)), None) => {
                first = Some((signal, Instant::now() + bound));
                if let Some(stop) = stopper.request(signal, terminate) {
                    return stop;
                }
            }
            (Ok(Event::Signal(_)) | Err(_), Some((signal, _))) => {
                return stopper.force(signal, terminate);
            }
            (Err(_), None) => unreachable!("the worker's thread always answers"),
        }
    }
}
