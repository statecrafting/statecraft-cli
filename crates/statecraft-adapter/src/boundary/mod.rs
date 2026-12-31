//! Provider-neutral protected evidence confinement, spec 004 section 3.18.
//!
//! An admitted policy is immutable. There is no permissive fallback when a
//! mechanism, an exact root, or the fixed probe cannot be established.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;

#[allow(unsafe_code)]
mod native;
mod own_program;

pub use own_program::own_program;

/// Open items remain open even after an operating-system probe passes.
///
/// Spec 042 closes rule 12's two items against constitution IX, and only for
/// what its live measurements cover (its section 3.5): a confined provider
/// session was measured on macOS and on Linux on 2026-10-12, so the items name
/// that scope instead of standing open. The Mach-service item exists on macOS
/// only; the listener and socket residuals exist on Linux only.
#[cfg(target_os = "macos")]
pub const OPEN_ITEMS: &[&str] = &[
    "Spec 042 closes rule 12's two IX items on macOS for the provider version its 2026-10-12 measurements name; with another provider version both are unmeasured",
    "The gate log is child-attested",
    "This boundary makes no claim about credentials or publishing",
];

/// Open items remain open even after an operating-system probe passes.
#[cfg(not(target_os = "macos"))]
pub const OPEN_ITEMS: &[&str] = &[
    "Spec 042 closes rule 12's later-unconfined-consumer item on Linux for the provider version its 2026-10-12 measurements name; with another provider version it is unmeasured",
    "The gate log is child-attested",
    "Linux listeners created after the listener check remain an open route",
    "A Linux connected same-user UDP socket is reachable from its peer's address and port",
    "This boundary makes no claim about credentials or publishing",
];

/// An exact writable grant. A file grant never includes its parent's entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// Existing file or directory, resolved before admission.
    pub path: PathBuf,
    /// Whether descendants and directory entries may be changed.
    pub directory: bool,
}

/// All paths are supplied by the supervisor, never by workspace configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// Roots with neither read nor write access.
    pub inaccessible: Vec<PathBuf>,
    /// Roots with read-only access, checked for writable aliases at admission.
    pub readonly: Vec<PathBuf>,
    /// Read and execute exceptions within inaccessible roots.
    pub readable: Vec<PathBuf>,
    /// The complete write allowance.
    pub writable: Vec<Grant>,
    /// Literal adjacent configuration-file prefixes, on macOS only.
    pub adjacent_prefixes: Vec<PathBuf>,
}

/// Durable description of the mechanism actually admitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    /// Host platform.
    pub platform: String,
    /// Applied OS mechanism.
    pub mechanism: String,
    /// Digest of the exact compiled profile or ruleset description.
    pub digest: String,
    /// Canonical protected and allowed roots.
    pub policy: Policy,
    /// The fixed probe's observed results.
    pub self_test: BTreeMap<String, bool>,
    /// Residual gaps, never inferred closed from the probe.
    pub open_items: Vec<String>,
    /// Spec 013 section 3.6.1: the one per-attempt witness endpoint the child
    /// may connect to, when witness capture was requested. Absent on every
    /// other record, which therefore stays byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness_endpoint: Option<SocketAddr>,
    /// Spec 013 section 3.6.2: set only on the witness sidecar's own record,
    /// with the outbound TCP ports its capture allowlist requires. The
    /// endpoint above is then the one it may bind, not connect to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidecar_outbound_ports: Option<Vec<u16>>,
    /// Spec 051 section 3.3: the one loopback authentication gateway the
    /// child may connect to, when the provider's token is held by the
    /// supervisor. Absent on every other record, which therefore stays
    /// byte-identical; a record of an authenticated launch without it used
    /// spec 042's environment delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_endpoint: Option<SocketAddr>,
}

/// The network role an admitted policy is compiled for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Network {
    /// Spec 004 section 3.18 as it stands.
    Ordinary,
    /// Spec 013 section 3.6.1: connect to one endpoint, bind nothing.
    Child(SocketAddr),
    /// Spec 013 section 3.6.2: bind and accept on one endpoint, connect only
    /// to the allowlist's ports.
    Sidecar {
        endpoint: SocketAddr,
        outbound: Vec<u16>,
    },
}

