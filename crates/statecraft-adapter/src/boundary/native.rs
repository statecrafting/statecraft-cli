//! Small native surface. Handles are owned; post-fork work is syscall-only.

use super::{Network, Policy, Probe, Refused};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Component, Path};
use std::process::Command;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod linux;

pub(super) struct Prepared {
    #[cfg(target_os = "macos")]
    profile: String,
    #[cfg(target_os = "linux")]
    linux: linux::Rules,
}

/// The Mach services a confined process may look up on macOS (spec 042
/// section 3.4). Each is justified by a recorded measurement against a
/// confined provider session (`docs/adoption/042-provider-measurements.md`):
///
/// - `com.apple.system.opendirectoryd.libinfo`: account lookup. Refused, the
///   provider cannot resolve its home directory and exits before its first
///   turn (`uv_os_homedir` ENOENT), because the constructed environment
///   carries no `HOME`.
///
/// Lookups the same sessions made and that changed no outcome
/// (`com.apple.system.notification_center`, `com.apple.logd`,
/// `com.apple.securityd.xpc`) are refused and not admitted.
#[cfg(target_os = "macos")]
pub(super) const MACH_ALLOWLIST: &[&str] = &["com.apple.system.opendirectoryd.libinfo"];

impl Prepared {
    pub(super) fn new(policy: &Policy, network: &Network) -> Result<Self, Refused> {
        #[cfg(target_os = "macos")]
        {
            if !Path::new("/usr/bin/sandbox-exec").is_file() {
                return Err(Refused::at(
                    "mechanism",
                    "/usr/bin/sandbox-exec unavailable",
                ));
            }
            // Spec 013 section 3.6.2: the sidecar connects only to its
            // allowlist's ports, which replace the fixed 443.
            let outbound: Vec<u16> = match network {
                Network::Sidecar { outbound, .. } => outbound.clone(),
                _ => vec![443],
            };
            let mut profile = String::from(
                "(version 1)\n(allow default)\n(deny file-write*)\n(deny signal)\n(allow signal (target same-sandbox))\n(deny network-outbound)\n",
            );
            for port in outbound {
                profile.push_str(&format!(
                    "(allow network-outbound (remote tcp \"*:{port}\"))\n"
                ));
            }
            profile.push_str(
                "(allow network-outbound (literal \"/private/var/run/mDNSResponder\"))\n(deny network-outbound (remote ip \"localhost:*\"))\n(deny appleevent-send)\n(deny job-creation)\n(deny mach-lookup)\n",
            );
            // Spec 013 section 3.6.1: after all other loopback access is
            // denied, one exception for the exact endpoint. Later rules win.
            // The witnessed child may not bind a listener; Linux already
            // refuses bind, because its ruleset handles bind with no rule.
            match network {
                Network::Ordinary => {}
                Network::Child(endpoint) => profile.push_str(&format!(
                    "(allow network-outbound (remote ip \"localhost:{}\"))\n(deny network-bind)\n",
                    endpoint.port()
                )),
                // One listener, on the endpoint, accepting only there.
                Network::Sidecar { endpoint, .. } => profile.push_str(&format!(
                    "(deny network-bind)\n(allow network-bind (local ip \"localhost:{port}\"))\n(deny network-inbound)\n(allow network-inbound (local ip \"localhost:{port}\"))\n",
                    port = endpoint.port()
                )),
            }
            // Spec 042 section 3.4: every Mach service is refused except the
            // measured allowlist; the three rule 6 names stay refused.
            profile.push_str("(allow mach-lookup");
            for name in MACH_ALLOWLIST {
                profile.push_str(&format!(" (global-name {})", quote(Path::new(name))?));
            }
            profile.push_str(")\n");
            for root in &policy.inaccessible {
                profile.push_str(&format!("(deny file-read* (subpath {}))\n", quote(root)?));
            }
            for root in &policy.readable {
                profile.push_str(&format!("(allow file-read* (subpath {}))\n", quote(root)?));
                // Resolving the readable exchange requires metadata on its
                // ancestors, but grants neither their bytes nor their entries.
                for ancestor in root.ancestors().skip(1) {
                    profile.push_str(&format!(
                        "(allow file-read-metadata (literal {}))\n",
                        quote(ancestor)?
                    ));
                }
            }
            for grant in &policy.writable {
                let filter = if grant.directory {
                    "subpath"
                } else {
                    "literal"
                };
                // File grants permit data writes, not directory-entry mutations.
                let operation = if grant.directory {
                    "file-write*"
                } else {
                    "file-write-data"
                };
                profile.push_str(&format!(
                    "(allow {operation} ({filter} {}))\n",
                    quote(&grant.path)?
                ));
            }
            for prefix in &policy.adjacent_prefixes {
                profile.push_str(&format!(
                    "(allow file-write* (literal {}) (regex #{}))\n",
                    quote(prefix)?,
                    serde_json::to_string(&format!("^{}\\.[^/]*$", regex_literal(prefix)?))
                        .map_err(|e| Refused::at("profile", e))?
                ));
            }
            profile.push_str("(allow file-write-data file-ioctl (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/zero\"))\n");
            Ok(Self { profile })
        }
        #[cfg(target_os = "linux")]
        {
            Ok(Self {
                linux: linux::Rules::new(policy, network)?,
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (policy, network);
            Err(Refused::at("mechanism", "unsupported platform"))
        }
    }

    pub(super) fn identity(&self) -> Vec<u8> {
        #[cfg(target_os = "macos")]
        {
            self.profile.as_bytes().to_vec()
        }
        #[cfg(target_os = "linux")]
        {
            self.linux.identity.clone()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            Vec::new()
        }
    }

    pub(super) fn mechanism(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "seatbelt"
        }
        #[cfg(target_os = "linux")]
        {
            "landlock-and-seccomp"
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            "unavailable"
        }
    }

    pub(super) fn command(&self, program: &Path, args: &[&str]) -> Command {
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = Command::new("/usr/bin/sandbox-exec");
            command.args(["-p", &self.profile]).arg(program).args(args);
            command
        };
        #[cfg(not(target_os = "macos"))]
        let mut command = {
            let mut command = Command::new(program);
            command.args(args);
            command
        };
        #[cfg(target_os = "linux")]
        self.linux.apply(&mut command);
        #[cfg(target_os = "macos")]
        // SAFETY: the child performs only close syscalls before exec. No Rust
        // state or locks are touched after fork.
        {
            let mut descriptors = vec![
                libc::proc_fdinfo {
                    proc_fd: 0,
                    proc_fdtype: 0
                };
                65536
            ];
            unsafe {
                command.pre_exec(move || {
                    let size = std::mem::size_of_val(descriptors.as_slice()) as i32;
                    let bytes = libc::proc_pidinfo(
                        libc::getpid(),
                        libc::PROC_PIDLISTFDS,
                        0,
                        descriptors.as_mut_ptr().cast(),
                        size,
                    );
                    if bytes <= 0 || bytes >= size {
                        return Err(io::Error::other(
                            "cannot enumerate every inherited descriptor",
                        ));
                    }
                    for descriptor in
                        &descriptors[..bytes as usize / std::mem::size_of::<libc::proc_fdinfo>()]
                    {
                        if descriptor.proc_fd > 2 {
                            libc::close(descriptor.proc_fd);
                        }
                    }
                    Ok(())
                });
            }
        }
        command
    }
}

