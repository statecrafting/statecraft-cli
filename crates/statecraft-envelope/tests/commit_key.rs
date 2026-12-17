//! Spec 150 section 3.3: the commit-signing key, its entry kind in root set
//! version 3, and the commit signature in Git's SSH signature format.
//!
//! Every seed here is a conspicuously public, deterministic test-only value
//! derived from an ASCII label that says so. None is, or may become, a real
//! host key, commit-signing key, issuer key or owner root.

use statecraft_envelope::dimensions::IssuerTrust;
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    CommitKeyAuthorization, CommitKeyDetachedSignature, CommitKeyEnrolment, CommitKeyPayload,
    CommitKeyRecordKind, CommitKeyRevocation, HostAuthorization, HostEnrolment, HostPayload,
    HostRecordKind, RootSetV3, SCOPE_COMMIT, commit_signature, sign_commit, ssh_public_key,
    sshsig_sign, sshsig_verify, verify_commit, verify_commit_key_detached,
};
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerEligibility, IssuerIdentity, IssuerPayload, OwnerRoot,
    OwnerRootPublic, RootSetDocument, RootSetV2, VerifiedRootSet, identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::{
    CommitSigner, DOMAIN_COMMIT_KEY_ENROLMENT, DOMAIN_COMMIT_KEY_REVOCATION, DOMAIN_HOST_ENROLMENT,
    Signer,
};

const OWNER_LABEL: &str = "statecraft TEST-ONLY owner root seed: public, never production";
const HOST_LABEL: &str = "statecraft TEST-ONLY host key seed: public, never production";
const COMMIT_LABEL: &str = "statecraft TEST-ONLY commit-signing seed: public, never production";
const ISSUER_LABEL: &str = "statecraft TEST-ONLY online issuer seed: public, never production";

const HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2e";
const OTHER_HOST_ID: &str = "0190a7c4-5b1e-7c3a-9d2f-4e6a8b0c1d2f";

/// 2026-12-16T05:00:00Z in milliseconds.
const T0: u64 = 1_797_397_200_000;

const COMMIT: &[u8] = b"tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\n\
parent 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b\n\
author statecraft-test <test@example.invalid> 1797397200 +0000\n\
committer statecraft-test <test@example.invalid> 1797397200 +0000\n\
\n\
an agent-branch commit\n";

fn seed(label: &str) -> [u8; 32] {
    *blake3::hash(label.as_bytes()).as_bytes()
}

fn signer(label: &str) -> Signer {
    Signer::from_seed(&seed(label))
}

fn commit_signer() -> CommitSigner {
    CommitSigner::from_seed(&seed(COMMIT_LABEL))
}

fn at(ms_after: i64) -> Hlc {
    Hlc::new((T0 as i64 + ms_after) as u64, 0)
}

fn base(owner: &Signer, issuer: &Signer) -> RootSetV2 {
    let fact = identity_created_fact(&issuer.public(), at(-5_000));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(at(-5_000)),
        not_after: None,
    });
    RootSetV2 {
        root_set_version: 3,
        owner_roots: vec![OwnerRoot {
            public_key: owner.public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner.public().id(),
            signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
            payload,
        }],
        rotations: vec![],
        revocations: vec![],
    }
}

fn host_auth(owner: &Signer, host: &Signer) -> HostAuthorization {
    let payload = HostPayload::Enrolment(HostEnrolment {
        host_id: HOST_ID.into(),
        public_key: host.public(),
        not_before: at(-1_000),
        not_after: None,
    });
    HostAuthorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    }
}

fn commit_enrolment(public_key: statecraft_envelope::sign::PublicKey) -> CommitKeyEnrolment {
    CommitKeyEnrolment {
        host_id: HOST_ID.into(),
        public_key,
        not_before: at(-1_000),
        not_after: Some(at(100_000)),
    }
}

fn authorize(owner: &Signer, payload: CommitKeyPayload) -> CommitKeyAuthorization {
    CommitKeyAuthorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    }
}