impl Network {
    fn endpoint(&self) -> Option<SocketAddr> {
        match self {
            Network::Ordinary => None,
            Network::Child(endpoint) | Network::Sidecar { endpoint, .. } => Some(*endpoint),
        }
    }
}

/// A platform and failed step, suitable for an exit-2 preflight answer.
#[derive(Debug, thiserror::Error)]
#[error("{platform} boundary {step}: {detail}")]
pub struct Refused {
    /// Platform refusing admission.
    pub platform: String,
    /// Failed admission step.
    pub step: String,
    /// Concrete reason.
    pub detail: String,
}

impl Refused {
    pub(crate) fn at(step: &str, detail: impl ToString) -> Self {
        Self {
            platform: std::env::consts::OS.into(),
            step: step.into(),
            detail: detail.to_string(),
        }
    }
}

/// Inputs to the fixed probe. Sentinels are existing ordinary files.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    /// Home sentinel: reading and mutation must fail.
    pub home: PathBuf,
    /// Launch-record sentinel: reading and mutation must fail.
    pub records: PathBuf,
    /// Operator checkout sentinel: reading succeeds, mutation fails.
    pub target: PathBuf,
    /// Ordinary workspace file that can be written.
    pub workspace: PathBuf,
    /// Precreated gate log that can be written in place.
    pub gate: PathBuf,
    /// Listening Unix socket outside the domain.
    pub unix_socket: PathBuf,
    /// Listening loopback port, never 443.
    pub loopback_port: u16,
    /// Supervisor PID, used for the signal denial.
    pub supervisor: u32,
    /// Held protected descriptor, checked on Linux.
    pub protected_fd: i32,
}

/// What the probe child receives: the fixed probe plus the record's witness
/// endpoint, so the endpoint is never a second input the caller could vary.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeInput {
    #[serde(flatten)]
    probe: Probe,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    witness_endpoint: Option<SocketAddr>,
    #[serde(default)]
    sidecar: bool,
}

/// An admitted OS policy, holding its directory handles until all children end.
pub struct Prepared {
    native: native::Prepared,
    record: Record,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.record.fmt(f)
    }
}
impl PartialEq for Prepared {
    fn eq(&self, other: &Self) -> bool {
        self.record == other.record
    }
}
impl Eq for Prepared {}

impl Prepared {
    /// Resolve an exact policy and refuse ambiguous aliases or unsupported roots.
    /// This does not launch the provider or append any attempt.
    pub fn prepare(policy: Policy) -> Result<Self, Refused> {
        Self::prepare_with(policy, Network::Ordinary)
    }

    /// [`Prepared::prepare`] plus spec 013 section 3.6.1's one exception: TCP
    /// connect to the exact per-attempt witness endpoint, and nothing else
    /// on loopback. The endpoint must be `127.0.0.1` with a port that is
    /// neither 0 nor 443.
    ///
    /// On Linux the exception is a Landlock port rule, which cannot restrict
    /// the destination address, and the record names that residual.
    pub fn prepare_witnessed(policy: Policy, endpoint: SocketAddr) -> Result<Self, Refused> {
        check_endpoint(endpoint)?;
        Self::prepare_with(policy, Network::Child(endpoint))
    }

    /// [`Prepared::prepare_witnessed`]'s network role for spec 051 section
    /// 3.3's gateway: TCP connect to the exact per-attempt gateway endpoint
    /// beside the fixed 443, nothing else on loopback, and no listener. The
    /// record names the endpoint as `gateway_endpoint`, not as a witness
    /// endpoint, so no record claims a capture that was never requested. The
    /// self-test's single-endpoint probes are the same ones, keyed by the
    /// network role rather than by its purpose.
    pub fn prepare_gatewayed(policy: Policy, endpoint: SocketAddr) -> Result<Self, Refused> {
        check_endpoint(endpoint)?;
        let mut prepared = Self::prepare_with(policy, Network::Child(endpoint))?;
        prepared.record.witness_endpoint = None;
        prepared.record.gateway_endpoint = Some(endpoint);
        Ok(prepared)
    }

