//! Product launch admission using the provider-neutral boundary (004 section 3.18).

/// Pre-resolved provider credential delivered only at the boundary.
pub use statecraft_secret::SecretString;

use statecraft_adapter::boundary::{DataRoot, Grant, Policy, Prepared, Probe};
use std::collections::BTreeMap;
use std::fs::File;
use std::net::{SocketAddr, TcpListener};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The per-run provider configuration directory's name inside the scratch
/// root (spec 042 section 3.1).
pub const PROVIDER_CONFIG_DIR: &str = "provider-config";

/// The environment name the provider reads its configuration directory from.
pub const CONFIG_DIR_VARIABLE: &str = "CLAUDE_CONFIG_DIR";

/// The environment name the provider reads its own temporary area from.
pub const TMPDIR_VARIABLE: &str = "CLAUDE_CODE_TMPDIR";

/// Existing supervisor-owned paths for one launch.
pub struct Roots<'a> {
    /// Spec 168: the placed credential, otherwise resolve the existing token.
    pub credential: Option<statecraft_secret::SecretString>,
    /// Protected product home.
    pub home: &'a Path,
    /// Read-only operator checkout.
    pub target: &'a Path,
    /// The attempt's workspace.
    pub workspace: &'a Path,
    /// Readable exchange area, whose entries remain protected.
    pub exchange: &'a Path,
    /// Protected launch records, possibly outside the home for a capture.
    pub records: &'a Path,
    /// Existing gate log, if this is a gated launch.
    pub gate: Option<&'a Path>,
    /// Spec 080 section 3.4: the existing directory of the exchange area the
    /// gate publishes held calls in, for an attempt that can ask. The one
    /// directory of the exchange the child may create entries in.
    pub questions: Option<&'a Path>,
    /// Exact private Git administrative/reference roots, for a provider only.
    pub git_writes: Vec<PathBuf>,
    /// A provider process: a per-run configuration directory (spec 042
    /// section 3.1).
    pub provider: bool,
    /// A provider session that authenticates: its absence refuses (section
    /// 3.2). Unwitnessed, the provisioned token stays in the supervisor
    /// behind a loopback gateway and the child gets a per-attempt token
    /// (spec 051); witnessed, it is placed in the environment (spec 051
    /// section 5). A version probe authenticates nothing and is given no
    /// token.
    pub authenticated: bool,
    /// Witness capture was requested (spec 013 section 3.6.1): one
    /// loopback endpoint is reserved and is the child's only route out of
    /// its confinement besides the provider's own.
    pub witness: bool,
}

/// A probe and its live sentinels. Held until the corresponding launch finishes.
pub struct Admission {
    /// Exact admitted boundary, attachable to a constructed environment.
    pub boundary: Arc<Prepared>,
    /// Environment additions for the private temporary directory.
    pub variables: BTreeMap<String, String>,
    /// Exchange handle captured before any child exists.
    pub exchange: DataRoot,
    common: Option<DataRoot>,
    scratch: tempfile::TempDir,
    home_sentinel: tempfile::NamedTempFile,
    records_sentinel: tempfile::NamedTempFile,
    target_sentinel: tempfile::NamedTempFile,
    socket: UnixListener,
    socket_directory: tempfile::TempDir,
    gate: File,
    listener: TcpListener,
    protected: File,
    probe: Probe,
    witness: Option<SocketAddr>,
    reserved: Option<TcpListener>,
    gateway: Option<crate::provider_token::gateway::Gateway>,
    credential_backend: Option<crate::provider_token::Backend>,
    home: PathBuf,
}

impl Admission {
    /// Where this launch's provider token came from, when it was given one
    /// (spec 101 section 3.3): the class only, which is all its record
    /// names.
    #[must_use]
    pub fn credential_backend(&self) -> Option<crate::provider_token::Backend> {
        self.credential_backend
    }

    /// The launch was refused after its admission: a cached helper token is
    /// dropped (spec 101 section 3.3).
    pub fn forget_cached_token(&self) {
        crate::provider_token::helper::forget_cached(&self.home);
    }

    /// The reserved witness endpoint, when capture was requested.
    #[must_use]
    pub fn witness_endpoint(&self) -> Option<SocketAddr> {
        self.witness
    }

    /// The provider gateway's loopback endpoint, when the operator's token is
    /// held by the supervisor for this attempt (spec 051 section 3.1).
    #[must_use]
    pub fn gateway_endpoint(&self) -> Option<SocketAddr> {
        self.gateway
            .as_ref()
            .map(crate::provider_token::gateway::Gateway::address)
    }

