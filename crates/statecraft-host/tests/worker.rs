//! Spec 121 sections 3.4 and 3.5: the worker's cycle against a scripted hub
//! on a loopback port, with the host read through a scripted [`Reader`].

#![cfg(unix)]

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, json as answer};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::enrolment::WorkerState;
use statecraft_host::owed::{self, Entry, Owed};
use statecraft_host::relay::Reply;
use statecraft_host::state::{self, Facts, Reader, Reason};
use statecraft_host::stop::Stopper;
use statecraft_host::worker::{self, Answerer, Kept, Refusal, Stop, Worker};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::{Acked, Delivery, Outcome};
use statecraft_hosted::{Clock, Origin};
use std::cell::{Cell as StdCell, RefCell};
use std::path::Path;
use std::time::Duration;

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
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        Err("unsupported")
    }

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
    fn answer(&self, d: &Delivery) -> Reply {
        worker::refuse(d, "unknown-act").into()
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
        stopper: &Stopper::default(),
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
        last_input_at: Value::Null,
        push_mode: Value::Null,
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
        last_input_at: Value::Null,
        push_mode: Value::Null,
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
        stopper: &Stopper::default(),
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
    fn answer(&self, d: &Delivery) -> Reply {
        Acked::new(&d.delivery_id, Outcome::Ok, "").into()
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
        stopper: &Stopper::default(),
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

// Spec 171: `lastInputAt`.

/// 2026-12-19T08:14:18Z, the heartbeat's clock below.
const NOW: u64 = 1_797_668_058;

#[test]
fn last_input_at_is_the_heartbeats_clock_less_the_idle_time_in_whole_seconds() {
    let at = |now: u64, idle: Duration| state::last_input_at(Ok(idle), now, 0);
    for (now, idle, said) in [
        (NOW, Duration::from_secs(15), "2026-12-19T08:14:03Z"),
        // Truncated to the second it fell in, never rounded up.
        (NOW, Duration::from_millis(14_001), "2026-12-19T08:14:03Z"),
        (NOW, Duration::ZERO, "2026-12-19T08:14:18Z"),
        // Calendar edges: the epoch, a leap day, a new year, a century that
        // is not a leap year.
        (0, Duration::ZERO, "1970-01-01T00:00:00Z"),
        (1_709_251_199, Duration::ZERO, "2024-02-29T23:59:59Z"),
        (1_709_251_200, Duration::ZERO, "2024-03-01T00:00:00Z"),
        (
            1_798_761_600,
            Duration::from_secs(1),
            "2026-12-31T23:59:59Z",
        ),
        (1_798_761_600, Duration::ZERO, "2027-01-01T00:00:00Z"),
        (
            4_107_542_400,
            Duration::from_secs(1),
            "2100-02-28T23:59:59Z",
        ),
        (4_107_542_400, Duration::ZERO, "2100-03-01T00:00:00Z"),
    ] {
        assert_eq!(at(now, idle), json!(said), "{now} {idle:?}");
    }
}

#[test]
fn last_input_at_is_null_when_no_input_came_since_the_worker_started() {
    let started = NOW - 60;
    let at = |idle: Duration| state::last_input_at(Ok(idle), NOW, started);
    assert_eq!(at(Duration::from_secs(60)), json!("2026-12-19T08:13:18Z"));
    assert_eq!(at(Duration::from_millis(60_001)), Value::Null);
    assert_eq!(at(Duration::from_secs(86_400)), Value::Null);
    // A clock set back below the worker's start says no more than that.
    let back = state::last_input_at(Ok(Duration::from_secs(1)), started - 5, started);
    assert_eq!(back, Value::Null);
}

#[test]
fn last_input_at_is_absent_with_its_reason_when_there_is_no_reading() {
    for reason in ["unsupported", "unreadable"] {
        assert_eq!(
            state::last_input_at(Err(reason), NOW, 0),
            json!({ "absent": reason })
        );
    }
}

/// [`Scripted`], with one idle reading for each heartbeat.
struct Idle {
    host: Scripted,
    readings: RefCell<Vec<Result<Duration, Reason>>>,
}

impl Reader for Idle {
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        self.host.report(args)
    }
    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        self.host.declaration(root)
    }
    fn idle(&self) -> Result<Duration, Reason> {
        self.readings.borrow_mut().remove(0)
    }
}