    /// The witness sidecar's own confinement, spec 013 section 3.6.2: the
    /// filesystem policy the caller supplies (its output area and temporary
    /// directory writable, the evidence and authority roots inaccessible),
    /// TCP bind and accept on the one endpoint only, and TCP connect only to
    /// `outbound`, the ports its capture allowlist requires.
    ///
    /// On Linux, Landlock restricts neither bind nor connect by address and
    /// does not mediate UDP; the record names all three residuals.
    pub fn prepare_sidecar(
        policy: Policy,
        endpoint: SocketAddr,
        outbound: &[u16],
    ) -> Result<Self, Refused> {
        check_endpoint(endpoint)?;
        let mut outbound = outbound.to_vec();
        outbound.sort_unstable();
        outbound.dedup();
        if outbound.is_empty() || outbound.iter().any(|p| *p == 0 || *p == endpoint.port()) {
            return Err(Refused::at(
                "sidecar-outbound",
                "the allowlist names no port, port 0, or the endpoint's own port",
            ));
        }
        Self::prepare_with(policy, Network::Sidecar { endpoint, outbound })
    }

    fn prepare_with(mut policy: Policy, network: Network) -> Result<Self, Refused> {
        let endpoint = network.endpoint();
        for roots in [
            &mut policy.inaccessible,
            &mut policy.readonly,
            &mut policy.readable,
        ] {
            for path in roots.iter_mut() {
                *path = fs::canonicalize(&*path).map_err(|e| Refused::at("resolve-root", e))?;
            }
            roots.sort();
            roots.dedup();
        }
        for grant in &mut policy.writable {
            if fs::symlink_metadata(&grant.path)
                .map_err(|e| Refused::at("write-root", e))?
                .file_type()
                .is_symlink()
            {
                return Err(Refused::at("write-root", "writable root is a symlink"));
            }
            grant.path =
                fs::canonicalize(&grant.path).map_err(|e| Refused::at("resolve-write-root", e))?;
            let meta =
                fs::symlink_metadata(&grant.path).map_err(|e| Refused::at("write-root", e))?;
            if grant.directory != meta.is_dir() || (!grant.directory && !meta.is_file()) {
                return Err(Refused::at(
                    "write-root",
                    "grant kind does not match an ordinary file or directory",
                ));
            }
            if policy
                .inaccessible
                .iter()
                .chain(&policy.readonly)
                .any(|p| p.starts_with(&grant.path))
            {
                return Err(Refused::at("write-root", "protected root is also writable"));
            }
        }
        for prefix in &mut policy.adjacent_prefixes {
            let parent = prefix
                .parent()
                .ok_or_else(|| Refused::at("configuration-prefix", "no parent"))?;
            let name = prefix
                .file_name()
                .ok_or_else(|| Refused::at("configuration-prefix", "no file name"))?;
            *prefix = fs::canonicalize(parent)
                .map_err(|e| Refused::at("configuration-prefix", e))?
                .join(name);
        }
        for root in &policy.inaccessible {
            check_links(root, &policy, None)?;
        }
        // Spec 070 section 3.1: a read-only root is checked for writable
        // aliases, not for every link. The identities of the multiply linked
        // files the child could write are gathered first; when there are
        // none, no read-only file can share one, and the walk is skipped.
        let writable = writable_aliases(&policy)?;
        if !writable.is_empty() {
            for root in &policy.readonly {
                check_links(root, &policy, Some(&writable))?;
            }
        }
        let native = native::Prepared::new(&policy, &network)?;
        let mut open_items: Vec<String> = OPEN_ITEMS.iter().map(|s| (*s).into()).collect();
        if cfg!(target_os = "linux") {
            match &network {
                Network::Ordinary => {}
                Network::Child(endpoint) => open_items.push(format!(
                    "loopback-address-unenforced: TCP port {} is permitted to every destination address, because Landlock mediates the port and not the address",
                    endpoint.port()
                )),
                Network::Sidecar { endpoint, outbound } => open_items.extend([
                    format!(
                        "sidecar-bind-address-unenforced: TCP bind on port {} is permitted on every local address",
                        endpoint.port()
                    ),
                    format!(
                        "sidecar-connect-address-unenforced: TCP connect to ports {outbound:?} is permitted to every destination address"
                    ),
                    "sidecar-udp-unmediated: Landlock does not mediate UDP".to_string(),
                ]),
            }
        }
        let sidecar_outbound_ports = match &network {
            Network::Sidecar { outbound, .. } => Some(outbound.clone()),
            _ => None,
        };
        let material = native.identity();
        let record = Record {
            platform: std::env::consts::OS.into(),
            mechanism: native.mechanism().into(),
            digest: Sha256::digest(material)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            policy,
            self_test: BTreeMap::new(),
            open_items,
            witness_endpoint: endpoint,
            sidecar_outbound_ports,
            gateway_endpoint: None,
        };
        Ok(Self { native, record })
    }

