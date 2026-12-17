//! Spec 127: the host signing key's pure contract.
//!
//! Every seed here is a conspicuously public, deterministic test-only value
//! derived from an ASCII label that says so. None is, or may become, a real
//! host key or owner root.

use statecraft_envelope::dimensions::{IssuerTrust, Signature as SignatureStatus};
use statecraft_envelope::hash::{Hash, KeyId};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    HostAuthorization, HostDetachedSignature, HostDomain, HostEnrolment, HostPayload,
    HostRecordKind, HostRevocation, HostSignatureLine, HostVerdict, RootSetV3, evidence_time,
    strict_host_id, verify_host_detached, verify_host_signature,
};
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerEligibility, IssuerPayload, OwnerRoot, OwnerRootPublic,
    RootSetDocument, RootSetV2, VerifiedRootSet,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::{
    DOMAIN_ATTESTATION, DOMAIN_ENTRY, DOMAIN_HOST_ENROLMENT, DOMAIN_HOST_REVOCATION,
    DOMAIN_HOST_RUN_RECORD, DOMAIN_HOST_RUN_RECORD_SEGMENT, DOMAIN_ISSUER_ENROLMENT,
    DOMAIN_ISSUER_REVOCATION, DOMAIN_ISSUER_ROTATION, Signer,
};

const OWNER_LABEL: &str = "statecraft TEST-ONLY owner root seed: public, never production";
const HOST_LABEL: &str = "statecraft TEST-ONLY host key seed: public, never production";
const SECOND_HOST_LABEL: &str =
    "statecraft TEST-ONLY second host key seed: public, never production";
const ISSUER_LABEL: &str = "statecraft TEST-ONLY online issuer seed: public, never production";

const HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const OTHER_HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";
const RECORD_HASH: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const RECORD: &[u8] = br#"{"id":"r-1","timestamp":"2026-12-10T05:00:00Z","payload":{}}"#;

/// 2026-12-10T05:00:00Z in milliseconds.
const T0: u64 = 1_796_878_800_000;

fn signer(label: &str) -> Signer {
    Signer::from_seed(blake3::hash(label.as_bytes()).as_bytes())
}

fn at(ms_after: i64) -> Hlc {
    Hlc::new((T0 as i64 + ms_after) as u64, 0)
}

fn record_line(host: &Signer) -> HostSignatureLine {
    HostSignatureLine::sign(
        host,
        HostDomain::RunRecord,
        HOST_ID,
        RECORD,
        Some(RECORD_HASH),
    )
    .unwrap()
}

fn enrolment(host: &Signer, host_id: &str) -> HostEnrolment {
    HostEnrolment {
        host_id: host_id.to_string(),
        public_key: host.public(),
        not_before: at(-1_000),
        not_after: Some(at(10_000)),
    }
}

fn authorize(owner: &Signer, payload: HostPayload) -> HostAuthorization {
    HostAuthorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    }
}

fn base(owner: &Signer) -> RootSetV2 {
    RootSetV2 {
        root_set_version: 7,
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
    }
}

fn set(
    owner: &Signer,
    enrolments: Vec<HostEnrolment>,
    revocations: Vec<HostRevocation>,
) -> RootSetV3 {
    RootSetV3 {
        base: base(owner),
        host_enrolments: enrolments
            .into_iter()
            .map(|e| authorize(owner, HostPayload::Enrolment(e)))
            .collect(),
        host_revocations: revocations
            .into_iter()
            .map(|r| authorize(owner, HostPayload::Revocation(r)))
            .collect(),
        commit_key_enrolments: None,
        commit_key_revocations: None,
    }
}

fn enrolled(owner: &Signer, host: &Signer) -> VerifiedRootSet {
    set(owner, vec![enrolment(host, HOST_ID)], vec![])
        .verify()
        .unwrap()
}

