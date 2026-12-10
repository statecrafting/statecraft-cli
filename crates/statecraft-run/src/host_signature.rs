//! Host signatures beside the run record (spec 127, amending spec 003
//! section 3.3).
//!
//! When a host key is usable, every append to a chain signs the exact line
//! bytes it wrote and appends one signature line to
//! `<home>/record-signatures/<key>.jsonl`. The signature is never a member of
//! the record: the chain file, its records and its hashes are unchanged.
//!
//! This module owns the signature file and the join of its lines to a
//! chain's records. It holds no key. A [`RecordSigner`] is given to it by the
//! crate that owns custody, and the pure verification is the envelope
//! crate's.
//!
//! Three properties, each the spec's:
//!
//! - **The record comes first.** [`sign_after_append`] runs only after the
//!   record is durable, and nothing it does can change, delay or refuse that
//!   append. A key that cannot be loaded, a signer that declines and a write
//!   that fails all leave the record unsigned.
//! - **The bytes in hand.** What is signed is the in-memory line the append
//!   wrote, never bytes read back or serialized again.
//! - **Unsigned is not an error.** A record with no line reads `unsigned`,
//!   and no reader here fails because of it.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use attest_ledger_core::LedgerRecord;
use statecraft_envelope::host::{
    HostDomain, HostSignatureLine, HostVerdict, evidence_time, verify_host_signature,
};
use statecraft_envelope::issuer::VerifiedRootSet;

/// What signs a record's line bytes. Implemented by the crate that owns the
/// key's custody; this crate never reads a seed.
pub trait RecordSigner: Send + Sync {
    /// The signature line for one record, with its terminating LF, or `None`
    /// when no usable key exists. `line` is the record's exact line bytes
    /// without the newline, and `record_hash` its attest-ledger hash.
    ///
    /// An implementation loads its key at most once, reports an unusable key
    /// itself, and never panics: `None` leaves the record unsigned.
    fn sign_record(&self, line: &[u8], record_hash: &str) -> Option<Vec<u8>>;

    /// Told when a signature line could not be written. The record it was
    /// for is already durable and stays unsigned.
    fn write_failed(&self, _path: &Path, _error: &std::io::Error) {}
}

static PROCESS_SIGNER: OnceLock<Arc<dyn RecordSigner>> = OnceLock::new();

/// Install the signer every chain opened by this process signs with. The
/// first call wins and answers `true`; a later call changes nothing.
///
/// A process that installs none signs nothing, which is every process before
/// spec 127 and every test that does not ask for a key.
pub fn install_signer(signer: Arc<dyn RecordSigner>) -> bool {
    PROCESS_SIGNER.set(signer).is_ok()
}

/// The signer a newly opened chain starts with.
pub(crate) fn process_signer() -> Option<Arc<dyn RecordSigner>> {
    PROCESS_SIGNER.get().cloned()
}

/// The directory of a product home that holds every chain's signature file.
pub const SIGNATURES_DIR: &str = "record-signatures";

/// The signature file beside a repository's chain: the same key, in a
/// directory of its own so that no reader of `records/` sees it.
pub fn signature_path(home: &Path, target: &Path) -> PathBuf {
    let key = crate::repository::key(target);
    home.join(SIGNATURES_DIR).join(format!("{key}.jsonl"))
}

/// The signature file for a chain file `<home>/records/<key>.jsonl`.
pub(crate) fn signature_path_for_chain(chain: &Path) -> Option<PathBuf> {
    let home = chain.parent()?.parent()?;
    Some(home.join(SIGNATURES_DIR).join(chain.file_name()?))
}

/// Sign one appended record and append its signature line. Called only after
/// the record is durable; returns nothing because nothing here may change
/// the append's answer.
pub(crate) fn sign_after_append(
    signer: &dyn RecordSigner,
    chain: &Path,
    line: &[u8],
    record_hash: &str,
) {
    let Some(signature) = signer.sign_record(line, record_hash) else {
        return;
    };
    let Some(path) = signature_path_for_chain(chain) else {
        return;
    };
    if let Err(e) = append_line(&path, &signature) {
        signer.write_failed(&path, &e);
    }
}