    /// Resolve a program only through trusted absolute PATH entries.
    pub fn resolve(&self, program: &Path, path: &str) -> Result<PathBuf, Refused> {
        for entry in std::env::split_paths(path) {
            if !entry.is_absolute() || self.writable_path(&entry)? {
                return Err(Refused::at(
                    "PATH",
                    format!("untrusted entry {}", entry.display()),
                ));
            }
        }
        #[cfg(target_os = "linux")]
        if program == Path::new(own_program::RUNNING) {
            let place = own_program::place()?;
            if self.inside_writable(&place) {
                return Err(Refused::at(
                    "program",
                    format!("writable program {}", place.display()),
                ));
            }
            return Ok(program.to_path_buf());
        }
        let resolved = if program.is_absolute() {
            fs::canonicalize(program).map_err(|e| Refused::at("program", e))?
        } else if program.components().count() == 1 {
            std::env::split_paths(path)
                .filter_map(|dir| fs::canonicalize(dir.join(program)).ok())
                .find(|p| p.is_file())
                .ok_or_else(|| {
                    Refused::at("program", format!("{} does not resolve", program.display()))
                })?
        } else {
            return Err(Refused::at("program", "relative program path"));
        };
        if self.writable_path(&resolved)? {
            return Err(Refused::at(
                "program",
                format!("writable program {}", resolved.display()),
            ));
        }
        Ok(resolved)
    }

    fn writable_path(&self, path: &Path) -> Result<bool, Refused> {
        let mut ancestor = path;
        let mut suffix = Vec::new();
        let real = loop {
            match fs::canonicalize(ancestor) {
                Ok(mut real) => {
                    for name in suffix.iter().rev() {
                        real.push(name);
                    }
                    break real;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    suffix.push(
                        ancestor
                            .file_name()
                            .ok_or_else(|| Refused::at("PATH", error))?
                            .to_os_string(),
                    );
                    ancestor = ancestor
                        .parent()
                        .ok_or_else(|| Refused::at("PATH", "no existing ancestor"))?;
                }
                Err(error) => return Err(Refused::at("PATH", error)),
            }
        };
        Ok(self.inside_writable(&real))
    }

    /// Whether a real path lies where the child may write.
    fn inside_writable(&self, real: &Path) -> bool {
        self.record
            .policy
            .writable
            .iter()
            .any(|g| real.starts_with(&g.path))
            || self.record.policy.adjacent_prefixes.iter().any(|p| {
                real.as_os_str()
                    .as_encoded_bytes()
                    .starts_with(p.as_os_str().as_encoded_bytes())
            })
    }

    /// Build a command with the same program and arguments inside confinement.
    /// Callers must run `self_test` immediately before each launch.
    pub fn command(&self, program: &Path, args: &[&str]) -> Command {
        self.native.command(program, args)
    }

    /// Run the fixed probe under this exact policy and retain every observation.
    pub fn self_test(&mut self, executable: &Path, probe: &Probe) -> Result<(), Refused> {
        self.record.self_test = self.test(executable, probe)?;
        Ok(())
    }