fn verdict(
    signature: SignatureStatus,
    issuer_trust: IssuerTrust,
    reason: Option<&'static str>,
) -> HostVerdict {
    HostVerdict {
        signature,
        issuer_trust,
        reason,
    }
}

// ---------------------------------------------------------------------------
// The signature line (sections 3.3 and 3.4)
// ---------------------------------------------------------------------------

#[test]
fn the_line_has_its_members_in_ascending_key_order_and_nothing_else() {
    let host = signer(HOST_LABEL);
    let line = record_line(&host);
    let text = String::from_utf8(line.line_bytes()).unwrap();
    let public_key = hex::encode(host.public().0);
    let expected = format!(
        "{{\"domain\":\"host.run-record\",\"host_id\":\"{HOST_ID}\",\"key_id\":\"{}\",\"payload_digest\":\"{}\",\"public_key\":\"{public_key}\",\"record_hash\":\"{RECORD_HASH}\",\"schema_version\":1,\"signature\":\"{}\"}}",
        host.public().id().0.to_hex(),
        statecraft_envelope::hash::sha256_hex(RECORD),
        hex::encode(line.signature.0),
    );
    assert_eq!(text, expected);
    assert_eq!(line.to_bytes(), format!("{expected}\n").into_bytes());
    assert_eq!(HostSignatureLine::parse(text.as_bytes()).unwrap(), line);

    let keys: Vec<String> = serde_json::from_str::<serde_json::Value>(&text)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys.len(), 8);
    assert_eq!(keys, sorted);
}

#[test]
fn a_segment_line_has_seven_members_and_no_record_hash() {
    let host = signer(HOST_LABEL);
    let manifest = b"segment manifest bytes";
    let line =
        HostSignatureLine::sign(&host, HostDomain::RunRecordSegment, HOST_ID, manifest, None)
            .unwrap();
    let bytes = line.line_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(!text.contains("record_hash"));
    assert_eq!(HostSignatureLine::parse(&bytes).unwrap(), line);
    assert_eq!(
        verify_host_signature(manifest, Some(&bytes), None, None),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("no-root-set")
        )
    );
    // A member that does not belong to the domain cannot be signed either.
    assert!(
        HostSignatureLine::sign(
            &host,
            HostDomain::RunRecordSegment,
            HOST_ID,
            manifest,
            Some(RECORD_HASH)
        )
        .is_err()
    );
    assert!(HostSignatureLine::sign(&host, HostDomain::RunRecord, HOST_ID, RECORD, None).is_err());
}

#[test]
fn every_malformed_line_is_refused_and_reads_malformed_signature() {
    let host = signer(HOST_LABEL);
    let good = String::from_utf8(record_line(&host).line_bytes()).unwrap();
    let key_id = host.public().id().0.to_hex();
    let other_key_id = signer(SECOND_HOST_LABEL).public().id().0.to_hex();
    let signature = hex::encode(record_line(&host).signature.0);
    let segment = String::from_utf8(
        HostSignatureLine::sign(&host, HostDomain::RunRecordSegment, HOST_ID, RECORD, None)
            .unwrap()
            .line_bytes(),
    )
    .unwrap();

    let cases: Vec<(&str, String)> = vec![
        (
            "unknown member",
            good.replace("\"schema_version\"", "\"extra\":1,\"schema_version\""),
        ),
        (
            "duplicate member",
            good.replace(
                "\"schema_version\":1",
                "\"schema_version\":1,\"schema_version\":1",
            ),
        ),
        (
            "missing member",
            good.replace(&format!("\"host_id\":\"{HOST_ID}\","), ""),
        ),
        (
            "record_hash missing under host.run-record",
            good.replace(&format!("\"record_hash\":\"{RECORD_HASH}\","), ""),
        ),
        (
            "record_hash under host.run-record-segment",
            segment.replace(
                "\"schema_version\"",
                &format!("\"record_hash\":\"{RECORD_HASH}\",\"schema_version\""),
            ),
        ),
        ("members out of order", {
            let moved = good.replace(&format!("\"host_id\":\"{HOST_ID}\","), "");
            moved.replace(
                "\"schema_version\"",
                &format!("\"host_id\":\"{HOST_ID}\",\"schema_version\""),
            )
        }),
        ("insignificant whitespace", good.replace("\":\"", "\": \"")),
        ("a trailing newline", format!("{good}\n")),
        (
            "uppercase hex",
            good.replace(&signature, &signature.to_uppercase()),
        ),
        (
            "another schema_version",
            good.replace("\"schema_version\":1", "\"schema_version\":2"),
        ),
        (
            "key_id not derived from public_key",
            good.replace(&key_id, &other_key_id),
        ),
        (
            "an unknown domain",
            good.replace("host.run-record", "ledger.entry"),
        ),
        (
            "a host id that is not a UUID",
            good.replace(HOST_ID, "host-1"),
        ),
        (
            "a record_hash that is not a sha256 hash",
            good.replace("sha256:", "blake3:"),
        ),
    ];
    for (what, line) in cases {
        assert!(
            HostSignatureLine::parse(line.as_bytes()).is_err(),
            "{what} parsed"
        );
        assert_eq!(
            verify_host_signature(RECORD, Some(line.as_bytes()), None, None),
            verdict(
                SignatureStatus::Fail,
                IssuerTrust::Unknown,
                Some("malformed-signature")
            ),
            "{what}"
        );
    }
}