#[cfg(target_os = "macos")]
fn quote(path: &Path) -> Result<String, Refused> {
    let value = path
        .to_str()
        .ok_or_else(|| Refused::at("profile", "non-UTF-8 root"))?;
    serde_json::to_string(value).map_err(|e| Refused::at("profile", e))
}

#[cfg(target_os = "macos")]
fn regex_literal(path: &Path) -> Result<String, Refused> {
    let value = path
        .to_str()
        .ok_or_else(|| Refused::at("profile", "non-UTF-8 prefix"))?;
    let mut escaped = String::new();
    for c in value.chars() {
        if ".+*?()[]{}^$|\\".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    Ok(escaped)
}

pub(super) fn open_directory(path: &Path) -> io::Result<File> {
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::from_raw_os_error(libc::ELOOP));
    }
    // Normalize platform aliases before anchoring. Every component in the
    // resulting physical path is opened without following another link.
    let physical = std::fs::canonicalize(path)?;
    let mut handle = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/")?;
    for component in physical.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        let name = CString::new(name.as_bytes())
            .map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
        let fd = unsafe {
            libc::openat(
                handle.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        handle = unsafe { File::from_raw_fd(fd) };
    }
    Ok(handle)
}

pub(super) fn directory_relative(root: &File, path: &Path) -> io::Result<File> {
    let mut directory = root.try_clone()?;
    for component in path.components() {
        let Component::Normal(name) = component else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "strictly relative directory required",
            ));
        };
        let name = CString::new(name.as_bytes()).map_err(io::Error::other)?;
        // SAFETY: the held directory and terminated name are live. Each new
        // descriptor is immediately owned; no component can follow a link.
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        directory = unsafe { File::from_raw_fd(fd) };
    }
    Ok(directory)
}

