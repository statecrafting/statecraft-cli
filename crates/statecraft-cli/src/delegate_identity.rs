//! The two secrets of a machine that is to decide for a person, and the
//! `delegate identity` verbs (spec 224 sections 3.1 and 3.2).
//!
//! The client secret signs the machine in, and the signing key signs its acts.
//! Each is kept in a file of its own in `~/.statecraft-host/delegate/`, by the
//! rules spec 127 section 3.2 has for the host key. Both are held only in
//! zeroizing buffers and the signer, and no answer or message has a byte of
//! either.
//!
//! No verb of this release decides with them.

#![cfg_attr(not(unix), allow(dead_code))]

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use statecraft_envelope::sign::{PublicKey, Signer};
use zeroize::Zeroizing;

use crate::exit::Exit;
use crate::host_key::{self, failed, refuse, the_host_dir};
use crate::render::Answer;
use crate::trust::{Outcome, parse_opts, require};

/// The directory of the two files, in the host directory.
pub const DELEGATE_DIR: &str = "delegate";
/// The suffix of the file with the client secret.
const SECRET: &str = ".secret";
/// The suffix of the file with the signing key's seed.
const SEED: &str = ".seed";
/// The most bytes of a client secret.
const SECRET_MAX: usize = 1024;
/// The word for a signing key that is the host's own.
pub const KEY_IS_HOST_KEY: &str = "delegate-key-is-host-key";

/// What every answer about a key says of it.
const DECIDES_NOTHING: &str = "the key decides nothing yet: no verb of this release decides";

/// `delegate identity init`'s usage line.
pub const INIT_USAGE: &str =
    "usage: delegate identity init --client <id>   (the client secret is read from standard input)";
/// `delegate identity show`'s usage line.
pub const SHOW_USAGE: &str = "usage: delegate identity show";
/// `delegate identity remove`'s usage line.
pub const REMOVE_USAGE: &str = "usage: delegate identity remove";

/// Whether `id` is a client id this product takes: 2 to 128 characters, lower
/// case letters, digits, `.`, `_` and `-`, the first a letter or a digit.
///
/// The id is a file's name. Two ids that differ in case alone would be one file
/// on many computers, and a first `.` or `-` is read as something else.
#[must_use]
pub fn is_client_id(id: &str) -> bool {
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (2..=128).contains(&id.len())
        && id.as_bytes().first().is_some_and(plain)
        && id
            .bytes()
            .all(|b| plain(&b) || matches!(b, b'.' | b'_' | b'-'))
}

fn file(dir: &Path, client: &str, suffix: &str) -> PathBuf {
    dir.join(format!("{client}{suffix}"))
}

/// The clients of which the directory holds a file, in order. A name that is
/// no client's is passed over: other files of the machine are kept here too.
fn clients(dir: &Path) -> Result<Vec<String>, Answer<Value>> {
    let unread = |e: std::io::Error| failed(format!("{}: {e}", dir.display()), Value::Null);
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unread(e)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let name = entry.map_err(unread)?.file_name();
        let client = name
            .to_str()
            .and_then(|n| n.strip_suffix(SECRET).or_else(|| n.strip_suffix(SEED)));
        if let Some(client) = client.filter(|c| is_client_id(c)) {
            found.push(client.to_string());
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

/// A secret as it was given: one line of visible ASCII, with or without its
/// newline. The message never has a byte of it.
fn secret_in(given: &[u8]) -> Result<&[u8], &'static str> {
    let line = given.strip_suffix(b"\n").unwrap_or(given);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    match line.len() {
        0 => Err("is empty"),
        n if n > SECRET_MAX => Err("is larger than 1024 bytes"),
        _ if !line.iter().all(u8::is_ascii_graphic) => {
            Err("is not one line of visible ASCII characters")
        }
        _ => Ok(line),
    }
}

/// Refuse a file that has a second name: this directory does not govern who
/// reads it there.
#[cfg(unix)]
fn one_name(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.nlink() != 1 => {
            Err(format!("{}: is hard linked", path.display()))
        }
        _ => Ok(()),
    }
}

/// The client secret of `client`, from a file of its own that only its owner
/// reads.
#[cfg(unix)]
fn load_secret(dir: &Path, client: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    use std::os::unix::fs::MetadataExt;
    let path = file(dir, client, SECRET);
    let why = |e: &str| format!("{}: {e}", path.display());
    let io = |e: std::io::Error| why(&e.kind().to_string());
    let meta = std::fs::symlink_metadata(&path).map_err(io)?;
    if !meta.is_file() {
        return Err(why("is not a regular file"));
    }
    one_name(&path)?;
    if meta.mode() & 0o077 != 0 {
        return Err(why("is readable or writable by others"));
    }
    let mut opened = std::fs::File::open(&path).map_err(io)?;
    let now = opened.metadata().map_err(io)?;
    if (now.dev(), now.ino()) != (meta.dev(), meta.ino()) {
        return Err(why("changed while it was being opened"));
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(SECRET_MAX + 4));
    Read::by_ref(&mut opened)
        .take(SECRET_MAX as u64 + 3)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    let secret = Zeroizing::new(secret_in(&bytes).map_err(why)?.to_vec());
    Ok(secret)
}