#[test]
fn a_host_signature_fails_under_every_other_domain() {
    let host = signer(HOST_LABEL);
    let line = record_line(&host);
    let key = host.public();
    assert!(
        key.verify_strict(DOMAIN_HOST_RUN_RECORD, RECORD, &line.signature)
            .is_ok()
    );
    for other in [
        DOMAIN_HOST_RUN_RECORD_SEGMENT,
        DOMAIN_HOST_ENROLMENT,
        DOMAIN_HOST_REVOCATION,
        DOMAIN_ISSUER_ENROLMENT,
        DOMAIN_ISSUER_ROTATION,
        DOMAIN_ISSUER_REVOCATION,
        DOMAIN_ENTRY,
        DOMAIN_ATTESTATION,
    ] {
        assert!(
            key.verify_strict(other, RECORD, &line.signature).is_err(),
            "verified under {}",
            other.0
        );
    }
    // The same signature presented on a segment line over the same bytes.
    let relabelled = HostSignatureLine {
        domain: HostDomain::RunRecordSegment,
        record_hash: None,
        ..line
    };
    assert_eq!(
        verify_host_signature(RECORD, Some(&relabelled.line_bytes()), None, None),
        verdict(
            SignatureStatus::Fail,
            IssuerTrust::Unknown,
            Some("bad-signature")
        )
    );
}

// ---------------------------------------------------------------------------
// Verification (section 3.6), one test per row of the table
// ---------------------------------------------------------------------------

#[test]
fn no_signature_line_reads_unsigned_and_unknown() {
    let owner = signer(OWNER_LABEL);
    let roots = enrolled(&owner, &signer(HOST_LABEL));
    for roots in [None, Some(&roots)] {
        assert_eq!(
            verify_host_signature(RECORD, None, roots, Some(at(0))),
            verdict(
                SignatureStatus::Unsigned,
                IssuerTrust::Unknown,
                Some("unsigned")
            )
        );
    }
}

#[test]
fn a_record_edited_by_one_byte_reads_fail() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let roots = enrolled(&owner, &host);
    let line = record_line(&host).line_bytes();
    for i in 0..RECORD.len() {
        let mut edited = RECORD.to_vec();
        edited[i] ^= 0x01;
        assert_eq!(
            verify_host_signature(&edited, Some(&line), Some(&roots), Some(at(0))),
            verdict(
                SignatureStatus::Fail,
                IssuerTrust::Unknown,
                Some("digest-mismatch")
            ),
            "byte {i}"
        );
    }
}

