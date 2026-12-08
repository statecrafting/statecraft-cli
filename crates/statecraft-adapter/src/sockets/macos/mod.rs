//! macOS: `libproc`, through the declarations in [`ffi`].
//!
//! Copied from `listeners` 0.6.1 `src/platform/macos/` and narrowed (see
//! `PROVENANCE.md`): the members come from `PROC_PGRP_ONLY`, a failure to
//! read a member is recorded rather than read as "no sockets", and a name
//! that is not UTF-8 is decoded lossily rather than dropping the socket.

mod ffi;

use super::{Holder, Holders, Platform, Read, Socket, loopback_or_wildcard};
use ffi::{
    CProcFdInfo, CSocketFdInfo, FD_TYPE_SOCKET, PROC_ALL_PIDS, PROC_PGRP_ONLY,
    PROC_PID_FD_SOCKET_INFO, PROC_PID_LIST_FDS, PROC_PID_PATH_INFO_MAXSIZE,
};
use std::ffi::{c_int, c_void};
use std::mem::{self, MaybeUninit};

/// The live platform.
pub(super) struct Darwin;

impl Platform for Darwin {
    fn members(&self, group: u32) -> Result<Vec<u32>, String> {
        list_pids(PROC_PGRP_ONLY, group)
    }

    fn read(&self, pid: u32) -> Result<Read, String> {
        Ok(match socket_fds(pid) {
            Ok(fds) => Read::Sockets(fds.iter().filter_map(|fd| socket(pid, *fd)).collect()),
            Err(e) if e.raw_os_error() == Some(libc::ESRCH) => Read::Exited,
            Err(e) => Read::Unread(format!("its descriptors: {e}")),
        })
    }

    fn name(&self, pid: u32) -> String {
        name(pid).unwrap_or_else(|| "unknown".to_string())
    }
}

/// Spec 096 section 3.4 on macOS: every process this user can read, each
/// socket descriptor a TCP socket on `port` at a loopback or wildcard
/// address. A process that cannot be read is skipped, and the answer says
/// not-visible when nothing readable holds the port.
pub(super) fn holders(port: u16) -> Holders {
    let pids = match list_pids(PROC_ALL_PIDS, 0) {
        Ok(pids) => pids,
        Err(why) => return Holders::Unavailable(format!("the process listing: {why}")),
    };
    let found: Vec<Holder> = pids
        .into_iter()
        .filter(|pid| {
            socket_fds(*pid).is_ok_and(|fds| {
                fds.iter().filter_map(|fd| socket(*pid, *fd)).any(|s| {
                    s.protocol == super::Protocol::Tcp
                        && s.local.port() == port
                        && loopback_or_wildcard(&s.local)
                })
            })
        })
        .map(|pid| Holder {
            pid,
            process_name: name(pid).unwrap_or_else(|| "unknown".to_string()),
        })
        .collect();
    if found.is_empty() {
        Holders::NotVisible
    } else {
        Holders::Found(found)
    }
}

/// Upstream's `ProcPid::get_all`, for one listing type: every process, or
/// the members of one process group. An empty group is an empty list.
fn list_pids(kind: u32, info: u32) -> Result<Vec<u32>, String> {
    // SAFETY: a null buffer asks only for the size.
    let bytes = unsafe { ffi::proc_listpids(kind, info, std::ptr::null_mut(), 0) };
    if bytes < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if bytes == 0 {
        return Ok(Vec::new());
    }
    // Room for processes that appear between the two calls.
    let count = usize::try_from(bytes).unwrap_or(0) / mem::size_of::<c_int>() + 64;
    let mut pids: Vec<c_int> = vec![0; count];
    let size = c_int::try_from(pids.len() * mem::size_of::<c_int>()).map_err(|e| e.to_string())?;
    // SAFETY: the buffer is `size` bytes of `c_int`.
    let filled =
        unsafe { ffi::proc_listpids(kind, info, pids.as_mut_ptr().cast::<c_void>(), size) };
    if filled < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let filled = usize::try_from(filled).unwrap_or(0) / mem::size_of::<c_int>();
    let mut pids: Vec<u32> = pids
        .into_iter()
        .take(filled)
        .filter_map(|p| u32::try_from(p).ok())
        .filter(|p| *p > 0)
        .collect();
    pids.sort_unstable();
    pids.dedup();
    Ok(pids)
}