fn append_line(path: &Path, line: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    // A crash mid-write leaves a line without its newline. The next line
    // starts on a line of its own, so the torn one is one malformed line and
    // never a prefix glued to a good one.
    let len = file.seek(SeekFrom::End(0))?;
    let mut bytes = Vec::with_capacity(line.len() + 1);
    if len > 0 {
        let mut last = [0u8; 1];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            bytes.push(b'\n');
        }
    }
    bytes.extend_from_slice(line);
    file.write_all(&bytes)?;
    file.sync_all()
}

/// One record's reading: which record, and what its signature says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSignature {
    /// The record's position in the chain.
    pub index: usize,
    /// The record's attest-ledger hash.
    pub record_hash: String,
    /// The verdict of spec 127 section 3.6.
    pub verdict: HostVerdict,
}

/// A chain's signatures, read record by record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SignatureReport {
    /// One reading per complete record, oldest first.
    pub records: Vec<RecordSignature>,
    /// Signature lines that match no record: a line that does not parse, a
    /// line under the segment domain, a line naming a hash the chain does not
    /// hold, and every line after the first for one record. Reported, never
    /// an error.
    pub orphans: usize,
}

/// Read a chain's signature file and verify each record's line against the
/// exact line bytes in the chain file (spec 127 section 3.6).
///
/// A line is joined to the record whose hash its `record_hash` selector
/// names; the selector grants nothing, since verification recomputes the
/// digest and checks the signature over the record's own bytes. `roots` is a
/// root set the caller has verified and pinned, or `None`. Each record's
/// evidence time is its own `timestamp`.
///
/// An absent chain reads as no records and an absent signature file as no
/// lines. A torn trailing record is not a record and is not read.
pub fn read_signatures(
    home: &Path,
    target: &Path,
    roots: Option<&VerifiedRootSet>,
) -> std::io::Result<SignatureReport> {
    let chain = read_or_empty(&crate::record::chain_path(home, target))?;
    let signatures = read_or_empty(&signature_path(home, target))?;

    let mut by_hash: BTreeMap<String, &[u8]> = BTreeMap::new();
    let mut orphans = 0usize;
    for line in complete_lines(&signatures) {
        let hash = match HostSignatureLine::parse(line) {
            Ok(HostSignatureLine {
                domain: HostDomain::RunRecord,
                record_hash: Some(hash),
                ..
            }) => hash,
            _ => {
                orphans += 1;
                continue;
            }
        };
        if let std::collections::btree_map::Entry::Vacant(e) = by_hash.entry(hash) {
            e.insert(line);
        } else {
            orphans += 1;
        }
    }

    let mut records = Vec::new();
    for line in complete_lines(&chain) {
        // A line the chain's own reader would refuse is the chain's defect
        // to report, not a signature's; it is not counted as a record here.
        let Ok(record) = serde_json::from_slice::<LedgerRecord>(line) else {
            continue;
        };
        let signature = by_hash.remove(&record.record_hash);
        records.push(RecordSignature {
            index: records.len(),
            verdict: verify_host_signature(
                line,
                signature,
                roots,
                evidence_time(&record.timestamp),
            ),
            record_hash: record.record_hash,
        });
    }
    orphans += by_hash.len();
    Ok(SignatureReport { records, orphans })
}

fn read_or_empty(path: &Path) -> std::io::Result<Vec<u8>> {
    match std::fs::read(path) {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// The newline-terminated, nonempty lines of a file, each without its LF.
fn complete_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split_inclusive(|b| *b == b'\n')
        .filter_map(|l| l.strip_suffix(b"\n"))
        .filter(|l| !l.is_empty())
}
