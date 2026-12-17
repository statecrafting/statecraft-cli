//! Spec 127 sections 3.3, 3.4, 3.6 and 3.7: signing at append, the signature
//! file beside the chain, and records without a signature.
//!
//! Every seed here is a conspicuously public, test-only value. None is, or
//! may become, a real host key or owner root.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use statecraft_envelope::dimensions::{IssuerTrust, Signature as SignatureStatus};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    HostAuthorization, HostDomain, HostEnrolment, HostPayload, HostRevocation, HostSignatureLine,
    RootSetV3,
};
use statecraft_envelope::issuer::{OwnerRoot, RootSetV2, VerifiedRootSet};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_run::host_signature::{RecordSigner, read_signatures, signature_path};
use statecraft_run::record::{Chain, Entry, Identity, Kind, chain_path};

/// TEST-ONLY seeds: public, never production.
const HOST_SEED: [u8; 32] = [0x27; 32];
const OTHER_HOST_SEED: [u8; 32] = [0x28; 32];
const OWNER_SEED: [u8; 32] = [0x29; 32];

const HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const OTHER_HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";
const TIMESTAMP: &str = "2026-12-10T05:00:00Z";
/// `TIMESTAMP` in milliseconds.
const T0: u64 = 1_796_878_800_000;

struct TestSigner {
    signer: Signer,
    host_id: &'static str,
    write_failures: AtomicUsize,
}

impl TestSigner {
    fn new(seed: &[u8; 32]) -> Arc<Self> {
        Arc::new(TestSigner {
            signer: Signer::from_seed(seed),
            host_id: HOST_ID,
            write_failures: AtomicUsize::new(0),
        })
    }
}

impl RecordSigner for TestSigner {
    fn sign_record(&self, line: &[u8], record_hash: &str) -> Option<Vec<u8>> {
        HostSignatureLine::sign(
            &self.signer,
            HostDomain::RunRecord,
            self.host_id,
            line,
            Some(record_hash),
        )
        .ok()
        .map(|l| l.to_bytes())
    }

    fn write_failed(&self, _path: &Path, _error: &std::io::Error) {
        self.write_failures.fetch_add(1, Ordering::SeqCst);
    }
}

/// A signer with no usable key.
struct NoKey;

impl RecordSigner for NoKey {
    fn sign_record(&self, _line: &[u8], _record_hash: &str) -> Option<Vec<u8>> {
        None
    }
}

fn entry(subject: &str) -> Entry {
    Entry {
        kind: Kind::Intent,
        run_id: "r-1".into(),
        attempt: 1,
        subject: subject.into(),
        effect_id: Identity::Absent,
        idempotency_key: None,
        detail: serde_json::json!({"note": "fixture"}),
    }
}

fn append(chain: &mut Chain, n: usize) {
    for _ in 0..n {
        let at = chain.records().len();
        chain
            .append(&format!("id-{at}"), TIMESTAMP, &entry(&format!("s-{at}")))
            .unwrap();
    }
}

fn at(ms_after: i64) -> Hlc {
    Hlc::new((T0 as i64 + ms_after) as u64, 0)
}

fn roots(host_id: &str, revoked_since: Option<Hlc>) -> VerifiedRootSet {
    let owner = Signer::from_seed(&OWNER_SEED);
    let host = Signer::from_seed(&HOST_SEED);
    let authorize = |payload: HostPayload| HostAuthorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    };
    RootSetV3 {
        base: RootSetV2 {
            root_set_version: 1,
            owner_roots: vec![OwnerRoot {
                public_key: owner.public(),
                status: RootStatus::Active,
                not_before: None,
                not_after: None,
                since: None,
            }],
            enrolments: vec![],
            rotations: vec![],
            revocations: vec![],
        },
        host_enrolments: vec![authorize(HostPayload::Enrolment(HostEnrolment {
            host_id: host_id.to_string(),
            public_key: host.public(),
            not_before: at(-60_000),
            not_after: None,
        }))],
        host_revocations: revoked_since
            .map(|since| {
                authorize(HostPayload::Revocation(HostRevocation {
                    host_id: host_id.to_string(),
                    key: host.public().id(),
                    since,
                    reason: "test-only".to_string(),
                }))
            })
            .into_iter()
            .collect(),
        commit_key_enrolments: None,
        commit_key_revocations: None,
    }
    .verify()
    .unwrap()
}

fn statuses(
    home: &Path,
    target: &Path,
    roots: Option<&VerifiedRootSet>,
) -> Vec<(SignatureStatus, IssuerTrust, Option<&'static str>)> {
    read_signatures(home, target, roots)
        .unwrap()
        .records
        .into_iter()
        .map(|r| {
            (
                r.verdict.signature,
                r.verdict.issuer_trust,
                r.verdict.reason,
            )
        })
        .collect()
}

