//! Spec 129: the hub's route for a run that landed, against a scripted cell
//! on a loopback port. The body is platform spec 011's, member for member.

mod support;

use serde_json::{Value, json};
use statecraft_hosted::Origin;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{Cite, NotTaken};
use statecraft_hosted::moves::{Landed, MAX_HUMAN_ACTS, landed};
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
