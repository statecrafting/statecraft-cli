//! Spec 130 through the built binary: `spec ratify --act` (section 3.4;
//! R-3, the act cases of V-1).
//!
//! The repository is `spec_ratify`'s, with a hosted declaration committed
//! on `origin`'s `main` naming the cell and its `RepositoryId`. The issuer
//! root is pinned in the operator's host directory as `host login
//! --issuer-root` keeps it, and the act file is the form spec 121's worker
//! writes (`support/human_act_fixture.rs`). Every refusal is asserted by its
//! exit code and its reason word, and by the chain file holding no new line.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

#[path = "support/ratify_fixture.rs"]
mod ratify_fixture;

#[path = "support/human_act_fixture.rs"]
mod human_act_fixture;

use human_act_fixture::{RatifyAct, act_file, issuer, stranger};
use ratify_fixture::{SPEC, sha256};
use review_fixture::{Fixture, git};
use serde_json::Value;
use statecraft_envelope::hash::Hash;
use std::path::PathBuf;

/// A ratifiable draft whose declaration maps it to the fixture's
/// `RepositoryId`, published, with the issuer root pinned: the fixture,
/// the head and the draft's sha256.
fn hosted() -> (Fixture, String, String) {
    let (f, text) = Fixture::ratifiable();
    let t = f.target.path();
    std::fs::create_dir_all(t.join(".statecraft")).unwrap();
    std::fs::write(
        t.join(".statecraft/hosted.json"),
        human_act_fixture::declaration(),
    )
    .unwrap();
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "the hosted declaration"]);
    f.publish();
    human_act_fixture::pin(f.operator_home.path());
    let head = f.head();
    (f, head, sha256(&text))
}

/// Write `file` beside the fixture's scripts and name it.
fn write(f: &Fixture, name: &str, file: &[u8]) -> String {
    let path: PathBuf = f.bin.path().join(name);
    std::fs::write(&path, file).unwrap();
    path.to_string_lossy().into_owned()
}

/// The act file for `act`, signed by the pinned issuer at `idp`.
fn signed(f: &Fixture, act: &RatifyAct) -> String {
    let file = act_file(&act.bytes(), &issuer(), "idp");
    write(f, "act.json", &serde_json::to_vec(&file).unwrap())
}

/// A refusal: exit 2, the reason word, and nothing appended.
fn refuses(f: &Fixture, answer: &(i32, Value), reason: &str, lines: usize) {
    assert_eq!(answer.0, 2, "{}", answer.1);
    assert_eq!(answer.1["outcome"], "refused", "{}", answer.1);
    assert_eq!(answer.1["reason"], reason, "{}", answer.1);
    assert_eq!(f.chain_lines(), lines, "a refusal appends nothing");
}

#[test]
fn a_verified_act_for_these_bytes_is_recorded_though_its_window_has_passed() {
    let (f, head, digest) = hosted();
    let act = RatifyAct::new(SPEC, &head, &digest);
    let file = signed(&f, &act);
    let before = f.chain_lines();
    // The act's not_after is in 2026-09, long past: the record verifies by
    // the issuer's verified_at, never this host's clock.
    let (code, answer) = f.ratify(&head, &["--act", &file]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.chain_lines(), before + 1);
    let record = &f.ratifications()[0];
    let id = Hash::of(&act.bytes()).to_hex();
    assert_eq!(record["act"]["id"], id.as_str());
    assert_eq!(record["act"]["assurance"], "idp");
    // `idp` carries no credential.
    assert!(record["act"].get("credential").is_none(), "{record}");
    // The record digest is the human-act attestation's id.
    let carried: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(record["act"]["record"], carried["record"]["attestation"]);
    assert_eq!(record["sha256"], digest.as_str());
    assert_eq!(answer["act"], record["act"]);

    // With the digest also expected, both must match.
    let (code, answer) = f.ratify(&head, &["--expect-digest", &digest, "--act", &file]);
    assert_eq!(code, 0, "{answer}");
}

