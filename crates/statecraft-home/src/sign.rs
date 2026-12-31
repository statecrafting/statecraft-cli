//! The supervisor's sign, which the admission gate asks for before it admits a
//! call (spec 210 section 3.2).
//!
//! One file in the attempt's exchange directory, which the child can read and
//! not write: a count and the time, `<count> <unix seconds>`. It is replaced
//! every second on a thread of its own, so whatever else the supervisor waits
//! for does not hold it back, and a supervisor that is stopped or gone does.

use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// The sign's name in the exchange directory. The gate's script names it too.
pub const SIGN: &str = "supervisor.sign";

/// How often it is replaced: within the two seconds the gate relies on.
const EVERY: Duration = Duration::from_secs(1);

/// How old a sign may be, and how long the gate watches one that is older for
/// a change, in seconds. The gate's script states it as `sign_wait`.
pub const SIGN_WAIT_SECONDS: u32 = 10;

/// A sign that is kept until this is dropped, and then removed.
#[derive(Debug)]
pub struct Sign {
    stop: Option<Sender<()>>,
    keeper: Option<JoinHandle<()>>,
}

impl Sign {
    /// Write the first sign to `exchange` and keep it.
    ///
    /// # Errors
    ///
    /// The first could not be written. One that fails later is tried again:
    /// until it succeeds the gate sees no supervisor and refuses.
    pub fn keep(exchange: &Path) -> std::io::Result<Self> {
        write(exchange, 1)?;
        let dir = exchange.to_path_buf();
        let (stop, stopped) = channel::<()>();
        let keeper = std::thread::Builder::new()
            .name("supervisor-sign".into())
            .spawn(move || {
                let mut count = 1_u64;
                while stopped.recv_timeout(EVERY) == Err(RecvTimeoutError::Timeout) {
                    count += 1;
                    let _ = write(&dir, count);
                }
                let _ = std::fs::remove_file(dir.join(SIGN));
            })?;
        Ok(Self {
            stop: Some(stop),
            keeper: Some(keeper),
        })
    }
}

impl Drop for Sign {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(keeper) = self.keeper.take() {
            let _ = keeper.join();
        }
    }
}

/// Replace the sign whole, so the gate never reads a part of one.
fn write(exchange: &Path, count: u64) -> std::io::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let next = exchange.join(".supervisor.sign.next");
    std::fs::write(&next, format!("{count} {now}\n"))?;
    std::fs::rename(&next, exchange.join(SIGN))
}
