//! SIGINT and SIGTERM for `host run` (spec 176 section 3.1), and the SIGTERM
//! a forced stop sends its child; and the signals an attempt holds (spec 004
//! section 5, 2026-12-30).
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
const SIGKILL: c_int = 9;
/// `SIG_ERR`, which is `(void (*)(int))-1`.
const SIG_ERR: usize = usize::MAX;
/// `SIG_DFL`.
const SIG_DFL: usize = 0;
/// `SIG_IGN`.
const SIG_IGN: usize = 1;

/// The write end of the pipe, for the handler.
static PIPE: AtomicI32 = AtomicI32::new(-1);

unsafe extern "C" {
    fn signal(signum: c_int, handler: usize) -> usize;
    fn write(fd: c_int, bytes: *const c_void, count: usize) -> isize;
    fn kill(pid: i32, signum: c_int) -> c_int;
}

extern "C" fn on_signal(signum: c_int) {
    let byte = signum as u8;
    // SAFETY: `write` is async-signal-safe, `byte` outlives the call, and the
    // descriptor was given up by `listen` and is never closed.
    unsafe { write(PIPE.load(Ordering::SeqCst), (&raw const byte).cast(), 1) };
}

/// [`on_signal`] as the address `signal` takes.
fn handler() -> usize {
    on_signal as extern "C" fn(c_int) as usize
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
        if unsafe { signal(signum, handler()) } == SIG_ERR {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Give SIGHUP, SIGINT and SIGTERM to the attempt this process holds, from
/// now on. Outside an attempt each still ends the process by itself, and one
/// that was ignored when the process started, as `nohup` does, stays ignored;
/// what it had started in a process group of its own is killed first.
pub fn end_what_was_started() -> std::io::Result<()> {
    use statecraft_cli::interrupt::{Signal as Held, end_with, note};
    end_with(|held| end_by(held as c_int));
    let (mut received, sent) = std::io::pipe()?;
    PIPE.store(sent.into_raw_fd(), Ordering::SeqCst);
    std::thread::Builder::new()
        .name("attempt-signals".into())
        .spawn(move || {
            let mut byte = [0u8];
            while received.read_exact(&mut byte).is_ok() {
                let Some(held) = Held::ALL.into_iter().find(|s| *s as u8 == byte[0]) else {
                    continue;
                };
                if !note(held) {
                    // No attempt is held, so nobody else would end what this
                    // process started in a group of its own.
                    statecraft_adapter::groups::end_all(end_group);
                    // Nothing is ignored after this: that would discard the
                    // signal just sent, where it is still pending.
                    end_by(held as c_int);
                    continue;
                }
                for later in Held::ALL {
                    // SAFETY: `SIG_IGN` is a disposition and not an address.
                    unsafe { signal(later as c_int, SIG_IGN) };
                }
            }
        })?;
    for held in Held::ALL {
        let signum = held as c_int;
        // SAFETY: the handler only writes to the pipe stored above, and
        // `SIG_IGN` is a disposition and not an address.
        let before = unsafe {
            let before = signal(signum, handler());
            if before == SIG_IGN {
                signal(signum, SIG_IGN);
            }
            before
        };
        if before == SIG_ERR {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Kill the process group `group`, which this process started.
fn end_group(group: u32) {
    if let Ok(group) = i32::try_from(group)
        && group > 1
    {
        // SAFETY: `kill` takes two integers and touches no memory here.
        unsafe { kill(-group, SIGKILL) };
    }
}

/// End this process by `signum`, as if it had never been handled.
fn end_by(signum: c_int) {
    if let Ok(pid) = i32::try_from(std::process::id()) {
        // SAFETY: both take integers and touch no memory here.
        unsafe {
            signal(signum, SIG_DFL);
            kill(pid, signum);
        }
    }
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