#[test]
fn an_act_for_another_digest_repository_spec_head_kind_or_decision_refuses_act_mismatch() {
    let (f, head, digest) = hosted();
    let lines = f.chain_lines();
    let good = RatifyAct::new(SPEC, &head, &digest);
    let cases: Vec<(&str, RatifyAct)> = vec![
        (
            "digest",
            RatifyAct {
                digest: "ab".repeat(32),
                ..good.clone()
            },
        ),
        (
            "construction",
            RatifyAct {
                construction: "git-blob",
                ..good.clone()
            },
        ),
        (
            "repository",
            RatifyAct {
                repository: "22".repeat(32),
                ..good.clone()
            },
        ),
        (
            "spec",
            RatifyAct {
                spec: "108-y".into(),
                ..good.clone()
            },
        ),
        (
            "head",
            RatifyAct {
                head: "cd".repeat(20),
                ..good.clone()
            },
        ),
        (
            "kind",
            RatifyAct {
                kind: "run.decide",
                ..good.clone()
            },
        ),
        (
            "superseded",
            RatifyAct {
                decision: "superseded",
                ..good.clone()
            },
        ),
    ];
    for (what, act) in cases {
        let file = signed(&f, &act);
        let answer = f.ratify(&head, &["--act", &file]);
        assert_eq!(answer.1["reason"], "act-mismatch", "{what}: {}", answer.1);
        refuses(&f, &answer, "act-mismatch", lines);
    }
}

#[test]
fn a_project_with_no_hosted_declaration_maps_to_no_repository_and_mismatches() {
    let (f, text) = Fixture::ratifiable();
    human_act_fixture::pin(f.operator_home.path());
    let head = f.head();
    let lines = f.chain_lines();
    let file = signed(&f, &RatifyAct::new(SPEC, &head, &sha256(&text)));
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "act-mismatch",
        lines,
    );
}

#[test]
fn a_record_that_does_not_verify_under_the_pin_refuses_signature_invalid() {
    let (f, head, digest) = hosted();
    let lines = f.chain_lines();
    let act = RatifyAct::new(SPEC, &head, &digest);
    // Signed by an issuer the pinned root set does not enrol.
    let file = act_file(&act.bytes(), &stranger(), "idp");
    let file = write(&f, "stranger.json", &serde_json::to_vec(&file).unwrap());
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-invalid",
        lines,
    );
    // A record for other act bytes.
    let other = RatifyAct {
        spec: "108-y".into(),
        ..act.clone()
    };
    let mut swapped = act_file(&act.bytes(), &issuer(), "idp");
    swapped["record"] = act_file(&other.bytes(), &issuer(), "idp")["record"].clone();
    let file = write(&f, "swapped.json", &serde_json::to_vec(&swapped).unwrap());
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-invalid",
        lines,
    );
    // Bytes that are not the act file's form, such as bare act bytes.
    let file = write(&f, "bare.cbor", &act.bytes());
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-invalid",
        lines,
    );
}

#[test]
fn no_record_carried_or_no_issuer_root_pinned_refuses_signature_unavailable() {
    let (f, head, digest) = hosted();
    let lines = f.chain_lines();
    let act = RatifyAct::new(SPEC, &head, &digest);
    let mut bare = act_file(&act.bytes(), &issuer(), "idp");
    bare.as_object_mut().unwrap().remove("record");
    let file = write(&f, "bare.json", &serde_json::to_vec(&bare).unwrap());
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-unavailable",
        lines,
    );

    // A session-confirmed record grants nothing.
    let session = act_file(&act.bytes(), &issuer(), "session");
    let file = write(&f, "session.json", &serde_json::to_vec(&session).unwrap());
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-unavailable",
        lines,
    );

    let file = signed(&f, &act);
    std::fs::remove_file(
        f.operator_home
            .path()
            .join(".statecraft-host/issuer-root.json"),
    )
    .unwrap();
    refuses(
        &f,
        &f.ratify(&head, &["--act", &file]),
        "signature-unavailable",
        lines,
    );
}

#[test]
fn the_earlier_checks_come_first_and_an_unreadable_file_is_a_failure() {
    let (f, head, digest) = hosted();
    let lines = f.chain_lines();
    let file = signed(&f, &RatifyAct::new(SPEC, &head, &digest));
    // `--expect-digest` is judged before the act.
    let answer = f.ratify(
        &head,
        &["--expect-digest", &"ab".repeat(32), "--act", &file],
    );
    refuses(&f, &answer, "stale-draft", lines);
    // A file that cannot be read appends nothing and is exit 4.
    let missing = f.bin.path().join("absent.json");
    let root = f.root();
    let (code, envelope) = f.envelope(&[
        "spec",
        "ratify",
        &root,
        SPEC,
        "--head",
        &head,
        "--act",
        missing.to_str().unwrap(),
        "bart",
        "why",
    ]);
    assert_eq!(code, 4, "{envelope}");
    assert_eq!(envelope["outcome"], "failed", "{envelope}");
    assert_eq!(f.chain_lines(), lines);
}