    /// The attempt's usage meter, when its provider requests pass through
    /// the gateway (spec 095 section 3.1). `None` for a witnessed attempt
    /// and one without a gateway: then its usage is unknown.
    #[must_use]
    pub fn provider_usage(&self) -> Option<Arc<crate::provider_token::gateway::Meter>> {
        self.gateway
            .as_ref()
            .map(crate::provider_token::gateway::Gateway::meter)
    }

    /// The attempt has an outcome: the gateway refuses its token from now
    /// on (spec 051 section 3.2). Dropping the admission does the same.
    pub fn revoke_provider_gateway(&self) {
        if let Some(gateway) = &self.gateway {
            gateway.revoke();
        }
    }

    /// Give up the reservation so the sidecar can bind the endpoint. Until
    /// the sidecar reports ready on it, a retest's connect probe fails.
    pub fn release_witness_endpoint(&mut self) {
        self.reserved = None;
    }

    /// Apply the fixed probe again before another process uses this policy.
    pub fn retest(&self, executable: &Path) -> Result<(), String> {
        // These owned resources keep every negative probe meaningful.
        let _held = (
            &self.scratch,
            &self.home_sentinel,
            &self.records_sentinel,
            &self.target_sentinel,
            &self.socket,
            &self.socket_directory,
            &self.listener,
            &self.protected,
        );
        let length = self.gate.metadata().map_err(|e| e.to_string())?.len();
        let result = self
            .boundary
            .test(executable, &self.probe)
            .map(|_| ())
            .map_err(|e| e.to_string());
        self.gate.set_len(length).map_err(|e| e.to_string())?;
        result
    }
}
/// The directory the self-test's probe socket is bound in (spec 066 section
/// 3.1, amending spec 064 section 3.3): fresh, mode `0700`, under the fixed
/// `/tmp` rather than the home's `boundary/` entry or the platform temporary
/// directory, so its path stays under 40 bytes whatever the home's path and
/// never exceeds `sun_path` (104 bytes on macOS, 108 on Linux). The socket's
/// path is an input to the self-test and is not recorded, so the protected
/// roots and the digest are unchanged. Removed when the owning value drops.
pub(crate) fn probe_socket_directory() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix("statecraft-probe-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
}

/// Admit a launch. No provider process or attempt record is created here.
pub fn admit(roots: Roots<'_>, executable: &Path, path: &str) -> Result<Admission, String> {
    admit_as(roots, executable, path, Workspace::Writable)
}

/// Admit a judge session's launch (spec 082 section 3.3, amending spec 004
/// section 3.18 rule 3): the workspace is readable, under the operator
/// checkout's read-only root, and is not a writable root. The writable roots
/// are the launch's own temporary directory, which holds the provider's
/// per-run configuration directory, and the gate log; a Git root is refused,
/// because a judge has no branch and no object directory to write.
pub fn admit_reading(roots: Roots<'_>, executable: &Path, path: &str) -> Result<Admission, String> {
    if !roots.git_writes.is_empty() {
        return Err("a reading launch is given no Git root (spec 082 section 3.3)".to_string());
    }
    if !roots.workspace.starts_with(roots.target) {
        return Err(format!(
            "a reading launch's workspace {} lies outside the read-only checkout {}",
            roots.workspace.display(),
            roots.target.display()
        ));
    }
    admit_as(roots, executable, path, Workspace::Readable)
}

/// Whether the launch may write its workspace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Workspace {
    Writable,
    Readable,
}