#[test]
fn a_matching_digest_with_a_signature_over_other_bytes_reads_bad_signature() {
    let host = signer(HOST_LABEL);
    let forged = HostSignatureLine {
        signature: host.sign(DOMAIN_HOST_RUN_RECORD, b"other bytes"),
        ..record_line(&host)
    };
    assert_eq!(
        verify_host_signature(RECORD, Some(&forged.line_bytes()), None, None),
        verdict(
            SignatureStatus::Fail,
            IssuerTrust::Unknown,
            Some("bad-signature")
        )
    );
}

#[test]
fn a_passing_signature_without_a_root_set_reads_no_root_set() {
    let line = record_line(&signer(HOST_LABEL)).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), None, Some(at(0))),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("no-root-set")
        )
    );
}

#[test]
fn an_unenrolled_key_reads_pass_and_unknown() {
    let owner = signer(OWNER_LABEL);
    let roots = enrolled(&owner, &signer(SECOND_HOST_LABEL));
    let line = record_line(&signer(HOST_LABEL)).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), Some(&roots), Some(at(0))),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("self-anchored")
        )
    );
    // A version 2 set enrols no host at all.
    let v2 = base(&owner).verify().unwrap();
    assert!(v2.hosts.is_empty());
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), Some(&v2), Some(at(0))).reason,
        Some("self-anchored")
    );
}

#[test]
fn an_enrolled_key_reads_pass_and_pass() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let roots = enrolled(&owner, &host);
    let line = record_line(&host).line_bytes();
    for t in [at(-1_000), at(0), at(10_000)] {
        assert_eq!(
            verify_host_signature(RECORD, Some(&line), Some(&roots), Some(t)),
            verdict(SignatureStatus::Pass, IssuerTrust::Pass, None)
        );
    }
}

#[test]
fn the_same_key_for_another_host_id_reads_fail() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let roots = set(&owner, vec![enrolment(&host, OTHER_HOST_ID)], vec![])
        .verify()
        .unwrap();
    let line = record_line(&host).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), Some(&roots), Some(at(0))),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Fail,
            Some("host-id-mismatch")
        )
    );
}

#[test]
fn an_unreadable_evidence_time_reads_unknown() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let roots = enrolled(&owner, &host);
    let line = record_line(&host).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), Some(&roots), None),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("evidence-time-unknown")
        )
    );
}

#[test]
fn a_revoked_key_fails_at_and_after_since_and_passes_before_it() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let revocation = HostRevocation {
        host_id: HOST_ID.to_string(),
        key: host.public().id(),
        since: at(500),
        reason: "test-only compromise".to_string(),
    };
    let roots = set(&owner, vec![enrolment(&host, HOST_ID)], vec![revocation])
        .verify()
        .unwrap();
    let line = record_line(&host).line_bytes();
    let read = |t: Hlc| verify_host_signature(RECORD, Some(&line), Some(&roots), Some(t));
    assert_eq!(
        read(at(499)),
        verdict(SignatureStatus::Pass, IssuerTrust::Pass, None)
    );
    for t in [at(500), at(501), at(9_000)] {
        assert_eq!(
            read(t),
            verdict(
                SignatureStatus::Pass,
                IssuerTrust::Fail,
                Some("key-revoked")
            )
        );
    }
}

#[test]
fn a_time_outside_the_enrolment_window_reads_fail() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let roots = enrolled(&owner, &host);
    let line = record_line(&host).line_bytes();
    let read = |t: Hlc| verify_host_signature(RECORD, Some(&line), Some(&roots), Some(t));
    assert_eq!(
        read(at(-1_001)),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Fail,
            Some("key-not-yet-effective")
        )
    );
    assert_eq!(
        read(at(10_001)),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Fail,
            Some("key-expired")
        )
    );
}