/// The signing key of `client`, which is never the host's own.
#[cfg(unix)]
fn load_key(host: &Path, client: &str) -> Result<Signer, String> {
    let seed = file(&host.join(DELEGATE_DIR), client, SEED);
    one_name(&seed)?;
    let signer = crate::trust::load_seed(&seed).map_err(|a| a.summary)?;
    if is_host_key(host, &signer.public()) {
        return Err(format!("{KEY_IS_HOST_KEY}: {}", seed.display()));
    }
    Ok(signer)
}

/// Whether `key` is this host's, the one in use or one it had: each has a
/// public record in `keys/`.
fn is_host_key(host: &Path, key: &PublicKey) -> bool {
    let keys = host.join(host_key::KEYS_DIR);
    std::fs::symlink_metadata(host_key::public_file(&keys, &key.id().0.to_hex())).is_ok()
}

/// The public half, as the grant takes it, and the key's id beside it.
fn public_half(client: &str, key: &PublicKey) -> Value {
    json!({
        "client": client,
        "publicKey": hex::encode(key.0),
        "keyId": key.id().0.to_hex(),
        "decides": false,
    })
}

fn public_text(client: &str, key: &PublicKey) -> String {
    format!(
        "client     {client}\npublic key {}   (for the grant)\nkey id     {}\n{DECIDES_NOTHING}\n",
        hex::encode(key.0),
        key.id().0.to_hex()
    )
}

