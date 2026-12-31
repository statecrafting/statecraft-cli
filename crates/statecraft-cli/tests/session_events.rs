//! Spec 182 through the binary: the `events` verbs and the send after a verb,
//! against a loopback stand-in for aicortex that stores events and answers
//! `duplicate` for one it holds.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Cell, discovery, json as answer, jwt};
use review_fixture::{Fixture, RUN};
use serde_json::{Value, json};
use statecraft_home::home::{Layout, Personal};
use statecraft_run::record::{Entry, Kind};
use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Output;
use std::sync::{Arc, Mutex};

const REFRESH: &str = "refresh-secret-0182";
const OPERATOR: &str = "operator-name-0182";
const REASON: &str = "reason-text-0182";

/// [`Fixture::cli`] with a proxy nothing listens on.
fn sent(f: &Fixture, args: &[&str]) -> Output {
    let mut command = f.command(args);
    command.envs(cell::DEAD_PROXY).output().unwrap()
}

/// How the stand-in answers.
struct Mode {
    /// An event's status; 200 stores it.
    status: u16,
    /// Whether an event is stored whatever the status says.
    stores: bool,
    scope: &'static str,
    knows_client: bool,
    renews: bool,
    held: BTreeSet<String>,
}

struct Aicortex {
    cell: Cell,
    mode: Arc<Mutex<Mode>>,
}

impl Aicortex {
    fn start() -> Aicortex {
        let mode = Arc::new(Mutex::new(Mode {
            status: 200,
            stores: true,
            scope: "memory.write",
            knows_client: true,
            renews: true,
            held: BTreeSet::new(),
        }));
        let shared = Arc::clone(&mode);
        let cell = Cell::start(Box::new(move |origin, req, _| {
            if let Some(a) = discovery(origin, &req.path) {
                return a;
            }
            let mut m = shared.lock().unwrap();
            let form = String::from_utf8_lossy(&req.body).to_string();
            match req.path.as_str() {
                "/auth/v1/oidc/device" if !m.knows_client => {
                    answer(401, json!({ "error": "invalid_client" }))
                }
                "/auth/v1/oidc/device" => answer(
                    200,
                    json!({
                        "device_code": "device-0182",
                        "user_code": "ABCD-0182",
                        "verification_uri": format!("{origin}/auth/v1/device"),
                        "expires_in": 60,
                        "interval": 1,
                    }),
                ),
                "/auth/v1/oidc/token" if form.contains("refresh_token=") && !m.renews => {
                    answer(400, json!({ "error": "invalid_grant" }))
                }
                "/auth/v1/oidc/token" => answer(
                    200,
                    json!({
                        "access_token": jwt("RS256", json!([origin])),
                        "token_type": "Bearer",
                        "expires_in": 600,
                        "refresh_token": REFRESH,
                        "scope": m.scope,
                    }),
                ),
                "/session/token/revoke" => answer(200, json!({})),
                "/api/v1/ingest/sessions" => {
                    let event: Value = serde_json::from_slice(&req.body).unwrap();
                    let id = event["event_id"].as_str().unwrap().to_string();
                    let new = !m.stores || m.held.insert(id);
                    let state = if new { "admitted" } else { "duplicate" };
                    answer(m.status, json!([{ "id": "memory-0182", "state": state }]))
                }
                other => panic!("{other} is no path of this product's"),
            }
        }));
        Aicortex { cell, mode }
    }

    fn set(&self, change: impl FnOnce(&mut Mode)) {
        change(&mut self.mode.lock().unwrap());
    }

    /// The bodies of every event request so far.
    fn sent(&self) -> Vec<Vec<u8>> {
        self.cell
            .requests()
            .into_iter()
            .filter(|r| r.path == "/api/v1/ingest/sessions")
            .map(|r| r.body)
            .collect()
    }
}

fn configure(f: &Fixture, a: &Aicortex, project: &str) {
    let layout = Layout::new(f.home.path());
    let mut personal = Personal::read(&layout).unwrap();
    personal.session_events = Some(json!({
        "origin": a.cell.origin,
        "clientId": "statecraft-cli",
        "repositories": { f.root(): { "project": project } },
    }));
    personal.write(&layout).unwrap();
}