#[test]
fn a_record_timestamp_is_read_as_physical_milliseconds() {
    assert_eq!(evidence_time("1970-01-01T00:00:00Z"), Some(Hlc::new(0, 0)));
    assert_eq!(evidence_time("2026-12-10T05:00:00Z"), Some(Hlc::new(T0, 0)));
    assert_eq!(
        evidence_time("2026-12-10T05:00:00.25Z"),
        Some(Hlc::new(T0 + 250, 0))
    );
    assert_eq!(
        evidence_time("2026-12-10T05:00:00.123456789+00:00"),
        Some(Hlc::new(T0 + 123, 0))
    );
    assert_eq!(
        evidence_time("2024-02-29T00:00:00Z"),
        Some(Hlc::new(1_709_164_800_000, 0))
    );
    for unreadable in [
        "",
        "2026-12-10",
        "2026-12-10 05:00:00Z",
        "2026-12-10T05:00:00",
        "2026-12-10T05:00:00+01:00",
        "2026-12-10T05:00:00.Z",
        "2026-13-10T05:00:00Z",
        "2026-02-29T05:00:00Z",
        "2026-12-10T24:00:00Z",
        "2026-12-10T05:00:60Z",
        "1969-12-31T23:59:59Z",
        "2026-12-10T05:00:00Zjunk",
    ] {
        assert_eq!(evidence_time(unreadable), None, "{unreadable:?}");
    }
}

// ---------------------------------------------------------------------------
// Payloads and the detached signature (section 3.5)
// ---------------------------------------------------------------------------

#[test]
fn payloads_decode_only_from_bytes_that_re_encode_to_themselves() {
    let host = signer(HOST_LABEL);
    let e = enrolment(&host, HOST_ID);
    let bytes = e.canonical_bytes();
    assert_eq!(HostEnrolment::decode(&bytes).unwrap(), e);
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(HostEnrolment::decode(&trailing).is_err());

    let r = HostRevocation {
        host_id: HOST_ID.to_string(),
        key: host.public().id(),
        since: at(0),
        reason: "test-only".to_string(),
    };
    assert_eq!(HostRevocation::decode(&r.canonical_bytes()).unwrap(), r);
    // The kind is fixed by the caller and never read from the bytes.
    assert!(HostPayload::decode(HostRecordKind::Revocation, &bytes).is_err());
    assert!(HostPayload::decode(HostRecordKind::Enrolment, &r.canonical_bytes()).is_err());
}

#[test]
fn payload_rules_are_enforced() {
    let host = signer(HOST_LABEL);
    let good = enrolment(&host, HOST_ID);

    let mut value = match good.to_value() {
        statecraft_envelope::value::Value::Map(m) => m,
        _ => unreachable!(),
    };
    value.insert(
        "scope".into(),
        statecraft_envelope::value::Value::text("platform"),
    );
    assert!(
        HostEnrolment::from_value(&statecraft_envelope::value::Value::Map(value.clone())).is_err(),
        "scope platform"
    );
    value.insert(
        "scope".into(),
        statecraft_envelope::value::Value::text("host"),
    );
    value.remove("not_before");
    assert!(
        HostEnrolment::from_value(&statecraft_envelope::value::Value::Map(value)).is_err(),
        "not_before is required"
    );

    let inverted = HostEnrolment {
        not_after: Some(at(-2_000)),
        ..good.clone()
    };
    assert!(inverted.validate().is_err());
    let bad_id = HostEnrolment {
        host_id: HOST_ID.to_uppercase(),
        ..good
    };
    assert!(bad_id.validate().is_err());

    let empty_reason = HostRevocation {
        host_id: HOST_ID.to_string(),
        key: host.public().id(),
        since: at(0),
        reason: String::new(),
    };
    assert!(empty_reason.validate().is_err());
    assert!(HostRevocation::decode(&empty_reason.canonical_bytes()).is_err());
}

