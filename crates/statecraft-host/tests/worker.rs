//! Spec 121 sections 3.4 and 3.5: the worker's cycle against a scripted hub
//! on a loopback port, with the host read through a scripted [`Reader`].

#![cfg(unix)]

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, json as answer};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::WorkerState;
use statecraft_host::state::{self, Facts, Reader, Reason};
use statecraft_host::worker::{self, Answerer, Kept, Refusal, Stop, Worker};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::{Acked, Delivery, Outcome};
use statecraft_hosted::{Clock, Origin};
use std::cell::Cell as StdCell;
use std::path::Path;

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const DELIVERY: &str = "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f";
const HEAD: &str = "sha256:cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const BARE: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const EPOCH: &str = "0123456789abcdef0123456789abcdef";

struct Fake {
    now: StdCell<u64>,
}

impl Clock for Fake {
    fn now(&self) -> u64 {
        self.now.get()
    }
    fn sleep(&self, seconds: u64) {
        self.now.set(self.now.get() + seconds);
    }
}

/// One project at `/work/alpha` with one live attempt holding one open
/// question, halted at `dispatch` under `head`, its loop idle after
/// `accepted`.
struct Scripted {
    origin: String,
    /// `run list`'s `halt.head`; `None` leaves the member out, as a binary
    /// older than cli draft 126 does.
    head: Option<Value>,
    fail: Option<&'static str>,
}

impl Reader for Scripted {
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        if let Some(verb) = self.fail
            && args[0] == verb
        {
            return Err("verb-failed");
        }
        Ok(match args {
            ["project", "list"] => json!([{ "path": "/work/alpha", "armed": true }]),
            ["run", "list", "/work/alpha"] => {
                let mut list = json!({
                    "runs": [
                        { "id": "run-1", "attempts": [{ "number": 1, "outcome": "accepted" }] },
                        { "id": "run-2", "attempts": [{ "number": 3, "outcome": null }] },
                    ],
                    "halt": { "halted": [{ "scope": "dispatch", "operator": "o", "reason": "/etc/x", "at": "t" }], "unreadable": null },
                });
                if let Some(head) = &self.head {
                    list["halt"]["head"] = head.clone();
                }
                list
            }
            ["run", "show", "/work/alpha", "run-2"] => json!({
                "openQuestions": [{ "id": "question-000001", "attempt": 3, "toolName": "Bash", "raisedAt": 1, "expiresAt": 2, "ageSeconds": 1 }],
                "prompt": "never sent",
            }),
            ["loop", "show", "/work/alpha"] => json!({
                "invocations": [{ "iterations": [{ "ended": { "word": "accepted" } }] }],
                "openSteps": [],
            }),
            _ => return Err("unexpected"),
        })
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        assert_eq!(root, Path::new("/work/alpha"));
        Ok(Some(
            serde_json::to_vec(&json!({
                "schemaVersion": 1,
                "cell": self.origin,
                "repository": "abababababababababababababababababababababababababababababababab",
                "clientId": "statecraft-cli",
                "scopes": ["hub:host"],
            }))
            .unwrap(),
        ))
    }
}

struct RefuseAll;

impl Answerer for RefuseAll {
    fn answer(&self, d: &Delivery) -> Acked {
        worker::refuse(d, "unknown-act")
    }
}

fn host_dir() -> (tempfile::TempDir, HostDir) {
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join(".statecraft-host"));
    dir.ensure().unwrap();
    (t, dir)
}

fn enrol(dir: &HostDir, origin: &Origin, issued_at: u64) {
    let c: Credential = serde_json::from_value(json!({
        "origin": origin.as_str(),
        "accessToken": "access-secret",
        "refreshToken": "refresh-secret",
        "expiresIn": 3600,
        "issuedAt": issued_at,
        "scope": "hub:host",
    }))
    .unwrap();
    Store::at(&dir.hub_credentials()).save(origin, &c).unwrap();
}

fn ack(generation: u64, paused: bool, deliveries: Value) -> Answer {
    answer(
        200,
        json!({
            "serverTime": 1, "storeEpoch": EPOCH,
            "directives": { "paused": paused, "laneLimit": null, "quotaLimits": {} },
            "generation": generation, "setBy": null, "deliveries": deliveries,
        }),
    )
}

