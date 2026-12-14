//! Spec 130 section 3.3 at the record level: the ratification record is its
//! own kind in the run record, the run fold skips it, the latest record for a
//! spec is the one in force, and a record that cannot be read is unreadable
//! rather than read around (R-2).

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_run::halt;
use statecraft_run::ratification::{self, Act, Ratification, Unsigned, VerifiedAct};
use statecraft_run::record::{Chain, Entry, Identity, Kind, chain_path};
use statecraft_run::runs;
use std::path::Path;

fn git(dir: &Path, args: &[&str]) {
    let out = hermetic_git::command()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    git(dir.path(), &["config", "user.email", "t@example.com"]);
    git(dir.path(), &["config", "user.name", "t"]);
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "one"]);
    dir
}

fn ratified(spec: &str, text: &[u8], at: &str) -> Ratification {
    Ratification {
        spec: spec.to_string(),
        head: "1111111111111111111111111111111111111111".into(),
        sha256: ratification::file_digest(text),
        blob: "2222222222222222222222222222222222222222".into(),
        operator: "bart".into(),
        reason: "read and agreed".into(),
        act: Act::not_recorded(),
        at: at.to_string(),
    }
}

#[test]
fn a_ratification_is_one_record_of_its_own_kind_holding_every_member() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    let recorded = ratification::append(&mut chain, &ratified("107-x", b"the text", "t1")).unwrap();
    assert_eq!(chain.records().len(), 1);
    assert_eq!(recorded.position, 0);

    // The payload as stored: the kind, the subject, and the members of
    // section 3.3, with `act` the one word of a desk ratification.
    let payload = &chain.records()[0].payload;
    assert_eq!(payload["kind"], "ratification");
    assert_eq!(payload["subject"], "ratification");
    let detail = &payload["detail"];
    let mut members: Vec<&str> = detail
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    members.sort_unstable();
    assert_eq!(
        members,
        [
            "act", "at", "blob", "head", "operator", "reason", "sha256", "spec"
        ]
    );
    assert_eq!(detail["act"], "not-recorded");
    assert_eq!(detail["sha256"], ratification::file_digest(b"the text"));
    assert_eq!(detail["at"], "t1");

    // Read back from the file, the fold answers the same record and digest.
    let (reopened, _) = Chain::open(home.path(), target.path()).unwrap();
    let folded = ratification::fold(&reopened).unwrap();
    assert_eq!(folded, vec![recorded]);
    assert_eq!(folded[0].digest.len(), 64);
}

#[test]
fn the_run_fold_and_the_halt_fold_skip_the_kind() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    ratification::append(&mut chain, &ratified("107-x", b"text", "t1")).unwrap();
    // R-2: the run fold skips the kind, so a ratification is no run.
    assert!(runs(&chain).is_empty());
    // The halt fold reads only its own kind.
    assert!(halt::fold(&chain).unwrap().halted.is_empty());
    assert!(halt::admit(&chain).is_ok());
}

#[test]
fn the_latest_record_of_a_spec_is_the_one_in_force() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    ratification::append(&mut chain, &ratified("107-x", b"first", "t1")).unwrap();
    ratification::append(&mut chain, &ratified("108-y", b"other", "t2")).unwrap();
    let again = ratification::append(&mut chain, &ratified("107-x", b"second", "t3")).unwrap();
    let folded = ratification::fold(&chain).unwrap();
    assert_eq!(folded.len(), 3);
    assert_eq!(ratification::in_force(&folded, "107-x"), Some(&again));
    assert_eq!(
        ratification::in_force(&folded, "108-y")
            .unwrap()
            .detail
            .sha256,
        ratification::file_digest(b"other")
    );
    assert_eq!(ratification::in_force(&folded, "109-z"), None);
}

#[test]
fn a_verified_act_is_recorded_with_its_assurance_and_a_credential_only_for_passkey() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    let mut idp = ratified("107-x", b"text", "t1");
    idp.act = Act::Verified(VerifiedAct {
        id: "a".repeat(64),
        assurance: "idp".into(),
        credential: None,
        record: "b".repeat(64),
    });
    ratification::append(&mut chain, &idp).unwrap();
    let mut passkey = ratified("107-x", b"text", "t2");
    passkey.act = Act::Verified(VerifiedAct {
        id: "c".repeat(64),
        assurance: "passkey".into(),
        credential: Some("credential-1".into()),
        record: "d".repeat(64),
    });
    ratification::append(&mut chain, &passkey).unwrap();

    let stored = |n: usize| chain.records()[n].payload["detail"]["act"].clone();
    assert_eq!(stored(0)["assurance"], "idp");
    assert!(stored(0).get("credential").is_none(), "{}", stored(0));
    assert_eq!(stored(1)["credential"], "credential-1");
    let folded = ratification::fold(&chain).unwrap();
    assert_eq!(folded[0].detail.act, idp.act);
    assert_eq!(folded[1].detail.act, passkey.act);
    assert_eq!(
        folded[1].detail.act.body_value(),
        format!("{} assurance passkey", "c".repeat(64))
    );
    assert_eq!(
        Act::Unsigned(Unsigned::NotRecorded).body_value(),
        "not-recorded"
    );
}

