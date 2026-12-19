//! The issuer root pin (spec 121 section 3.2 rule 7).
//!
//! `host login --issuer-root <file>` names a public pin file holding the
//! platform issuer's root set, which the person obtained independently of
//! the cell. It is read under spec 036's independent-pin rule: never from
//! the cell's discovery answer, a hub reply or a relayed body, and never
//! compiled in. A symbolic link, a file that is not regular, one over 1 MiB,
//! or one that does not parse and verify as a version 2 or version 3 root
//! set is refused `issuer-root-invalid`. A valid file is copied, byte for
//! byte, into the host directory, and the granting acts of section 3.6 rule
//! 4 are verified under that copy.

use crate::dir::{HostDir, ISSUER_ROOT};
use statecraft_envelope::issuer::{RootSetDocument, VerifiedRootSet};

/// The largest pin file read.
pub const MAX_PIN: u64 = 1 << 20;

/// The refusal word of every defect in a pin file.
pub const INVALID: &str = "issuer-root-invalid";

/// A pinned root set: the file's bytes and the set they verify to.
#[derive(Debug, Clone)]
pub struct Pin {
    bytes: Vec<u8>,
    set: VerifiedRootSet,
}

impl Pin {
    /// Parse and verify a root set's bytes. A legacy (version 1) set cannot
    /// establish a trusted issuer, so it is refused.
    pub fn parse(bytes: &[u8]) -> Result<Pin, String> {
        let doc = RootSetDocument::parse(bytes).map_err(|e| format!("not a root set: {e}"))?;
        let set = match &doc {
            RootSetDocument::V2(s) => s.verify(),
            RootSetDocument::V3(s) => s.verify(),
            RootSetDocument::LegacyV1(_) => {
                return Err("a version 1 root set cannot establish a trusted issuer".into());
            }
        }
        .map_err(|e| format!("the root set does not verify: {e}"))?;
        Ok(Pin {
            bytes: bytes.to_vec(),
            set,
        })
    }

    /// The verified set.
    pub fn set(&self) -> &VerifiedRootSet {
        &self.set
    }

    /// The set's digest, lowercase hexadecimal.
    pub fn digest(&self) -> String {
        self.set.digest.to_hex()
    }
}

/// Read the pin file the person named. Every defect is one `Err`, whose
/// text says which; the caller refuses it [`INVALID`].
pub fn read_named(path: &std::path::Path) -> Result<Pin, String> {
    use std::io::Read;
    let name = path.display();
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{name}: {}", e.kind()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{name} is a symbolic link"));
    }
    if !meta.file_type().is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {}", e.kind()))?;
    // Judged again on the open file, so a swap after the first look is seen.
    let opened = file
        .metadata()
        .map_err(|e| format!("{name}: {}", e.kind()))?;
    if !opened.is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    if opened.len() > MAX_PIN {
        return Err(format!("{name} is larger than 1 MiB"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_PIN + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {}", e.kind()))?;
    if bytes.len() as u64 > MAX_PIN {
        return Err(format!("{name} is larger than 1 MiB"));
    }
    Pin::parse(&bytes)
}

/// Keep `pin` as the host's copy, owner-only.
pub fn store(dir: &HostDir, pin: &Pin) -> std::io::Result<()> {
    crate::write_owner_only(&dir.file(ISSUER_ROOT), &pin.bytes)
}

/// The host's copy, if one is kept. A copy that is not an owner-only regular
/// file, or no longer verifies, is an `Err`, never a pin.
pub fn load(dir: &HostDir) -> Result<Option<Pin>, String> {
    match crate::read_owner_only(&dir.file(ISSUER_ROOT), MAX_PIN)? {
        None => Ok(None),
        Some(bytes) => Pin::parse(&bytes).map(Some),
    }
}

/// Delete the host's copy; whether there was one.
pub fn remove(dir: &HostDir) -> std::io::Result<bool> {
    crate::remove(&dir.file(ISSUER_ROOT))
}
