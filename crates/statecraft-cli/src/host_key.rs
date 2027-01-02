//! The host signing key: its custody, the signer every chain signs with, and
//! the `host key` verbs (spec 127 sections 3.2, 3.5 and 3.6, amending 006),
//! and the request signature under `host.request` (spec 150 section 3.2).
//!
//! The formats and the verifier are the envelope crate's and the signature
//! file is the run crate's. What lives here is what those crates refuse to
//! own: the files under `~/.statecraft-host/keys/`, exclusive creation,
//! owner-only permissions and the operating system's random source.
//!
//! The seed is held only in zeroizing buffers and the signer. It is written
//! once, to `<key-id>.seed`, and appears in no answer, message, log, record
//! or other file. `host key show`, `host key request` and `host key verify`
//! never open it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};
use statecraft_envelope::dimensions::Signature as SignatureStatus;
use statecraft_envelope::hash::Hash;
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    HostDomain, HostEnrolment, HostRequest, HostSignatureLine, REQUEST_NONCE_BYTES, strict_host_id,
};
use statecraft_envelope::issuer::lower_hex;
use statecraft_envelope::sign::{PublicKey, Signature, Signer};
use statecraft_run::host_signature::{RecordSigner, read_signatures};
use zeroize::Zeroizing;

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use crate::trust::{Outcome, parse_opts, refused, require};

/// The host directory's name under the user's home (spec 127 section 3.1).
pub use statecraft_home::home::HOST_DIR;
/// The file the host id is kept in: the UUID and one LF.
pub const HOST_ID_FILE: &str = "host-id";
/// The directory the key files are in.
pub const KEYS_DIR: &str = "keys";
/// The file naming the current key: the key id and one LF.
pub const CURRENT_FILE: &str = "current";

/// `host key init`'s usage line.
pub const INIT_USAGE: &str = "usage: host key init";
/// `host key show`'s usage line.
pub const SHOW_USAGE: &str = "usage: host key show";
/// `host key request`'s usage line.
pub const REQUEST_USAGE: &str = "usage: host key request --out <new-enrolment-request.cbor>";
/// `host key rotate`'s usage line.
pub const ROTATE_USAGE: &str = "usage: host key rotate";
/// `host key verify`'s usage line.
pub const VERIFY_USAGE: &str = "usage: host key verify <path>";

/// Where the host directory is for this process: `$HOME/.statecraft-host`.
/// With no `HOME` there is none, and nothing is signed.
pub fn host_dir() -> Option<PathBuf> {
    statecraft_home::home::host_directory()
}

fn keys_dir(host: &Path) -> PathBuf {
    host.join(KEYS_DIR)
}

fn seed_path(host: &Path, key_id: &str) -> PathBuf {
    keys_dir(host).join(format!("{key_id}.seed"))
}

/// The public record's path for a key id in a directory of key files.
pub(crate) fn public_file(keys: &Path, key_id: &str) -> PathBuf {
    keys.join(format!("{key_id}.public.json"))
}

// ---------------------------------------------------------------------------
// The public record
// ---------------------------------------------------------------------------

/// A key's public record, `<key-id>.public.json`: exactly
/// `{schema_version: 1, host_id, public_key, key_id, created}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicRecord {
    /// The host the key was generated for.
    pub host_id: String,
    /// The public key.
    pub public_key: PublicKey,
    /// When the key was generated, RFC 3339 UTC.
    pub created: String,
}

impl PublicRecord {
    /// The key id: BLAKE3-256 of the 32 public-key bytes, lowercase hex.
    pub fn key_id(&self) -> String {
        self.public_key.id().0.to_hex()
    }

    /// The file's bytes: the five members in the order the spec writes
    /// them, no insignificant whitespace, one LF. Every value is a UUID,
    /// lowercase hexadecimal, an integer or a timestamp this module wrote, so
    /// none needs a JSON escape.
    fn to_bytes(&self) -> Vec<u8> {
        format!(
            "{{\"schema_version\":1,\"host_id\":\"{}\",\"public_key\":\"{}\",\"key_id\":\"{}\",\"created\":\"{}\"}}\n",
            self.host_id,
            hex::encode(self.public_key.0),
            self.key_id(),
            self.created,
        )
        .into_bytes()
    }

