//! Spec 182 sections 3.1, 3.6 and 3.7 at the client: the configuration, the
//! credential's one file and its scope, and what each answer means, against a
//! loopback stand-in for aicortex.

#[path = "support/cell.rs"]
mod cell;

use cell::{Answer, Cell, json as answer};
use serde_json::{Value, json};
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::{Body, Http, Route};
use statecraft_hosted::session_events::{self, Config, Sent, post, writes_only};
use statecraft_hosted::{Error, Origin};
use std::path::Path;
use std::time::{Duration, Instant};

fn member() -> Value {
    json!({
        "origin": "https://memory.example",
        "clientId": "statecraft-cli",
        "repositories": { "/work/alpha": { "project": "alpha" } },
    })
}

#[test]
fn a_listed_repository_has_its_project_and_no_other_has_one() {
    let config = Config::parse(&member()).unwrap();
    assert_eq!(config.origin.as_str(), "https://memory.example");
    assert_eq!(config.client_id, "statecraft-cli");
    assert_eq!(config.project(Path::new("/work/alpha/")), Some("alpha"));
    assert_eq!(config.project(Path::new("/work/alphabet")), None);
    assert_eq!(config.project(Path::new("/work")), None);
}

#[test]
fn a_malformed_member_is_refused_naming_what_is_wrong() {
    let cases = [
        ("/origin", json!("https://memory.example/api"), "origin"),
        ("/origin", json!("http://memory.example"), "origin"),
        ("/origin", json!("https://me@memory.example"), "origin"),
        ("/clientId", json!(""), "clientId"),
        ("/clientId", json!("a b"), "clientId"),
        ("/repositories", json!([]), "sessionEvents"),
        (
            "/repositories",
            json!({ "work": { "project": "a" } }),
            "`work`",
        ),
        (
            "/repositories",
            json!({ "/a": { "project": "a" }, "/a/": { "project": "b" } }),
            "twice",
        ),
        (
            "/repositories/~1work~1alpha",
            json!({ "project": "a", "scope": "shared" }),
            "scope",
        ),
        (
            "/repositories/~1work~1alpha/project",
            json!(""),
            "/work/alpha",
        ),
        (
            "/repositories/~1work~1alpha/project",
            json!("a/b"),
            "/work/alpha",
        ),
        (
            "/repositories/~1work~1alpha/project",
            json!("a".repeat(129)),
            "/work/alpha",
        ),
    ];
    for (at, value, names) in cases {
        let mut m = member();
        *m.pointer_mut(at).unwrap() = value.clone();
        let why = Config::parse(&m).unwrap_err();
        assert!(
            why.starts_with("home.json sessionEvents") && why.contains(names),
            "{at} {value}: {why}"
        );
    }
    let mut unknown = member();
    unknown["token"] = json!("x");
    assert!(Config::parse(&unknown).unwrap_err().contains("token"));
    assert!(Config::parse(&Value::Null).is_err());
}

fn token(scope: Option<Value>) -> String {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut claims = json!({ "sub": "person" });
    if let Some(scope) = scope {
        claims["scope"] = scope;
    }
    format!("e30.{}.c2ln", b64.encode(claims.to_string()))
}

fn credential(origin: &str, response: Option<&str>, claim: Option<Value>) -> Credential {
    serde_json::from_value(json!({
        "origin": origin,
        "accessToken": token(claim),
        "refreshToken": "refresh-0182",
        "expiresIn": 600,
        "issuedAt": 1_000,
        "scope": response,
    }))
    .unwrap()
}

/// R-4: any other aicortex scope refuses the token, wherever it is named.
#[test]
fn a_token_is_for_writing_only() {
    let judge = |response: Option<&str>, claim: Option<Value>| {
        writes_only(&credential("https://memory.example", response, claim))
    };
    for (response, claim) in [
        (None, None),
        (Some("memory.write"), None),
        (None, Some(json!("openid memory.write"))),
        (Some("memory.write"), Some(json!("memory.write"))),
    ] {
        assert_eq!(judge(response, claim), Ok(()));
    }
    for other in [
        "memory.read",
        "memory.delete",
        "memory.promote",
        "memory.new",
    ] {
        let both = format!("memory.write {other}");
        for (response, claim) in [
            (Some(both.as_str()), None),
            (None, Some(json!(both))),
            (Some("memory.write"), Some(json!(both))),
        ] {
            let Err(Error::Refused(why)) = judge(response, claim) else {
                panic!("{other} is accepted")
            };
            assert!(why.contains(other), "{why}");
        }
    }
    assert!(judge(Some("openid"), None).is_err());
    assert!(judge(Some("memory.write"), Some(json!(["memory.read"]))).is_err());
}

