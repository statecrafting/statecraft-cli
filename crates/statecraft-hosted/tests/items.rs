//! Spec 129: the hub's item routes for a host, against a scripted cell on a
//! loopback port. The bodies are platform spec 011's, member for member.

mod support;

use serde_json::{Value, json};
use statecraft_hosted::Origin;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{
    As, Cite, Cited, Kind, Listing, MAX_PAGES, NotRead, NotTaken, Op, PAGE, Publish, Published,
    holds_host, publish, published,
};
use std::collections::BTreeMap;
use support::cell::{Answer, Cell, json as answer};

const HOST: &str = "0b9f6c1e-3d2a-4c5b-8e7f-1a2b3c4d5e6f";
const TOKEN: &str = "access-token-secret-value";

fn credential(origin: &str) -> Credential {
    serde_json::from_value(json!({
        "origin": origin, "accessToken": TOKEN, "expiresIn": 3600, "issuedAt": 1,
        "scope": "hub:host",
    }))
    .unwrap()
}

fn digest(c: char) -> String {
    format!("sha256:{}", c.to_string().repeat(64))
}

fn cite(id: &str, c: char) -> Cite {
    Cite {
        id: id.into(),
        digest: digest(c),
    }
}

fn map(members: &[(&str, &str)]) -> BTreeMap<String, String> {
    members
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn open() -> Publish {
    Publish {
        op: Op::Open,
        kind: Kind::Question,
        repository: "ab".repeat(32),
        spec: Some("080-work-order".into()),
        source: map(&[
            ("run", "run-1"),
            ("attempt", "1"),
            ("question", "question-000001"),
        ]),
        subject: cite("run-1/1/question/4", 'a'),
        assignee: Some("ada".into()),
        expires: Some(1_793_001_800_000),
        recorded_at: None,
        detail: map(&[("tool", "Bash"), ("inputDigest", &digest('b'))]),
        record: None,
        closes: None,
    }
}

fn failed() -> Publish {
    Publish {
        kind: Kind::DeliveryFailed,
        source: map(&[("run", "run-1"), ("head", "0123abcd")]),
        subject: cite("run-1/1/delivery-result/9", 'a'),
        expires: None,
        detail: map(&[
            ("result", "failed"),
            ("next", "operator"),
            ("nextReason", "delivery-failed"),
        ]),
        ..open()
    }
}

fn resolve() -> Publish {
    Publish {
        op: Op::Resolve,
        assignee: None,
        expires: None,
        detail: BTreeMap::new(),
        record: Some(cite("run-1/1/question-answer/5", 'c').into()),
        closes: Some(As::ResolvedElsewhere),
        ..open()
    }
}

fn send(cell: &Cell, entry: &Publish) -> Result<Published, NotTaken> {
    let origin = Origin::parse(&cell.origin).unwrap();
    publish(
        &Http::new(),
        &origin,
        &credential(&cell.origin),
        HOST,
        entry,
    )
}

fn answering(status: u16, body: Value) -> Cell {
    Cell::start(Box::new(move |_, _, _| answer(status, body.clone())))
}

#[test]
fn an_entry_is_the_platforms_body_with_the_bearer() {
    let cell = answering(200, json!({ "outcome": "opened", "item": HOST }));
    assert_eq!(send(&cell, &open()).unwrap().outcome, "opened");
    send(&cell, &resolve()).unwrap();
    let reqs = cell.requests();
    assert_eq!(
        (reqs[0].method.as_str(), reqs[0].path.as_str()),
        ("POST", "/api/hub/items")
    );
    assert_eq!(
        reqs[0].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let sent = |n: usize| serde_json::from_slice::<Value>(&reqs[n].body).unwrap();
    let source = json!({ "run": "run-1", "attempt": "1", "question": "question-000001" });
    let subject = json!({ "id": "run-1/1/question/4", "digest": digest('a') });
    assert_eq!(
        sent(0),
        json!({
            "host": HOST, "op": "open", "kind": "question", "repository": "ab".repeat(32),
            "spec": "080-work-order", "source": source, "subject": subject,
            "assignee": "ada", "expires": 1_793_001_800_000u64,
            "detail": { "tool": "Bash", "inputDigest": digest('b') },
        })
    );
    assert_eq!(
        sent(1),
        json!({
            "host": HOST, "op": "resolve", "kind": "question", "repository": "ab".repeat(32),
            "spec": "080-work-order", "source": source, "subject": subject,
            "record": { "id": "run-1/1/question-answer/5", "digest": digest('c') },
            "as": "resolved-elsewhere",
        })
    );
}

/// R-4: the id covers the kind, key, action, subject and cited digest, and
/// nothing that a replay could change.
#[test]
fn a_publish_id_covers_its_key_action_and_digests_only() {
    let id = open().id();
    let changed = |f: &dyn Fn(&mut Publish)| {
        let mut p = open();
        f(&mut p);
        p.id()
    };
    assert_eq!(id, changed(&|p| p.expires = None));
    assert_eq!(id, changed(&|p| p.assignee = None));
    assert_eq!(id.len(), 64);
    let others = [
        changed(&|p| p.subject.digest = digest('d')),
        changed(&|p| p.repository = "cd".repeat(32)),
        changed(&|p| p.source = map(&[("run", "run-2")])),
        resolve().id(),
        Publish {
            record: Some(cite("other", 'e').into()),
            ..resolve()
        }
        .id(),
    ];
    for (n, other) in others.iter().enumerate() {
        assert_ne!(&id, other, "{n}");
        assert!(!others[..n].contains(other), "{n}");
    }
}

#[test]
fn each_refusal_is_read_and_none_is_an_acknowledgement() {
    let entry = |status, member: Option<&str>| NotTaken::Entry {
        status,
        member: member.map(str::to_string),
    };
    for (status, body, expected) in [
        (401, json!({}), NotTaken::LoggedOut),
        (404, json!({ "error": "not found" }), NotTaken::NotFound),
        (
            422,
            json!({ "error": "invalid", "member": "detail.tool" }),
            entry(422, Some("detail.tool")),
        ),
        (
            413,
            json!({ "member": "source.run" }),
            entry(413, Some("source.run")),
        ),
        // The hub's words are kept only where they name a member.
        (
            422,
            json!({ "member": "a sentence the hub wrote" }),
            entry(422, None),
        ),
        (422, json!("no object"), entry(422, None)),
        (429, json!({}), NotTaken::Busy),
        (403, json!({ "error": "forbidden" }), NotTaken::Caller(403)),
        (409, json!({}), NotTaken::Caller(409)),
        (503, json!({}), NotTaken::Unanswered),
        (302, json!({}), NotTaken::Unanswered),
        // A success whose word cannot be read acknowledges nothing.
        (200, json!({ "ok": true }), NotTaken::Unanswered),
    ] {
        let cell = answering(status, body);
        assert_eq!(send(&cell, &open()), Err(expected), "{status}");
    }
}

#[test]
fn a_hub_never_reached_is_told_from_an_answer_that_was_lost() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let nobody = Cell {
        origin: format!("http://127.0.0.1:{port}"),
        requests: Default::default(),
    };
    assert_eq!(send(&nobody, &open()), Err(NotTaken::Unsent));
    // Read in full, then answered with a body shorter than it declares.
    let cell = Cell::start(Box::new(|_, _, _| Answer {
        status: 200,
        headers: vec![("Content-Encoding".into(), "identity".into())],
        body: b"{\"outcome\":".to_vec(),
    }));
    assert_eq!(send(&cell, &open()), Err(NotTaken::Unanswered));
    assert_eq!(cell.requests().len(), 1);
}

/// I-1: a value outside its member's pattern is refused here, so no sentence,
/// path or unnamed member is ever put in a request.
#[test]
fn an_entry_that_breaks_the_platforms_rules_is_never_sent() {
    let cell = answering(200, json!({ "outcome": "opened" }));
    type Break = Box<dyn Fn(&mut Publish)>;
    let source = |k: &'static str, v: &'static str| -> Break {
        Box::new(move |p| {
            p.source.insert(k.into(), v.into());
        })
    };
    let detail = |k: &'static str, v: &'static str| -> Break {
        Box::new(move |p| {
            p.detail.insert(k.into(), v.into());
        })
    };
    let cases: Vec<(&str, Break)> = vec![
        (
            "repository",
            Box::new(|p| p.repository = "/work/alpha".into()),
        ),
        ("spec", Box::new(|p| p.spec = Some("two words".into()))),
        ("source", source("run", "~/run")),
        ("source", source("question", "question-one")),
        ("source", source("path", "x")),
        ("subject", Box::new(|p| p.subject.digest = "a".repeat(64))),
        ("subject", Box::new(|p| p.subject.id = "x".repeat(257))),
        ("assignee", Box::new(|p| p.assignee = Some("a b".into()))),
        ("detail", detail("tool", "run the tests")),
        ("detail", detail("input", "x")),
        ("detail", detail("inputDigest", "b")),
        (
            "record",
            Box::new(|p| p.record = Some(cite("r", 'c').into())),
        ),
        ("record", Box::new(|p| p.op = Op::Withdraw)),
        ("as", Box::new(|p| p.closes = Some(As::Expired))),
    ];
    for (member, change) in cases {
        let mut p = open();
        change(&mut p);
        let refused = NotTaken::Entry {
            status: 422,
            member: Some(member.into()),
        };
        assert_eq!(send(&cell, &p), Err(refused), "{member}");
    }
    let origin = Origin::parse(&cell.origin).unwrap();
    let c = credential(&cell.origin);
    assert!(publish(&Http::new(), &origin, &c, "../x", &open()).is_err());
    assert!(cell.requests().is_empty());
}

/// The same for a failed delivery, whose members are its own.
#[test]
fn a_failed_delivery_has_its_own_source_and_closed_words() {
    let cell = answering(200, json!({ "outcome": "opened" }));
    send(&cell, &failed()).unwrap();
    let sent: Value = serde_json::from_slice(&cell.requests()[0].body).unwrap();
    assert_eq!(sent["kind"], "delivery-failed");
    assert_eq!(
        sent["source"],
        json!({ "run": "run-1", "head": "0123abcd" })
    );
    let detail = |k: &str, v: &str| {
        let mut p = failed();
        p.detail.insert(k.into(), v.into());
        ("detail", p)
    };
    let cases = [
        detail("result", "passed"),
        detail("next", "land"),
        detail("nextReason", "two words"),
        detail("tool", "Bash"),
        (
            "source",
            Publish {
                source: open().source,
                ..failed()
            },
        ),
        (
            "source",
            Publish {
                source: failed().source,
                ..open()
            },
        ),
        (
            "expires",
            Publish {
                expires: Some(1),
                ..failed()
            },
        ),
        // The platform admits it on a stop alone.
        (
            "recordedAt",
            Publish {
                recorded_at: Some(1),
                ..failed()
            },
        ),
    ];
    for (member, p) in cases {
        assert_eq!(p.check(), Err(member));
    }
}

/// The source members of each kind sent, against the platform's own table:
/// `Kind::source_members` in `crates/statecraft-hub/src/inbox/wire.rs` at
/// platform commit 35f2ff55. The hub refuses a source with any other member.
#[test]
fn each_kinds_source_members_are_the_platforms() {
    let platform: [(&str, Kind, &[&str]); 5] = [
        ("question", Kind::Question, &["run", "attempt", "question"]),
        ("delivery-failed", Kind::DeliveryFailed, &["run", "head"]),
        ("loop-stopped", Kind::LoopStopped, &["invocation"]),
        ("candidate", Kind::Candidate, &["run", "candidate"]),
        ("ratify", Kind::Ratify, &["spec"]),
    ];
    for (word, kind, members) in platform {
        assert_eq!(serde_json::to_value(kind).unwrap(), word);
        assert_eq!(kind.source_members(), members, "{word}");
        let source = |members: &[&str]| -> BTreeMap<String, String> {
            let value = |m: &str| {
                if m == "question" {
                    "question-000001"
                } else {
                    "x"
                }
            };
            members
                .iter()
                .map(|m| (m.to_string(), value(m).into()))
                .collect()
        };
        let entry = |source| Publish {
            kind,
            source,
            expires: None,
            assignee: None,
            detail: match kind {
                Kind::Ratify => map(&[("commit", &"a".repeat(40))]),
                _ => BTreeMap::new(),
            },
            ..open()
        };
        assert_eq!(entry(source(members)).check(), Ok(()), "{word}");
        let more = [members, &["more"]].concat();
        for wrong in [&more[..], &members[1..]] {
            assert_eq!(entry(source(wrong)).check(), Err("source"), "{word}");
        }
    }
}

/// A loop's stop carries the platform's closed stop words, and nothing else.
#[test]
fn a_loop_stop_has_its_own_closed_words() {
    let with = |k: &str, v: &str| {
        Publish {
            kind: Kind::LoopStopped,
            source: map(&[("invocation", "loop-1-2")]),
            expires: None,
            detail: map(&[(k, v)]),
            ..open()
        }
        .check()
    };
    for word in [
        "waiting",
        "operator-required",
        "delivery-failed",
        "halted",
        "refused",
        "failed",
    ] {
        assert_eq!(with("stop", word), Ok(()));
    }
    assert_eq!(with("reason", "mode-operator"), Ok(()));
    assert_eq!(with("run", "run-1"), Ok(()));
    for (k, v) in [
        ("stop", "idle"),
        ("stop", "bound"),
        ("reason", "two words"),
        ("run", "/work/alpha"),
        ("detail", "x"),
        ("next", "decide"),
    ] {
        assert_eq!(with(k, v), Err("detail"), "{k} {v}");
    }
}

/// A candidate carries `next`, the five reasons the platform admits, and its
/// attempt (spec 209 R-1).
#[test]
fn a_candidate_has_its_own_closed_words() {
    let with = |k: &str, v: &str| {
        Publish {
            kind: Kind::Candidate,
            source: map(&[("run", "run-1"), ("candidate", "0123abcd")]),
            expires: None,
            detail: map(&[(k, v)]),
            ..open()
        }
        .check()
    };
    for (k, v) in [
        ("next", "decide"),
        ("next", "operator"),
        ("nextReason", "mode-operator"),
        ("nextReason", "hold-not-reworkable"),
        ("nextReason", "rework-bound"),
        ("nextReason", "authority-change"),
        ("nextReason", "not-accepted"),
        ("attempt", "1"),
        ("attempt", "4294967295"),
    ] {
        assert_eq!(with(k, v), Ok(()), "{k} {v}");
    }
    for (k, v) in [
        ("next", "land"),
        ("nextReason", "delivery-failed"),
        ("nextReason", "attempt-not-completed"),
        ("nextReason", "withheld"),
        ("result", "failed"),
        ("word", "accepted"),
        ("attempt", ""),
        ("attempt", "0"),
        ("attempt", "01"),
        ("attempt", "+1"),
        ("attempt", "1 "),
        ("attempt", "42949672950"),
    ] {
        assert_eq!(with(k, v), Err("detail"), "{k} {v}");
    }
}

/// A draft names its commit, and ends at one: never at a record, as a
/// record's need never ends at a commit.
#[test]
fn a_draft_has_a_commit_and_no_assignee() {
    let commit = "a".repeat(40);
    let draft = Publish {
        kind: Kind::Ratify,
        source: map(&[("spec", "012-x")]),
        assignee: None,
        expires: None,
        detail: map(&[("commit", &commit)]),
        ..open()
    };
    let ended = |record: Cited, of: &Publish| Publish {
        op: Op::Withdraw,
        detail: BTreeMap::new(),
        record: Some(record),
        ..of.clone()
    };
    let at = |commit: &str| Cited::Commit {
        commit: commit.into(),
    };
    assert_eq!(draft.check(), Ok(()));
    let withdrawn = ended(at(&commit), &draft);
    assert_eq!(withdrawn.check(), Ok(()));
    let sent = serde_json::to_value(&withdrawn).unwrap();
    assert_eq!(sent["record"], json!({ "commit": commit }));
    assert_eq!(serde_json::from_value::<Publish>(sent).unwrap(), withdrawn);
    assert_ne!(withdrawn.id(), ended(at(&"b".repeat(40)), &draft).id());

    let change = |change: fn(&mut Publish)| {
        let mut p = draft.clone();
        change(&mut p);
        p.check()
    };
    assert_eq!(change(|p| p.detail.clear()), Err("detail"));
    assert_eq!(
        change(|p| p.detail = map(&[("commit", "main")])),
        Err("detail")
    );
    assert_eq!(change(|p| p.assignee = Some("ada".into())), Err("assignee"));
    assert_eq!(ended(cite("r", 'c').into(), &draft).check(), Err("record"));
    assert_eq!(ended(at("abc"), &draft).check(), Err("record"));
    let mut question = open();
    question.expires = None;
    question.assignee = None;
    assert_eq!(ended(at(&commit), &question).check(), Err("record"));
}

fn uuid(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// One entry of platform B-13's page.
fn listed(n: usize) -> Value {
    json!({
        "item": uuid(n), "kind": "question", "subjectDigest": digest('a'),
        "key": { "repository": "ab".repeat(32), "source": {
            "run": format!("run-{n}"), "attempt": "1", "question": "question-000001" } },
    })
}

fn read(cell: &Cell) -> Result<Listing, NotRead> {
    let origin = Origin::parse(&cell.origin).unwrap();
    let credential = credential(&cell.origin);
    published(&Http::new(), &origin, &credential, HOST, &|| true)
}

fn holds(cell: &Cell) -> Result<bool, NotTaken> {
    let origin = Origin::parse(&cell.origin).unwrap();
    holds_host(&Http::new(), &origin, &credential(&cell.origin), HOST)
}

#[test]
fn the_open_items_are_read_by_every_page_and_other_kinds_left_out() {
    let base = format!("/api/hub/items/published?state=open&host={HOST}");
    let after = format!("{base}&cursor={}", uuid(PAGE - 1));
    let (first, second) = (base.clone(), after.clone());
    let cell = Cell::start(Box::new(move |_, r, _| {
        assert_eq!((r.method.as_str(), r.body.len()), ("GET", 0));
        if r.path == first {
            let items: Vec<Value> = (0..PAGE).map(listed).collect();
            return answer(200, json!({ "items": items, "next": uuid(PAGE - 1) }));
        }
        assert_eq!(r.path, second);
        let update = json!({ "item": uuid(PAGE), "kind": "host-update",
            "subjectDigest": digest('b'),
            "key": { "repository": null, "source": { "product": "statecraft" } } });
        let delivery = json!({ "item": uuid(PAGE + 1), "kind": "delivery-failed",
            "subjectDigest": digest('b'),
            "key": { "repository": "ab".repeat(32), "source": failed().source } });
        answer(
            200,
            json!({ "items": [update, delivery, listed(PAGE + 2)], "next": null }),
        )
    }));
    let listing = read(&cell).unwrap();
    assert!(listing.complete);
    assert_eq!(listing.items.len(), PAGE + 2);
    assert_eq!(listing.items[PAGE].key(), failed().key());
    let one = Publish {
        source: map(&[
            ("run", "run-1"),
            ("attempt", "1"),
            ("question", "question-000001"),
        ]),
        ..open()
    };
    assert_eq!(listing.items[1].key(), one.key());
    assert_eq!(listing.items[1].subject_digest, digest('a'));
    let paths: Vec<String> = cell.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, [base, after]);
}

#[test]
fn the_pages_are_bounded_and_the_read_says_it_stopped() {
    let cell = Cell::start(Box::new(|_, r, _| {
        let n = r
            .path
            .split_once("&cursor=")
            .map_or(0, |(_, c)| usize::from_str_radix(&c[..8], 16).unwrap() + 1);
        answer(200, json!({ "items": [listed(n)], "next": uuid(n) }))
    }));
    let listing = read(&cell).unwrap();
    assert!(!listing.complete);
    assert_eq!(listing.items.len(), MAX_PAGES);
    assert_eq!(cell.requests().len(), MAX_PAGES);
}

#[test]
fn a_page_that_is_not_the_platforms_is_unreadable_whole() {
    let with = |pointer: &str, v: Value| {
        let mut e = listed(1);
        *e.pointer_mut(pointer).unwrap() = v;
        json!({ "items": [e], "next": null })
    };
    let mut extra = listed(1);
    extra["state"] = json!("open");
    let many: Vec<Value> = (0..=PAGE).map(listed).collect();
    for (what, body) in [
        ("no next", json!({ "items": [] })),
        (
            "a page member",
            json!({ "items": [], "next": null, "x": 1 }),
        ),
        ("an item member", json!({ "items": [extra], "next": null })),
        ("a kind", with("/kind", json!("poll"))),
        ("an item id", with("/item", json!("../x"))),
        ("a digest", with("/subjectDigest", json!("a"))),
        ("a repository", with("/key/repository", Value::Null)),
        ("a source", with("/key/source/question", json!("one"))),
        // A kind built here is held to its own source, as a question is: it
        // is not passed over like a kind this crate cannot send.
        (
            "a failed delivery's source",
            json!({ "items": [{ "item": uuid(1), "kind": "delivery-failed",
                "subjectDigest": digest('b'),
                "key": { "repository": "ab".repeat(32),
                    "source": { "run": "run-1", "pullRequest": "7" } } }], "next": null }),
        ),
        ("a cursor", json!({ "items": [listed(1)], "next": "a&b" })),
        ("an endless page", json!({ "items": [], "next": uuid(1) })),
        (
            "the order",
            json!({ "items": [listed(2), listed(1)], "next": null }),
        ),
        (
            "a repeated page",
            json!({ "items": [listed(1)], "next": uuid(1) }),
        ),
        ("the page bound", json!({ "items": many, "next": null })),
    ] {
        let cell = answering(200, body);
        assert_eq!(read(&cell), Err(NotRead::Unreadable), "{what}");
    }
}

#[test]
fn the_read_tells_a_host_the_hub_does_not_hold() {
    assert_eq!(holds(&answering(404, json!({}))), Ok(false));
    let empty = json!({ "items": [], "next": null });
    assert_eq!(holds(&answering(200, empty)), Ok(true));
    for (status, why) in [
        (401, NotTaken::LoggedOut),
        (403, NotTaken::Caller(403)),
        (422, NotTaken::Caller(422)),
        (503, NotTaken::Unanswered),
    ] {
        let cell = answering(status, json!({ "member": "state" }));
        assert_eq!(holds(&cell), Err(why.clone()));
        assert_eq!(read(&cell), Err(NotRead::Not(why)), "{status}");
    }
}