/// Upstream's `SocketFd::get_all_of_pid`, with the platform's error kept.
fn socket_fds(pid: u32) -> std::io::Result<Vec<c_int>> {
    let pid = c_int::try_from(pid).map_err(std::io::Error::other)?;
    clear_errno();
    // SAFETY: a null buffer asks only for the size.
    let buffer_size =
        unsafe { ffi::proc_pidinfo(pid, PROC_PID_LIST_FDS, 0, std::ptr::null_mut(), 0) };
    if buffer_size <= 0 {
        let error = std::io::Error::last_os_error();
        // No error and no size: a process with no descriptor at all.
        return if error.raw_os_error() == Some(0) {
            Ok(Vec::new())
        } else {
            Err(error)
        };
    }
    let number_of_fds = usize::try_from(buffer_size).unwrap_or(0) / mem::size_of::<CProcFdInfo>();
    let mut fds: Vec<CProcFdInfo> = Vec::new();
    fds.resize_with(number_of_fds, CProcFdInfo::default);
    // SAFETY: the buffer holds `buffer_size` bytes of `CProcFdInfo`.
    let return_code = unsafe {
        ffi::proc_pidinfo(
            pid,
            PROC_PID_LIST_FDS,
            0,
            fds.as_mut_ptr().cast::<c_void>(),
            buffer_size,
        )
    };
    if return_code <= 0 {
        return Err(std::io::Error::last_os_error());
    }
    let filled = usize::try_from(return_code).unwrap_or(0) / mem::size_of::<CProcFdInfo>();
    Ok(fds
        .iter()
        .take(filled)
        .filter(|fd| fd.fd_type() == FD_TYPE_SOCKET)
        .map(CProcFdInfo::fd)
        .collect())
}

/// Upstream's `ProtoListener::from_pid_fd`. A descriptor closed since the
/// listing, or a socket that is not TCP or UDP over IP, is `None`.
fn socket(pid: u32, fd: c_int) -> Option<Socket> {
    let pid = c_int::try_from(pid).ok()?;
    let size = mem::size_of::<CSocketFdInfo>();
    let mut sinfo: MaybeUninit<CSocketFdInfo> = MaybeUninit::uninit();
    // SAFETY: the buffer is `size` bytes for one `CSocketFdInfo`.
    let return_code = unsafe {
        ffi::proc_pidfdinfo(
            pid,
            fd,
            PROC_PID_FD_SOCKET_INFO,
            sinfo.as_mut_ptr().cast::<c_void>(),
            c_int::try_from(size).ok()?,
        )
    };
    // Upstream checks only for a negative answer; a short one leaves the
    // structure partly unwritten, so it is refused too.
    if usize::try_from(return_code).ok()? < size {
        return None;
    }
    // SAFETY: the kernel wrote the whole structure, checked just above.
    let info = unsafe { sinfo.assume_init() };
    info.to_socket()
}

/// Upstream's `ProcName::from_pid`, decoded lossily.
fn name(pid: u32) -> Option<String> {
    let pid = c_int::try_from(pid).ok()?;
    let mut buf: Vec<u8> = vec![0; PROC_PID_PATH_INFO_MAXSIZE];
    let size = u32::try_from(buf.len()).ok()?;
    // SAFETY: the buffer is `size` bytes.
    let ret = unsafe { ffi::proc_name(pid, buf.as_mut_ptr().cast::<c_void>(), size) };
    if ret <= 0 {
        return None;
    }
    buf.truncate(usize::try_from(ret).ok()?);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn clear_errno() {
    // SAFETY: `__error` returns this thread's errno location.
    unsafe { *libc::__error() = 0 };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The structure the kernel fills is the size `PROC_PIDFDSOCKETINFO`
    /// expects (`struct socket_fdinfo`, 792 bytes on arm64 and x86_64).
    #[test]
    fn census_r5_the_copied_structure_has_the_kernels_size() {
        assert_eq!(mem::size_of::<CSocketFdInfo>(), 792);
        assert_eq!(mem::size_of::<CProcFdInfo>(), 8);
    }

    /// This process is in its own listing, and a group that does not exist
    /// has no members.
    #[test]
    fn census_r1_the_member_listing_reads_a_process_group() {
        let me = std::process::id();
        // SAFETY: getpgrp has no preconditions.
        let group = u32::try_from(unsafe { libc::getpgrp() }).unwrap();
        assert!(Darwin.members(group).unwrap().contains(&me));
        assert_eq!(Darwin.members(0x3fff_fff0).unwrap(), Vec::<u32>::new());
    }

    /// A socket this process holds is read with its address and state, and
    /// a pid that does not exist reads as exited.
    #[test]
    fn census_r2_a_held_listener_is_read_from_this_process() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let local = listener.local_addr().unwrap();
        let Read::Sockets(sockets) = Darwin.read(std::process::id()).unwrap() else {
            panic!("this process could not be read");
        };
        assert!(
            sockets
                .iter()
                .any(|s| s.local == local && s.state == "listen"),
            "{sockets:?}"
        );
        assert!(matches!(Darwin.read(0x3fff_fff0).unwrap(), Read::Exited));
    }
}