#[test]
fn a_ratification_record_that_does_not_parse_or_a_torn_tail_is_unreadable() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    ratification::append(&mut chain, &ratified("107-x", b"text", "t1")).unwrap();
    // A record of the kind with a member this product does not know.
    chain
        .append(
            "ratification/1",
            "t2",
            &Entry {
                kind: Kind::Ratification,
                run_id: String::new(),
                attempt: 0,
                subject: ratification::SUBJECT.into(),
                idempotency_key: None,
                detail: serde_json::json!({"spec": "107-x", "approved": true}),
                effect_id: Identity::Absent,
            },
        )
        .unwrap();
    let refused = ratification::fold(&chain).unwrap_err();
    assert!(refused.detail.contains("record 1"), "{refused}");

    // A chain that ended mid-record: what the torn bytes said is unknown.
    let other = tempfile::tempdir().unwrap();
    let (mut whole, _) = Chain::open(other.path(), target.path()).unwrap();
    ratification::append(&mut whole, &ratified("107-x", b"text", "t1")).unwrap();
    let path = chain_path(other.path(), target.path());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"{\"recordId\":\"torn");
    std::fs::write(&path, bytes).unwrap();
    let (torn, report) = Chain::open(other.path(), target.path()).unwrap();
    assert!(report.torn_tail.is_some());
    assert!(ratification::fold(&torn).is_err());
}

#[test]
fn a_record_that_binds_no_sha256_is_not_appended() {
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    let mut wrong = ratified("107-x", b"text", "t1");
    wrong.sha256 = "sha256:abc".into();
    assert!(ratification::append(&mut chain, &wrong).is_err());
    assert!(chain.records().is_empty());
    assert!(ratification::is_spec_id("130-ratify-verb"));
    for id in ["", ".", "..", "a/b", "a:b", "a b", "-x~1^"] {
        assert!(!ratification::is_spec_id(id), "{id}");
    }
}

#[test]
fn a_delivery_effect_is_done_only_by_its_latest_settled_record_for_that_ratification() {
    use ratification::{Delivery, Effect};
    let home = tempfile::tempdir().unwrap();
    let target = repo();
    let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
    let recorded = ratification::append(&mut chain, &ratified("107-x", b"text", "t1")).unwrap();
    let mut note = |effect, state: &str, facts: serde_json::Value| {
        let delivery = Delivery {
            record: recorded.digest.clone(),
            spec: "107-x".into(),
            effect,
            state: state.into(),
            facts: serde_json::from_value(facts).unwrap(),
        };
        ratification::append_delivery(&mut chain, &delivery, "t2").unwrap();
    };
    note(Effect::Commit, "intent", serde_json::json!({}));
    note(Effect::Commit, "done", serde_json::json!({"commit": "c1"}));
    note(Effect::Push, "intent", serde_json::json!({}));
    note(
        Effect::Push,
        "failed",
        serde_json::json!({"failure": "git push failed"}),
    );
    note(Effect::PullRequest, "intent", serde_json::json!({}));

    let folded = ratification::deliveries(&chain).unwrap();
    assert_eq!(folded.len(), 5);
    let done = |effect| ratification::done(&folded, &recorded.digest, effect);
    assert_eq!(done(Effect::Commit).unwrap()["commit"], "c1");
    // A failed outcome is not done, and an intent alone settles nothing.
    assert!(done(Effect::Push).is_none());
    assert!(done(Effect::PullRequest).is_none());
    // Another ratification record's delivery is not this one's.
    assert!(ratification::done(&folded, "another-record", Effect::Commit).is_none());
    // The ratification fold reads only its own subject, and the run fold
    // skips the kind whole.
    assert_eq!(ratification::fold(&chain).unwrap().len(), 1);
    assert!(runs(&chain).is_empty());
    // As stored: the kind and the delivery subject.
    let payload = &chain.records()[1].payload;
    assert_eq!(payload["kind"], "ratification");
    assert_eq!(payload["subject"], "ratification-delivery");
    assert_eq!(payload["detail"]["effect"], "commit");
    assert_eq!(
        chain.records()[5].payload["detail"]["effect"],
        "pull-request"
    );
}