fn set(
    owner: &Signer,
    commit: Option<Vec<CommitKeyEnrolment>>,
    revoked: Option<Vec<CommitKeyRevocation>>,
) -> RootSetV3 {
    let issuer = signer(ISSUER_LABEL);
    let host = signer(HOST_LABEL);
    RootSetV3 {
        base: base(owner, &issuer),
        host_enrolments: vec![host_auth(owner, &host)],
        host_revocations: vec![],
        commit_key_enrolments: commit.map(|l| {
            l.into_iter()
                .map(|e| authorize(owner, CommitKeyPayload::Enrolment(e)))
                .collect()
        }),
        commit_key_revocations: revoked.map(|l| {
            l.into_iter()
                .map(|r| authorize(owner, CommitKeyPayload::Revocation(r)))
                .collect()
        }),
    }
}

fn enrolled() -> VerifiedRootSet {
    let owner = signer(OWNER_LABEL);
    set(
        &owner,
        Some(vec![commit_enrolment(commit_signer().public())]),
        None,
    )
    .verify()
    .unwrap()
}

// ---------------------------------------------------------------------------
// The entry kind in root set version 3
// ---------------------------------------------------------------------------

#[test]
fn an_enrolled_commit_key_is_eligible_for_commit_signing_only() {
    let v = enrolled();
    let key = commit_signer().public().id();
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, Some(at(0))),
        (IssuerTrust::Pass, None)
    );
    // Never in scope host.
    assert_eq!(
        v.host_trust(&key, HOST_ID, Some(at(0))),
        (IssuerTrust::Unknown, Some("self-anchored"))
    );
    // Never in scope platform, nor in any other an issuer key answers.
    assert_eq!(
        v.eligibility(&key, at(0), "platform"),
        IssuerEligibility::Unknown
    );
    assert_eq!(
        v.eligibility(&key, at(0), SCOPE_COMMIT),
        IssuerEligibility::Unknown
    );
    // And a host key is never eligible for commit signing.
    let host = signer(HOST_LABEL).public().id();
    assert_eq!(
        v.commit_key_trust(&host, HOST_ID, Some(at(0))),
        (IssuerTrust::Unknown, Some("self-anchored"))
    );
    assert_eq!(
        v.commit_key_trust(&key, OTHER_HOST_ID, Some(at(0))),
        (IssuerTrust::Fail, Some("host-id-mismatch"))
    );
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, Some(at(-2_000))).1,
        Some("key-not-yet-effective")
    );
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, Some(at(100_001))).1,
        Some("key-expired")
    );
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, None).1,
        Some("evidence-time-unknown")
    );
}

#[test]
fn a_commit_key_equal_to_the_host_key_is_refused_at_enrolment() {
    let owner = signer(OWNER_LABEL);
    let host = signer(HOST_LABEL);
    let refused = set(&owner, Some(vec![commit_enrolment(host.public())]), None).verify();
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("a commit-signing key is a host key")
    );
    // And against a set already verified.
    let v = set(&owner, None, None).verify().unwrap();
    assert!(
        v.check_commit_key_enrolment(&owner.public().id(), &commit_enrolment(host.public()))
            .is_err()
    );
    assert!(
        v.check_commit_key_enrolment(
            &owner.public().id(),
            &commit_enrolment(commit_signer().public())
        )
        .is_ok()
    );
}

#[test]
fn an_owner_root_an_issuer_key_or_a_repeated_key_is_refused_as_a_commit_key() {
    let owner = signer(OWNER_LABEL);
    let issuer = signer(ISSUER_LABEL);
    for (key, why) in [
        (owner.public(), "a commit-signing key is an owner root"),
        (issuer.public(), "a commit-signing key is an issuer key"),
    ] {
        let err = set(&owner, Some(vec![commit_enrolment(key)]), None)
            .verify()
            .unwrap_err();
        assert!(err.to_string().contains(why), "{err}");
    }
    let twice = commit_enrolment(commit_signer().public());
    let err = set(&owner, Some(vec![twice.clone(), twice]), None)
        .verify()
        .unwrap_err();
    assert!(err.to_string().contains("enrolled more than once"), "{err}");
}