fn run(dir: &HostDir, c: &Cell, cycles: u64) -> Stop {
    let origin = Origin::parse(&c.origin).unwrap();
    let clock = Fake {
        now: StdCell::new(10),
    };
    let reader = Scripted {
        origin: c.origin.clone(),
        head: Some(json!(HEAD)),
        fail: None,
    };
    Worker {
        dir,
        http: &Http::new(),
        origin: &origin,
        host_id: HOST,
        version: "0.1.0",
        heartbeat_secs: 15,
        clock: &clock,
        reader: &reader,
        answerer: &RefuseAll,
        updater: None,
        cycles: Some(cycles),
    }
    .run()
    .unwrap_or_else(|e| panic!("{e:?}"))
}

fn bodies(c: &Cell, suffix: &str) -> Vec<Value> {
    c.requests()
        .into_iter()
        .filter(|r| r.path.ends_with(suffix))
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect()
}

#[test]
fn the_heartbeat_reports_the_host_without_a_path_or_a_prompt() {
    let c = Cell::start(Box::new(|_, _, _| ack(1, false, json!([]))));
    let (_t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    assert_eq!(run(&dir, &c, 1), Stop::Bounded);
    let beat = &bodies(&c, "/heartbeat")[0];
    assert_eq!(beat["heartbeatSecs"], 15);
    assert_eq!(beat["versions"]["statecraft-cli"], "0.1.0");
    let s = &beat["hostState"];
    assert_eq!(s["schema"], state::SCHEMA);
    assert_eq!(
        s["projects"],
        json!([{ "name": "alpha", "repositoryId": "abababababababababababababababababababababababababababababababab" }])
    );
    assert_eq!(
        s["lanes"],
        json!([{ "repository": "alpha", "lane": 1, "run": "run-2", "live": true }])
    );
    assert_eq!(
        s["attempts"],
        json!([{ "project": "alpha", "run": "run-2", "attempt": 3 }])
    );
    assert_eq!(
        s["questions"],
        json!([{ "id": "question-000001", "project": "alpha", "run": "run-2", "toolName": "Bash" }])
    );
    assert_eq!(s["halt"][0]["scopes"], json!(["dispatch"]));
    assert_eq!(s["halt"][0]["head"], BARE);
    assert_eq!(
        s["loop"],
        json!([{ "project": "alpha", "state": "idle", "lastStop": "accepted" }])
    );
    assert_eq!(s["providers"], json!({ "absent": "no-verb" }));
    let text = beat.to_string();
    for leaked in [
        "/work",
        "never sent",
        "/etc/x",
        "access-secret",
        "refresh-secret",
    ] {
        assert!(!text.contains(leaked), "{leaked} in {text}");
    }
}

#[test]
fn a_member_a_verb_cannot_answer_is_absent_never_partial() {
    let origin = Origin::parse("http://127.0.0.1:9").unwrap();
    let reader = Scripted {
        origin: origin.to_string(),
        head: Some(json!(HEAD)),
        fail: Some("run"),
    };
    let facts = Facts {
        label: "h",
        version: "0",
        heartbeat_secs: 15,
        applied_generation: None,
        acked: &[],
        update: json!({ "staged": "none" }),
        unapplied: json!([]),
    };
    let s = state::host_state(&reader, origin.as_str(), &facts);
    for member in ["lanes", "attempts", "questions"] {
        assert_eq!(s[member], json!({ "absent": "verb-failed" }), "{member}");
    }
    let reader = Scripted {
        origin: origin.to_string(),
        head: Some(json!(HEAD)),
        fail: Some("project"),
    };
    let s = state::host_state(&reader, origin.as_str(), &facts);
    assert_eq!(s["projects"], json!({ "absent": "verb-failed" }));
}

/// Section 3.5: the halt head as bare hex, or `none` where the record holds no halt,
/// which `run list` answers `null`. An answer without the member says
/// nothing about it.
#[test]
fn a_null_halt_head_is_none_and_a_missing_one_is_absent() {
    let facts = Facts {
        label: "h",
        version: "0",
        heartbeat_secs: 15,
        applied_generation: None,
        acked: &[],
        update: json!({ "staged": "none" }),
        unapplied: json!([]),
    };
    let absent = json!({ "absent": "not-reported" });
    let unreadable = json!({ "absent": "halt-unreadable" });
    for (head, want) in [
        (Some(json!(HEAD)), json!(BARE)),
        (Some(json!(BARE)), unreadable.clone()),
        (Some(json!("sha256:cd")), unreadable.clone()),
        (Some(json!(HEAD.to_uppercase())), unreadable),
        (Some(Value::Null), json!("none")),
        (Some(json!(7)), absent.clone()),
        (None, absent),
    ] {
        let reader = Scripted {
            origin: "http://127.0.0.1:9".into(),
            head,
            fail: None,
        };
        let s = state::host_state(&reader, "http://127.0.0.1:9", &facts);
        assert_eq!(s["halt"][0]["head"], want);
    }
}

#[test]
fn a_declaration_for_another_cell_gives_no_repository_id() {
    let reader = Scripted {
        origin: "https://other.example".into(),
        head: Some(json!(HEAD)),
        fail: None,
    };
    let p = state::projects(&reader, "http://127.0.0.1:9").unwrap();
    assert_eq!(p[0].name, "alpha");
    assert_eq!(p[0].repository_id, None);
}

#[test]
fn directives_are_kept_and_the_next_heartbeat_reports_their_generation() {
    let c = Cell::start(Box::new(|_, _, n| ack(4 + n as u64, true, json!([]))));
    let (_t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    run(&dir, &c, 2);
    let beats = bodies(&c, "/heartbeat");
    assert_eq!(beats[0]["appliedGeneration"], Value::Null);
    assert_eq!(beats[1]["appliedGeneration"], 4);
    let kept = Kept::read(&dir).unwrap().unwrap();
    assert_eq!(kept.store_epoch, EPOCH);
    assert!(kept.directives.paused);
    let w = WorkerState::read(&dir).unwrap().unwrap();
    assert_eq!(w.applied_generation, Some(5));
    assert!(w.last_contact.is_some());
}

#[test]
fn an_older_generation_in_the_same_epoch_is_ignored_and_a_new_epoch_is_applied() {
    let (_t, dir) = host_dir();
    let at = |epoch: &str, generation: u64| statecraft_hosted::hub::HeartbeatAck {
        server_time: 1,
        store_epoch: epoch.into(),
        directives: Default::default(),
        generation,
        deliveries: vec![],
    };
    assert_eq!(worker::apply(&dir, &at(EPOCH, 7)).unwrap(), 7);
    assert_eq!(worker::apply(&dir, &at(EPOCH, 3)).unwrap(), 7);
    let other = "fedcba9876543210fedcba9876543210";
    assert_eq!(worker::apply(&dir, &at(other, 1)).unwrap(), 1);
    assert_eq!(Kept::read(&dir).unwrap().unwrap().store_epoch, other);
}

#[test]
fn each_delivery_is_answered_once_on_the_ack_route() {
    let c = Cell::start(Box::new(|_, req, n| {
        if req.path.ends_with("/ack") {
            return answer(200, json!({}));
        }
        let deliveries = if n == 0 {
            json!([{ "deliveryId": DELIVERY, "kind": "statecraft/other/v1", "body": { "x": 1 }, "created": 1, "expires": 2 }])
        } else {
            json!([])
        };
        ack(1, false, deliveries)
    }));
    let (_t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    run(&dir, &c, 2);
    let acks = bodies(&c, "/ack");
    assert_eq!(
        acks,
        vec![json!({ "outcome": "refused", "reason": "unknown-act" })]
    );
    assert_eq!(bodies(&c, "/heartbeat")[1]["acked"], json!([]));
}

#[test]
fn an_answer_the_ack_route_refuses_goes_in_the_next_heartbeat() {
    let c = Cell::start(Box::new(|_, req, n| {
        if req.path.ends_with("/ack") {
            return answer(503, json!({}));
        }
        let deliveries = if n == 0 {
            json!([{ "deliveryId": DELIVERY, "kind": "k", "body": {}, "created": 1, "expires": 2 }])
        } else {
            json!([])
        };
        ack(1, false, deliveries)
    }));
    let (_t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    run(&dir, &c, 3);
    let beats = bodies(&c, "/heartbeat");
    assert_eq!(
        beats[1]["acked"],
        json!([{ "deliveryId": DELIVERY, "outcome": "refused", "reason": "unknown-act" }])
    );
    assert_eq!(beats[2]["acked"], json!([]));
}

#[test]
fn an_unreachable_hub_is_retried_with_capped_backoff() {
    let c = Cell::start(Box::new(|_, _, n| {
        if n < 2 {
            answer(503, json!({}))
        } else {
            ack(1, false, json!([]))
        }
    }));
    let (_t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    assert_eq!(run(&dir, &c, 3), Stop::Bounded);
    assert_eq!(bodies(&c, "/heartbeat").len(), 3);
    assert_eq!(worker::backoff(15, 1), 30);
    assert_eq!(worker::backoff(15, 20), worker::MAX_BACKOFF);
}

#[test]
fn a_missing_credential_or_a_login_request_stops_the_worker_logged_out() {
    let c = Cell::start(Box::new(|_, _, _| answer(401, json!({}))));
    let (_t, dir) = host_dir();
    assert_eq!(run(&dir, &c, 5), Stop::LoggedOut);
    assert!(c.requests().is_empty());
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    assert_eq!(run(&dir, &c, 5), Stop::LoggedOut);
}

#[test]
fn a_second_worker_is_refused_and_an_open_directory_stops_the_first() {
    let c = Cell::start(Box::new(|_, _, _| ack(1, false, json!([]))));
    let (_t, dir) = host_dir();
    let _held = statecraft_host::lock::acquire(&dir).unwrap();
    let origin = Origin::parse(&c.origin).unwrap();
    let clock = Fake {
        now: StdCell::new(10),
    };
    let reader = Scripted {
        origin: c.origin.clone(),
        head: Some(json!(HEAD)),
        fail: None,
    };
    let w = Worker {
        dir: &dir,
        http: &Http::new(),
        origin: &origin,
        host_id: HOST,
        version: "0.1.0",
        heartbeat_secs: 15,
        clock: &clock,
        reader: &reader,
        answerer: &RefuseAll,
        updater: None,
        cycles: Some(1),
    };
    assert!(matches!(w.run(), Err(Refusal::Running)));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir.root(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(w.run(), Err(Refusal::Directory(_))));
    assert!(c.requests().is_empty());
    let _ = Outcome::Ok;
}

/// Answers `ok` and says the bundle was replaced.
struct Replacing;

impl Answerer for Replacing {
    fn answer(&self, d: &Delivery) -> Acked {
        Acked::new(&d.delivery_id, Outcome::Ok, "")
    }
    fn replaced(&self) -> bool {
        true
    }
}

#[test]
fn a_worker_whose_bundle_was_replaced_sends_its_answer_and_exits() {
    // The first ack is lost, so the exiting worker sends it again; the
    // second delivery is left for the new bundle's worker.
    let acks = std::sync::atomic::AtomicUsize::new(0);
    let c = Cell::start(Box::new(move |_, req, _| {
        if req.path.ends_with("/ack") {
            let n = acks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return answer(if n == 0 { 503 } else { 200 }, json!({}));
        }
        let of = |id: &str| json!({ "deliveryId": id, "kind": "k", "body": {}, "created": 1, "expires": 2 });
        ack(1, false, json!([of(DELIVERY), of(HOST)]))
    }));
    let (_t, dir) = host_dir();
    let origin = Origin::parse(&c.origin).unwrap();
    enrol(&dir, &origin, 5);
    let clock = Fake {
        now: StdCell::new(10),
    };
    let reader = Scripted {
        origin: c.origin.clone(),
        head: Some(json!(HEAD)),
        fail: None,
    };
    let stop = Worker {
        dir: &dir,
        http: &Http::new(),
        origin: &origin,
        host_id: HOST,
        version: "0.1.0",
        heartbeat_secs: 15,
        clock: &clock,
        reader: &reader,
        answerer: &Replacing,
        updater: None,
        cycles: Some(5),
    }
    .run()
    .unwrap();
    assert_eq!(stop, Stop::Updated);
    assert_eq!(bodies(&c, "/heartbeat").len(), 1);
    let sent: Vec<String> = c
        .requests()
        .into_iter()
        .map(|r| r.path)
        .filter(|p| p.ends_with("/ack"))
        .collect();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|p| p.contains(DELIVERY)), "{sent:?}");
}