    /// Read a record strictly: exactly the five members, a version of 1, a
    /// canonical host id, and a `key_id` derived from `public_key`.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let v: Value =
            serde_json::from_slice(bytes).map_err(|_| "the public record is not JSON")?;
        let m = v.as_object().ok_or("the public record is not an object")?;
        const MEMBERS: [&str; 5] = [
            "schema_version",
            "host_id",
            "public_key",
            "key_id",
            "created",
        ];
        if m.len() != MEMBERS.len() || MEMBERS.iter().any(|k| !m.contains_key(*k)) {
            return Err("the public record does not have exactly its five members".into());
        }
        if m["schema_version"].as_i64() != Some(1) {
            return Err("the public record's schema_version is not 1".into());
        }
        let text = |k: &str| {
            m[k].as_str()
                .ok_or_else(|| format!("the public record's {k} is not a string"))
        };
        let host_id = text("host_id")?.to_string();
        strict_host_id(&host_id).map_err(|_| "the public record's host_id is not a host id")?;
        let key = lower_hex(text("public_key")?, 32, "public_key")
            .map_err(|_| "the public record's public_key is not 64 lowercase hex")?;
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&key);
        let record = PublicRecord {
            host_id,
            public_key: PublicKey(public_key),
            created: text("created")?.to_string(),
        };
        if text("key_id")? != record.key_id() {
            return Err("the public record's key_id is not derived from its public_key".into());
        }
        Ok(record)
    }

    fn read(host: &Path, key_id: &str) -> Result<Self, String> {
        Self::read_in(&keys_dir(host), key_id)
    }

    /// Read the public record of `key_id` in a directory of key files.
    pub(crate) fn read_in(keys: &Path, key_id: &str) -> Result<Self, String> {
        let path = public_file(keys, key_id);
        let bytes = read_small(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let record = Self::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if record.key_id() != key_id {
            return Err(format!(
                "{}: the public record is for another key",
                path.display()
            ));
        }
        Ok(record)
    }
}

/// Read a regular, non-symlinked file of at most 4096 bytes.
pub(crate) fn read_small(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.kind().to_string())?;
    if meta.file_type().is_symlink() {
        return Err("is a symbolic link".into());
    }
    if !meta.is_file() {
        return Err("is not a regular file".into());
    }
    if meta.len() > 4096 {
        return Err("is larger than 4096 bytes".into());
    }
    std::fs::read(path).map_err(|e| e.kind().to_string())
}

/// The key id `current` names, or `None` when there is no current key.
fn current_key_id(host: &Path) -> Result<Option<String>, String> {
    current_key_id_in(&keys_dir(host))
}

