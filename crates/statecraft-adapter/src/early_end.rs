//! How a child ended that produced no event, and the end of its error stream.
//!
//! Spec 147 section 3.1. A child that ends before its first event leaves
//! nothing on its event stream to explain itself: what names the fault is its
//! exit and what it wrote to its error stream. Both are kept for that child
//! alone. For any other child the error stream is read, so that writing to it
//! never blocks, and dropped.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Read;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The most bytes of the error stream kept.
pub const ERROR_TAIL_LIMIT: usize = 4096;

/// How long the supervisor waits for the error stream to close once the
/// child's group has ended. Only a process that left the group and holds the
/// stream open uses any of it.
const CLOSES_WITHIN: Duration = Duration::from_secs(5);

/// How the child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Exit {
    /// It exited with this code.
    Code(i32),
    /// This signal ended it.
    Signal(i32),
}

impl Exit {
    /// The exit a status reports; `None` for a status that is neither.
    #[must_use]
    pub fn of(status: ExitStatus) -> Option<Self> {
        #[cfg(unix)]
        if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
            return Some(Self::Signal(signal));
        }
        status.code().map(Self::Code)
    }

    /// What a refusal and `startup show` say of it.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Code(code) => format!("the child exited {code} before its first event"),
            Self::Signal(signal) => {
                format!("signal {signal} ended the child before its first event")
            }
        }
    }
}

/// The last [`ERROR_TAIL_LIMIT`] bytes of an error stream and its whole
/// length. It has no serialization, so none of its bytes can reach a record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrorTail {
    bytes: u64,
    ring: VecDeque<u8>,
}

impl ErrorTail {
    fn push(&mut self, read: &[u8]) {
        self.bytes += read.len() as u64;
        self.ring.extend(read);
        let over = self.ring.len().saturating_sub(ERROR_TAIL_LIMIT);
        self.ring.drain(..over);
    }

    /// The whole length of the stream, in bytes.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The bytes kept, in order.
    #[must_use]
    pub fn kept(&self) -> Vec<u8> {
        self.ring.iter().copied().collect()
    }
}

/// A supervised child whose event stream reached its end with no event read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyEnd {
    /// How it ended.
    pub exit: Exit,
    /// The end of what it wrote to its error stream.
    pub stderr: ErrorTail,
}

/// The thread that reads a child's error stream for as long as it is open.
pub(crate) struct ErrorReader {
    tail: Arc<Mutex<ErrorTail>>,
    thread: JoinHandle<()>,
}

impl ErrorReader {
    pub(crate) fn start(mut stream: impl Read + Send + 'static) -> Self {
        let tail = Arc::new(Mutex::new(ErrorTail::default()));
        let shared = Arc::clone(&tail);
        let thread = std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => lock(&shared).push(&buffer[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        Self { tail, thread }
    }

    /// What was read, once the stream closed or [`CLOSES_WITHIN`] passed.
    pub(crate) fn finish(self) -> ErrorTail {
        let until = Instant::now() + CLOSES_WITHIN;
        while !self.thread.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        lock(&self.tail).clone()
    }
}

fn lock(tail: &Mutex<ErrorTail>) -> std::sync::MutexGuard<'_, ErrorTail> {
    tail.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tail_keeps_the_last_bytes_and_counts_every_one() {
        let stream: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let tail = ErrorReader::start(VecDeque::from(stream.clone())).finish();
        assert_eq!(tail.bytes(), 10_000);
        assert_eq!(tail.kept(), stream[10_000 - ERROR_TAIL_LIMIT..]);
    }

    #[test]
    fn an_exit_is_a_code_or_a_signal_and_never_both() {
        let json = |exit| serde_json::to_value(exit).unwrap();
        assert_eq!(json(Exit::Code(71)), serde_json::json!({"code": 71}));
        assert_eq!(json(Exit::Signal(9)), serde_json::json!({"signal": 9}));
    }
}
