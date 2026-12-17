//! The commit-signing key: its custody, the `host commit-key` verbs, and the
//! signing step of the verb that writes the agent branch (spec 150 section
//! 3.3, amending specs 127 and 006).
//!
//! The key is a separate Ed25519 key, generated from the operating system's
//! random source, never derived from the host seed and never stored as it.
//! It lives beside the host key in the host directory, under spec 127's
//! custody rules: `~/.statecraft-host/commit-keys/<key-id>.seed` by
//! exclusive creation, mode 0600, in a 0700 directory, with a public record
//! and a `current` file of the same shapes as the host key's. The protected
//! set keeps the whole host directory from a supervised process.
//!
//! It signs one thing: an agent-branch commit, in Git's SSH signature
//! format, when `land open` writes it (spec 150 section 5, items 4 and 5).
//! The format and the verifier are the envelope crate's.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{CommitKeyEnrolment, SCOPE_COMMIT, sign_commit};
use statecraft_envelope::sign::{CommitSigner, PublicKey};
use statecraft_land::deliver::{self, CommitError};

use crate::exit::Exit;
use crate::host_key::{self, CURRENT_FILE, KEYS_DIR, PublicRecord};
use crate::render::Answer;
use crate::trust::{Outcome, parse_opts, require};

/// The directory the commit-signing key files are in, in the host directory.
pub const COMMIT_KEYS_DIR: &str = "commit-keys";

/// `host commit-key init`'s usage line.
pub const INIT_USAGE: &str = "usage: host commit-key init";
/// `host commit-key show`'s usage line.
pub const SHOW_USAGE: &str = "usage: host commit-key show";
/// `host commit-key request`'s usage line.
pub const REQUEST_USAGE: &str =
    "usage: host commit-key request --out <new-commit-key-enrolment-request.cbor>";

fn commit_keys_dir(host: &Path) -> PathBuf {
    host.join(COMMIT_KEYS_DIR)
}

fn seed_file(keys: &Path, key_id: &str) -> PathBuf {
    keys.join(format!("{key_id}.seed"))
}

// ---------------------------------------------------------------------------
// Loading the key
// ---------------------------------------------------------------------------

/// What the host directory holds for commit signing.
pub enum Loaded {
    /// No current commit-signing key.
    Absent,
    /// A current key that must not be used, and why.
    Unusable(String),
    /// A usable key and the host id it signs for.
    Usable(Box<(CommitSigner, String)>),
}

/// The public keys of every host key record in `keys/`, current or retired.
fn host_public_keys(host: &Path) -> Vec<PublicKey> {
    let keys = host.join(KEYS_DIR);
    std::fs::read_dir(&keys)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".public.json")?;
            PublicRecord::read_in(&keys, id).ok().map(|r| r.public_key)
        })
        .collect()
}

/// Load the current commit-signing key from `host` by spec 127's usability
/// rules: an owner-only directory, a public record for the key `current`
/// names, a seed that is a regular owner-only file with one name and is the
/// key its record names. A key that is any host key of this host is refused
/// too: the host key never signs a commit.
#[cfg(unix)]
pub fn load(host: &Path) -> Loaded {
    use std::os::unix::fs::MetadataExt;
    let keys = commit_keys_dir(host);
    let key_id = match host_key::current_key_id_in(&keys) {
        Ok(Some(id)) => id,
        Ok(None) => return Loaded::Absent,
        Err(why) => return Loaded::Unusable(why),
    };
    if let Err(why) = host_key::owner_only_dir(&keys) {
        return Loaded::Unusable(why);
    }
    let record = match PublicRecord::read_in(&keys, &key_id) {
        Ok(r) => r,
        Err(why) => return Loaded::Unusable(why),
    };
    let seed = seed_file(&keys, &key_id);
    match std::fs::symlink_metadata(&seed) {
        Ok(meta) if meta.is_file() && meta.nlink() != 1 => {
            return Loaded::Unusable(format!("seed file {}: is hard linked", seed.display()));
        }
        _ => {}
    }
    let signer = match crate::trust::load_seed_bytes(&seed) {
        Ok(bytes) => CommitSigner::from_seed(&bytes),
        Err(answer) => return Loaded::Unusable(answer.summary),
    };
    if signer.public() != record.public_key {
        return Loaded::Unusable(format!(
            "seed file {}: is not the key its public record names",
            seed.display()
        ));
    }
    if host_public_keys(host).contains(&record.public_key) {
        return Loaded::Unusable(format!(
            "commit-signing key {key_id} is a host key; the host key never signs a commit"
        ));
    }
    Loaded::Usable(Box::new((signer, record.host_id)))
}

#[cfg(not(unix))]
pub fn load(_host: &Path) -> Loaded {
    Loaded::Absent
}

// ---------------------------------------------------------------------------
// The signing step
// ---------------------------------------------------------------------------

fn git_object(root: &Path, commit: &str) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(["cat-file", "commit", commit])
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "could not execute git".to_string())?;
    if !out.status.success() {
        return Err(format!("git cat-file commit {commit} failed"));
    }
    Ok(out.stdout)
}