#[test]
fn last_input_at_is_read_for_each_heartbeat_and_never_carried_over() {
    let c = Cell::start(Box::new(|_, _, _| ack(1, false, json!([]))));
    let (_t, dir) = host_dir();
    let origin = Origin::parse(&c.origin).unwrap();
    enrol(&dir, &origin, NOW);
    let clock = Fake {
        now: StdCell::new(NOW),
    };
    let reader = |fail| Idle {
        host: Scripted {
            origin: c.origin.clone(),
            fail,
            head: None,
        },
        readings: RefCell::new(vec![
            Ok(Duration::from_secs(3_600)),
            Ok(Duration::from_secs(5)),
            Err("unreadable"),
            Ok(Duration::from_secs(35)),
        ]),
    };
    // The last heartbeats read no project: the member is there all the same.
    for fail in [None, Some("project")] {
        clock.now.set(NOW);
        let stop = Worker {
            dir: &dir,
            http: &Http::new(),
            origin: &origin,
            host_id: HOST,
            version: "0.1.0",
            heartbeat_secs: 15,
            clock: &clock,
            reader: &reader(fail),
            answerer: &RefuseAll,
            updater: None,
            cycles: Some(4),
            stopper: &Stopper::default(),
        }
        .run()
        .unwrap();
        assert_eq!(stop, Stop::Bounded);
        let sent: Vec<Value> = bodies(&c, "/heartbeat")
            .iter()
            .rev()
            .take(4)
            .rev()
            .map(|b| b["hostState"]["lastInputAt"].clone())
            .collect();
        // At 0, 15, 30 and 45 seconds of the worker's life.
        assert_eq!(
            sent,
            [
                Value::Null,
                json!("2026-12-19T08:14:28Z"),
                json!({ "absent": "unreadable" }),
                json!("2026-12-19T08:14:28Z"),
            ]
        );
    }
}

// Spec 189: an act whose verb queued its change.

const ACT: &str = "acacacacacacacacacacacacacacacacacacacacacacacacacacacacacacacac";

/// Queues the act of every delivery it is given, as the relay does.
struct Queues<'a>(&'a HostDir, String);

impl Answerer for Queues<'_> {
    fn answer(&self, d: &Delivery) -> Reply {
        let mut entry = Entry::new(ACT, "call.deny", &self.1, d);
        entry.project = Some("/work/alpha".into());
        entry.run = Some("run-2".into());
        entry.question = Some("question-000001".into());
        let mut owed = Owed::read(self.0).unwrap();
        owed.keep(self.0, entry).unwrap();
        Reply::Queued
    }
}

/// The record gains the act's answer at second `at`.
struct Recorded<'a> {
    host: Scripted,
    clock: &'a Fake,
    at: u64,
}

impl Reader for Recorded<'_> {
    fn idle(&self) -> Result<Duration, Reason> {
        self.host.idle()
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        if args[..2] != ["record", "events"] {
            return self.host.report(args);
        }
        let reason = owed::mark(ACT, &self.host.origin, None);
        let event = json!({
            "position": 0, "recordHash": HEAD, "id": "r", "at": "t",
            "entry": {
                "kind": "evidence", "subject": "question-answer", "run_id": "run-2", "attempt": 3,
                "detail": { "questionId": "question-000001", "decision": "deny", "reason": reason },
            },
        });
        let events = if self.clock.now() >= self.at {
            vec![event]
        } else {
            vec![]
        };
        Ok(json!({ "events": events, "more": false, "tornTail": null }))
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        self.host.declaration(root)
    }
}

/// The same host with one draft, whose checkout after its first publish holds
/// no commit the publisher names.
struct Unheld(Scripted);

impl Reader for Unheld {
    fn idle(&self) -> Result<Duration, Reason> {
        self.0.idle()
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        let head = "c".repeat(40);
        let against = match args {
            ["record", "events", ..] => {
                return Ok(json!({ "events": [], "more": false, "tornTail": null }));
            }
            ["project", "specs", _] => Value::Null,
            ["project", "specs", _, "--against", commit] => {
                json!({ "commit": commit, "head": "unknown" })
            }
            _ => return self.0.report(args),
        };
        let digest = format!("sha256:{}", "d".repeat(64));
        let mut v = json!({ "head": head, "defaultHead": head, "clean": true, "specs": [
            { "id": "1-a", "status": "draft", "ready": false, "digest": digest }] });
        if !against.is_null() {
            v["against"] = against;
        }
        Ok(v)
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        self.0.declaration(root)
    }
}

