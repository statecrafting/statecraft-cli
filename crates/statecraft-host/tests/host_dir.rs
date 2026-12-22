//! Spec 121's host directory: owner-only directories (section 3.3 rule 1),
//! the one-worker lock (section 3.4 rule 1), the issuer root pin (section 3.2
//! rule 7) and the enrolment. Every seed is a public, test-only value.

#![cfg(unix)]

use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment as IssuerEnrolment, IssuerIdentity, IssuerPayload, OwnerRoot,
    RootSetV2, identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_host::dir::{HostDir, ISSUER_ROOT};
use statecraft_host::enrolment::{Enrolment, WorkerState, person_of};
use statecraft_host::lock::{self, LockError};
use statecraft_host::pin::{self, MAX_PIN, Pin};
use std::os::unix::fs::PermissionsExt;

fn mode(p: &std::path::Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

fn host() -> (tempfile::TempDir, HostDir) {
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join(".statecraft-host"));
    dir.ensure().unwrap();
    (t, dir)
}

/// A version 2 root set enrolling one issuer, as its JSON file.
fn root_set_file() -> Vec<u8> {
    let owner = Signer::from_seed(&[7; 32]);
    let issuer = Signer::from_seed(&[9; 32]);
    let at = Hlc::new(1_790_000_000_000, 0);
    let fact = identity_created_fact(&issuer.public(), at);
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(IssuerEnrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(at),
        not_after: None,
    });
    let signature = owner.sign(payload.kind().domain(), &payload.canonical_bytes());
    RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner.public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner.public().id(),
            payload,
            signature,
        }],
        rotations: vec![],
        revocations: vec![],
    }
    .to_bytes()
}

#[test]
fn ensure_creates_the_host_directory_and_credentials_owner_only() {
    let (_t, dir) = host();
    assert_eq!(mode(dir.root()), 0o700);
    assert_eq!(mode(&dir.root().join("credentials")), 0o700);
    assert!(dir.check_owner_only().is_ok());
    assert_eq!(
        dir.hub_credentials(),
        dir.root().join("credentials").join("hub")
    );
}