fn write_object(root: &Path, object: &[u8]) -> Result<String, String> {
    use std::io::Write;
    let mut child = Command::new("git")
        .args(["hash-object", "-t", "commit", "-w", "--stdin"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "could not execute git".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(object).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("git hash-object could not write the signed commit".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// One commit of `tree` on `parent` that Git does not sign, whatever the
/// operator's `commit.gpgSign` says: the commit-signing key signs it next.
fn unsigned_commit(
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
) -> Result<String, CommitError> {
    use std::io::Write;
    let failed = |e: String| CommitError::Failed(e);
    let mut child = Command::new("git")
        .args(["commit-tree", "--no-gpg-sign", tree, "-p", parent])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed("could not execute git".into()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(message.as_bytes())
            .map_err(|e| failed(e.to_string()))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| failed(e.to_string()))?;
    if !out.status.success() {
        return Err(failed("git commit-tree failed".into()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Sign the unsigned commit `commit` in the repository at `root` with
/// `signer`: the same object with the `gpgsig` header Git writes, stored as
/// a new commit. Answers the signed commit; the unsigned one is left
/// unreferenced. The written object is read back and compared.
pub fn sign_with(signer: &CommitSigner, root: &Path, commit: &str) -> Result<String, String> {
    let object = git_object(root, commit)?;
    let signed = sign_commit(signer, &object).map_err(|e| e.to_string())?;
    let made = write_object(root, &signed)?;
    if git_object(root, &made)? != signed {
        return Err(format!(
            "the signed commit {made} is not the object written"
        ));
    }
    Ok(made)
}

/// One commit on the agent branch, as `land open` writes it (spec 150
/// section 3.3 rule 3 and section 5 item 5), with the commit-signing key in
/// `host`, or `None` for no host directory.
///
/// With a usable current commit-signing key, the commit is written unsigned
/// and then signed by that key only, whatever `signed` asks: Git's own
/// signing is not used. With none, the commit is spec 082's, signed by Git
/// when `signed` asks. With a current key that is unusable, nothing is
/// written: the commit is never made unsigned in its place.
///
/// # Errors
///
/// [`CommitError::Unsigned`] for an unusable key or a failed signing step,
/// [`CommitError::Failed`] for a failed commit.
pub fn delivery_commit_in(
    host: Option<&Path>,
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    signed: bool,
) -> Result<String, CommitError> {
    match host.map_or(Loaded::Absent, load) {
        Loaded::Absent => deliver::commit(root, tree, parent, message, signed),
        Loaded::Unusable(why) => Err(CommitError::Unsigned(format!(
            "commit-key-unusable: {why}; no commit is written"
        ))),
        Loaded::Usable(key) => {
            let (signer, _) = *key;
            let unsigned = unsigned_commit(root, tree, parent, message)?;
            sign_with(&signer, root, &unsigned).map_err(CommitError::Unsigned)
        }
    }
}

/// [`delivery_commit_in`] over this process's host directory.
///
/// # Errors
///
/// As [`delivery_commit_in`].
pub fn delivery_commit(
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    signed: bool,
) -> Result<String, CommitError> {
    delivery_commit_in(
        host_key::host_dir().as_deref(),
        root,
        tree,
        parent,
        message,
        signed,
    )
}

// ---------------------------------------------------------------------------
// The verbs
// ---------------------------------------------------------------------------

fn report(host: &Path, record: &PublicRecord) -> Value {
    json!({
        "hostDirectory": host.display().to_string(),
        "hostId": record.host_id,
        "keyId": record.key_id(),
        "publicKey": hex::encode(record.public_key.0),
        "sshPublicKey": statecraft_envelope::host::ssh_public_key(&record.public_key),
        "created": record.created,
    })
}

/// Generate the host's commit-signing key and make it current. Refused when
/// the host has no host id (run `host key init` first), when a current
/// commit-signing key exists, or when the host directory or `commit-keys/`
/// exists with group or other permission bits.
pub fn init(rest: &[String]) -> Outcome {
    host_key::no_arguments(rest, INIT_USAGE)?;
    #[cfg(not(unix))]
    {
        Ok(host_key::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(host_key::the_host_dir()
            .and_then(|host| init_in(&host))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn init_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let keys = commit_keys_dir(host);
    for dir in [host, keys.as_path()] {
        if std::fs::symlink_metadata(dir).is_ok() {
            host_key::owner_only_dir(dir).map_err(host_key::refuse)?;
        }
    }
    if std::fs::symlink_metadata(keys.join(CURRENT_FILE)).is_ok() {
        return Err(host_key::refuse(format!(
            "a current commit-signing key exists in {}",
            keys.display()
        )));
    }
    let host_id = host_key::read_host_id(host)?.ok_or_else(|| {
        host_key::refuse(format!(
            "{} has no host id; `host key init` creates one",
            host.display()
        ))
    })?;
    host_key::ensure_owner_only_dir(&keys)?;
    let record = host_key::write_new_key_in(&keys, &host_id)?;
    let summary = format!(
        "new commit-signing key {}\nhost id {}\nseed written to {} (owner-only)\n",
        record.key_id(),
        record.host_id,
        seed_file(&keys, &record.key_id()).display()
    );
    Ok(Answer::new(report(host, &record), Exit::Ok, summary))
}

/// Answer the current commit-signing key from its public record and the file
/// modes, and whether it is usable. The seed is opened only to check that it
/// is the key its record names, and nothing of it is reported.
pub fn show(rest: &[String]) -> Outcome {
    host_key::no_arguments(rest, SHOW_USAGE)?;
    Ok(host_key::the_host_dir()
        .and_then(|host| show_in(&host))
        .unwrap_or_else(|a| a))
}

fn show_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let keys = commit_keys_dir(host);
    let Some(key_id) = host_key::current_key_id_in(&keys).map_err(host_key::refuse)? else {
        return Ok(Answer::new(
            json!({ "hostDirectory": host.display().to_string(), "current": null }),
            Exit::Ok,
            format!("no commit-signing key in {}\n", keys.display()),
        ));
    };
    let record = PublicRecord::read_in(&keys, &key_id).map_err(host_key::refuse)?;
    let mut current = report(host, &record);
    current
        .as_object_mut()
        .expect("an object")
        .remove("hostDirectory");
    let (usable, why) = match load(host) {
        Loaded::Usable(_) => (true, None),
        Loaded::Unusable(why) => (false, Some(why)),
        // The key named a moment ago is gone: report that, never a key
        // record beside "no current key".
        Loaded::Absent => (
            false,
            Some("the current key changed while it was read".to_string()),
        ),
    };
    let seed = host_key::mode_json(&seed_file(&keys, &key_id));
    let dir = host_key::mode_json(&keys);
    let summary = format!(
        "commit-signing key {key_id}\nhost id {}\nusable: {}\n",
        record.host_id,
        why.as_deref().unwrap_or("yes")
    );
    Ok(Answer::new(
        json!({
            "hostDirectory": host.display().to_string(),
            "current": current,
            "usable": usable,
            "unusableReason": why,
            "seedFile": seed,
            "keysDirectory": dir,
        }),
        Exit::Ok,
        summary,
    ))
}

/// Write the current commit-signing key's enrolment payload, scope `commit`,
/// with `not_before` the current time, to `--out` by exclusive creation, and
/// answer its payload digest. It reads the public record and never the seed.
pub fn request(rest: &[String]) -> Outcome {
    let o = parse_opts(rest, &["out"], &[], REQUEST_USAGE)?;
    require(&o, &["out"], REQUEST_USAGE)?;
    let out = o.path("out").expect("required");
    #[cfg(not(unix))]
    {
        let _ = out;
        Ok(host_key::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(host_key::the_host_dir()
            .and_then(|host| request_in(&host, &out))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn request_in(host: &Path, out: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let keys = commit_keys_dir(host);
    let key_id = host_key::current_key_id_in(&keys)
        .map_err(host_key::refuse)?
        .ok_or_else(|| {
            host_key::refuse(format!(
                "no current commit-signing key in {}; `host commit-key init` creates one",
                keys.display()
            ))
        })?;
    let record = PublicRecord::read_in(&keys, &key_id).map_err(host_key::refuse)?;
    if host_public_keys(host).contains(&record.public_key) {
        return Err(host_key::refuse(format!(
            "commit-signing key {key_id} is a host key and is never enrolled as a commit key"
        )));
    }
    let enrolment = CommitKeyEnrolment {
        host_id: record.host_id.clone(),
        public_key: record.public_key,
        not_before: Hlc::new(host_key::unix_now().as_millis() as u64, 0),
        not_after: None,
    };
    enrolment
        .validate()
        .map_err(|e| crate::trust::envelope_refusal("the enrolment payload", &e))?;
    let bytes = enrolment.canonical_bytes();
    crate::trust::check_new_output(out, "--out")?;
    crate::trust::create_new(out, &bytes, 0o644).map_err(|e| {
        host_key::failed(
            format!("--out {}: {e}; nothing was written", out.display()),
            Value::Null,
        )
    })?;
    let digest = statecraft_envelope::hash::Hash::of(&bytes).to_hex();
    let value = json!({
        "kind": "commit-key-enrolment",
        "hostId": record.host_id,
        "keyId": key_id,
        "publicKey": hex::encode(record.public_key.0),
        "scope": SCOPE_COMMIT,
        "notBefore": { "physical": enrolment.not_before.physical, "logical": enrolment.not_before.logical },
        "payloadDigest": digest,
        "requestFile": out.display().to_string(),
    });
    let summary = format!(
        "commit-key enrolment request for key {key_id}, host id {}\npayload digest: {digest}\nwritten to {}\n",
        record.host_id,
        out.display()
    );
    Ok(Answer::new(value, Exit::Ok, summary))
}
