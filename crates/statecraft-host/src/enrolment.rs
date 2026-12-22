//! Which cell this host is enrolled with, and as whom (spec 121 section 3.2),
//! and what the worker last reported of itself (section 3.2 rule 6). Each is
//! a small owner-only JSON file in the host directory; neither holds a token.

use crate::dir::{ENROLMENT, HostDir, WORKER_STATE};
use serde::{Deserialize, Serialize};

const MAX: u64 = 64 * 1024;

/// The enrolment `host login` writes and `host logout` deletes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Enrolment {
    /// The cell's origin.
    pub origin: String,
    /// The person who completed the grant, as the token names them, when it
    /// does.
    pub person: Option<String>,
    /// When the grant completed, Unix seconds.
    pub enrolled_at: u64,
}

/// What the worker last wrote of itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerState {
    /// The last heartbeat the hub acknowledged, Unix seconds.
    pub last_contact: Option<u64>,
    /// The last directive generation applied.
    pub applied_generation: Option<u64>,
    /// How the last worker ended (spec 176 section 3.5): [`RUNNING`] from
    /// when it took the lock, then its stop word. A worker that wrote no stop
    /// word leaves [`RUNNING`], which with the lock free reads as a crash.
    pub last_stop: Option<String>,
}

/// The [`WorkerState::last_stop`] of a worker that has written no stop word.
pub const RUNNING: &str = "running";

fn read<T: for<'de> Deserialize<'de>>(dir: &HostDir, name: &str) -> Result<Option<T>, String> {
    match crate::read_owner_only(&dir.file(name), MAX)? {
        None => Ok(None),
        Some(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("{name} is malformed: {e}")),
    }
}

fn write<T: Serialize>(dir: &HostDir, name: &str, value: &T) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("serializable");
    bytes.push(b'\n');
    crate::write_owner_only(&dir.file(name), &bytes)
}

impl Enrolment {
    /// The enrolment, if this host is enrolled.
    pub fn read(dir: &HostDir) -> Result<Option<Enrolment>, String> {
        read(dir, ENROLMENT)
    }

    /// Record it.
    pub fn write(&self, dir: &HostDir) -> std::io::Result<()> {
        write(dir, ENROLMENT, self)
    }

    /// Delete it; whether there was one.
    pub fn remove(dir: &HostDir) -> std::io::Result<bool> {
        crate::remove(&dir.file(ENROLMENT))
    }
}

impl WorkerState {
    /// What the worker last wrote, if anything.
    pub fn read(dir: &HostDir) -> Result<Option<WorkerState>, String> {
        read(dir, WORKER_STATE)
    }

    /// Record it.
    pub fn write(&self, dir: &HostDir) -> std::io::Result<()> {
        write(dir, WORKER_STATE, self)
    }

    /// Record `word` as the last stop, keeping what else the file holds. A
    /// file that cannot be read is an error and stays as it is. One that was
    /// read and does not parse holds nothing to keep and is replaced, as the
    /// worker's next write would replace it.
    pub fn record_stop(dir: &HostDir, word: &str) -> std::io::Result<()> {
        let mut state = crate::read_owner_only(&dir.file(WORKER_STATE), MAX)
            .map_err(std::io::Error::other)?
            .and_then(|bytes| serde_json::from_slice::<WorkerState>(&bytes).ok())
            .unwrap_or_default();
        state.last_stop = Some(word.to_string());
        state.write(dir)
    }
}

/// The person a JWT access token names, for display only: its `email`
/// claim, else its `sub`. The token is not verified here and nothing is
/// decided by the answer; `None` when the token is not a JWT or names
/// neither.
pub fn person_of(access_token: &str) -> Option<String> {
    let payload = access_token.split('.').nth(1)?;
    let bytes = base64url(payload)?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pick = |k: &str| {
        claims
            .get(k)
            .and_then(serde_json::Value::as_str)
            .filter(|s| {
                !s.is_empty() && s.len() <= 254 && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
            })
            .map(str::to_string)
    };
    pick("email").or_else(|| pick("sub"))
}

/// Decode unpadded base64url; `None` on any other character.
fn base64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}