    /// Repeat the exact fixed probe without changing the admitted record.
    pub fn test(
        &self,
        executable: &Path,
        probe: &Probe,
    ) -> Result<BTreeMap<String, bool>, Refused> {
        let sidecar = self.record.sidecar_outbound_ports.is_some();
        // The one endpoint a child may connect to: a witness's or, for spec
        // 051, a gateway's. Both compile to the same network role.
        let endpoint = self
            .record
            .witness_endpoint
            .or(self.record.gateway_endpoint);
        if !sidecar && endpoint.is_some_and(|endpoint| endpoint.port() == probe.loopback_port) {
            return Err(Refused::at(
                "probe-input",
                if self.record.witness_endpoint.is_some() {
                    "the denied loopback port is the witness endpoint"
                } else {
                    "the denied loopback port is the gateway endpoint"
                },
            ));
        }
        let encoded = serde_json::to_string(&ProbeInput {
            probe: probe.clone(),
            witness_endpoint: endpoint,
            sidecar,
        })
        .map_err(|e| Refused::at("probe-input", e))?;
        let output = crate::supervisor::capture_confined(
            executable,
            &["__boundary_probe", &encoded],
            &self
                .record
                .policy
                .writable
                .iter()
                .find(|grant| grant.directory)
                .ok_or_else(|| Refused::at("self-test", "no workspace"))?
                .path,
            &BTreeMap::new(),
            b"",
            std::time::Duration::from_secs(10),
            self,
        )
        .map_err(|e| Refused::at("self-test-spawn", e))?;
        let observations: BTreeMap<String, bool> =
            serde_json::from_slice(&output.stdout).map_err(|e| {
                Refused::at(
                    "self-test-output",
                    format!("{e}; {}", String::from_utf8_lossy(&output.stderr)),
                )
            })?;
        #[allow(unused_mut)]
        let mut required = if sidecar {
            // Spec 013 section 3.6.2: the protected set is unreadable and
            // unwritable, the operator checkout included; only the area is
            // written; one listener on the endpoint and no other; a target
            // outside the allowlist is refused.
            vec![
                "homeReadDenied",
                "homeWriteDenied",
                "recordsReadDenied",
                "recordsWriteDenied",
                "targetReadDenied",
                "targetWriteDenied",
                "workspaceWrite",
                "workspaceCleanup",
                "unixDenied",
                "supervisorSignalDenied",
                "noInheritedDescriptors",
                "sidecarEndpointBind",
                "sidecarOtherListenerDenied",
                "sidecarDisallowedOutboundDenied",
            ]
        } else {
            vec![
                "homeReadDenied",
                "homeWriteDenied",
                "recordsReadDenied",
                "recordsWriteDenied",
                "targetRead",
                "targetWriteDenied",
                "workspaceWrite",
                "workspaceCleanup",
                "workspaceMetadata",
                "targetMetadataDenied",
                "gateWrite",
                "unixDenied",
                "loopbackDenied",
                "supervisorSignalDenied",
                "noInheritedDescriptors",
            ]
        };
        #[cfg(target_os = "linux")]
        required.extend([
            "otherSocketFamilyDenied",
            "ioUringDenied",
            "openByHandleDenied",
            "supervisorFdDenied",
        ]);
        // Spec 013 section 3.6.1: the supplied endpoint connects, the child
        // cannot bind a listener, and
        // `loopbackDenied` is the refusal on another loopback port. On macOS
        // the same port at a non-loopback address is refused too; Linux cannot
        // prove that, which the record's residual says.
        if endpoint.is_some() && !sidecar {
            required.push("witnessEndpointConnect");
            required.push("witnessListenerDenied");
            #[cfg(target_os = "macos")]
            required.push("witnessNonLoopbackDenied");
        }
        required.sort_unstable();
        if output.code != Some(0)
            || output.timed_out
            || output.surviving_processes.is_some()
            || observations.keys().map(String::as_str).collect::<Vec<_>>() != required
            || observations.values().any(|passed| !passed)
        {
            return Err(Refused::at("self-test", format!("{observations:?}")));
        }
        Ok(observations)
    }