#[test]
fn host_ids_have_one_spelling() {
    assert!(strict_host_id(HOST_ID).is_ok());
    for bad in [
        "",
        "0190A7C4-5B1E-7C3A-9D2F-4E6A8B0C1D2E",
        "0190a7c45b1e7c3a9d2f4e6a8b0c1d2e",
        "{0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e}",
        "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2",
        "0190a7c4-5b1e-7c3a-9d2f_4e6a8b0c1d2e",
    ] {
        assert!(strict_host_id(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_detached_host_signature_is_bound_to_its_kind_root_and_payload() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let root = OwnerRootPublic::of(&owner);
    let payload = enrolment(&host, HOST_ID).canonical_bytes();
    let sig = HostDetachedSignature::sign(&owner, HostRecordKind::Enrolment, &payload);

    let parsed = HostDetachedSignature::parse(&sig.to_bytes()).unwrap();
    assert_eq!(parsed, sig);
    assert_eq!(sig.to_json()["kind"], "host-enrolment");
    assert_eq!(
        verify_host_detached(&root, HostRecordKind::Enrolment, &payload, &sig).unwrap(),
        HostPayload::Enrolment(enrolment(&host, HOST_ID))
    );

    // Another kind, another root, another payload.
    assert!(
        sig.verify(&owner.public(), HostRecordKind::Revocation, &payload)
            .is_err()
    );
    assert!(
        sig.verify(&host.public(), HostRecordKind::Enrolment, &payload)
            .is_err()
    );
    let other = enrolment(&host, OTHER_HOST_ID).canonical_bytes();
    assert!(
        sig.verify(&owner.public(), HostRecordKind::Enrolment, &other)
            .is_err()
    );
    // An issuer kind's word is not a host kind, and the reverse.
    let issuer_word = String::from_utf8(sig.to_bytes())
        .unwrap()
        .replace("host-enrolment", "enrolment");
    assert!(HostDetachedSignature::parse(issuer_word.as_bytes()).is_err());
    assert!(
        statecraft_envelope::issuer::DetachedSignature::parse(&sig.to_bytes()).is_err(),
        "an issuer reader accepted a host kind"
    );
    // A signature made under the issuer enrolment domain over the same bytes.
    let cross = HostDetachedSignature {
        signature: owner.sign(DOMAIN_ISSUER_ENROLMENT, &payload),
        ..sig
    };
    assert!(
        cross
            .verify(&owner.public(), HostRecordKind::Enrolment, &payload)
            .is_err()
    );
}

// ---------------------------------------------------------------------------
// Root set version 3 (section 3.5 rule 4)
// ---------------------------------------------------------------------------

#[test]
fn version_3_is_version_2_with_exactly_two_added_members() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let v3 = set(&owner, vec![enrolment(&host, HOST_ID)], vec![]);
    let bytes = v3.to_bytes();

    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let v2_json: serde_json::Value = serde_json::from_slice(&base(&owner).to_bytes()).unwrap();
    let mut added: Vec<&String> = json
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| !v2_json.as_object().unwrap().contains_key(*k))
        .collect();
    added.sort();
    assert_eq!(added, ["host_enrolments", "host_revocations"]);
    assert_eq!(json["schema_version"], 3);

    let doc = RootSetDocument::parse(&bytes).unwrap();
    assert_eq!(doc.v3(), Some(&v3));
    assert!(doc.v2().is_none());
    assert_eq!(RootSetV3::parse(&bytes).unwrap(), v3);

    // The digest covers the host members, so it is not the version 2 digest
    // and it moves when an enrolment is added.
    let verified = v3.verify().unwrap();
    assert_eq!(verified.digest, v3.digest());
    assert_ne!(v3.digest(), base(&owner).digest());
    assert_ne!(v3.digest(), set(&owner, vec![], vec![]).digest());

    // A version 2 document reads as before and enrols no host.
    let v2_doc = RootSetDocument::parse(&base(&owner).to_bytes()).unwrap();
    assert!(v2_doc.v3().is_none());
    assert!(v2_doc.v2().unwrap().verify().unwrap().hosts.is_empty());
}

#[test]
fn the_version_3_reader_is_strict() {
    let owner = signer(OWNER_LABEL);
    let v3 = set(
        &owner,
        vec![enrolment(&signer(HOST_LABEL), HOST_ID)],
        vec![],
    );
    let json: serde_json::Value = serde_json::from_slice(&v3.to_bytes()).unwrap();
    let edited = |f: &dyn Fn(&mut serde_json::Map<String, serde_json::Value>)| {
        let mut j = json.clone();
        f(j.as_object_mut().unwrap());
        serde_json::to_vec(&j).unwrap()
    };

    let unknown = edited(&|m| {
        m.insert("extra".into(), serde_json::json!(1));
    });
    assert!(RootSetDocument::parse(&unknown).is_err());
    let missing = edited(&|m| {
        m.remove("host_revocations");
    });
    assert!(RootSetDocument::parse(&missing).is_err());
    // Host members under schema_version 2 are unknown members there.
    let as_v2 = edited(&|m| {
        m.insert("schema_version".into(), serde_json::json!(2));
    });
    assert!(RootSetDocument::parse(&as_v2).is_err());
    let as_v4 = edited(&|m| {
        m.insert("schema_version".into(), serde_json::json!(4));
    });
    assert!(RootSetDocument::parse(&as_v4).is_err());
    let extra_in_item = edited(&|m| {
        m["host_enrolments"][0]
            .as_object_mut()
            .unwrap()
            .insert("note".into(), serde_json::json!("x"));
    });
    assert!(RootSetDocument::parse(&extra_in_item).is_err());
    // A revocation payload in the enrolments list is not an enrolment.
    let swapped = edited(&|m| {
        m["host_enrolments"][0]["payload"] = serde_json::json!({
            "host_id": HOST_ID,
            "key": signer(HOST_LABEL).public().id().0.to_hex(),
            "since": {"physical": T0, "logical": 0},
            "reason": "x",
        });
    });
    assert!(RootSetDocument::parse(&swapped).is_err());
}

#[test]
fn a_host_authorization_needs_a_pinned_root_that_may_authorize_and_its_own_domain() {
    let owner = signer(OWNER_LABEL);
    let stranger = signer(SECOND_HOST_LABEL);
    let host = signer(HOST_LABEL);
    let e = enrolment(&host, HOST_ID);

    // Signed by a key that is not a root of the set.
    let mut s = set(&owner, vec![], vec![]);
    s.host_enrolments = vec![authorize(&stranger, HostPayload::Enrolment(e.clone()))];
    assert!(s.verify().is_err());

    // Signed by the root under the issuer enrolment domain.
    let payload = HostPayload::Enrolment(e.clone());
    s.host_enrolments = vec![HostAuthorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(DOMAIN_ISSUER_ENROLMENT, &payload.canonical_bytes()),
        payload,
    }];
    assert!(s.verify().is_err());

    // A root whose window opens after the enrolment's not_before.
    let mut late = set(&owner, vec![e.clone()], vec![]);
    late.base.owner_roots[0].not_before = Some(at(0));
    assert!(late.verify().is_err());

    // A revoked root authorizes nothing at or after its since.
    let mut revoked = set(&owner, vec![e], vec![]);
    revoked.base.owner_roots[0].status = RootStatus::Revoked;
    revoked.base.owner_roots[0].since = Some(at(-5_000));
    assert!(revoked.verify().is_err());
}