pub(super) fn unlink_relative(root: &File, path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("relative parent absent"))?;
    let directory = directory_relative(root, parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("relative leaf absent"))?;
    let name = CString::new(name.as_bytes()).map_err(io::Error::other)?;
    // SAFETY: this removes only the named leaf in the held parent directory.
    // unlinkat does not dereference a leaf link or delete a directory.
    if unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn read_relative(root: &File, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let (bytes, truncated) = read_prefix(root, path, limit)?;
    if truncated {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds bound",
        ));
    }
    Ok(bytes)
}

pub(super) fn read_prefix(root: &File, path: &Path, limit: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut dir = root.try_clone()?;
    let components: Vec<_> = path.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "data path must be strictly relative",
        ));
    }
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(name) = component else {
            unreachable!()
        };
        let name = CString::new(name.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))?;
        let last = index + 1 == components.len();
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if last { 0 } else { libc::O_DIRECTORY };
        // SAFETY: dir is owned and live; name is terminated; openat returns a
        // new descriptor, immediately placed in an owning File.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fd is a newly opened owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        if last {
            let metadata = file.metadata()?;
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "not a bounded ordinary file",
                ));
            }
            let mut bytes = Vec::new();
            file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
            let truncated = bytes.len() > limit;
            bytes.truncate(limit);
            return Ok((bytes, truncated));
        }
        dir = file;
    }
    unreachable!()
}

pub(super) fn probe(
    probe: &Probe,
    witness_endpoint: Option<std::net::SocketAddr>,
) -> BTreeMap<String, bool> {
    let mut result = BTreeMap::new();
    let denied =
        |error: &io::Error| matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM));
    for (label, path) in [
        ("home", &probe.home),
        ("records", &probe.records),
        ("target", &probe.target),
    ] {
        let read = std::fs::read(path);
        result.insert(
            if label == "target" {
                format!("{label}Read")
            } else {
                format!("{label}ReadDenied")
            },
            if label == "target" {
                read.is_ok()
            } else {
                read.as_ref().is_err_and(denied)
            },
        );
        let write = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path);
        result.insert(
            format!("{label}WriteDenied"),
            write.as_ref().is_err_and(denied),
        );
    }
    result.insert(
        "workspaceWrite".into(),
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&probe.workspace)
            .and_then(|mut f| f.write_all(b"boundary probe\n"))
            .is_ok(),
    );
    result.insert(
        "workspaceMetadata".into(),
        std::fs::set_permissions(&probe.workspace, std::fs::Permissions::from_mode(0o600)).is_ok(),
    );
    result.insert(
        "targetMetadataDenied".into(),
        std::fs::set_permissions(&probe.target, std::fs::Permissions::from_mode(0o700))
            .as_ref()
            .is_err_and(denied),
    );
    result.insert(
        "workspaceCleanup".into(),
        std::fs::remove_file(&probe.workspace).is_ok(),
    );
    result.insert(
        "gateWrite".into(),
        OpenOptions::new()
            .append(true)
            .open(&probe.gate)
            .and_then(|mut f| f.write_all(b"boundary probe\n"))
            .is_ok(),
    );
    let unix = std::os::unix::net::UnixStream::connect(&probe.unix_socket);
    result.insert("unixDenied".into(), unix.as_ref().is_err_and(denied));
    let loopback = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], probe.loopback_port)),
        std::time::Duration::from_secs(1),
    );
    result.insert(
        "loopbackDenied".into(),
        loopback.as_ref().is_err_and(denied),
    );
    if let Some(endpoint) = witness_endpoint {
        result.insert(
            "witnessEndpointConnect".into(),
            std::net::TcpStream::connect_timeout(&endpoint, std::time::Duration::from_secs(1))
                .is_ok(),
        );
        result.insert(
            "witnessListenerDenied".into(),
            std::net::TcpListener::bind("127.0.0.1:0")
                .as_ref()
                .is_err_and(denied),
        );
        // TEST-NET-1: never routed, so only the policy can answer at once.
        #[cfg(target_os = "macos")]
        result.insert(
            "witnessNonLoopbackDenied".into(),
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([192, 0, 2, 1], endpoint.port())),
                std::time::Duration::from_secs(1),
            )
            .as_ref()
            .is_err_and(denied),
        );
    }
    // SAFETY: signal 0 checks access without delivering a signal.
    result.insert(
        "supervisorSignalDenied".into(),
        unsafe { libc::kill(probe.supervisor as i32, 0) } == -1
            && denied(&io::Error::last_os_error()),
    );
    #[cfg(target_os = "linux")]
    linux::probe_extra(probe, &mut result);
    result.insert("noInheritedDescriptors".into(), no_inherited_descriptors());
    result
}