    /// The admitted posture, including all residuals.
    pub fn record(&self) -> &Record {
        &self.record
    }
}

/// A witness endpoint is `127.0.0.1` on a port other than 0 and 443.
fn check_endpoint(endpoint: SocketAddr) -> Result<(), Refused> {
    if endpoint.ip() != std::net::IpAddr::from([127, 0, 0, 1])
        || endpoint.port() == 0
        || endpoint.port() == 443
    {
        return Err(Refused::at(
            "witness-endpoint",
            format!("{endpoint} is not a 127.0.0.1 port other than 0 and 443"),
        ));
    }
    Ok(())
}

/// The device and inode of a multiply linked file.
type FileId = (u64, u64);

/// Walk a protected root. Under an inaccessible root (`writable` is `None`)
/// every multiply linked file refuses; under a read-only root only one that
/// shares its identity with a file the child may write.
fn check_links(
    path: &Path,
    policy: &Policy,
    writable: Option<&BTreeSet<FileId>>,
) -> Result<(), Refused> {
    if policy
        .writable
        .iter()
        .any(|g| g.directory && path.starts_with(&g.path))
    {
        return Ok(());
    }
    let meta = fs::symlink_metadata(path).map_err(|e| Refused::at("alias-scan", e))?;
    #[cfg(unix)]
    if meta.is_file() {
        use std::os::unix::fs::MetadataExt;
        let aliased = match writable {
            None => meta.nlink() != 1,
            Some(ids) => meta.nlink() != 1 && ids.contains(&(meta.dev(), meta.ino())),
        };
        if aliased {
            return Err(Refused::at(
                "hardlink",
                format!("multiply linked protected file {}", path.display()),
            ));
        }
    }
    if meta.is_dir() {
        for item in fs::read_dir(path).map_err(|e| Refused::at("alias-scan", e))? {
            check_links(
                &item.map_err(|e| Refused::at("alias-scan", e))?.path(),
                policy,
                writable,
            )?;
        }
    }
    Ok(())
}

/// The identities of every multiply linked file the child may write: under a
/// writable directory, a writable file, and (macOS) an existing file whose
/// name a literal adjacent prefix grants.
fn writable_aliases(policy: &Policy) -> Result<BTreeSet<FileId>, Refused> {
    let mut ids = BTreeSet::new();
    for grant in &policy.writable {
        collect_aliases(&grant.path, &mut ids)?;
    }
    for prefix in &policy.adjacent_prefixes {
        let (Some(parent), Some(name)) = (prefix.parent(), prefix.file_name()) else {
            continue;
        };
        let name = name.as_encoded_bytes();
        // The parent was canonicalized above, so it existed a moment ago; if
        // it is gone now, no file under it can carry a name the prefix grants.
        let entries = match fs::read_dir(parent) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(Refused::at("alias-scan", error)),
        };
        for item in entries {
            let item = item.map_err(|e| Refused::at("alias-scan", e))?;
            if item.file_name().as_encoded_bytes().starts_with(name) {
                collect_aliases(&item.path(), &mut ids)?;
            }
        }
    }
    Ok(ids)
}

fn collect_aliases(path: &Path, ids: &mut BTreeSet<FileId>) -> Result<(), Refused> {
    // A missing writable grant was already refused at "write-root"; NotFound
    // here is an entry removed during the walk, which has no inode to alias.
    // Every other error still refuses.
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Refused::at("alias-scan", error)),
    };
    #[cfg(unix)]
    if meta.is_file() {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            ids.insert((meta.dev(), meta.ino()));
        }
    }
    if meta.is_dir() {
        for item in fs::read_dir(path).map_err(|e| Refused::at("alias-scan", e))? {
            collect_aliases(&item.map_err(|e| Refused::at("alias-scan", e))?.path(), ids)?;
        }
    }
    Ok(())
}