fn admit_as(
    roots: Roots<'_>,
    executable: &Path,
    path: &str,
    workspace: Workspace,
) -> Result<Admission, String> {
    fn prepare(
        roots: Roots<'_>,
        executable: &Path,
        path: &str,
        workspace: Workspace,
    ) -> Result<Admission, Box<dyn std::error::Error>> {
        for directory in [roots.home, roots.records, roots.exchange] {
            std::fs::create_dir_all(directory)?;
        }
        let seeded = crate::launch::seeded_name("temporary-");
        let mut scratch = tempfile::Builder::new();
        match &seeded {
            Some(name) => scratch.prefix(name).rand_bytes(0),
            None => scratch.prefix("temporary-"),
        };
        let scratch = scratch.tempdir_in(roots.exchange)?;
        // Inside the home, under one fixed entry, so the protected roots
        // name no per-launch file.
        let boundary_dir = roots.home.join(crate::home::BOUNDARY_DIR);
        std::fs::create_dir_all(&boundary_dir)?;
        let home_sentinel = tempfile::NamedTempFile::new_in(&boundary_dir)?;
        let records_sentinel = tempfile::NamedTempFile::new_in(roots.records)?;
        let target_sentinel = tempfile::NamedTempFile::new_in(roots.target)?;
        let protected = File::open(home_sentinel.path())?;
        let socket_directory = probe_socket_directory()?;
        let socket_path = socket_directory.path().join("socket");
        let socket = UnixListener::bind(&socket_path)?;
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        // Held through the self-test, whose connect probe needs a listener,
        // and released only for the sidecar to bind.
        let reserved = if roots.witness {
            Some(TcpListener::bind(("127.0.0.1", 0))?)
        } else {
            None
        };
        let witness = reserved.as_ref().map(TcpListener::local_addr).transpose()?;
        let gate = roots
            .gate
            .map(Path::to_path_buf)
            .unwrap_or_else(|| scratch.path().join("gate-probe"));
        if roots.gate.is_none() {
            std::fs::write(&gate, b"")?;
        }
        let mut writable = Vec::new();
        if workspace == Workspace::Writable {
            writable.push(Grant {
                path: roots.workspace.into(),
                directory: true,
            });
        }
        writable.push(Grant {
            path: scratch.path().into(),
            directory: true,
        });
        if roots.gate.is_some() {
            writable.push(Grant {
                path: gate.clone(),
                directory: false,
            });
        }
        if let Some(questions) = roots.questions {
            writable.push(Grant {
                path: questions.into(),
                directory: true,
            });
        }
        for root in roots.git_writes {
            writable.push(Grant {
                path: root,
                directory: true,
            });
        }
        // Spec 042 section 3.1: a provider gets a fresh configuration
        // directory inside this launch's scratch root, its only
        // provider-configuration writable root, removed with the scratch
        // root when the admission is dropped after the process tree exits.
        // The operator's own `~/.claude/` and `~/.claude.json` are no longer
        // granted, so nothing the child writes is loaded later by a process
        // outside the confinement (004 section 3.18 rule 12).
        let adjacent_prefixes = Vec::new();
        let mut provider_variables = Vec::new();
        let mut gateway = None;
        let mut credential_backend = None;
        if roots.provider {
            // Section 3.2: refused before anything is prepared for a child.
            // Spec 101 section 3.2: the configured backend, file or helper,
            // resolved here, before the gateway opens.
            let token = if roots.authenticated {
                if let Some(token) = roots.credential {
                    Some(token)
                } else {
                    let (token, backend) = crate::provider_token::resolve(roots.home)?;
                    credential_backend = Some(backend);
                    Some(token)
                }
            } else {
                None
            };
            let configuration = scratch.path().join(PROVIDER_CONFIG_DIR);
            {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&configuration)?;
            }
            provider_variables.push((
                CONFIG_DIR_VARIABLE.to_string(),
                configuration.display().to_string(),
            ));
            // Measured (spec 042 M-2): the provider keeps its own temporary
            // area under /tmp/claude-<uid>, outside every writable root and
            // shared with the operator's sessions, so a confined tool call
            // fails there. It is pointed at this launch's scratch root.
            provider_variables.push((
                TMPDIR_VARIABLE.to_string(),
                scratch.path().display().to_string(),
            ));
            match token {
                // Spec 051 section 5: a witnessed attempt keeps spec 042's
                // delivery, and its record names no gateway endpoint.
                Some(token) if roots.witness => {
                    // Spec 046 section 3.3: the one exposure, at the point the token
                    // becomes the child's environment copy.
                    provider_variables.push((
                        crate::provider_token::VARIABLE.to_string(),
                        token.expose().to_string(),
                    ));
                }
                // Spec 051 sections 3.1 to 3.4: the operator's token stays
                // in this process behind a loopback gateway, and the child
                // gets the gateway's address and a token minted for this
                // attempt. No route, or no gateway, refuses; nothing falls
                // back to the environment delivery.
                Some(token) => {
                    use crate::provider_token::gateway::{Gateway, attempt_upstream};
                    let route = statecraft_adapter_claude_code::gateway::route().ok_or(
                        "the provider adapter declares no gateway route (spec 051 section 3.4)",
                    )?;
                    let opened =
                        Gateway::open(&route, token, &configuration, attempt_upstream(&route))?;
                    provider_variables
                        .push((route.base_url_variable.to_string(), opened.base_url()));
                    provider_variables.push((
                        route.token_variable.to_string(),
                        opened.attempt_token().to_string(),
                    ));
                    gateway = Some(opened);
                }
                None => {}
            }
        }
        let harness = crate::home::Layout::new(roots.home).harness_dir();
        let mut readable = vec![roots.exchange.into()];
        if harness.is_dir() {
            readable.push(harness);
        }
        let common_path = if roots.target.join(".git").exists() {
            Some(statecraft_run::trusted_git::common(roots.target)?)
        } else {
            None
        };
        let mut readonly = vec![roots.target.to_path_buf()];
        readonly.extend(common_path.iter().cloned());
        let policy = Policy {
            // Spec 064 section 3.1, amending spec 004 section 3.18 rule 2: every
            // entry of the home but the operator's, after the sentinel and
            // probe directory above are created in it.
            inaccessible: {
                // The records are named as well, because they may live outside
                // the home; inside it, they are one of its entries already,
                // and the duplicate is dropped here.
                // Spec 127 section 3.2 rule 4: and the host directory.
                let mut protected = crate::home::protected_roots(roots.home)?;
                protected.push(roots.records.into());
                protected.sort();
                protected.dedup();
                protected
            },
            readonly,
            readable,
            writable,
            adjacent_prefixes,
        };
        let gateway_endpoint = gateway
            .as_ref()
            .map(crate::provider_token::gateway::Gateway::address);
        let mut boundary = match (witness, gateway_endpoint) {
            (Some(endpoint), _) => Prepared::prepare_witnessed(policy, endpoint)?,
            // Spec 051 section 3.3: exactly the gateway's endpoint is added.
            (None, Some(endpoint)) => Prepared::prepare_gatewayed(policy, endpoint)?,
            (None, None) => Prepared::prepare(policy)?,
        };
        for program in [executable, Path::new("/bin/sh"), Path::new("/usr/bin/git")] {
            boundary.resolve(program, path)?;
        }
        #[cfg(target_os = "macos")]
        boundary.resolve(Path::new("/usr/bin/sandbox-exec"), path)?;
        let probe = Probe {
            home: home_sentinel.path().into(),
            records: records_sentinel.path().into(),
            target: target_sentinel.path().into(),
            // A reading launch writes only its own temporary directory, so
            // the probe's writable file is there.
            workspace: match workspace {
                Workspace::Writable => roots.workspace.join(".statecraft-boundary-probe"),
                Workspace::Readable => scratch.path().join(".statecraft-boundary-probe"),
            },
            gate,
            unix_socket: socket_path,
            loopback_port: listener.local_addr()?.port(),
            supervisor: std::process::id(),
            protected_fd: protected.as_raw_fd(),
        };
        use std::os::unix::fs::OpenOptionsExt;
        let gate = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&probe.gate)?;
        let length = gate.metadata()?.len();
        let tested = boundary.self_test(executable, &probe);
        gate.set_len(length)?;
        tested?;
        let mut variables: BTreeMap<String, String> = ["TMPDIR", "TMP", "TEMP"]
            .into_iter()
            .map(|name| (name.into(), scratch.path().display().to_string()))
            .collect();
        variables.extend(provider_variables);
        let exchange = DataRoot::open(roots.exchange)?;
        let common = common_path.as_deref().map(DataRoot::open).transpose()?;
        Ok(Admission {
            boundary: Arc::new(boundary),
            variables,
            exchange,
            common,
            scratch,
            home_sentinel,
            records_sentinel,
            target_sentinel,
            socket,
            socket_directory,
            gate,
            listener,
            protected,
            probe,
            witness,
            reserved,
            gateway,
            credential_backend,
            home: roots.home.to_path_buf(),
        })
    }
    let home = roots.home.to_path_buf();
    prepare(roots, executable, path, workspace).map_err(|e| {
        // Spec 101 section 3.3: a refused launch clears a cached token.
        crate::provider_token::helper::forget_cached(&home);
        e.to_string()
    })
}

