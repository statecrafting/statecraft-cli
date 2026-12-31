//! Which process a process id names (spec 210 section 3.1).
//!
//! A process id is used again once its process has been reaped. What tells two
//! holders of one id apart is when the process started and which boot of the
//! system that was. Both are read as the system gives them and compared as
//! they are, never as a time of day.

use serde::{Deserialize, Serialize};
use statecraft_run::reconcile::{Doubt, ProviderStanding, group_exists, process_exists};

/// What tells a process from another that had, or gets, the same id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessIdentity {
    /// When it started, in the system's own unit.
    pub started: String,
    /// The boot of the system it started in.
    pub boot: String,
}

/// What a process id names now.
enum Holder {
    /// Nothing that runs: no process, or one that ended and is not reaped.
    Nobody,
    /// A process that started then.
    Started(String),
    /// Something, and its start cannot be read.
    Unreadable,
}

/// The identity of the running process `pid`, where the system gives it.
#[must_use]
pub fn of(pid: u32) -> Option<ProcessIdentity> {
    match holder(pid) {
        Holder::Started(started) => Some(ProcessIdentity {
            started,
            boot: native::boot()?,
        }),
        Holder::Nobody | Holder::Unreadable => None,
    }
}

/// Whether `pid` is, now, the process `recorded` was read from.
#[must_use]
pub fn is_still(pid: u32, recorded: &ProcessIdentity) -> bool {
    of(pid).as_ref() == Some(recorded)
}

/// What became of the provider a launch record names (spec 210 section 3.3).
/// `recorded` is absent in a record an older release wrote.
#[must_use]
pub fn standing(pid: u32, recorded: Option<&ProcessIdentity>) -> ProviderStanding {
    let boot = native::boot();
    if let (Some(recorded), Some(boot)) = (recorded, &boot)
        && recorded.boot != *boot
    {
        return ProviderStanding::Another;
    }
    match (holder(pid), recorded) {
        (Holder::Nobody, _) if group_exists(pid) => ProviderStanding::Unknown(Doubt::GroupRemains),
        (Holder::Nobody, _) => ProviderStanding::Ended,
        (_, None) => ProviderStanding::Unknown(Doubt::NotRecorded),
        (Holder::Started(now), Some(recorded)) if now != recorded.started => {
            ProviderStanding::Another
        }
        (Holder::Started(_), Some(_)) if boot.is_some() => ProviderStanding::Running,
        _ => ProviderStanding::Unknown(Doubt::Unreadable),
    }
}

fn holder(pid: u32) -> Holder {
    match native::started(pid) {
        Some(Some(started)) => Holder::Started(started),
        Some(None) => Holder::Nobody,
        None if process_exists(pid) => Holder::Unreadable,
        None => Holder::Nobody,
    }
}

/// Each `started` is `Some(None)` for a process that ended and is not reaped,
/// and `None` where the system says nothing.
#[cfg(target_os = "linux")]
mod native {
    pub(super) fn started(pid: u32) -> Option<Option<String>> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The name, in parentheses, can hold anything; what follows cannot.
        let mut fields = stat.rsplit_once(')')?.1.split_ascii_whitespace();
        // Field 3 is the state and field 22 the start, in clock ticks.
        let ended = matches!(fields.next()?, "Z" | "X" | "x");
        let ticks: u64 = fields.nth(18)?.parse().ok()?;
        Some((!ended).then(|| ticks.to_string()))
    }

    pub(super) fn boot() -> Option<String> {
        let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        let id = id.trim();
        (!id.is_empty()).then(|| id.to_string())
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod native {
    pub(super) fn started(pid: u32) -> Option<Option<String>> {
        let pid = i32::try_from(pid).ok().filter(|p| *p > 0)?;
        let size = i32::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
        // SAFETY: `proc_bsdinfo` is integers alone, so zeroes are a value of
        // it, and the call writes at most `size` bytes to it. The argument 1
        // has the system answer for a process that is not reaped yet too.
        let info = unsafe {
            let mut info: libc::proc_bsdinfo = std::mem::zeroed();
            let read =
                libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size);
            if read != size {
                return None;
            }
            info
        };
        Some(
            (info.pbi_status != libc::SZOMB)
                .then(|| format!("{}.{:06}", info.pbi_start_tvsec, info.pbi_start_tvusec)),
        )
    }

    pub(super) fn boot() -> Option<String> {
        let mut bytes = [0_u8; 64];
        let mut length = bytes.len();
        // SAFETY: the name ends in a zero byte, and the call writes at most
        // `length` bytes to `bytes`, which is that long, and says how many.
        let read = unsafe {
            libc::sysctlbyname(
                c"kern.bootsessionuuid".as_ptr(),
                bytes.as_mut_ptr().cast(),
                &raw mut length,
                std::ptr::null_mut(),
                0,
            )
        };
        if read != 0 {
            return None;
        }
        let id = std::ffi::CStr::from_bytes_until_nul(&bytes)
            .ok()?
            .to_str()
            .ok()?;
        (!id.is_empty()).then(|| id.to_string())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod native {
    pub(super) fn started(_: u32) -> Option<Option<String>> {
        None
    }

    pub(super) fn boot() -> Option<String> {
        None
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    fn group(script: &str) -> Child {
        Command::new("/bin/sh")
            .args(["-c", script])
            .process_group(0)
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_process_is_told_from_another_of_its_id_and_from_one_of_another_boot() {
        let mut child = group("exec /bin/sleep 300");
        let pid = child.id();
        let own = of(pid).unwrap();
        assert!(is_still(pid, &own));
        assert_eq!(of(pid).as_ref(), Some(&own), "it reads the same again");
        assert_eq!(standing(pid, Some(&own)), ProviderStanding::Running);
        assert_eq!(
            standing(pid, None),
            ProviderStanding::Unknown(Doubt::NotRecorded)
        );
        for other in [
            ProcessIdentity {
                started: "1".into(),
                ..own.clone()
            },
            ProcessIdentity {
                boot: "another".into(),
                ..own.clone()
            },
        ] {
            assert!(!is_still(pid, &other));
            assert_eq!(standing(pid, Some(&other)), ProviderStanding::Another);
        }
        child.kill().unwrap();
        // Ended and not reaped: it runs no more, and its id is still its own.
        let since = std::time::Instant::now();
        while of(pid).is_some() && since.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!is_still(pid, &own));
        child.wait().unwrap();
        assert_eq!(standing(pid, Some(&own)), ProviderStanding::Ended);
        assert_eq!(standing(pid, None), ProviderStanding::Ended);
    }

    #[test]
    fn a_group_without_its_leader_leaves_a_doubt() {
        let mut leader = group("/bin/sleep 300 & exit 0");
        let pid = leader.id();
        let own = of(pid);
        leader.wait().unwrap();
        for recorded in [own.as_ref(), None] {
            assert_eq!(
                standing(pid, recorded),
                ProviderStanding::Unknown(Doubt::GroupRemains)
            );
        }
        let _ = Command::new("/bin/kill")
            .args(["-s", "KILL", "--", &format!("-{pid}")])
            .status();
    }

    #[test]
    fn an_id_no_process_can_have_names_nobody() {
        for pid in [0, u32::MAX] {
            assert_eq!(of(pid), None);
            assert_eq!(standing(pid, None), ProviderStanding::Ended);
        }
    }
}