#[test]
fn a_chain_appended_with_a_key_has_one_signature_line_per_record_that_verifies() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/signed");
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(TestSigner::new(&HOST_SEED)));
    append(&mut chain, 3);

    let chain_bytes = std::fs::read(chain_path(home.path(), target)).unwrap();
    let signature_bytes = std::fs::read(signature_path(home.path(), target)).unwrap();
    let records: Vec<&[u8]> = chain_bytes
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    let lines: Vec<&[u8]> = signature_bytes
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(records.len(), 3);
    assert_eq!(lines.len(), 3);
    assert!(signature_bytes.ends_with(b"\n"));

    // Each line is over the exact line bytes of its record, in order, and
    // names that record's hash.
    for (i, (record, line)) in records.iter().zip(&lines).enumerate() {
        let parsed = HostSignatureLine::parse(line).unwrap();
        assert_eq!(
            parsed
                .payload_digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            statecraft_envelope::hash::sha256_hex(record)
        );
        assert_eq!(
            parsed.record_hash.as_deref(),
            Some(chain.records()[i].record_hash.as_str())
        );
        assert!(
            parsed
                .public_key
                .verify_strict(HostDomain::RunRecord.domain(), record, &parsed.signature)
                .is_ok()
        );
    }

    let report = read_signatures(home.path(), target, None).unwrap();
    assert_eq!(report.orphans, 0);
    assert_eq!(
        statuses(home.path(), target, None),
        vec![
            (
                SignatureStatus::Pass,
                IssuerTrust::Unknown,
                Some("no-root-set")
            );
            3
        ]
    );
    assert_eq!(
        report.records.iter().map(|r| r.index).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
}

#[test]
fn trust_follows_the_root_set_and_the_records_own_timestamp() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/trust");
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(TestSigner::new(&HOST_SEED)));
    append(&mut chain, 2);
    let read = |roots: &VerifiedRootSet| statuses(home.path(), target, Some(roots));

    // Enrolled for this host id.
    assert_eq!(
        read(&roots(HOST_ID, None)),
        vec![(SignatureStatus::Pass, IssuerTrust::Pass, None); 2]
    );
    // The same key enrolled for another host id.
    assert_eq!(
        read(&roots(OTHER_HOST_ID, None)),
        vec![
            (
                SignatureStatus::Pass,
                IssuerTrust::Fail,
                Some("host-id-mismatch")
            );
            2
        ]
    );
    // Revoked at the records' timestamp, and one millisecond after it.
    assert_eq!(
        read(&roots(HOST_ID, Some(at(0)))),
        vec![
            (
                SignatureStatus::Pass,
                IssuerTrust::Fail,
                Some("key-revoked")
            );
            2
        ]
    );
    assert_eq!(
        read(&roots(HOST_ID, Some(at(1)))),
        vec![(SignatureStatus::Pass, IssuerTrust::Pass, None); 2]
    );

    // A key no root enrolled signs a passing, self-anchored signature.
    let other_home = tempfile::tempdir().unwrap();
    let (mut other, _) = Chain::open(other_home.path(), target).unwrap();
    other.sign_with(Some(TestSigner::new(&OTHER_HOST_SEED)));
    append(&mut other, 1);
    assert_eq!(
        statuses(other_home.path(), target, Some(&roots(HOST_ID, None))),
        vec![(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("self-anchored")
        )]
    );
}

#[test]
fn a_record_edited_by_one_byte_reads_fail() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/edited");
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(TestSigner::new(&HOST_SEED)));
    append(&mut chain, 3);
    drop(chain);

    let path = chain_path(home.path(), target);
    let text = std::fs::read_to_string(&path).unwrap();
    // One byte of the second record's payload: "s-1" becomes "s-9".
    let edited = text.replacen("\"s-1\"", "\"s-9\"", 1);
    assert_eq!(edited.len(), text.len());
    assert_ne!(edited, text);
    std::fs::write(&path, edited).unwrap();

    assert_eq!(
        statuses(home.path(), target, None),
        vec![
            (
                SignatureStatus::Pass,
                IssuerTrust::Unknown,
                Some("no-root-set")
            ),
            (
                SignatureStatus::Fail,
                IssuerTrust::Unknown,
                Some("digest-mismatch")
            ),
            (
                SignatureStatus::Pass,
                IssuerTrust::Unknown,
                Some("no-root-set")
            ),
        ]
    );
}

#[test]
fn a_record_appended_with_no_key_reads_unsigned_and_the_chain_still_opens_and_folds() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/mixed");

    // Before this spec, and in every process that installs no signer.
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    append(&mut chain, 2);
    assert!(!signature_path(home.path(), target).exists());
    assert!(!home.path().join("record-signatures").exists());
    drop(chain);

    // Then with a key, then with a signer that has no usable key.
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(TestSigner::new(&HOST_SEED)));
    append(&mut chain, 1);
    chain.sign_with(Some(Arc::new(NoKey)));
    append(&mut chain, 1);
    drop(chain);

    let unsigned = (
        SignatureStatus::Unsigned,
        IssuerTrust::Unknown,
        Some("unsigned"),
    );
    let trusted = roots(HOST_ID, None);
    assert_eq!(
        statuses(home.path(), target, Some(&trusted)),
        vec![
            unsigned,
            unsigned,
            (SignatureStatus::Pass, IssuerTrust::Pass, None),
            unsigned,
        ]
    );
    assert_eq!(
        read_signatures(home.path(), target, Some(&trusted))
            .unwrap()
            .orphans,
        0
    );

    // No old record is signed later, and the chain opens, verifies and folds
    // exactly as it does without any signature.
    let (chain, report) = Chain::open(home.path(), target).unwrap();
    assert_eq!(report.records, 4);
    assert!(report.torn_tail.is_none());
    assert_eq!(chain.entries().len(), 4);
    let lines = std::fs::read_to_string(signature_path(home.path(), target)).unwrap();
    assert_eq!(lines.lines().count(), 1);
}