/// The key id a directory's `current` names, or `None` when there is none.
pub(crate) fn current_key_id_in(keys: &Path) -> Result<Option<String>, String> {
    let path = keys.join(CURRENT_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {}", path.display(), e.kind())),
        Ok(_) => {}
    }
    let bytes = read_small(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let id = bytes
        .strip_suffix(b"\n")
        .and_then(|b| std::str::from_utf8(b).ok())
        .filter(|s| lower_hex(s, 32, "key id").is_ok())
        .ok_or_else(|| format!("{}: is not a key id and LF", path.display()))?;
    Ok(Some(id.to_string()))
}

// ---------------------------------------------------------------------------
// Loading the key (section 3.2 rule 3)
// ---------------------------------------------------------------------------

/// What the host directory holds for signing.
enum Current {
    /// No current key: nothing is signed and nothing is reported.
    Absent,
    /// A current key that must not be used, and why.
    Unusable(String),
    /// A usable key and the host id it signs for.
    Usable(Box<(Signer, String)>),
}

#[cfg(unix)]
pub(crate) fn owner_only_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let meta =
        std::fs::symlink_metadata(path).map_err(|e| format!("{}: {}", path.display(), e.kind()))?;
    if !meta.is_dir() {
        return Err(format!("{} is not a directory", path.display()));
    }
    if meta.mode() & 0o077 != 0 {
        return Err(format!(
            "{} has group or other permission bits",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn load_current(host: &Path) -> Current {
    use std::os::unix::fs::MetadataExt;
    let key_id = match current_key_id(host) {
        Ok(Some(id)) => id,
        Ok(None) => return Current::Absent,
        Err(why) => return Current::Unusable(why),
    };
    if let Err(why) = owner_only_dir(&keys_dir(host)) {
        return Current::Unusable(why);
    }
    let record = match PublicRecord::read(host, &key_id) {
        Ok(r) => r,
        Err(why) => return Current::Unusable(why),
    };
    let seed = seed_path(host, &key_id);
    // A seed with a second name is reachable by a path this directory's
    // permissions do not govern, so it is not used.
    match std::fs::symlink_metadata(&seed) {
        Ok(meta) if meta.is_file() && meta.nlink() != 1 => {
            return Current::Unusable(format!("seed file {}: is hard linked", seed.display()));
        }
        _ => {}
    }
    let signer = match crate::trust::load_seed(&seed) {
        Ok(s) => s,
        Err(answer) => return Current::Unusable(answer.summary),
    };
    if signer.public() != record.public_key {
        return Current::Unusable(format!(
            "seed file {}: is not the key its public record names",
            seed.display()
        ));
    }
    Current::Usable(Box::new((signer, record.host_id)))
}

#[cfg(not(unix))]
fn load_current(_host: &Path) -> Current {
    Current::Absent
}

// ---------------------------------------------------------------------------
// The signer
// ---------------------------------------------------------------------------

/// The process's record signer (spec 127 section 3.3): it loads the current
/// host key at most once, on the first append, and signs every record's line
/// bytes with it.
///
/// With no current key it signs nothing and says nothing. With a current key
/// that is unusable it signs nothing and reports `host-key-unusable` with the
/// reason on standard error, once; every append still succeeds, unsigned.
pub struct HostSigner {
    host: Option<PathBuf>,
    loaded: OnceLock<Option<(Signer, String)>>,
    write_reported: AtomicBool,
}

impl HostSigner {
    /// A signer over an explicit host directory, or none.
    pub fn new(host: Option<PathBuf>) -> Self {
        HostSigner {
            host,
            loaded: OnceLock::new(),
            write_reported: AtomicBool::new(false),
        }
    }

    /// Install the signer over this process's host directory. Reads nothing:
    /// the key is loaded by the first append.
    pub fn install_for_process() {
        statecraft_run::host_signature::install_signer(Arc::new(HostSigner::new(host_dir())));
    }

    fn key(&self) -> Option<&(Signer, String)> {
        self.loaded
            .get_or_init(|| match load_current(self.host.as_deref()?) {
                Current::Absent => None,
                Current::Unusable(why) => {
                    eprintln!("host-key-unusable: {why}; records are appended unsigned");
                    None
                }
                Current::Usable(key) => Some(*key),
            })
            .as_ref()
    }
}

impl RecordSigner for HostSigner {
    fn sign_record(&self, line: &[u8], record_hash: &str) -> Option<Vec<u8>> {
        let (signer, host_id) = self.key()?;
        HostSignatureLine::sign(
            signer,
            HostDomain::RunRecord,
            host_id,
            line,
            Some(record_hash),
        )
        .ok()
        .map(|l| l.to_bytes())
    }

    fn write_failed(&self, path: &Path, error: &std::io::Error) {
        if !self.write_reported.swap(true, Ordering::SeqCst) {
            eprintln!(
                "host-signature-unwritten: {}: {}; the record is appended unsigned",
                path.display(),
                error.kind()
            );
        }
    }
}

/// Sign a segment manifest's exact bytes under `host.run-record-segment`
/// (section 3.3 rule 2; spec 123 section 3.5): the signature line without
/// its newline, or `None` when this host has no usable current key. Never an
/// error and never reported: a segment with no signature is submitted
/// unsigned.
pub fn sign_segment(bytes: &[u8]) -> Option<Vec<u8>> {
    let Current::Usable(key) = load_current(&host_dir()?) else {
        return None;
    };
    let (signer, host_id) = *key;
    HostSignatureLine::sign(&signer, HostDomain::RunRecordSegment, &host_id, bytes, None)
        .ok()
        .map(|line| line.line_bytes())
}

/// The host id and the id of the current key, read from disk each
/// time: a rotation deletes the retired seed (spec 154 section 3.2).
pub(crate) fn current_identity_in(host: &Path) -> Result<(String, [u8; 32]), String> {
    match load_current(host) {
        Current::Absent => Err("this host has no signing key; `host key init` makes one".into()),
        Current::Unusable(why) => Err(why),
        Current::Usable(key) => Ok((key.1, key.0.public().id().0.0)),
    }
}

/// A request to the cell signed under `host.request` (spec 150 section 3.2):
/// the signed bytes, to be sent beside the request unchanged, and the
/// signature over them.
#[derive(Debug, Clone)]
pub struct SignedRequest {
    /// The canonical signed bytes.
    pub bytes: Vec<u8>,
    /// The host key's signature over them under `host.request`.
    pub signature: Signature,
}

impl SignedRequest {
    /// The value of the `Statecraft-Host-Request` header (spec 150).
    #[must_use]
    pub fn header(&self) -> String {
        statecraft_hosted::executions::host_request_value(&self.bytes, &self.signature.0)
    }
}

/// Sign a request with this host's current key under `host.request`, at the
/// current time with a fresh random nonce. `Ok(None)` when the host has no
/// current key. A current key that is unusable is an error: the request is
/// never sent unsigned in its place (spec 150 section 3.1 rule 3).
pub fn sign_request(
    method: &str,
    path: &str,
    body: &[u8],
    chain_digest: Option<[u8; 32]>,
) -> Result<Option<SignedRequest>, String> {
    let Some(host) = host_dir() else {
        return Ok(None);
    };
    sign_request_in(&host, method, path, body, chain_digest)
}

/// [`sign_request`], over an explicit host directory.
pub fn sign_request_in(
    host: &Path,
    method: &str,
    path: &str,
    body: &[u8],
    chain_digest: Option<[u8; 32]>,
) -> Result<Option<SignedRequest>, String> {
    let (signer, host_id) = match load_current(host) {
        Current::Absent => return Ok(None),
        Current::Unusable(why) => return Err(format!("host-key-unusable: {why}")),
        Current::Usable(key) => *key,
    };
    let mut nonce = [0u8; REQUEST_NONCE_BYTES];
    getrandom::getrandom(&mut nonce)
        .map_err(|e| format!("the operating system's random source is unavailable: {e}"))?;
    let request = HostRequest::new(
        method,
        path,
        body,
        &host_id,
        &signer.public(),
        unix_now().as_millis() as u64,
        nonce,
        chain_digest,
    )
    .map_err(|e| e.to_string())?;
    let signature = request.sign(&signer).map_err(|e| e.to_string())?;
    Ok(Some(SignedRequest {
        bytes: request.canonical_bytes(),
        signature,
    }))
}

// ---------------------------------------------------------------------------
// Writing a key
// ---------------------------------------------------------------------------

pub(crate) fn failed(summary: impl Into<String>, details: Value) -> Answer<Value> {
    Answer::new(details, Exit::Failed, summary).with_kind(ErrorKind::Io)
}

pub(crate) fn refuse(summary: impl Into<String>) -> Answer<Value> {
    refused(ErrorKind::Refused, summary, Value::Null)
}

#[cfg(not(unix))]
pub(crate) fn unsupported() -> Answer<Value> {
    refuse("the host key needs owner-only file permissions, which this platform does not provide")
}

/// The refusal a host verb gives where owner-only permissions are not
/// available.
pub fn refuse_unsupported() -> Answer<Value> {
    refuse(
        "the host directory needs owner-only file permissions, which this platform does not provide",
    )
}

pub(crate) fn no_arguments(rest: &[String], usage: &str) -> Result<(), String> {
    match rest.first() {
        Some(arg) => Err(format!("unexpected argument `{arg}`\n{usage}")),
        None => Ok(()),
    }
}

pub(crate) fn the_host_dir() -> Result<PathBuf, Answer<Value>> {
    host_dir().ok_or_else(|| {
        refused(
            ErrorKind::Config,
            "HOME is not set, so there is no host directory",
            Value::Null,
        )
    })
}

/// A directory that exists must be a directory with no group or other bits;
/// one that does not exist is created `0700`.
#[cfg(unix)]
pub(crate) fn ensure_owner_only_dir(path: &Path) -> Result<(), Answer<Value>> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::symlink_metadata(path) {
        Ok(_) => owner_only_dir(path).map_err(refuse),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::DirBuilder::new()
            .mode(0o700)
            .create(path)
            .and_then(|()| owner_only_dir(path).map_err(std::io::Error::other))
            .map_err(|e| failed(format!("{}: {e}", path.display()), Value::Null)),
        Err(e) => Err(failed(
            format!("{}: {}", path.display(), e.kind()),
            Value::Null,
        )),
    }
}

#[cfg(unix)]
pub(crate) fn create_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

pub(crate) fn sync_dir(path: &Path) -> std::io::Result<()> {
    std::fs::File::open(path)?.sync_all()
}

/// A new random UUID (version 4) in its canonical text form.
pub(crate) fn new_uuid() -> Result<String, getrandom::Error> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// The host id in `host-id`, or `None` when the file is absent. A file that
/// holds anything but one canonical host id and LF is refused, never replaced.
pub(crate) fn read_host_id(host: &Path) -> Result<Option<String>, Answer<Value>> {
    let path = host.join(HOST_ID_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(refuse(format!("{}: {}", path.display(), e.kind()))),
        Ok(_) => {}
    }
    let bytes = read_small(&path).map_err(|e| refuse(format!("{}: {e}", path.display())))?;
    bytes
        .strip_suffix(b"\n")
        .and_then(|b| std::str::from_utf8(b).ok())
        .filter(|s| strict_host_id(s).is_ok())
        .map(|s| Some(s.to_string()))
        .ok_or_else(|| {
            refuse(format!(
                "{}: is not a host id (a lowercase hyphenated UUID and LF)",
                path.display()
            ))
        })
}

/// The host id in `host-id`, generated once and written by exclusive
/// creation when the file is absent (spec 127 section 3.1; spec 121 section
/// 3.1). `host` must already be an owner-only directory.
#[cfg(unix)]
pub(crate) fn host_id_or_new(host: &Path) -> Result<String, Answer<Value>> {
    if let Some(id) = read_host_id(host)? {
        return Ok(id);
    }
    let id = new_uuid().map_err(|e| {
        failed(
            format!("the operating system's random source is unavailable: {e}"),
            Value::Null,
        )
    })?;
    let path = host.join(HOST_ID_FILE);
    create_new(&path, format!("{id}\n").as_bytes())
        .map_err(|e| failed(format!("{}: {e}", path.display()), Value::Null))?;
    Ok(id)
}

pub(crate) fn unix_now() -> std::time::Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

/// Generate a key and make it current: the seed and the public record by
/// exclusive creation, then `current` by rename, each flushed to disk.
#[cfg(unix)]
fn write_new_key(host: &Path, host_id: &str) -> Result<PublicRecord, Answer<Value>> {
    write_new_key_in(&keys_dir(host), host_id)
}

/// [`write_new_key`], in a named directory of key files: the host key's
/// `keys/` or the commit-signing key's `commit-keys/` (spec 150).
#[cfg(unix)]
pub(crate) fn write_new_key_in(keys: &Path, host_id: &str) -> Result<PublicRecord, Answer<Value>> {
    let keys = keys.to_path_buf();
    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(&mut seed[..]).map_err(|e| {
        failed(
            format!("the operating system's random source is unavailable: {e}"),
            Value::Null,
        )
    })?;
    let signer = Signer::from_seed(&seed);
    let record = PublicRecord {
        host_id: host_id.to_string(),
        public_key: signer.public(),
        created: statecraft_environment::time::rfc3339_utc(unix_now().as_secs() as i64),
    };
    drop(signer);
    let key_id = record.key_id();
    let seed_file = keys.join(format!("{key_id}.seed"));
    let public_file = public_file(&keys, &key_id);
    let current = keys.join(CURRENT_FILE);
    let staged = keys.join(format!("{CURRENT_FILE}.{}.new", std::process::id()));

    // The seed's text is encoded straight into a zeroizing buffer, so no
    // unwiped copy of it is made on the way to the file.
    let mut line = Zeroizing::new([0u8; 65]);
    hex::encode_to_slice(&seed[..], &mut line[..64]).expect("64 bytes hold 32 encoded");
    line[64] = b'\n';
    drop(seed);

    // A key that did not become current leaves nothing behind: a seed with
    // no public record and no `current` naming it would be key material no
    // verb reports. Each file is removed only if this call created it, and
    // the rename is the last step, so once it happened nothing is removed.
    let mut created: Vec<PathBuf> = Vec::new();
    let mut step = |path: &Path, bytes: &[u8]| -> std::io::Result<()> {
        let made = create_new(path, bytes);
        // Exclusive creation fails with `AlreadyExists` only for a file
        // that was there before; after any other failure the file may be
        // this call's, half written.
        if !matches!(&made, Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists) {
            created.push(path.to_path_buf());
        }
        made
    };
    let written = step(&seed_file, &line[..])
        .map_err(|e| (seed_file.as_path(), e))
        .and_then(|()| {
            step(&public_file, &record.to_bytes()).map_err(|e| (public_file.as_path(), e))
        })
        .and_then(|()| {
            step(&staged, format!("{key_id}\n").as_bytes()).map_err(|e| (current.as_path(), e))
        })
        .and_then(|()| std::fs::rename(&staged, &current).map_err(|e| (current.as_path(), e)));
    drop(line);
    if let Err((what, e)) = written {
        for path in created {
            let _ = std::fs::remove_file(path);
        }
        let _ = sync_dir(&keys);
        return Err(failed(
            format!(
                "{}: {e}; the current key is unchanged and no file of the new key is kept",
                what.display()
            ),
            Value::Null,
        ));
    }
    // The new key is current. A directory flush that fails now is reported,
    // and nothing is removed: the key the host will sign with must stay.
    sync_dir(&keys).map_err(|e| {
        failed(
            format!(
                "{}: the new key {key_id} is current, but the directory was not flushed: {e}",
                keys.display()
            ),
            Value::Null,
        )
    })?;
    Ok(record)
}

fn key_report(host: &Path, record: &PublicRecord) -> Value {
    json!({
        "hostDirectory": host.display().to_string(),
        "hostId": record.host_id,
        "keyId": record.key_id(),
        "publicKey": hex::encode(record.public_key.0),
        "created": record.created,
    })
}

// ---------------------------------------------------------------------------
// host key init
// ---------------------------------------------------------------------------

/// Generate the host's key. Refused when a current key exists, or when the
/// host directory or `keys/` exists with group or other permission bits.
pub fn init(rest: &[String]) -> Outcome {
    no_arguments(rest, INIT_USAGE)?;
    #[cfg(not(unix))]
    {
        Ok(unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| init_in(&host))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn init_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let keys = keys_dir(host);
    // Checked before anything is created, so a refusal writes nothing.
    for dir in [host, keys.as_path()] {
        if std::fs::symlink_metadata(dir).is_ok() {
            owner_only_dir(dir).map_err(refuse)?;
        }
    }
    if std::fs::symlink_metadata(keys.join(CURRENT_FILE)).is_ok() {
        return Err(refuse(format!(
            "a current host key exists in {}; `host key rotate` replaces it",
            keys.display()
        )));
    }
    ensure_owner_only_dir(host)?;
    ensure_owner_only_dir(&keys)?;
    let host_id = host_id_or_new(host)?;
    let record = write_new_key(host, &host_id)?;
    let summary = format!(
        "new host key {}\nhost id {}\nseed written to {} (owner-only)\n",
        record.key_id(),
        record.host_id,
        seed_path(host, &record.key_id()).display()
    );
    Ok(Answer::new(key_report(host, &record), Exit::Ok, summary))
}

// ---------------------------------------------------------------------------
// host key rotate
// ---------------------------------------------------------------------------

/// Make a new key current exactly as `init` does, then remove the retired
/// seed and keep its public record.
pub fn rotate(rest: &[String]) -> Outcome {
    no_arguments(rest, ROTATE_USAGE)?;
    #[cfg(not(unix))]
    {
        Ok(unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| rotate_in(&host))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn rotate_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let keys = keys_dir(host);
    let none = || {
        refuse(format!(
            "no current host key in {}; `host key init` creates one",
            keys.display()
        ))
    };
    if std::fs::symlink_metadata(&keys).is_err() {
        return Err(none());
    }
    owner_only_dir(host).map_err(refuse)?;
    owner_only_dir(&keys).map_err(refuse)?;
    let retired = current_key_id(host).map_err(refuse)?.ok_or_else(none)?;
    let host_id = read_host_id(host)?.ok_or_else(|| {
        refuse(format!(
            "{} does not exist",
            host.join(HOST_ID_FILE).display()
        ))
    })?;
    let record = write_new_key(host, &host_id)?;
    let mut report = key_report(host, &record);
    report["retiredKeyId"] = json!(retired);
    let retired_seed = seed_path(host, &retired);
    let removed = match std::fs::remove_file(&retired_seed) {
        Ok(()) => sync_dir(&keys),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    };
    if let Err(e) = removed {
        return Err(failed(
            format!(
                "the new key {} is current, but the retired seed {} was not removed: {e}; remove it by hand",
                record.key_id(),
                retired_seed.display()
            ),
            report,
        ));
    }
    let summary = format!(
        "new host key {}\nretired {retired}: its seed is removed and its public record kept\n",
        record.key_id()
    );
    Ok(Answer::new(report, Exit::Ok, summary))
}

// ---------------------------------------------------------------------------
// host key show
// ---------------------------------------------------------------------------

#[cfg(unix)]
fn mode_of(path: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|m| m.mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(_path: &Path) -> Option<u32> {
    None
}

pub(crate) fn mode_json(path: &Path) -> Value {
    match mode_of(path) {
        Some(mode) => json!({
            "path": path.display().to_string(),
            "mode": format!("{mode:04o}"),
            "ownerOnly": mode & 0o077 == 0,
        }),
        None => json!({ "path": path.display().to_string(), "mode": null, "ownerOnly": false }),
    }
}

/// The key ids of every public record in `keys/` except `current`'s.
fn retired_key_ids(host: &Path, current: Option<&str>) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(keys_dir(host))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".public.json")?;
            (lower_hex(id, 32, "key id").is_ok() && Some(id) != current).then(|| id.to_string())
        })
        .collect();
    ids.sort();
    ids
}

/// Answer the current key from its public record and the file modes. The
/// seed is never opened.
pub fn show(rest: &[String]) -> Outcome {
    no_arguments(rest, SHOW_USAGE)?;
    Ok(the_host_dir()
        .and_then(|host| show_in(&host))
        .unwrap_or_else(|a| a))
}

fn show_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let current = current_key_id(host).map_err(refuse)?;
    let retired = retired_key_ids(host, current.as_deref());
    let Some(key_id) = current else {
        return Ok(Answer::new(
            json!({
                "hostDirectory": host.display().to_string(),
                "current": null,
                "retiredKeyIds": retired,
            }),
            Exit::Ok,
            format!("no host key in {}\n", keys_dir(host).display()),
        ));
    };
    let record = PublicRecord::read(host, &key_id).map_err(refuse)?;
    let mut current = key_report(host, &record);
    current
        .as_object_mut()
        .expect("an object")
        .remove("hostDirectory");
    let seed = mode_json(&seed_path(host, &key_id));
    let keys = mode_json(&keys_dir(host));
    let summary = format!(
        "host key {}\nhost id {}\ncreated {}\nseed file mode {}, keys directory mode {}\n",
        key_id,
        record.host_id,
        record.created,
        seed["mode"].as_str().unwrap_or("absent"),
        keys["mode"].as_str().unwrap_or("absent"),
    );
    Ok(Answer::new(
        json!({
            "hostDirectory": host.display().to_string(),
            "current": current,
            "seedFile": seed,
            "keysDirectory": keys,
            "retiredKeyIds": retired,
        }),
        Exit::Ok,
        summary,
    ))
}

// ---------------------------------------------------------------------------
// host key request
// ---------------------------------------------------------------------------

/// Write the current key's enrolment payload, with `not_before` the current
/// time, to `--out` by exclusive creation, and answer its payload digest. It
/// reads the public record and never the seed.
pub fn request(rest: &[String]) -> Outcome {
    let o = parse_opts(rest, &["out"], &[], REQUEST_USAGE)?;
    require(&o, &["out"], REQUEST_USAGE)?;
    let out = o.path("out").expect("required");
    #[cfg(not(unix))]
    {
        let _ = out;
        Ok(unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| request_in(&host, &out))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn request_in(host: &Path, out: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let key_id = current_key_id(host).map_err(refuse)?.ok_or_else(|| {
        refuse(format!(
            "no current host key in {}; `host key init` creates one",
            keys_dir(host).display()
        ))
    })?;
    let record = PublicRecord::read(host, &key_id).map_err(refuse)?;
    let enrolment = HostEnrolment {
        host_id: record.host_id.clone(),
        public_key: record.public_key,
        not_before: Hlc::new(unix_now().as_millis() as u64, 0),
        not_after: None,
    };
    enrolment
        .validate()
        .map_err(|e| crate::trust::envelope_refusal("the enrolment payload", &e))?;
    let bytes = enrolment.canonical_bytes();
    crate::trust::check_new_output(out, "--out")?;
    crate::trust::create_new(out, &bytes, 0o644).map_err(|e| {
        failed(
            format!("--out {}: {e}; nothing was written", out.display()),
            Value::Null,
        )
    })?;
    let digest = Hash::of(&bytes).to_hex();
    let report = json!({
        "kind": "host-enrolment",
        "hostId": record.host_id,
        "keyId": key_id,
        "publicKey": hex::encode(record.public_key.0),
        "scope": "host",
        "notBefore": { "physical": enrolment.not_before.physical, "logical": enrolment.not_before.logical },
        "payloadDigest": digest,
        "requestFile": out.display().to_string(),
    });
    let summary = format!(
        "host enrolment request for key {key_id}, host id {}\npayload digest: {digest}\nwritten to {}\n",
        record.host_id,
        out.display()
    );
    Ok(Answer::new(report, Exit::Ok, summary))
}

// ---------------------------------------------------------------------------
// host key verify
// ---------------------------------------------------------------------------

/// Apply the envelope crate's verifier to one chain on this host, with no
/// root set (spec 127 section 3.6). `target` is the repository's root as its
/// records are keyed. A failing record is a finding; an unsigned record and
/// an orphan line are reported and are never an error.
pub fn verify(home: &Path, target: &Path) -> Answer<Value> {
    let report = match read_signatures(home, target, None) {
        Ok(r) => r,
        Err(e) => {
            return failed(
                format!("the records of {}: {e}", target.display()),
                Value::Null,
            );
        }
    };
    let (mut pass, mut fail, mut unsigned) = (0usize, 0usize, 0usize);
    let mut failing = Vec::new();
    let records: Vec<Value> = report
        .records
        .iter()
        .map(|r| {
            match r.verdict.signature {
                SignatureStatus::Pass => pass += 1,
                SignatureStatus::Unsigned => unsigned += 1,
                _ => {
                    fail += 1;
                    failing.push(format!(
                        "  record {} {}: {}\n",
                        r.index,
                        r.record_hash,
                        r.verdict.reason.unwrap_or("fail")
                    ));
                }
            }
            json!({
                "index": r.index,
                "recordHash": r.record_hash,
                "signature": r.verdict.signature,
                "issuerTrust": r.verdict.issuer_trust,
                "reason": r.verdict.reason,
            })
        })
        .collect();
    let mut summary = format!(
        "{} record(s): {pass} signed and passing, {fail} failing, {unsigned} unsigned; {} orphan signature line(s)\n",
        records.len(),
        report.orphans
    );
    for line in &failing {
        summary.push_str(line);
    }
    let exit = if fail == 0 { Exit::Ok } else { Exit::Finding };
    Answer::new(
        json!({
            "target": target.display().to_string(),
            "records": records,
            "totals": { "pass": pass, "fail": fail, "unsigned": unsigned, "orphan": report.orphans },
        }),
        exit,
        summary,
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A key that cannot become current leaves no file of its own: here the
    /// staged `current` cannot be created, after the seed and the public
    /// record were written.
    #[test]
    fn a_key_that_does_not_become_current_leaves_no_seed_behind() {
        let dir = tempfile::tempdir().unwrap();
        let host = dir.path().join(HOST_DIR);
        ensure_owner_only_dir(&host).unwrap();
        ensure_owner_only_dir(&keys_dir(&host)).unwrap();
        // Something that was there before, under the name the staged file
        // takes: exclusive creation refuses it, and it is not this call's.
        let staged = keys_dir(&host).join(format!("{CURRENT_FILE}.{}.new", std::process::id()));
        std::fs::create_dir(&staged).unwrap();

        let answer = write_new_key(&host, "0190a7c4-5b1e-4c3a-9d2f-4e6a8b0c1d2e").unwrap_err();
        assert_eq!(answer.exit, Exit::Failed);
        let left: Vec<String> = std::fs::read_dir(keys_dir(&host))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, vec![staged.file_name().unwrap().to_string_lossy()]);
        assert!(staged.is_dir(), "what was there before is not removed");
    }
}
