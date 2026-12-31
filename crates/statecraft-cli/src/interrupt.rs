//! A signal that asks this process to end while an attempt is held (spec 004
//! section 5, 2026-12-30).
//!
//! A provider runs in its own process group, so a signal to `run`, a terminal's
//! included, never reaches it: a `run` that simply ended would leave it going.
//! From an attempt's intent to its outcome the process therefore holds these
//! signals. The supervisor reads the first at its next poll, stops the group
//! and concludes the attempt; whatever follows it changes nothing. Outside an
//! attempt a signal does what it always did.
//!
//! The library sets no handler: the binary does, through [`note`].

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The signals held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// `SIGHUP`: the terminal went away.
    Hangup = 1,
    /// `SIGINT`: Control+C.
    Interrupt = 2,
    /// `SIGTERM`.
    Terminate = 15,
}

impl Signal {
    /// Every signal held.
    pub const ALL: [Self; 3] = [Self::Hangup, Self::Interrupt, Self::Terminate];

    /// Its name, as the attempt's outcome records it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hangup => "SIGHUP",
            Self::Interrupt => "SIGINT",
            Self::Terminate => "SIGTERM",
        }
    }
}

/// Whether an attempt is held.
static HELD: AtomicBool = AtomicBool::new(false);
/// The first signal received while one was, as its number, or 0.
static FIRST: AtomicU8 = AtomicU8::new(0);
/// How this process ends by a signal, which only the binary can do.
static END: OnceLock<fn(Signal)> = OnceLock::new();

/// Set how the process ends by a signal it had held.
pub fn end_with(end: fn(Signal)) {
    let _ = END.set(end);
}

/// Between two steps of a verb that has more to do: a signal that came too
/// late to stop its attempt ends the process here, before it starts anything
/// else.
pub fn end_if_received() {
    if let (Some(signal), Some(end)) = (received(), END.get()) {
        end(signal);
    }
}

/// An attempt is held until this is dropped.
#[derive(Debug)]
pub struct Hold(());

/// Hold the signals for one attempt.
#[must_use]
pub fn hold() -> Hold {
    HELD.store(true, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        HELD.store(false, Ordering::SeqCst);
    }
}

/// Take `signal`, which the process received. `false` when no attempt is
/// held: the caller then lets the signal have its default effect. When it is
/// taken the caller ignores every later one, for this process and what it
/// starts: a terminal sends Control+C to the helpers that conclude the attempt
/// too, and one that died would leave a false record.
pub fn note(signal: Signal) -> bool {
    if !HELD.load(Ordering::SeqCst) {
        return false;
    }
    let _ = FIRST.compare_exchange(0, signal as u8, Ordering::SeqCst, Ordering::SeqCst);
    true
}

/// The first signal received while an attempt was held. It stays: a process
/// asked to end starts nothing more.
#[must_use]
pub fn received() -> Option<Signal> {
    let first = FIRST.load(Ordering::SeqCst);
    Signal::ALL.into_iter().find(|s| *s as u8 == first)
}
