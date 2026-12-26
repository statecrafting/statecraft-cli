//! Whether this host's items may buzz a phone (spec 181): the one choice
//! `host notify` stores and `host status` answers as `pushMode`.

use crate::dir::{HostDir, NOTIFY};
use serde_json::{Value, json};

/// The words a person may choose from.
pub const MODES: [&str; 3] = ["auto", "always", "never"];

/// Longer than any of [`MODES`] and its newline.
const MAX: u64 = 64;

/// `pushMode` as stored: `auto` when nothing was chosen, and absent when the
/// choice cannot be read or is none of [`MODES`].
pub fn read(dir: &HostDir) -> Value {
    match crate::read_owner_only(&dir.file(NOTIFY), MAX) {
        Ok(None) => json!(MODES[0]),
        Ok(Some(bytes)) => MODES
            .iter()
            .find(|mode| bytes.strip_suffix(b"\n") == Some(mode.as_bytes()))
            .map_or_else(unreadable, |mode| json!(mode)),
        Err(_) => unreadable(),
    }
}

/// Store `mode`, one of [`MODES`].
pub fn write(dir: &HostDir, mode: &str) -> std::io::Result<()> {
    crate::write_owner_only(&dir.file(NOTIFY), format!("{mode}\n").as_bytes())
}

/// The one absence `pushMode` has.
pub(crate) fn unreadable() -> Value {
    crate::state::absent("unreadable")
}