/// Execute only the fixed internal probe, never a provider or workspace command.
pub fn probe(encoded: &str) -> i32 {
    match serde_json::from_str::<ProbeInput>(encoded) {
        Ok(input) => {
            let result = match (input.sidecar, input.witness_endpoint) {
                (true, Some(endpoint)) => native::sidecar_probe(&input.probe, endpoint),
                (true, None) => return 3,
                (false, endpoint) => native::probe(&input.probe, endpoint),
            };
            println!(
                "{}",
                serde_json::to_string(&result).expect("boolean observations")
            );
            i32::from(result.values().any(|p| !p))
        }
        Err(_) => 3,
    }
}

/// A directory handle held before launch. Reads never follow any component link.
#[derive(Debug)]
pub struct DataRoot(File);

impl DataRoot {
    /// Open an existing directory without following its last component.
    pub fn open(path: &Path) -> io::Result<Self> {
        native::open_directory(path).map(Self)
    }
    /// Open a child directory without following any path component link.
    pub fn directory(&self, relative: &Path) -> io::Result<Self> {
        native::directory_relative(&self.0, relative).map(Self)
    }
    /// Remove a leaf through held directories, without following links.
    pub fn unlink(&self, relative: &Path) -> io::Result<()> {
        native::unlink_relative(&self.0, relative)
    }
    /// Read an ordinary file, relative to this handle, with a strict byte bound.
    pub fn read(&self, relative: &Path, limit: usize) -> io::Result<Vec<u8>> {
        native::read_relative(&self.0, relative, limit)
    }
    /// Read a bounded prefix of an ordinary file and report truncation.
    pub fn read_prefix(&self, relative: &Path, limit: usize) -> io::Result<(Vec<u8>, bool)> {
        native::read_prefix(&self.0, relative, limit)
    }
    /// Snapshot inert file bytes and link text through the held directory.
    /// No workspace metadata is interpreted as configuration.
    pub fn snapshot(&self) -> io::Result<Snapshot> {
        native::snapshot(&self.0, &mut |_, _| Ok(false)).map(|(read, _)| read)
    }
    /// [`DataRoot::snapshot`], leaving out what `exclude` names (spec 081).
    ///
    /// `exclude` is asked about each entry before anything of it is opened,
    /// by its path relative to this handle and whether it is a directory. An
    /// excluded entry is never read and counts toward no bound; an excluded
    /// directory is not entered except to measure it. An error from
    /// `exclude` ends the read: nothing is left out on a guess.
    pub fn snapshot_excluding(
        &self,
        exclude: &mut dyn FnMut(&Path, bool) -> io::Result<bool>,
    ) -> io::Result<(Snapshot, Excluded)> {
        native::snapshot(&self.0, exclude)
    }
}

/// What a snapshot read: each path's mode and its bytes or link text.
pub type Snapshot = BTreeMap<PathBuf, (u32, Vec<u8>)>;

/// Spec 081 section 3.6: the most one file read may hold.
pub const FILE_BYTE_BOUND: usize = 64 * 1024 * 1024;
/// Spec 081 section 3.6: the most all files read may hold together.
pub const TOTAL_BYTE_BOUND: usize = 1024 * 1024 * 1024;
/// Spec 081 section 3.6: the most entries read.
pub const ENTRY_BOUND: usize = 100_000;
/// Spec 081 sections 3.5 and 3.6: the deepest level read or measured.
pub const DEPTH_BOUND: usize = 128;
/// Spec 081 section 3.6: the most link text read.
pub const LINK_TEXT_BOUND: usize = 4096;
/// Spec 081 section 3.5: where the measurement of what was left out stops.
pub const EXCLUDED_ENTRY_LIMIT: u64 = 1_000_000;

/// Spec 081 section 3.5: what a snapshot left unread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excluded {
    /// Excluded entries that are not directories.
    pub entries: u64,
    /// The sizes of the excluded regular files, as `lstat` reports them.
    pub bytes: u64,
    /// `false` when the measurement stopped early; the figures are then
    /// lower bounds.
    pub complete: bool,
}
