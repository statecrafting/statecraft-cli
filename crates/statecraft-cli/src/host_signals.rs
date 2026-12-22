//! SIGINT and SIGTERM for `host run` (spec 176 section 3.1), and the SIGTERM
//! a forced stop sends its child.
//!
//! The standard library offers neither, and the library beside this binary
//! and the host crate forbid `unsafe`, so the three C functions they need
//! are declared here, in the binary, and nowhere else. The handler writes
//! one byte to a pipe; a thread reads it and tells the worker's supervisor.

use statecraft_host::stop::{Signal, Sink};
use std::ffi::{c_int, c_void};
use std::io::Read;
use std::os::fd::IntoRawFd;
use std::sync::atomic::{AtomicI32, Ordering};

// The same numbers on every unix this product builds for.
const SIGINT: c_int = 2;
const SIGTERM: c_int = 15;
/// `SIG_ERR`, which is `(void (*)(int))-1`.
const SIG_ERR: usize = usize::MAX;

/// The write end of the pipe, for the handler.
static PIPE: AtomicI32 = AtomicI32::new(-1);

unsafe extern "C" {
    fn signal(signum: c_int, handler: extern "C" fn(c_int)) -> usize;
    fn write(fd: c_int, bytes: *const c_void, count: usize) -> isize;
    fn kill(pid: i32, signum: c_int) -> c_int;
}

extern "C" fn on_signal(signum: c_int) {
    let byte = signum as u8;
    // SAFETY: `write` is async-signal-safe, `byte` outlives the call, and the
    // descriptor was given up by `listen` and is never closed.
    unsafe { write(PIPE.load(Ordering::SeqCst), (&raw const byte).cast(), 1) };
}

/// Handle SIGINT and SIGTERM from now on, calling `on` with each, on a thread
/// of its own.
pub fn listen(on: Sink) -> std::io::Result<()> {
    let (mut received, sent) = std::io::pipe()?;
    PIPE.store(sent.into_raw_fd(), Ordering::SeqCst);
    std::thread::Builder::new()
        .name("host-signals".into())
        .spawn(move || {
            let mut byte = [0u8];
            while received.read_exact(&mut byte).is_ok() {
                on(if c_int::from(byte[0]) == SIGINT {
                    Signal::Interrupt
                } else {
                    Signal::Terminate
                });
            }
        })?;
    for signum in [SIGINT, SIGTERM] {
        // SAFETY: the handler only writes to the pipe stored above.
        if unsafe { signal(signum, on_signal) } == SIG_ERR {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Send SIGTERM to the child `pid`, which the caller has not reaped.
pub fn terminate(pid: u32) {
    if let Ok(pid) = i32::try_from(pid)
        && pid > 0
    {
        // SAFETY: `kill` takes two integers and touches no memory here.
        unsafe { kill(pid, SIGTERM) };
    }
}
