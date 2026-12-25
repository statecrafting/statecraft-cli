//! Spec 129: the hub's route for a run that landed, against a scripted cell
//! on a loopback port. The body is platform spec 011's, member for member.

mod support;

use serde_json::{Value, json};
use statecraft_hosted::Origin;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{Cite, NotTaken};
use statecraft_hosted::moves::{
    Approved, Landed, MAX_HUMAN_ACTS, MAX_READY, ReadySet, approved, landed, ready_set,
};
use support::cell::{Cell, json as answer};

const HOST: &str = "0b9f6c1e-3d2a-4c5b-8e7f-1a2b3c4d5e6f";

fn cite(id: &str, c: char) -> Cite {
    Cite {
        id: id.into(),
        digest: format!("sha256:{}", c.to_string().repeat(64)),
    }
}

fn line() -> Landed {
    Landed {
        repository: "ab".repeat(32),
        run: "run-1".into(),
        loop_record: cite("run-1/1/loop/9", 'a'),
        land: cite("run-1/1/delivery/8", 'b'),
        human_acts: vec!["decision".into()],
    }
}

fn send(cell: &Cell, host: &str, line: &Landed) -> Result<(), NotTaken> {
    let credential: Credential = serde_json::from_value(json!({
        "origin": cell.origin, "accessToken": "access-token", "expiresIn": 3600, "issuedAt": 1,
        "scope": "hub:host",
    }))
    .unwrap();
    let origin = Origin::parse(&cell.origin).unwrap();
    landed(&Http::new(), &origin, &credential, host, line)
}

#[test]
fn a_line_is_the_platforms_body_with_the_bearer() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, json!({ "added": 0 }))));
    send(&cell, HOST, &line()).unwrap();
    let r = &cell.requests()[0];
    assert_eq!(
        (r.method.as_str(), r.path.as_str()),
        ("POST", "/api/hub/moves")
    );
    assert_eq!(r.header("authorization"), Some("Bearer access-token"));
    let line = line();
    assert_eq!(
        serde_json::from_slice::<Value>(&r.body).unwrap(),
        json!({
            "host": HOST, "move": "landed", "repository": line.repository, "run": "run-1",
            "loop": { "id": "run-1/1/loop/9", "digest": line.loop_record.digest },
            "land": { "id": "run-1/1/delivery/8", "digest": line.land.digest },
            "humanActs": ["decision"],
        })
    );
}

#[test]
fn a_line_that_breaks_a_rule_is_not_sent() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, json!({}))));
    let changed = |f: &dyn Fn(&mut Landed)| {
        let mut l = line();
        f(&mut l);
        l
    };
    for (member, l) in [
        ("repository", changed(&|l| l.repository = "/a".into())),
        ("run", changed(&|l| l.run = "two words".into())),
        ("loop", changed(&|l| l.loop_record.digest = "a".into())),
        ("land", changed(&|l| l.land.id = String::new())),
        ("humanActs", changed(&|l| l.human_acts = vec!["a b".into()])),
        (
            "humanActs",
            changed(&|l| l.human_acts = vec!["a".into(); MAX_HUMAN_ACTS + 1]),
        ),
    ] {
        let refused = NotTaken::Entry {
            status: 422,
            member: Some(member.into()),
        };
        assert_eq!(send(&cell, HOST, &l), Err(refused));
    }
    assert!(send(&cell, "no-uuid", &line()).is_err());
    assert!(cell.requests().is_empty());
}

#[test]
fn a_refusal_is_no_acknowledgement() {
    for (status, expected) in [
        (401, NotTaken::LoggedOut),
        (404, NotTaken::NotFound),
        (429, NotTaken::Busy),
        (503, NotTaken::Unanswered),
    ] {
        let cell = Cell::start(Box::new(move |_, _, _| answer(status, json!({}))));
        assert_eq!(send(&cell, HOST, &line()), Err(expected));
    }
}

/// R-4: the id covers the run and its two records, and not who acted.
#[test]
fn a_lines_id_covers_its_records_only() {
    let id = line().id();
    let mut l = line();
    l.human_acts.clear();
    assert_eq!(l.id(), id);
    l.land = cite("run-1/1/delivery/8", 'c');
    assert_ne!(l.id(), id);
}

#[test]
fn the_corpus_lines_are_the_platforms_bodies_and_held_to_its_rules() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, json!({ "added": 0 }))));
    let credential: Credential = serde_json::from_value(json!({
        "origin": cell.origin, "accessToken": "access-token", "expiresIn": 3600, "issuedAt": 1,
        "scope": "hub:host",
    }))
    .unwrap();
    let origin = Origin::parse(&cell.origin).unwrap();
    let http = Http::new();
    let send_set = |s: &ReadySet| ready_set(&http, &origin, &credential, HOST, s);
    let send_line = |l: &Approved| approved(&http, &origin, &credential, HOST, l);
    let (repository, commit) = ("ab".repeat(32), "c".repeat(40));
    let set = |commit: &str, ready: Vec<String>| ReadySet {
        repository: repository.clone(),
        commit: commit.into(),
        ready,
    };
    let line = |commit: &str, spec: &str| Approved {
        repository: repository.clone(),
        commit: commit.into(),
        spec: spec.into(),
    };
    let refused = |member: &str| {
        Err(NotTaken::Entry {
            status: 422,
            member: Some(member.into()),
        })
    };
    for (member, commit, ready) in [
        ("commit", "main", vec![]),
        ("ready", &*commit, vec!["/work/alpha".into()]),
        ("ready", &commit, vec!["x".into(); MAX_READY + 1]),
    ] {
        assert_eq!(send_set(&set(commit, ready)), refused(member));
    }
    assert_eq!(send_line(&line("main", "1-a")), refused("commit"));
    assert_eq!(send_line(&line(&commit, "two words")), refused("spec"));
    assert!(cell.requests().is_empty());

    send_set(&set(&commit, vec!["1-a".into()])).unwrap();
    send_line(&line(&commit, "1-a")).unwrap();
    let sent = cell.requests();
    assert!(sent.iter().all(|r| r.path == "/api/hub/moves"));
    let sent: Vec<Value> = sent
        .iter()
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(
        sent,
        [
            json!({ "host": HOST, "move": "ready-set", "repository": repository,
                "commit": commit, "ready": ["1-a"] }),
            json!({ "host": HOST, "move": "lifecycle", "repository": repository,
                "commit": commit, "spec": "1-a", "to": "approved" }),
        ]
    );
}