#[test]
fn signing_never_changes_the_bytes_of_the_chain() {
    let target = Path::new("/fixture/same-bytes");
    let unsigned_home = tempfile::tempdir().unwrap();
    let signed_home = tempfile::tempdir().unwrap();

    let (mut unsigned, _) = Chain::open(unsigned_home.path(), target).unwrap();
    append(&mut unsigned, 3);
    let (mut signed, _) = Chain::open(signed_home.path(), target).unwrap();
    signed.sign_with(Some(TestSigner::new(&HOST_SEED)));
    append(&mut signed, 3);

    assert_eq!(
        std::fs::read(chain_path(unsigned_home.path(), target)).unwrap(),
        std::fs::read(chain_path(signed_home.path(), target)).unwrap()
    );
    // The signature file is in a directory of its own, not among the records.
    let in_records: Vec<_> = std::fs::read_dir(signed_home.path().join("records"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(in_records.len(), 1);
    assert_eq!(
        signature_path(signed_home.path(), target).parent().unwrap(),
        signed_home.path().join("record-signatures")
    );
}

#[test]
fn a_signature_that_cannot_be_written_never_refuses_the_append() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/unwritable");
    // The signature directory's name is taken by a file.
    std::fs::write(home.path().join("record-signatures"), b"not a directory").unwrap();

    let signer = TestSigner::new(&HOST_SEED);
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(signer.clone()));
    append(&mut chain, 2);
    drop(chain);

    assert_eq!(signer.write_failures.load(Ordering::SeqCst), 2);
    let (chain, report) = Chain::open(home.path(), target).unwrap();
    assert_eq!(report.records, 2);
    assert_eq!(chain.entries().len(), 2);
}

#[test]
fn a_torn_signature_line_and_a_line_for_no_record_are_orphans() {
    let home = tempfile::tempdir().unwrap();
    let target = Path::new("/fixture/orphans");
    let signer = TestSigner::new(&HOST_SEED);
    let (mut chain, _) = Chain::open(home.path(), target).unwrap();
    chain.sign_with(Some(signer.clone()));
    append(&mut chain, 1);

    // A crash mid-write: half a line with no newline.
    let path = signature_path(home.path(), target);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"{\"domain\":\"host.run-rec");
    // And, before it, a well-formed line naming a record this chain never held.
    let stray = signer
        .sign_record(
            b"another chain's record",
            "sha256:00000000000000000000000000000000000000000000000000000000000000aa",
        )
        .unwrap();
    let mut with_stray = stray.clone();
    with_stray.extend_from_slice(&bytes);
    std::fs::write(&path, with_stray).unwrap();

    // The next signature starts on a line of its own.
    append(&mut chain, 1);
    drop(chain);

    let report = read_signatures(home.path(), target, None).unwrap();
    assert_eq!(report.orphans, 2);
    assert_eq!(
        statuses(home.path(), target, None),
        vec![
            (
                SignatureStatus::Pass,
                IssuerTrust::Unknown,
                Some("no-root-set")
            );
            2
        ]
    );

    // A second line for a record that already has one is an orphan too.
    let mut doubled = std::fs::read(&path).unwrap();
    let first_good = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .nth(1)
        .unwrap()
        .to_string();
    doubled.extend_from_slice(first_good.as_bytes());
    doubled.push(b'\n');
    std::fs::write(&path, doubled).unwrap();
    assert_eq!(
        read_signatures(home.path(), target, None).unwrap().orphans,
        3
    );

    // A line under the segment domain signs a segment manifest, not a
    // record, so it joins no record either.
    let mut with_segment = std::fs::read(&path).unwrap();
    let segment = HostSignatureLine::sign(
        &signer.signer,
        HostDomain::RunRecordSegment,
        HOST_ID,
        b"a segment manifest",
        None,
    )
    .unwrap()
    .to_bytes();
    with_segment.extend_from_slice(&segment);
    std::fs::write(&path, with_segment).unwrap();
    assert_eq!(
        read_signatures(home.path(), target, None).unwrap().orphans,
        4
    );
}

#[test]
fn an_absent_chain_reads_as_no_records() {
    let home = tempfile::tempdir().unwrap();
    let report = read_signatures(home.path(), Path::new("/fixture/absent"), None).unwrap();
    assert!(report.records.is_empty());
    assert_eq!(report.orphans, 0);
    assert!(!home.path().join("records").exists());
    assert!(!home.path().join("record-signatures").exists());
}