/// Keep the client secret from standard input and make the signing key.
/// Refused while this host holds either file of any client.
pub fn init(rest: &[String]) -> Outcome {
    let o = parse_opts(rest, &["client"], &[], INIT_USAGE)?;
    require(&o, &["client"], INIT_USAGE)?;
    let client = o.get("client").expect("required").to_string();
    if !is_client_id(&client) {
        return Err(format!(
            "--client is 2 to 128 lower case letters, digits, `.`, `_` and `-`, and starts with a \
             letter or a digit\n{INIT_USAGE}"
        ));
    }
    #[cfg(not(unix))]
    {
        Ok(host_key::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| init_in(&host, &client, &mut std::io::stdin()))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn init_in(
    host: &Path,
    client: &str,
    input: &mut dyn Read,
) -> Result<Answer<Value>, Answer<Value>> {
    let dir = host.join(DELEGATE_DIR);
    // Checked before anything is read or created, so a refusal writes nothing.
    for path in [host, dir.as_path()] {
        if std::fs::symlink_metadata(path).is_ok() {
            host_key::owner_only_dir(path).map_err(refuse)?;
        }
    }
    if let Some(held) = clients(&dir)?.first() {
        return Err(refuse(format!(
            "{} holds the identity of `{held}`; `delegate identity remove` deletes it",
            dir.display()
        )));
    }
    let mut given = Zeroizing::new(Vec::with_capacity(SECRET_MAX + 4));
    input
        .take(SECRET_MAX as u64 + 3)
        .read_to_end(&mut given)
        .map_err(|_| failed("standard input could not be read", Value::Null))?;
    let secret = secret_in(&given)
        .map_err(|why| refuse(format!("the client secret on standard input {why}")))?;

    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(&mut seed[..]).map_err(|e| {
        failed(
            format!("the operating system's random source is unavailable: {e}"),
            Value::Null,
        )
    })?;
    let key = Signer::from_seed(&seed).public();
    let mut seed_line = Zeroizing::new([b'\n'; 65]);
    hex::encode_to_slice(&seed[..], &mut seed_line[..64]).expect("64 bytes hold 32 encoded");
    let mut secret_line = Zeroizing::new(Vec::with_capacity(secret.len() + 1));
    secret_line.extend_from_slice(secret);
    secret_line.push(b'\n');

    host_key::ensure_owner_only_dir(host)?;
    host_key::ensure_owner_only_dir(&dir)?;
    // Both or neither. A file that was there before is never removed: exclusive
    // creation fails on it with `AlreadyExists`.
    let mut made: Vec<PathBuf> = Vec::new();
    for (suffix, bytes) in [(SEED, &seed_line[..]), (SECRET, &secret_line[..])] {
        let path = file(&dir, client, suffix);
        let written = host_key::create_new(&path, bytes);
        if !matches!(&written, Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists) {
            made.push(path.clone());
        }
        if let Err(e) = written {
            let left: Vec<String> = made
                .iter()
                .filter(|p| std::fs::remove_file(p).is_err() && p.exists())
                .map(|p| p.display().to_string())
                .collect();
            let kept = if left.is_empty() {
                "nothing of the new identity is kept".to_string()
            } else {
                format!("remove by hand: {}", left.join(", "))
            };
            return Err(failed(
                format!("{}: {e}; {kept}", path.display()),
                Value::Null,
            ));
        }
    }
    host_key::sync_dir(&dir).map_err(|e| {
        failed(
            format!(
                "{}: both files are written, but the directory was not flushed: {e}",
                dir.display()
            ),
            public_half(client, &key),
        )
    })?;
    Ok(Answer::new(
        public_half(client, &key),
        Exit::Ok,
        public_text(client, &key),
    ))
}

/// The client id, the public key and whether both files are usable. A file that
/// is not usable is a finding.
pub fn show(rest: &[String]) -> Outcome {
    host_key::no_arguments(rest, SHOW_USAGE)?;
    #[cfg(not(unix))]
    {
        Ok(host_key::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| show_in(&host))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn show_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let dir = host.join(DELEGATE_DIR);
    let held = clients(&dir)?;
    if held.is_empty() {
        return Ok(Answer::new(
            json!({"identities": []}),
            Exit::Ok,
            format!("no machine identity in {}\n", dir.display()),
        ));
    }
    let places = host_key::owner_only_dir(host).and_then(|()| host_key::owner_only_dir(&dir));
    let mut usable = held.len() == 1 && places.is_ok();
    let mut summary = String::new();
    if let Err(why) = &places {
        summary.push_str(&format!("not usable: {why}\n"));
    }
    if held.len() > 1 {
        summary.push_str("not usable: this host holds files of more than one client\n");
    }
    let mut identities = Vec::new();
    for client in &held {
        // A directory that others can write to governs nothing below it, and a
        // key there is not read.
        let key = places.clone().and_then(|()| load_key(host, client));
        let secret = places.clone().and_then(|()| load_secret(&dir, client));
        let state = |why: Option<&String>| json!({"usable": why.is_none(), "reason": why});
        let mut shown = match &key {
            Ok(key) => {
                summary.push_str(&public_text(client, &key.public()));
                public_half(client, &key.public())
            }
            Err(_) => {
                summary.push_str(&format!("client     {client}\n"));
                json!({"client": client, "publicKey": null, "keyId": null, "decides": false})
            }
        };
        shown["signingKey"] = state(key.as_ref().err());
        shown["clientSecret"] = state(secret.as_ref().err());
        if places.is_ok() {
            for why in [key.as_ref().err(), secret.as_ref().err()]
                .into_iter()
                .flatten()
            {
                summary.push_str(&format!("not usable: {why}\n"));
            }
        }
        usable &= key.is_ok() && secret.is_ok();
        identities.push(shown);
    }
    let exit = if usable { Exit::Ok } else { Exit::Finding };
    let report = json!({"identities": identities, "usable": usable});
    Ok(Answer::new(report, exit, summary))
}

/// Delete both files of this host. It asks no cell for anything, so the grant
/// stays what it was.
pub fn remove(rest: &[String]) -> Outcome {
    host_key::no_arguments(rest, REMOVE_USAGE)?;
    #[cfg(not(unix))]
    {
        Ok(host_key::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(the_host_dir()
            .and_then(|host| remove_in(&host))
            .unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn remove_in(host: &Path) -> Result<Answer<Value>, Answer<Value>> {
    let dir = host.join(DELEGATE_DIR);
    // Nothing is deleted through a link to another place.
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
        return Err(refuse(format!("{} is not a directory", dir.display())));
    }
    let held = clients(&dir)?;
    let mut removed = Vec::new();
    for path in held
        .iter()
        .flat_map(|c| [file(&dir, c, SECRET), file(&dir, c, SEED)])
    {
        match std::fs::remove_file(&path) {
            Ok(()) => removed.push(path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(failed(
                    format!("{}: {e}; remove it by hand", path.display()),
                    json!({"clients": held, "removed": removed}),
                ));
            }
        }
    }
    let grant = "this ends no grant: whoever has a copy of the two files is still this machine to \
                 the cell, until the person who gave the grant revokes it or it ends";
    let report = json!({"clients": held, "removed": removed, "grantEnded": false});
    if removed.is_empty() {
        let none = format!("no machine identity in {}; {grant}\n", dir.display());
        return Ok(Answer::new(report, Exit::Ok, none));
    }
    host_key::sync_dir(&dir).map_err(|e| {
        failed(
            format!(
                "{}: the files are removed, but the directory was not flushed: {e}",
                dir.display()
            ),
            report.clone(),
        )
    })?;
    let summary = format!("removed {}\n{grant}\n", removed.join("\nremoved "));
    Ok(Answer::new(report, Exit::Ok, summary))
}