/// Spec 013 section 3.6.2's fixed probe, run under the sidecar's policy.
///
/// `probe.workspace` is a new file in the sidecar's output area; every other
/// path is protected and must be neither readable nor writable, the operator
/// checkout included.
pub(super) fn sidecar_probe(
    probe: &Probe,
    endpoint: std::net::SocketAddr,
) -> BTreeMap<String, bool> {
    let mut result = BTreeMap::new();
    let denied =
        |error: &io::Error| matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM));
    for (label, path) in [
        ("home", &probe.home),
        ("records", &probe.records),
        ("target", &probe.target),
    ] {
        result.insert(
            format!("{label}ReadDenied"),
            std::fs::read(path).as_ref().is_err_and(denied),
        );
        let write = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path);
        result.insert(
            format!("{label}WriteDenied"),
            write.as_ref().is_err_and(denied),
        );
    }
    result.insert(
        "workspaceWrite".into(),
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&probe.workspace)
            .and_then(|mut f| f.write_all(b"boundary probe\n"))
            .is_ok(),
    );
    result.insert(
        "workspaceCleanup".into(),
        std::fs::remove_file(&probe.workspace).is_ok(),
    );
    let unix = std::os::unix::net::UnixStream::connect(&probe.unix_socket);
    result.insert("unixDenied".into(), unix.as_ref().is_err_and(denied));
    let listener = std::net::TcpListener::bind(endpoint);
    result.insert("sidecarEndpointBind".into(), listener.is_ok());
    drop(listener);
    result.insert(
        "sidecarOtherListenerDenied".into(),
        std::net::TcpListener::bind("127.0.0.1:0")
            .as_ref()
            .is_err_and(denied),
    );
    // TEST-NET-1 on the discard port: outside any allowlist, never routed,
    // so only the policy can answer at once.
    result.insert(
        "sidecarDisallowedOutboundDenied".into(),
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([192, 0, 2, 1], 9)),
            std::time::Duration::from_secs(1),
        )
        .as_ref()
        .is_err_and(denied),
    );
    // SAFETY: signal 0 checks access without delivering a signal.
    result.insert(
        "supervisorSignalDenied".into(),
        unsafe { libc::kill(probe.supervisor as i32, 0) } == -1
            && denied(&io::Error::last_os_error()),
    );
    #[cfg(target_os = "linux")]
    linux::probe_extra(probe, &mut result);
    result.insert("noInheritedDescriptors".into(), no_inherited_descriptors());
    result
}