/// Spec 197 section 3.2 rule 5: the ledger's path is for the person at the
/// host. `host status` has it, and no request does.
#[test]
fn the_ledger_a_person_may_delete_is_named_here_and_never_sent() {
    let c = Cell::start(Box::new(|_, r, _| {
        match (r.method.as_str(), r.path.ends_with("/heartbeat")) {
            (_, true) => ack(1, false, json!([])),
            ("GET", _) => answer(200, json!({ "items": [], "next": null })),
            _ => answer(200, json!({ "outcome": "opened" })),
        }
    }));
    let (_t, dir) = host_dir();
    let origin = Origin::parse(&c.origin).unwrap();
    enrol(&dir, &origin, 5);
    let clock = Fake {
        now: StdCell::new(10),
    };
    let reader = Unheld(Scripted {
        origin: c.origin.clone(),
        head: Some(json!(HEAD)),
        fail: None,
    });
    let stop = Worker {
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
        cycles: Some(3),
        stopper: &Stopper::default(),
    }
    .run()
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(stop, Stop::Bounded);

    let status = statecraft_host::publish::Report::status(&dir, Some(&origin));
    let refused = &status["projects"][0]["refusals"][0];
    assert_eq!(refused["word"], "commit-unknown");
    let ledger = refused["ledger"].as_str().unwrap();
    assert!(Path::new(ledger).is_file());

    let sent = c.requests();
    let to = |suffix: &str| sent.iter().filter(|r| r.path.ends_with(suffix)).count();
    assert_eq!((to("/heartbeat"), to("/items"), to("/moves")), (3, 1, 1));
    let name = Path::new(ledger).file_stem().unwrap().to_str().unwrap();
    for r in &sent {
        let body = String::from_utf8_lossy(&r.body);
        for leaked in [ledger, name, ".statecraft-host", "/work", "commit-unknown"] {
            assert!(!body.contains(leaked), "{leaked} in {} {body}", r.path);
            assert!(!r.path.contains(leaked), "{leaked} in {}", r.path);
        }
    }
}

/// One worker from second `from`, over a record that gains the answer at
/// second `at`.
fn works(dir: &HostDir, c: &Cell, from: u64, at: u64, cycles: u64) {
    let origin = Origin::parse(&c.origin).unwrap();
    let clock = Fake {
        now: StdCell::new(from),
    };
    let stop = Worker {
        dir,
        http: &Http::new(),
        origin: &origin,
        host_id: HOST,
        version: "0.1.0",
        heartbeat_secs: 15,
        clock: &clock,
        reader: &Recorded {
            host: Scripted {
                origin: c.origin.clone(),
                head: None,
                fail: None,
            },
            clock: &clock,
            at,
        },
        answerer: &Queues(dir, origin.as_str().to_string()),
        updater: None,
        cycles: Some(cycles),
        stopper: &Stopper::default(),
    }
    .run()
    .unwrap();
    assert_eq!(stop, Stop::Bounded);
}

/// A hub that hands out one delivery, expiring at second 100, and answers its
/// acknowledgement route with `status`.
fn one_delivery(status: u16) -> (Cell, tempfile::TempDir, HostDir) {
    let c = Cell::start(Box::new(move |_, req, n| {
        if req.path.ends_with("/ack") {
            return answer(status, json!({}));
        }
        let deliveries = if n == 0 {
            json!([{ "deliveryId": DELIVERY, "kind": "k", "body": {}, "created": 1, "expires": 100_000 }])
        } else {
            json!([])
        };
        ack(1, false, deliveries)
    }));
    let (t, dir) = host_dir();
    enrol(&dir, &Origin::parse(&c.origin).unwrap(), 5);
    (c, t, dir)
}

fn acked(c: &Cell) -> Vec<Value> {
    let beats = bodies(c, "/heartbeat");
    beats.iter().map(|b| b["acked"].clone()).collect()
}

fn is_ok() -> Value {
    json!([{ "deliveryId": DELIVERY, "outcome": "ok" }])
}