#[test]
fn a_host_key_that_is_an_enrolled_commit_key_is_refused_as_a_host_enrolment() {
    let v = enrolled();
    let owner = signer(OWNER_LABEL);
    let e = HostEnrolment {
        host_id: HOST_ID.into(),
        public_key: commit_signer().public(),
        not_before: at(0),
        not_after: None,
    };
    let err = v
        .check_host_enrolment(&owner.public().id(), &e)
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("a host key is a commit-signing key")
    );
}

#[test]
fn a_version_3_set_without_the_members_reads_and_digests_as_before() {
    let owner = signer(OWNER_LABEL);
    let without = set(&owner, None, None);
    let bytes = without.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(!text.contains("commit_key"));
    let RootSetDocument::V3(parsed) = RootSetDocument::parse(&bytes).unwrap() else {
        panic!("not version 3");
    };
    assert_eq!(parsed, without);
    assert_eq!(parsed.to_bytes(), bytes);
    let v = parsed.verify().unwrap();
    assert!(v.commit_keys.is_empty());
    assert_eq!(v.digest, without.digest());

    // Present but empty is kept as present, so it has its own digest.
    let empty = set(&owner, Some(vec![]), Some(vec![]));
    assert_ne!(empty.digest(), without.digest());
    let RootSetDocument::V3(reparsed) = RootSetDocument::parse(&empty.to_bytes()).unwrap() else {
        panic!("not version 3");
    };
    assert_eq!(reparsed, empty);
}

#[test]
fn the_members_round_trip_and_refuse_a_payload_of_another_kind() {
    let owner = signer(OWNER_LABEL);
    let revocation = CommitKeyRevocation {
        host_id: HOST_ID.into(),
        key: commit_signer().public().id(),
        since: at(50_000),
        reason: "test-only".into(),
    };
    let full = set(
        &owner,
        Some(vec![commit_enrolment(commit_signer().public())]),
        Some(vec![revocation.clone()]),
    );
    let RootSetDocument::V3(parsed) = RootSetDocument::parse(&full.to_bytes()).unwrap() else {
        panic!("not version 3");
    };
    assert_eq!(parsed, full);
    let v = parsed.verify().unwrap();
    let key = commit_signer().public().id();
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, Some(at(49_999))),
        (IssuerTrust::Pass, None)
    );
    assert_eq!(
        v.commit_key_trust(&key, HOST_ID, Some(at(50_000))),
        (IssuerTrust::Fail, Some("key-revoked"))
    );
    // A revoked key is not an allowed signer.
    assert_eq!(v.allowed_signers(), "");

    // A revocation stored under the enrolments is refused.
    let mut swapped = full.clone();
    swapped.commit_key_enrolments = Some(vec![authorize(
        &owner,
        CommitKeyPayload::Revocation(revocation),
    )]);
    assert!(swapped.verify().is_err());

    // A commit-key member that is not an array is refused.
    let text = String::from_utf8(set(&owner, Some(vec![]), None).to_bytes()).unwrap();
    let broken = text.replace(
        "\"commit_key_enrolments\": []",
        "\"commit_key_enrolments\": {}",
    );
    assert_ne!(broken, text);
    assert!(RootSetDocument::parse(broken.as_bytes()).is_err());
}