/// Section 3.7: one owner-only file, found again whatever origin it names.
#[test]
fn the_credential_is_one_owner_only_file() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let store = session_events::store(home.path());
    let [a, b] = ["https://a.example", "https://b.example"].map(|o| Origin::parse(o).unwrap());
    assert!(store.held().unwrap().is_empty());
    store.save(&a, &credential(a.as_str(), None, None)).unwrap();
    let file = home.path().join("session-events/credential");
    assert_eq!(store.path(&a), file);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(store.load(&a).unwrap().unwrap().origin, a.as_str());
    // Configured elsewhere since: never presented to another origin.
    assert!(store.load(&b).is_err());
    store.save(&b, &credential(b.as_str(), None, None)).unwrap();
    let held = store.held().unwrap();
    assert_eq!(held.len(), 1, "a login replaces the one before it");
    assert_eq!(held[0].origin, b.as_str());
    // It is no cell's credential.
    let hosted = statecraft_hosted::credential::Store::new(home.path());
    assert!(hosted.held().unwrap().is_empty());
    assert!(store.delete(&b).unwrap());
    assert!(!file.exists());
}

fn events(status: u16, body: Value) -> (Cell, Origin) {
    let cell = Cell::start(Box::new(move |_, _, _| Answer {
        headers: vec![("Location".into(), "/elsewhere".into())],
        ..answer(status, body.clone())
    }));
    let origin = Origin::parse(&cell.origin).unwrap();
    (cell, origin)
}

/// Section 3.6's table.
#[test]
fn each_answer_has_its_result() {
    let ack = |state: &str| json!([{ "id": "019b30aa-0000", "state": state }]);
    let answered = |state| Sent::Answered {
        state,
        memory: Some("019b30aa-0000".into()),
    };
    for (status, body, result) in [
        (200, ack("admitted"), answered("admitted")),
        (200, ack("merged"), answered("merged")),
        (200, ack("quarantined"), answered("quarantined")),
        (200, ack("duplicate"), answered("duplicate")),
        (
            200,
            json!([{ "id": null, "state": "refused" }]),
            Sent::Answered {
                state: "refused",
                memory: None,
            },
        ),
        (
            400,
            json!({ "code": "unknown_event_kind", "detail": "x" }),
            Sent::Rejected(Some("unknown_event_kind".into())),
        ),
        (
            413,
            json!({ "code": "no word at all" }),
            Sent::Rejected(None),
        ),
        (401, json!({}), Sent::Unauthorized),
    ] {
        let (cell, origin) = events(status, body);
        assert_eq!(post(&Http::new(), &origin, "t-0182", b"{}"), result);
        let [request] = &cell.requests()[..] else {
            panic!("one request")
        };
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("POST", "/api/v1/ingest/sessions")
        );
        assert_eq!(request.header("authorization"), Some("Bearer t-0182"));
        assert_eq!(request.header("content-type"), Some("application/json"));
        assert_eq!(request.body, b"{}");
    }
}

#[test]
fn an_answer_that_settles_nothing_is_not_sent() {
    let not_sent = |status, body: Value| {
        let (cell, origin) = events(status, body);
        let Sent::NotSent(why) = post(&Http::new(), &origin, "t-0182", b"{}") else {
            panic!("{status} settled the event")
        };
        assert_eq!(cell.requests().len(), 1, "no redirect is followed");
        assert!(
            !why.contains("t-0182") && !why.contains("127.0.0.1"),
            "{why}"
        );
        why
    };
    for status in [302, 408, 429, 500, 503] {
        assert!(not_sent(status, json!({})).contains(&status.to_string()));
    }
    for status in [403, 404] {
        assert!(not_sent(status, json!({})).contains("events login"));
    }
    for body in [
        json!([]),
        json!({ "id": "a", "state": "admitted" }),
        json!([{ "id": "a", "state": "stored" }]),
        json!([{ "id": "a", "state": "admitted" }, { "id": "b", "state": "admitted" }]),
    ] {
        not_sent(200, body);
    }
    // Nobody listens.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let origin = Origin::parse(&origin).unwrap();
    assert!(matches!(
        post(&Http::new(), &origin, "t", b"{}"),
        Sent::NotSent(_)
    ));
}

/// Section 3.5: the limit is over every request together, however many.
#[test]
fn a_client_with_a_limit_ends_all_its_requests_within_it() {
    let slow = Cell::start(Box::new(|_, _, n| {
        std::thread::sleep(Duration::from_millis(if n == 0 { 300 } else { 5_000 }));
        answer(200, json!({}))
    }));
    let began = Instant::now();
    let http = Http::until(Duration::from_millis(900));
    let route = Route {
        method: "GET",
        template: "/",
    };
    let get = || http.send(route, &format!("{}/", slow.origin), None, &[], Body::None);
    assert!(get().is_ok());
    assert!(get().is_err());
    assert!(get().is_err());
    assert!(began.elapsed() < Duration::from_secs(3));
    assert!(
        slow.requests().len() <= 2,
        "nothing is sent after the limit"
    );
}