#[test]
fn enrolment_rules_of_the_set() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let second = signer(SECOND_HOST_LABEL);

    // One enrolment per key, whatever the host id.
    let twice = set(
        &owner,
        vec![enrolment(&host, HOST_ID), enrolment(&host, OTHER_HOST_ID)],
        vec![],
    );
    assert!(twice.verify().is_err());

    // A host id may hold several keys, with overlapping windows.
    let rotating = set(
        &owner,
        vec![enrolment(&host, HOST_ID), enrolment(&second, HOST_ID)],
        vec![],
    )
    .verify()
    .unwrap();
    assert_eq!(rotating.hosts.len(), 2);

    // No host key is an owner root.
    assert!(
        set(&owner, vec![enrolment(&owner, HOST_ID)], vec![])
            .verify()
            .is_err()
    );

    // No host key is an issuer key.
    let issuer = signer(ISSUER_LABEL);
    let issuer_enrolment = IssuerPayload::Enrolment(Enrolment {
        issuer_id: Hash::of(b"test-only issuer identity"),
        public_key: issuer.public(),
        scope: "platform".to_string(),
        not_before: Some(at(-1_000)),
        not_after: None,
    });
    let mut with_issuer = set(&owner, vec![enrolment(&issuer, HOST_ID)], vec![]);
    with_issuer.base.enrolments = vec![Authorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(DOMAIN_ISSUER_ENROLMENT, &issuer_enrolment.canonical_bytes()),
        payload: issuer_enrolment,
    }];
    assert!(with_issuer.verify().is_err());

    // Without the host enrolment the set verifies, and its issuer key is
    // eligible in scope platform and never trusted in scope host.
    with_issuer.host_enrolments.clear();
    let v = with_issuer.verify().unwrap();
    assert!(matches!(
        v.eligibility(&issuer.public().id(), at(0), "platform"),
        IssuerEligibility::Eligible { .. }
    ));
    let line = record_line(&issuer).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&line), Some(&v), Some(at(0))),
        verdict(
            SignatureStatus::Pass,
            IssuerTrust::Unknown,
            Some("self-anchored")
        )
    );
    // An owner root is not trusted in scope host either.
    let owner_line = record_line(&owner).line_bytes();
    assert_eq!(
        verify_host_signature(RECORD, Some(&owner_line), Some(&v), Some(at(0))).issuer_trust,
        IssuerTrust::Unknown
    );
    // And an enrolled host key is never eligible in scope platform.
    let hosts = enrolled(&owner, &host);
    for scope in ["platform", "host"] {
        assert_eq!(
            hosts.eligibility(&host.public().id(), at(0), scope),
            IssuerEligibility::Unknown
        );
    }
}