#[test]
fn the_owner_signs_a_commit_key_under_its_own_domains() {
    let owner = signer(OWNER_LABEL);
    let e = commit_enrolment(commit_signer().public());
    let bytes = e.canonical_bytes();
    assert_eq!(
        CommitKeyRecordKind::Enrolment.domain(),
        DOMAIN_COMMIT_KEY_ENROLMENT
    );
    assert_eq!(
        CommitKeyRecordKind::Revocation.domain(),
        DOMAIN_COMMIT_KEY_REVOCATION
    );
    let public = OwnerRootPublic {
        public_key: owner.public(),
    };
    let detached = CommitKeyDetachedSignature::sign(&owner, CommitKeyRecordKind::Enrolment, &bytes);
    assert!(
        verify_commit_key_detached(&public, CommitKeyRecordKind::Enrolment, &bytes, &detached)
            .is_ok()
    );
    // The same payload signed under the host enrolment domain is not a
    // commit-key authorization.
    let mut wrong = authorize(&owner, CommitKeyPayload::Enrolment(e.clone()));
    wrong.signature = owner.sign(DOMAIN_HOST_ENROLMENT, &bytes);
    let mut s = set(&owner, Some(vec![]), None);
    s.commit_key_enrolments = Some(vec![wrong]);
    assert!(s.verify().is_err());
    // And a commit-key payload is not a host enrolment.
    assert!(HostPayload::decode(HostRecordKind::Enrolment, &bytes).is_err());
    assert_eq!(CommitKeyEnrolment::decode(&bytes).unwrap(), e);
}

// ---------------------------------------------------------------------------
// The commit signature
// ---------------------------------------------------------------------------

#[test]
fn an_agent_branch_commit_is_signed_by_the_commit_key_and_not_by_the_host_key() {
    let commit = commit_signer();
    let host = signer(HOST_LABEL);
    let signed = sign_commit(&commit, COMMIT).unwrap();
    let text = String::from_utf8(signed.clone()).unwrap();
    assert!(text.contains("\ngpgsig -----BEGIN SSH SIGNATURE-----\n "));
    assert!(text.contains("\n -----END SSH SIGNATURE-----\n\nan agent-branch commit\n"));

    let (payload, _) = commit_signature(&signed).unwrap().unwrap();
    assert_eq!(payload, COMMIT);
    let by = verify_commit(&signed).unwrap();
    assert_eq!(by, commit.public());
    assert_ne!(by, host.public());

    // Its signer is eligible for commit signing and the host key is not.
    let v = enrolled();
    assert_eq!(
        v.commit_key_trust(&by.id(), HOST_ID, Some(at(0))).0,
        IssuerTrust::Pass
    );
    assert_eq!(
        v.commit_key_trust(&host.public().id(), HOST_ID, Some(at(0)))
            .0,
        IssuerTrust::Unknown
    );
}

#[test]
fn a_changed_commit_fails_and_a_signed_one_is_not_signed_twice() {
    let commit = commit_signer();
    let signed = sign_commit(&commit, COMMIT).unwrap();
    let tampered = String::from_utf8(signed.clone())
        .unwrap()
        .replace("an agent-branch commit", "another commit")
        .into_bytes();
    assert!(verify_commit(&tampered).is_err());
    assert!(sign_commit(&commit, &signed).is_err());
    assert!(verify_commit(COMMIT).is_err());
    assert!(commit_signature(COMMIT).unwrap().is_none());
}

#[test]
fn the_ssh_signature_is_bound_to_the_git_namespace_and_its_message() {
    let commit = commit_signer();
    let armored = sshsig_sign(&commit, b"message");
    assert!(armored.starts_with("-----BEGIN SSH SIGNATURE-----\n"));
    assert!(armored.ends_with("\n-----END SSH SIGNATURE-----\n"));
    assert!(armored.lines().all(|l| l.len() <= 70));
    assert_eq!(
        sshsig_verify(&armored, b"message").unwrap(),
        commit.public()
    );
    assert!(sshsig_verify(&armored, b"other").is_err());
    let truncated = armored.replacen("U1NIU0lH", "U1NIU0lI", 1);
    assert!(sshsig_verify(&truncated, b"message").is_err());
}

#[test]
fn the_allowed_signers_list_names_each_enrolled_commit_key() {
    let v = enrolled();
    let key = ssh_public_key(&commit_signer().public());
    assert!(key.starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI"));
    assert_eq!(
        v.allowed_signers(),
        format!("{HOST_ID} namespaces=\"git\" {key}\n")
    );
}