#[test]
fn a_host_directory_or_credentials_readable_by_others_is_refused_never_changed() {
    let (_t, dir) = host();
    std::fs::set_permissions(dir.root(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(dir.check_owner_only().unwrap_err().contains("0755"));
    assert!(dir.ensure().is_err());
    assert_eq!(mode(dir.root()), 0o755);

    std::fs::set_permissions(dir.root(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let credentials = dir.root().join("credentials");
    std::fs::set_permissions(&credentials, std::fs::Permissions::from_mode(0o750)).unwrap();
    assert!(dir.check_owner_only().unwrap_err().contains("credentials"));
}

#[test]
fn a_second_worker_lock_is_refused_while_the_first_is_held() {
    let (_t, dir) = host();
    assert_eq!(lock::held(&dir), Some(false));
    let first = lock::acquire(&dir).unwrap();
    assert!(matches!(lock::acquire(&dir), Err(LockError::Held)));
    assert_eq!(lock::held(&dir), Some(true));
    drop(first);
    assert_eq!(lock::held(&dir), Some(false));
    assert!(lock::acquire(&dir).is_ok());
}

#[test]
fn a_valid_pin_file_is_copied_owner_only_and_loads_to_the_same_set() {
    let (t, dir) = host();
    let named = t.path().join("issuer-root.public.json");
    std::fs::write(&named, root_set_file()).unwrap();
    let pin = pin::read_named(&named).unwrap();
    pin::store(&dir, &pin).unwrap();
    assert_eq!(mode(&dir.file(ISSUER_ROOT)), 0o600);
    assert_eq!(
        std::fs::read(dir.file(ISSUER_ROOT)).unwrap(),
        root_set_file()
    );
    let loaded = pin::load(&dir).unwrap().unwrap();
    assert_eq!(loaded.digest(), pin.digest());
    assert_eq!(loaded.digest().len(), 64);
    assert!(pin::remove(&dir).unwrap());
    assert!(pin::load(&dir).unwrap().is_none());
}

#[test]
fn a_link_a_directory_a_large_file_or_not_a_root_set_is_refused() {
    let (t, _dir) = host();
    let real = t.path().join("real.json");
    std::fs::write(&real, root_set_file()).unwrap();
    let link = t.path().join("link.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(
        pin::read_named(&link)
            .unwrap_err()
            .contains("symbolic link")
    );
    assert!(
        pin::read_named(t.path())
            .unwrap_err()
            .contains("not a regular file")
    );
    let large = t.path().join("large.json");
    std::fs::write(&large, vec![b' '; MAX_PIN as usize + 1]).unwrap();
    assert!(pin::read_named(&large).unwrap_err().contains("1 MiB"));
    let junk = t.path().join("junk.json");
    std::fs::write(&junk, b"{\"schema_version\": 2}").unwrap();
    assert!(pin::read_named(&junk).is_err());
    let legacy = br#"{"root_set_version":1,"roots":[],"signed_by":"x","origin":"pinned"}"#;
    assert!(Pin::parse(legacy).is_err());
    assert!(pin::read_named(&t.path().join("absent.json")).is_err());
}

#[test]
fn a_stored_pin_another_user_could_read_is_never_loaded() {
    let (t, dir) = host();
    let named = t.path().join("p.json");
    std::fs::write(&named, root_set_file()).unwrap();
    pin::store(&dir, &pin::read_named(&named).unwrap()).unwrap();
    std::fs::set_permissions(
        dir.file(ISSUER_ROOT),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    assert!(pin::load(&dir).is_err());
}

#[test]
fn the_enrolment_and_worker_state_round_trip_owner_only() {
    let (_t, dir) = host();
    assert!(Enrolment::read(&dir).unwrap().is_none());
    let e = Enrolment {
        origin: "https://cell.example".into(),
        person: Some("rae@example.test".into()),
        enrolled_at: 1,
    };
    e.write(&dir).unwrap();
    assert_eq!(mode(&dir.file("enrolment.json")), 0o600);
    assert_eq!(Enrolment::read(&dir).unwrap(), Some(e));
    assert!(Enrolment::remove(&dir).unwrap());
    assert!(!Enrolment::remove(&dir).unwrap());

    let w = WorkerState {
        last_contact: Some(5),
        applied_generation: Some(3),
        last_stop: None,
    };
    w.write(&dir).unwrap();
    assert_eq!(WorkerState::read(&dir).unwrap(), Some(w.clone()));
    // Spec 176 section 3.5: a stop word joins what the file holds.
    WorkerState::record_stop(&dir, "requested").unwrap();
    let last_stop = Some("requested".to_string());
    let stopped = WorkerState { last_stop, ..w };
    assert_eq!(WorkerState::read(&dir).unwrap(), Some(stopped));
    // A file an earlier release wrote has no such member and still reads.
    std::fs::write(
        dir.file("worker.json"),
        r#"{"lastContact":5,"appliedGeneration":3}"#,
    )
    .unwrap();
    let earlier = WorkerState::read(&dir).unwrap().unwrap();
    assert_eq!((earlier.last_contact, earlier.last_stop), (Some(5), None));

    // One that cannot be read is an error, and what it holds is kept.
    let path = dir.file("worker.json");
    let open = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode));
    let before = std::fs::read(&path).unwrap();
    open(0o644).unwrap();
    assert!(WorkerState::record_stop(&dir, "requested").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    open(0o600).unwrap();
    // One that does not parse holds nothing to keep.
    std::fs::write(&path, "{").unwrap();
    WorkerState::record_stop(&dir, "requested").unwrap();
    let state = WorkerState::read(&dir).unwrap().unwrap();
    assert_eq!(state.last_stop.as_deref(), Some("requested"));
}

#[test]
fn the_person_is_read_from_the_tokens_claims_for_display_only() {
    // {"email":"rae@example.test","sub":"s-1"} and {"sub":"s-1"}, base64url.
    let with_email = "h.eyJlbWFpbCI6InJhZUBleGFtcGxlLnRlc3QiLCJzdWIiOiJzLTEifQ.s";
    assert_eq!(person_of(with_email).as_deref(), Some("rae@example.test"));
    let sub_only = "h.eyJzdWIiOiJzLTEifQ.s";
    assert_eq!(person_of(sub_only).as_deref(), Some("s-1"));
    assert_eq!(person_of("opaque-token"), None);
    assert_eq!(person_of("h.!!!.s"), None);
}