#[test]
fn revocation_rules_of_the_set() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let revoke = |host_id: &str, key: KeyId| HostRevocation {
        host_id: host_id.to_string(),
        key,
        since: at(500),
        reason: "test-only".to_string(),
    };
    let key = host.public().id();

    // A key with no host enrolment.
    assert!(
        set(&owner, vec![], vec![revoke(HOST_ID, key)])
            .verify()
            .is_err()
    );
    // A key enrolled for another host id.
    assert!(
        set(
            &owner,
            vec![enrolment(&host, HOST_ID)],
            vec![revoke(OTHER_HOST_ID, key)]
        )
        .verify()
        .is_err()
    );
    // At most one revocation per key.
    assert!(
        set(
            &owner,
            vec![enrolment(&host, HOST_ID)],
            vec![revoke(HOST_ID, key), revoke(HOST_ID, key)]
        )
        .verify()
        .is_err()
    );

    // The checks a signing verb asks before the owner signs.
    let v = enrolled(&owner, &host);
    let root = owner.public().id();
    assert!(
        v.check_host_revocation(&root, &revoke(HOST_ID, key))
            .is_ok()
    );
    assert!(
        v.check_host_revocation(&root, &revoke(OTHER_HOST_ID, key))
            .is_err()
    );
    assert!(
        v.check_host_revocation(&key, &revoke(HOST_ID, key))
            .is_err()
    );
    assert!(
        v.check_host_enrolment(&root, &enrolment(&host, HOST_ID))
            .is_err()
    );
    assert!(
        v.check_host_enrolment(&root, &enrolment(&signer(SECOND_HOST_LABEL), HOST_ID))
            .is_ok()
    );
}