/// The look about a second later finds it, and the hub takes it at once.
#[test]
fn queued_act_is_answered_about_a_second_later() {
    let (c, _t, dir) = one_delivery(200);
    works(&dir, &c, 10, 11, 2);
    assert_eq!(bodies(&c, "/ack"), [json!({ "outcome": "ok" })]);
    assert_eq!(acked(&c), [json!([]), json!([])]);
}

/// Found later, it goes out in the heartbeat that looked, and once.
#[test]
fn queued_act_is_answered_in_the_heartbeat_that_finds_it() {
    let (c, _t, dir) = one_delivery(200);
    works(&dir, &c, 10, 40, 4);
    assert_eq!(bodies(&c, "/ack"), [] as [Value; 0]);
    assert_eq!(acked(&c), [json!([]), json!([]), is_ok(), json!([])]);
}

/// Nothing is said while nothing is known, and nothing once the delivery has
/// expired.
#[test]
fn queued_act_of_unknown_fate_is_never_answered() {
    let (c, _t, dir) = one_delivery(200);
    works(&dir, &c, 10, 150, 14);
    assert_eq!(bodies(&c, "/ack"), [] as [Value; 0]);
    assert!(acked(&c).iter().all(|a| *a == json!([])), "{:?}", acked(&c));
}

/// A worker started after another was killed goes on from the file: over an
/// act of unknown fate, and over an answer the hub had not taken.
#[test]
fn queued_act_is_answered_by_the_next_worker() {
    let (c, _t, dir) = one_delivery(503);
    works(&dir, &c, 10, 30, 1);
    works(&dir, &c, 30, 30, 2);
    assert_eq!(acked(&c), [json!([]), is_ok(), json!([])]);

    let (c, _t, dir) = one_delivery(503);
    works(&dir, &c, 10, 10, 1);
    assert_eq!(bodies(&c, "/ack").len(), 1);
    // Its answer is the one kept: this worker's record never shows it.
    works(&dir, &c, 30, 1_000, 2);
    assert_eq!(acked(&c), [json!([]), is_ok(), json!([])]);
}

/// A host whose `host status` gives the next scripted answer each time.
struct Choosing {
    host: Scripted,
    answers: RefCell<Vec<Result<Value, Reason>>>,
}

impl Reader for Choosing {
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        match args {
            ["host", "status"] => self.answers.borrow_mut().remove(0),
            _ => self.host.report(args),
        }
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        self.host.declaration(root)
    }

    fn idle(&self) -> Result<Duration, Reason> {
        self.host.idle()
    }
}

/// Spec 181 section 3.1 rule 5: each heartbeat reads the choice, and one that
/// cannot read it says so, not what the heartbeat before it said.
#[test]
fn push_mode_is_read_for_each_heartbeat_and_never_carried_over() {
    let c = Cell::start(Box::new(|_, _, _| ack(1, false, json!([]))));
    let (_t, dir) = host_dir();
    let origin = Origin::parse(&c.origin).unwrap();
    enrol(&dir, &origin, NOW);
    let clock = Fake {
        now: StdCell::new(NOW),
    };
    let unreadable = json!({ "absent": "unreadable" });
    let said = |mode: Value| Ok(json!({ "pushMode": mode }));
    let steps = [
        (said(json!("never")), json!("never")),
        (Err("verb-refused"), unreadable.clone()),
        (said(json!("always")), json!("always")),
        (said(unreadable.clone()), unreadable.clone()),
        (said(json!("auto")), json!("auto")),
        (said(json!("loud")), unreadable.clone()),
        (Ok(json!({})), unreadable),
    ];
    let (answers, want): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
    let stop = Worker {
        dir: &dir,
        http: &Http::new(),
        origin: &origin,
        host_id: HOST,
        version: "0.1.0",
        heartbeat_secs: 15,
        clock: &clock,
        // No project is read: the member is there all the same.
        reader: &Choosing {
            host: Scripted {
                origin: c.origin.clone(),
                fail: Some("project"),
                head: None,
            },
            answers: RefCell::new(answers),
        },
        answerer: &RefuseAll,
        updater: None,
        cycles: Some(want.len() as u64),
        stopper: &Stopper::default(),
    }
    .run()
    .unwrap();
    assert_eq!(stop, Stop::Bounded);
    let sent: Vec<Value> = bodies(&c, "/heartbeat")
        .iter()
        .map(|b| b["hostState"]["pushMode"].clone())
        .collect();
    assert_eq!(sent, want);
}