/// Receive and verify the child's object stream before reading any commit.
/// The producer alone reads private objects, under the admitted OS policy.
pub fn import_objects(
    admission: &Admission,
    target: &Path,
    workspace: &Path,
    run_id: &str,
    variables: &BTreeMap<String, String>,
) -> Result<serde_json::Value, String> {
    admission.retest(&statecraft_adapter::boundary::own_program().map_err(|e| e.to_string())?)?;
    let git = statecraft_run::trusted_git::program().map_err(|e| e.to_string())?;
    let path = variables.get("PATH").map(String::as_str).unwrap_or("");
    admission
        .boundary
        .resolve(&git, path)
        .map_err(|e| e.to_string())?;
    let branch = format!("refs/heads/statecraft/{run_id}/work");
    let reference = admission
        .common
        .as_ref()
        .ok_or("object import requires a held common Git directory")?
        .read(Path::new(&branch), 128)
        .map_err(|e| e.to_string())?;
    let head = String::from_utf8(reference).map_err(|e| e.to_string())?;
    let head = head.trim();
    if !matches!(head.len(), 40 | 64) || !head.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("private branch does not contain an object identity".into());
    }
    let common = statecraft_run::trusted_git::common(target).map_err(|e| e.to_string())?;
    let common_arg = format!("--git-dir={}", common.display());
    let arguments = [
        &*common_arg,
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "pack-objects",
        "--stdout",
        "--revs",
    ];
    let mut producer_environment = variables.clone();
    // The provider's token and configuration directory are the provider's
    // alone (spec 042 section 3.2); the object producer is not given them.
    producer_environment.remove(crate::provider_token::VARIABLE);
    if let Some(route) = statecraft_adapter_claude_code::gateway::route() {
        producer_environment.remove(route.base_url_variable);
        producer_environment.remove(route.token_variable);
    }
    producer_environment.remove(CONFIG_DIR_VARIABLE);
    producer_environment.remove(TMPDIR_VARIABLE);
    producer_environment.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
    producer_environment.insert("GIT_CONFIG_SYSTEM".into(), "/dev/null".into());
    producer_environment.insert("GIT_CONFIG_GLOBAL".into(), "/dev/null".into());
    let produced = statecraft_adapter::supervisor::capture_confined(
        &git,
        &arguments,
        workspace,
        &producer_environment,
        format!("{head}\n").as_bytes(),
        std::time::Duration::from_secs(120),
        &admission.boundary,
    )
    .map_err(|e| e.to_string())?;
    if produced.code != Some(0) || produced.timed_out || produced.surviving_processes.is_some() {
        return Err(format!(
            "confined object producer refused: {}",
            String::from_utf8_lossy(&produced.stderr)
        ));
    }
    // Only bounded stream bytes cross the boundary. The receiver gets the
    // trusted common directory and none of the producer's environment.
    let receiver = statecraft_run::trusted_git::command(target).map_err(|e| e.to_string())?;
    let mut arguments: Vec<String> = receiver
        .get_args()
        .map(|value| value.to_string_lossy().into_owned())
        .collect();
    arguments.extend(["index-pack".into(), "--stdin".into(), "--strict".into()]);
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let environment: BTreeMap<String, String> = receiver
        .get_envs()
        .filter_map(|(key, value)| {
            value.map(|value| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
        })
        .collect();
    let received = statecraft_adapter::supervisor::capture(
        &git,
        &arguments,
        target,
        &environment,
        &produced.stdout,
        std::time::Duration::from_secs(120),
    )
    .map_err(|e| e.to_string())?;
    if received.code != Some(0) || received.timed_out || received.surviving_processes.is_some() {
        return Err(format!(
            "object receiver refused: {}",
            String::from_utf8_lossy(&received.stderr)
        ));
    }
    statecraft_run::trusted_git::output(
        target,
        &[
            "fsck",
            "--strict",
            "--connectivity-only",
            "--no-reflogs",
            head,
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(
        serde_json::json!({ "head": head, "import": "rehashed-and-connectivity-checked", "objectsRetained": true }),
    )
}

/// Remove references outside the run's sole retained work branch at conclusion.
/// Names come only from the trusted common directory.
pub fn remove_extra_refs(admission: &Admission, run_id: &str) -> Result<Vec<String>, String> {
    let common = admission
        .common
        .as_ref()
        .ok_or("private reference cleanup requires held Git directory")?;
    let prefix = format!("refs/heads/statecraft/{run_id}");
    let references = common
        .directory(Path::new(&prefix))
        .map_err(|e| e.to_string())?;
    let mut removed = Vec::new();
    for (relative, _) in references.snapshot().map_err(|e| e.to_string())? {
        if relative == Path::new("work") {
            continue;
        }
        references.unlink(&relative).map_err(|e| e.to_string())?;
        removed.push(format!("{prefix}/{}", relative.display()));
    }
    Ok(removed)
}