/// A registered, armed repository whose events go to `a`, signed in.
fn signed_in(a: &Aicortex) -> Fixture {
    let f = Fixture::new(None);
    configure(&f, a, "alpha");
    let (code, v) = f.json(&["events", "login"]);
    assert_eq!(code, 0, "{v}");
    f
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// The lines about session events.
fn said(out: &Output) -> Vec<String> {
    stderr(out)
        .lines()
        .filter(|l| l.contains("session events"))
        .map(str::to_string)
        .collect()
}

fn log(f: &Fixture) -> PathBuf {
    f.home.path().join("session-events").join(format!(
        "{}.jsonl",
        statecraft_run::repository::key(f.target.path())
    ))
}

fn results(f: &Fixture) -> Vec<Value> {
    let text = std::fs::read_to_string(log(f)).unwrap();
    text.lines()
        .skip(1)
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn hold(f: &Fixture) -> Output {
    sent(f, &["review", "hold", &f.root(), RUN, OPERATOR, REASON])
}

/// A verb that appends a record that is no event.
fn halt(f: &Fixture) -> Output {
    let out = sent(f, &["halt", &f.root(), OPERATOR, REASON]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    out
}

fn resume(f: &Fixture) -> Output {
    let out = sent(f, &["resume", &f.root(), OPERATOR, REASON]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    out
}

/// Append an attempt's outcome as a supervisor would have.
fn outcome(f: &Fixture, n: u32) {
    let entry = Entry {
        kind: Kind::Outcome,
        run_id: RUN.into(),
        attempt: n,
        subject: "attempt".into(),
        idempotency_key: None,
        effect_id: statecraft_run::Identity::Absent,
        detail: json!({ "outcome": "failed", "note": REASON }),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = statecraft_environment::time::rfc3339_utc(now as i64);
    f.chain()
        .append(&format!("fixture/{n}"), &at, &entry)
        .unwrap();
}

/// Sections 3.2, 3.3, 3.4 and 3.6: a run's outcome and an operator's hold are
/// one event each, with the members the table names and nothing anyone wrote.
#[test]
fn an_outcome_and_a_decision_are_one_event_each() {
    let a = Aicortex::start();
    let f = signed_in(&a);
    let out = sent(&f, &["run", &f.root(), RUN]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(said(&out).len(), 1, "the log's beginning only: {out:?}");
    assert_eq!(a.sent().len(), 1);
    let out = hold(&f);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(said(&out).is_empty(), "{out:?}");

    let sent = a.sent();
    let events: Vec<Value> = sent
        .iter()
        .map(|b| serde_json::from_slice(b).unwrap())
        .collect();
    assert_eq!(events.len(), 2);
    let chain = f.chain();
    let hashes: BTreeSet<&str> = chain
        .records()
        .iter()
        .map(|r| r.record_hash.as_str())
        .collect();
    for (event, kind) in events.iter().zip(["outcome", "decision"]) {
        let members: Vec<&str> = event
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            members,
            [
                "actor",
                "body",
                "event_id",
                "kind",
                "producer",
                "project",
                "session_id",
                "spec",
                "timestamp"
            ]
        );
        assert_eq!(event["kind"], kind);
        assert_eq!(event["project"], "alpha");
        assert_eq!(event["spec"], RUN);
        assert_eq!(event["session_id"], format!("{RUN}/1"));
        assert_eq!(event["producer"]["id"], "statecraft-cli");
        assert!(event["timestamp"].is_u64());
        assert!(hashes.contains(event["event_id"].as_str().unwrap()));
    }
    let agent = json!({ "kind": "agent", "id": "statecraft-cli" });
    assert_eq!(events[0]["actor"], agent);
    let body = events[0]["body"].as_str().unwrap();
    let start = format!("Attempt 1 of run {RUN} in alpha ended completed at ");
    assert!(body.starts_with(&start), "{body}");
    assert!(
        body.ends_with(
            ", adapter claude-code. Completed means the attempt ran to its end, not that its \
             work was accepted."
        ),
        "{body}"
    );
    let operator = json!({ "kind": "human", "id": "operator" });
    assert_eq!(events[1]["actor"], operator);
    let body = events[1]["body"].as_str().unwrap();
    let start = format!("Attempt 1 of run {RUN} in alpha was decided hold at ");
    assert!(
        body.starts_with(&start) && body.ends_with(" by an operator."),
        "{body}"
    );
    for bytes in &sent {
        let text = String::from_utf8_lossy(bytes);
        for never in [
            OPERATOR,
            REASON,
            REFRESH,
            provider_token::FIXTURE_TOKEN,
            f.home.path().to_str().unwrap(),
            &f.root(),
        ] {
            assert!(!text.contains(never), "{never} is in {text}");
        }
    }

    let path = log(&f);
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains(REFRESH) && !text.contains("c2lnbmF0dXJl"));
    let results = results(&f);
    assert_eq!(results.len(), 2);
    for (line, bytes) in results.iter().zip(&sent) {
        assert_eq!(line["result"], "admitted");
        assert_eq!(line["memoryId"], "memory-0182");
        assert_eq!(serde_json::to_vec(&line["event"]).unwrap(), *bytes);
    }
}

/// Section 3.1: off, nothing is made and nothing is asked.
#[test]
fn nothing_is_made_where_events_are_off() {
    let a = Aicortex::start();
    let f = Fixture::new(None);
    assert!(said(&halt(&f)).is_empty());
    configure(&f, &a, "alpha");
    let layout = Layout::new(f.home.path());
    let mut personal = Personal::read(&layout).unwrap();
    personal.session_events.as_mut().unwrap()["repositories"] =
        json!({ "/elsewhere": { "project": "beta" } });
    personal.write(&layout).unwrap();
    assert!(said(&resume(&f)).is_empty());
    let (code, shown) = f.json(&["events", "show", &f.root()]);
    assert_eq!((code, &shown["on"]), (0, &json!(false)));
    assert!(!f.home.path().join("session-events").exists());

    // A malformed member is one line and changes no verb's exit.
    personal.session_events.as_mut().unwrap()["clientId"] = json!("");
    personal.write(&layout).unwrap();
    let out = halt(&f);
    assert!(said(&out)[0].contains("clientId"), "{out:?}");
    assert_eq!(said(&out).len(), 1);

    // Nor is anything begun inside a run attempt.
    configure(&f, &a, "alpha");
    let out = f
        .command(&["resume", &f.root(), OPERATOR, REASON])
        .env("STATECRAFT_RUN_ID", RUN)
        .output()
        .unwrap();
    assert!(said(&out).is_empty(), "{out:?}");
    assert!(!f.home.path().join("session-events").exists());
    assert!(a.cell.requests().is_empty());
}

/// Section 3.1: the repository's own declaration cannot turn it on, and turns
/// it off.
#[test]
fn a_declaration_that_names_a_destination_sends_nothing() {
    let a = Aicortex::start();
    let f = Fixture::with_project(Some(json!({
        "sessionEvents": { "origin": a.cell.origin }
    })));
    configure(&f, &a, "alpha");
    let out = halt(&f);
    assert_eq!(said(&out).len(), 1, "{out:?}");
    assert!(said(&out)[0].contains("project declaration"));
    assert!(!log(&f).exists());
    assert!(a.cell.requests().is_empty());
}

/// Sections 3.5 and 3.6: with aicortex down the verb is what it would have
/// been, and a later one sends the same bytes; an answer lost after the event
/// was stored ends as `duplicate`, once.
#[test]
fn what_was_not_sent_goes_with_a_later_verb_as_the_same_bytes() {
    let a = Aicortex::start();
    let f = signed_in(&a);
    halt(&f);
    a.set(|m| (m.status, m.stores) = (503, false));
    outcome(&f, 1);
    outcome(&f, 2);
    let out = resume(&f);
    let lines = said(&out);
    assert_eq!(lines.len(), 1, "{out:?}");
    assert!(
        lines[0].contains("2 event(s) not sent to 127.0.0.1: it answered 503"),
        "{lines:?}"
    );
    assert_eq!(a.sent().len(), 1, "it stops at the first");
    let first = a.sent()[0].clone();

    // Stored, and the answer lost.
    a.set(|m| (m.status, m.stores) = (500, true));
    halt(&f);
    a.set(|m| m.status = 200);
    assert!(said(&resume(&f)).is_empty());
    let sent = a.sent();
    assert_eq!(sent.len(), 4);
    assert!(sent[..3].iter().all(|b| *b == first));
    assert_ne!(sent[3], first);
    halt(&f);
    assert_eq!(a.sent().len(), 4, "nothing settled is sent again");
    let words: Vec<Value> = results(&f).iter().map(|l| l["result"].clone()).collect();
    assert_eq!(words, ["not-sent", "not-sent", "duplicate", "admitted"]);
}

/// Section 3.6 rules 1 and 2: a log that is gone or cannot be read is begun
/// anew, and nothing recorded before that is sent.
#[test]
fn a_new_log_never_sends_what_was_recorded_before_it() {
    let a = Aicortex::start();
    let f = signed_in(&a);
    outcome(&f, 1);
    let begins = halt(&f);
    assert!(said(&begins)[0].contains("events start now"), "{begins:?}");
    outcome(&f, 2);
    resume(&f);
    assert_eq!(a.sent().len(), 1);

    std::fs::remove_file(log(&f)).unwrap();
    assert!(said(&halt(&f))[0].contains("events start now"));
    std::fs::write(log(&f), "{\"version\":1").unwrap();
    std::fs::set_permissions(log(&f), std::fs::Permissions::from_mode(0o600)).unwrap();
    let out = resume(&f);
    assert_eq!(said(&out).len(), 1, "{out:?}");
    assert!(said(&out)[0].contains("set aside"));
    assert_eq!(a.sent().len(), 1, "no earlier record went");
    let aside = std::fs::read_dir(log(&f).parent().unwrap())
        .unwrap()
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".unreadable-")
        })
        .count();
    assert_eq!(aside, 1, "it is kept");
    outcome(&f, 3);
    halt(&f);
    assert_eq!(a.sent().len(), 2);
}

/// Section 3.5's bound, and section 3.4's withholding.
#[test]
fn a_verb_sends_twenty_and_withholds_what_holds_a_secret() {
    let a = Aicortex::start();
    let f = signed_in(&a);
    halt(&f);
    for n in 1..=23 {
        outcome(&f, n);
    }
    let (_, shown) = f.json(&["events", "show", &f.root()]);
    assert_eq!(shown["waiting"], 23);
    assert_eq!(shown["events"].as_array().unwrap().len(), 20);
    resume(&f);
    let sent = a.sent();
    assert_eq!(sent.len(), 20);
    for (event, bytes) in shown["events"].as_array().unwrap().iter().zip(&sent) {
        assert_eq!(event["event"].as_str().unwrap().as_bytes(), *bytes);
    }

    let (_, shown) = f.json(&["events", "show", &f.root()]);
    assert_eq!(shown["waiting"], 3);
    assert_eq!(
        shown["results"][0]["event"].as_str().unwrap().as_bytes(),
        sent[0]
    );

    configure(&f, &a, provider_token::FIXTURE_TOKEN);
    halt(&f);
    assert_eq!(a.sent().len(), 20);
    let withheld = &results(&f)[20..];
    assert_eq!(withheld.len(), 3);
    for line in withheld {
        assert_eq!(line["result"], "withheld");
        assert_eq!(line["reason"], "secret-value");
        assert_eq!(line.get("event"), None);
    }
    let text = std::fs::read_to_string(log(&f)).unwrap();
    assert!(!text.contains(provider_token::FIXTURE_TOKEN));
}

/// Make the stored sign-in `seconds` old; it was granted for 600.
fn age(f: &Fixture, seconds: u64) {
    let path = f.home.path().join("session-events/credential");
    let mut held: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    held["issuedAt"] = json!(now - seconds);
    std::fs::write(&path, held.to_string()).unwrap();
}

/// Section 3.7: a lapsed sign-in is renewed once, and otherwise the line says
/// to log in and the events wait.
#[test]
fn a_lapsed_sign_in_waits_for_a_login() {
    let a = Aicortex::start();
    let f = Fixture::new(None);
    configure(&f, &a, "alpha");
    halt(&f);
    outcome(&f, 1);
    let out = resume(&f);
    assert!(said(&out)[0].contains("events login"), "{out:?}");
    assert!(a.cell.requests().is_empty());

    assert_eq!(f.json(&["events", "login"]).0, 0);
    a.set(|m| (m.status, m.stores, m.renews) = (401, false, false));
    age(&f, 580);
    let out = halt(&f);
    assert!(said(&out)[0].contains("events login"), "{out:?}");
    assert_eq!(a.sent().len(), 1);
    a.set(|m| m.renews = true);
    age(&f, 580);
    resume(&f);
    assert_eq!(a.sent().len(), 3, "one renewal, then one more try");
    // One that has expired is renewed before it is presented at all.
    age(&f, 601);
    halt(&f);
    assert_eq!(a.sent().len(), 4);
    a.set(|m| m.status = 200);
    assert_eq!(f.json(&["events", "login"]).0, 0);
    resume(&f);
    assert_eq!(results(&f).last().unwrap()["result"], "admitted");

    let (code, v) = f.json(&["events", "logout"]);
    assert_eq!((code, &v["revocation"]), (0, &json!("confirmed")));
    assert!(!f.home.path().join("session-events/credential").exists());
    assert_eq!(f.json(&["events", "logout"]).1["held"], false);
}

/// Section 3.7's refusals: nothing is stored by any of them.
#[test]
fn a_login_that_is_not_for_writing_only_is_refused() {
    let a = Aicortex::start();
    let f = Fixture::new(None);
    let (code, v) = f.json(&["events", "login"]);
    assert_eq!((code, &v["reason"]), (2, &json!("not-configured")));
    configure(&f, &a, "alpha");
    let credential = f.home.path().join("session-events/credential");

    a.set(|m| m.knows_client = false);
    let out = sent(&f, &["events", "login"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("statecraft-cli"), "{text}");
    assert!(!credential.exists());

    a.set(|m| (m.knows_client, m.scope) = (true, "memory.write memory.read"));
    let out = sent(&f, &["events", "login"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("memory.read"));
    assert!(!credential.exists());

    // A machine `host login` has bound: no request.
    let host = f.operator_home.path().join(".statecraft-host");
    std::fs::create_dir(&host).unwrap();
    std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o700)).unwrap();
    let enrolment = statecraft_host::enrolment::Enrolment {
        origin: a.cell.origin.clone(),
        person: Some("person".into()),
        enrolled_at: 1,
    };
    enrolment
        .write(&statecraft_host::dir::HostDir::new(host))
        .unwrap();
    let before = a.cell.requests().len();
    let (code, v) = f.json(&["events", "login"]);
    assert_eq!((code, &v["reason"]), (2, &json!("host-bound")));
    assert!(said(&halt(&f)).is_empty());
    assert_eq!(a.cell.requests().len(), before);
    assert!(!log(&f).exists());
}

/// Section 3.7: `events show` asks nothing and writes nothing.
#[test]
fn show_asks_and_writes_nothing() {
    let a = Aicortex::start();
    let f = Fixture::new(None);
    configure(&f, &a, "alpha");
    let (code, v) = f.json(&["events", "show", &f.root()]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["on"], true);
    assert_eq!(v["project"], "alpha");
    assert_eq!(v["credential"]["held"], false);
    assert_eq!(v["events"], json!([]));
    assert!(!f.home.path().join("session-events").exists());
    assert!(a.cell.requests().is_empty());
}