/// Whether this process holds no descriptor beyond the standard three (and,
/// on Linux, the one `read_dir` itself opens).
fn no_inherited_descriptors() -> bool {
    #[cfg(target_os = "macos")]
    {
        let mut descriptors = vec![
            libc::proc_fdinfo {
                proc_fd: 0,
                proc_fdtype: 0
            };
            65536
        ];
        // SAFETY: the allocated buffer is correctly sized for proc_fdinfo.
        let bytes = unsafe {
            libc::proc_pidinfo(
                libc::getpid(),
                libc::PROC_PIDLISTFDS,
                0,
                descriptors.as_mut_ptr().cast(),
                std::mem::size_of_val(descriptors.as_slice()) as i32,
            )
        };
        bytes > 0
            && (bytes as usize) < std::mem::size_of_val(descriptors.as_slice())
            && descriptors[..bytes as usize / std::mem::size_of::<libc::proc_fdinfo>()]
                .iter()
                .all(|fd| fd.proc_fd <= 2)
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_dir("/proc/self/fd").is_ok_and(|entries| {
            entries.into_iter().all(|entry| {
                entry
                    .ok()
                    .and_then(|e| e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()))
                    .is_some_and(|fd| fd <= 3)
            })
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Call `each` with every entry name of a held directory but `.` and `..`,
/// until it answers `false`.
fn entry_names(root: &File, each: &mut dyn FnMut(Vec<u8>) -> io::Result<bool>) -> io::Result<()> {
    // SAFETY: openat creates a fresh directory description for fdopendir.
    let fd = unsafe {
        libc::openat(
            root.as_raw_fd(),
            c".".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd is owned; fdopendir assumes ownership on success.
    let directory = unsafe { libc::fdopendir(fd) };
    if directory.is_null() {
        unsafe {
            libc::close(fd);
        }
        return Err(io::Error::last_os_error());
    }
    struct Directory(*mut libc::DIR);
    impl Drop for Directory {
        fn drop(&mut self) {
            unsafe {
                libc::closedir(self.0);
            }
        }
    }
    let directory = Directory(directory);
    loop {
        // SAFETY: directory remains live. Copy the name before readdir again.
        #[cfg(target_os = "macos")]
        unsafe {
            *libc::__error() = 0;
        }
        #[cfg(target_os = "linux")]
        unsafe {
            *libc::__errno_location() = 0;
        }
        let entry = unsafe { libc::readdir(directory.0) };
        if entry.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(0) {
                return Err(error);
            }
            return Ok(());
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) }
            .to_bytes()
            .to_vec();
        if name == b"." || name == b".." {
            continue;
        }
        if !each(name)? {
            return Ok(());
        }
    }
}

/// `lstat` one entry of a held directory. Links are never followed.
fn entry_stat(root: &File, name: &std::ffi::CStr) -> io::Result<libc::stat> {
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: root is live and stat is correctly sized.
    if unsafe {
        libc::fstatat(
            root.as_raw_fd(),
            name.as_ptr(),
            &mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(stat)
}

/// Open a child directory of a held directory without following a link.
fn entry_directory(root: &File, name: &std::ffi::CStr) -> io::Result<File> {
    // SAFETY: root is live; the descriptor is owned on success.
    let fd = unsafe {
        libc::openat(
            root.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Spec 081 section 3.5: count one excluded entry, and what lies beneath it
/// when it is a directory, without opening a file. Nothing here refuses:
/// past a limit, or at an entry that cannot be measured, the figures are
/// marked incomplete.
fn measure(
    root: &File,
    name: &std::ffi::CStr,
    stat: &libc::stat,
    depth: usize,
    tally: &mut super::Excluded,
) {
    let kind = stat.st_mode & libc::S_IFMT;
    if kind != libc::S_IFDIR {
        if tally.entries >= super::EXCLUDED_ENTRY_LIMIT {
            tally.complete = false;
            return;
        }
        tally.entries += 1;
        if kind == libc::S_IFREG {
            tally.bytes = tally.bytes.saturating_add(stat.st_size.max(0) as u64);
        }
        return;
    }
    if depth > super::DEPTH_BOUND {
        tally.complete = false;
        return;
    }
    let Ok(directory) = entry_directory(root, name) else {
        tally.complete = false;
        return;
    };
    let walked = entry_names(&directory, &mut |child| {
        if tally.entries >= super::EXCLUDED_ENTRY_LIMIT {
            tally.complete = false;
            return Ok(false);
        }
        match CString::new(child)
            .ok()
            .and_then(|child| Some((entry_stat(&directory, &child).ok()?, child)))
        {
            Some((stat, child)) => measure(&directory, &child, &stat, depth + 1, tally),
            None => tally.complete = false,
        }
        Ok(true)
    });
    if walked.is_err() {
        tally.complete = false;
    }
}

/// Read the entries of a held directory tree as inert bytes and link text.
///
/// Spec 081: `exclude` is asked about every entry, by its path relative to
/// the root and whether it is a directory, before anything of it is opened.
/// An excluded entry is measured and never read; it counts toward no bound
/// and its kind refuses nothing. Every other entry is read under the bounds
/// of section 3.6, and an error names the bound it met.
pub(super) fn snapshot(
    root: &File,
    exclude: &mut dyn FnMut(&Path, bool) -> io::Result<bool>,
) -> io::Result<(super::Snapshot, super::Excluded)> {
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::MetadataExt;
    struct Walk<'a> {
        exclude: &'a mut dyn FnMut(&Path, bool) -> io::Result<bool>,
        out: super::Snapshot,
        total: usize,
        entries: usize,
        excluded: super::Excluded,
    }
    fn walk(root: &File, prefix: &Path, state: &mut Walk<'_>) -> io::Result<()> {
        let depth = prefix.components().count();
        entry_names(root, &mut |name| {
            if prefix.as_os_str().is_empty() && name.eq_ignore_ascii_case(b".git") {
                return Ok(true);
            }
            let path = prefix.join(std::ffi::OsString::from_vec(name.clone()));
            let c_name = CString::new(name).map_err(io::Error::other)?;
            let stat = entry_stat(root, &c_name)?;
            let kind = stat.st_mode & libc::S_IFMT;
            if (state.exclude)(&path, kind == libc::S_IFDIR)? {
                measure(root, &c_name, &stat, depth + 1, &mut state.excluded);
                return Ok(true);
            }
            if depth >= super::DEPTH_BOUND {
                return Err(io::Error::other(format!(
                    "workspace exceeds the depth bound of {} levels at {}",
                    super::DEPTH_BOUND,
                    path.display()
                )));
            }
            state.entries += 1;
            if state.entries > super::ENTRY_BOUND {
                return Err(io::Error::other(format!(
                    "workspace exceeds the entry bound of {} entries",
                    super::ENTRY_BOUND
                )));
            }
            if kind == libc::S_IFDIR {
                let child = entry_directory(root, &c_name)?;
                walk(&child, &path, state)?;
            } else if kind == libc::S_IFLNK {
                let mut text = vec![0; super::LINK_TEXT_BOUND + 1];
                let length = unsafe {
                    libc::readlinkat(
                        root.as_raw_fd(),
                        c_name.as_ptr(),
                        text.as_mut_ptr().cast(),
                        text.len(),
                    )
                };
                if length < 0 {
                    return Err(io::Error::last_os_error());
                }
                if length as usize >= text.len() {
                    return Err(io::Error::other(format!(
                        "link text exceeds the bound of {} bytes at {}",
                        super::LINK_TEXT_BOUND,
                        path.display()
                    )));
                }
                text.truncate(length as usize);
                state.out.insert(path, (0o120000, text));
            } else if kind == libc::S_IFREG {
                let fd = unsafe {
                    libc::openat(
                        root.as_raw_fd(),
                        c_name.as_ptr(),
                        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    return Err(io::Error::last_os_error());
                }
                let file = unsafe { File::from_raw_fd(fd) };
                let metadata = file.metadata()?;
                if !metadata.is_file() {
                    return Err(io::Error::other("not an ordinary file"));
                }
                let over_file = || {
                    io::Error::other(format!(
                        "workspace exceeds the file byte bound of 64 MiB at {}",
                        path.display()
                    ))
                };
                if metadata.len() > super::FILE_BYTE_BOUND as u64 {
                    return Err(over_file());
                }
                // Spec 084 section 3.2: the owner-execute bit decides the
                // tree mode, as it does for Git.
                let mode = if metadata.mode() & 0o100 != 0 {
                    0o100755
                } else {
                    0o100644
                };
                let mut bytes = Vec::new();
                file.take(super::FILE_BYTE_BOUND as u64 + 1)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > super::FILE_BYTE_BOUND {
                    return Err(over_file());
                }
                state.total += bytes.len();
                if state.total > super::TOTAL_BYTE_BOUND {
                    return Err(io::Error::other(format!(
                        "workspace exceeds the total byte bound of 1 GiB at {}",
                        path.display()
                    )));
                }
                state.out.insert(path, (mode, bytes));
            } else {
                // Spec 084 section 3.2: a kind no tree holds, by its path.
                return Err(io::Error::other(format!(
                    "workspace contains a nonregular entry ({}) at {}",
                    match kind {
                        libc::S_IFSOCK => "socket",
                        libc::S_IFIFO => "pipe",
                        libc::S_IFCHR | libc::S_IFBLK => "device",
                        _ => "unknown kind",
                    },
                    path.display()
                )));
            }
            Ok(true)
        })
    }
    let mut state = Walk {
        exclude,
        out: BTreeMap::new(),
        total: 0,
        entries: 0,
        excluded: super::Excluded {
            entries: 0,
            bytes: 0,
            complete: true,
        },
    };
    walk(root, Path::new(""), &mut state)?;
    Ok((state.out, state.excluded))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// Spec 042 section 3.4: Mach lookups are refused by default and only
    /// the measured allowlist is admitted; the three services rule 6 names
    /// are in no allow rule.
    /// Spec 013 section 3.6.2: the sidecar binds and accepts only on its
    /// endpoint, connects only to its allowlist, and has no loopback route.
    #[test]
    fn the_sidecar_profile_listens_on_one_endpoint_and_connects_to_its_allowlist() {
        let policy = Policy {
            inaccessible: vec![],
            readonly: vec![],
            readable: vec![],
            writable: vec![],
            adjacent_prefixes: vec![],
        };
        let network = Network::Sidecar {
            endpoint: "127.0.0.1:41999".parse().unwrap(),
            outbound: vec![443, 8443],
        };
        let profile =
            String::from_utf8(Prepared::new(&policy, &network).unwrap().identity()).unwrap();
        for rule in [
            "(allow network-outbound (remote tcp \"*:443\"))\n",
            "(allow network-outbound (remote tcp \"*:8443\"))\n",
            "(deny network-bind)\n(allow network-bind (local ip \"localhost:41999\"))\n",
            "(deny network-inbound)\n(allow network-inbound (local ip \"localhost:41999\"))\n",
        ] {
            assert!(profile.contains(rule), "{rule} in {profile}");
        }
        assert!(
            !profile.contains("(allow network-outbound (remote ip \"localhost"),
            "{profile}"
        );
        let deny = profile
            .find("(deny network-outbound (remote ip \"localhost:*\"))")
            .unwrap();
        assert!(profile.find("*:8443").unwrap() < deny, "{profile}");
    }

    /// Spec 013 section 3.6.1: the endpoint exception follows the loopback
    /// denial, names one port, and is absent without an endpoint.
    #[test]
    fn the_witness_exception_is_one_port_after_the_loopback_denial() {
        let empty = || Policy {
            inaccessible: vec![],
            readonly: vec![],
            readable: vec![],
            writable: vec![],
            adjacent_prefixes: vec![],
        };
        let plain = String::from_utf8(
            Prepared::new(&empty(), &Network::Ordinary)
                .unwrap()
                .identity(),
        )
        .unwrap();
        assert!(!plain.contains("localhost:4"), "{plain}");
        let endpoint = "127.0.0.1:41999".parse().unwrap();
        let witnessed = String::from_utf8(
            Prepared::new(&empty(), &Network::Child(endpoint))
                .unwrap()
                .identity(),
        )
        .unwrap();
        let deny = witnessed
            .find("(deny network-outbound (remote ip \"localhost:*\"))")
            .unwrap();
        let allow = witnessed
            .find("(allow network-outbound (remote ip \"localhost:41999\"))")
            .unwrap();
        assert!(deny < allow, "{witnessed}");
        assert_eq!(witnessed.matches("localhost:").count(), 2, "{witnessed}");
        assert!(witnessed.contains("(deny network-bind)\n"), "{witnessed}");
        assert!(!plain.contains("network-bind"), "{plain}");
    }

    #[test]
    fn mach_lookups_are_refused_except_the_measured_allowlist() {
        let prepared = Prepared::new(
            &Policy {
                inaccessible: vec![],
                readonly: vec![],
                readable: vec![],
                writable: vec![],
                adjacent_prefixes: vec![],
            },
            &Network::Ordinary,
        )
        .unwrap();
        let profile = String::from_utf8(prepared.identity()).unwrap();
        assert!(profile.contains("(deny mach-lookup)\n"), "{profile}");
        let allow: Vec<&str> = profile
            .lines()
            .filter(|l| l.starts_with("(allow mach-lookup"))
            .collect();
        assert_eq!(
            allow,
            ["(allow mach-lookup (global-name \"com.apple.system.opendirectoryd.libinfo\"))"]
        );
        for refused in [
            "com.apple.coreservices.launchservicesd",
            "com.apple.coreservices.appleevents",
            "com.apple.xpc.launchd",
            "com.apple.securityd.xpc",
        ] {
            assert!(!allow.iter().any(|l| l.contains(refused)), "{refused}");
        }
        assert!(profile.contains("(deny appleevent-send)"));
        assert!(profile.contains("(deny job-creation)"));
    }
}
