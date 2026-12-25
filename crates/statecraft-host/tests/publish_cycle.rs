//! Spec 129 section 3.2 with spec 176: the publisher as a step of the
//! worker's cycle, against a scripted hub on a loopback port.

#![cfg(unix)]

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, Request, json as answer};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::publish::{Ledger, Report};
use statecraft_host::relay::Reply;
use statecraft_host::state::{Project, Reader, Reason};
use statecraft_host::stop::{BOUND, Signal, Signals, Sink, Stopper, supervise};
use statecraft_host::worker::{self, Answerer, Asked, Stop, Worker};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::Delivery;
use statecraft_hosted::{Clock, Origin};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const DELIVERY: &str = "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f";
const ITEMS: &str = "/api/hub/items";

/// A clock that moves only when the worker waits.
struct Fake(AtomicU64);

impl Clock for Fake {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    fn sleep(&self, seconds: u64) {
        self.0.fetch_add(seconds, Ordering::SeqCst);
    }
}

/// One project whose record holds two open questions. `reading` is called
/// before the record is answered.
struct Alpha {
    origin: String,
    reading: Box<dyn Fn()>,
}

impl Reader for Alpha {
    fn idle(&self) -> Result<Duration, Reason> {
        Err("unsupported")
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        match args {
            ["project", "list"] => return Ok(json!([{ "path": "/work/alpha" }])),
            ["record", "events", ..] => (self.reading)(),
            ["project", "specs", ..] => {
                let head = "a".repeat(40);
                return Ok(
                    json!({ "head": head, "defaultHead": head, "clean": true, "specs": [],
                    "against": { "commit": head, "head": "same" } }),
                );
            }
            _ => return Err("verb-refused"),
        }
        let event = |n: u64| {
            json!({
                "position": n, "recordHash": format!("sha256:{n:064x}"), "id": format!("q/{n}"),
                "entry": { "kind": "evidence", "run_id": "r1", "attempt": 1,
                    "subject": "question", "detail": {
                        "id": format!("question-{:06}", n + 1), "expiresAt": 1_000_000,
                        "call": { "toolName": "Bash", "inputDigest": "b".repeat(64) } } },
            })
        };
        let events = match args.contains(&"--after") {
            true => json!([]),
            false => json!([event(0), event(1)]),
        };
        Ok(json!({ "more": false, "events": events, "tornTail": null }))
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        let declaration = json!({ "schemaVersion": 1, "cell": self.origin,
            "repository": "ab".repeat(32), "clientId": "statecraft-cli",
            "scopes": ["hub:host"] });
        Ok(Some(serde_json::to_vec(&declaration).unwrap()))
    }
}

struct RefuseAll;

impl Answerer for RefuseAll {
    fn answer(&self, d: &Delivery) -> Reply {
        worker::refuse(d, "unknown-act").into()
    }
}

/// A hub that acknowledges heartbeats, the first with a delivery, holds no
/// item, and answers a publish with `items`, given how many came before it.
fn hub(items: impl Fn(usize) -> Answer + Send + Sync + 'static) -> Cell {
    Cell::start(Box::new(move |_, r: &Request, n| {
        if r.path == ITEMS {
            return items(n);
        }
        if r.path.starts_with("/api/hub/items/published?") {
            return answer(200, json!({ "items": [], "next": null }));
        }
        if !r.path.ends_with("/heartbeat") {
            return answer(200, json!({}));
        }
        let delivery = json!({ "deliveryId": DELIVERY, "kind": "x", "body": {},
            "created": 1, "expires": 2 });
        answer(
            200,
            json!({
                "serverTime": 1, "storeEpoch": "0123456789abcdef0123456789abcdef",
                "directives": { "paused": false, "laneLimit": null, "quotaLimits": {} },
                "generation": 1, "setBy": null,
                "deliveries": if n == 0 { json!([delivery]) } else { json!([]) },
            }),
        )
    }))
}

fn opened() -> Answer {
    answer(200, json!({ "outcome": "opened" }))
}

struct World {
    _tmp: tempfile::TempDir,
    dir: HostDir,
    origin: Origin,
}

impl World {
    fn new(c: &Cell) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let dir = HostDir::new(tmp.path().join("host"));
        dir.ensure().unwrap();
        let origin = Origin::parse(&c.origin).unwrap();
        let credential: Credential = serde_json::from_value(json!({
            "origin": origin.as_str(), "accessToken": "a", "expiresIn": 100_000, "issuedAt": 1,
            "scope": "hub:host",
        }))
        .unwrap();
        let store = Store::at(&dir.hub_credentials());
        store.save(&origin, &credential).unwrap();
        World {
            _tmp: tmp,
            dir,
            origin,
        }
    }

    fn ledger(&self) -> Option<Ledger> {
        let project = Project {
            root: "/work/alpha".into(),
            name: "alpha".into(),
            repository_id: None,
        };
        Ledger::read(&Ledger::path(&self.dir, &self.origin, &project))
    }

    fn status(&self) -> Value {
        Report::status(&self.dir, Some(&self.origin))
    }

    fn run(&self, cycles: u64) -> Stop {
        work(&self.dir, &self.origin, &Stopper::default(), cycles, || ())
    }
}

fn work(
    dir: &HostDir,
    origin: &Origin,
    stopper: &Stopper,
    cycles: u64,
    reading: impl Fn() + 'static,
) -> Stop {
    Worker {
        dir,
        http: &Http::new(),
        origin,
        host_id: HOST,
        version: "0",
        heartbeat_secs: 15,
        clock: &Fake(AtomicU64::new(100)),
        reader: &Alpha {
            origin: origin.to_string(),
            reading: Box::new(reading),
        },
        answerer: &RefuseAll,
        updater: None,
        cycles: Some(cycles),
        stopper,
    }
    .cycle_until_stopped()
}

/// The requests sent, each by its last path segment.
fn sent(c: &Cell) -> Vec<String> {
    let name = |r: &Request| {
        let path = r.path.split('?').next().unwrap();
        path.rsplit('/').next().unwrap().to_string()
    };
    c.requests().iter().map(name).collect()
}

#[test]
fn each_cycle_publishes_after_its_heartbeat_and_its_deliveries() {
    let c = hub(|_| opened());
    let w = World::new(&c);
    assert_eq!(w.run(2), Stop::Bounded);
    // The second cycle has nothing to send.
    let want = [
        "heartbeat",
        "ack",
        "published",
        "items",
        "items",
        "moves",
        "heartbeat",
    ];
    assert_eq!(sent(&c), want);
    let status = w.status();
    assert_eq!(
        (&status["at"], &status["stopped"]),
        (&json!(115), &json!("none"))
    );
    assert_eq!(status["projects"][0]["open"], 2);
    // Each worker's start replays, and only its start. The hub gave its one
    // delivery to the first.
    w.run(2);
    assert_eq!(
        sent(&c)[7..],
        [
            "heartbeat",
            "published",
            "items",
            "items",
            "moves",
            "heartbeat"
        ]
    );
}

#[test]
fn a_failing_hub_leaves_heartbeats_and_deliveries_as_they_were() {
    let c = hub(|_| answer(503, json!({})));
    let w = World::new(&c);
    assert_eq!(w.run(3), Stop::Bounded);
    // One publish, then its backoff of two periods; the third cycle's is due.
    let want = [
        "heartbeat",
        "ack",
        "published",
        "items",
        "heartbeat",
        "heartbeat",
        "items",
    ];
    assert_eq!(sent(&c), want);
    let alpha = &w.status()["projects"][0];
    assert_eq!(
        (&alpha["open"], &alpha["unacknowledged"]),
        (&json!(0), &json!(1))
    );
    // A refused credential stops the worker, as it does for a heartbeat.
    let c = hub(|_| answer(401, json!({})));
    let w = World::new(&c);
    assert_eq!(w.run(3), Stop::LoggedOut);
    assert_eq!(w.status()["stopped"], "logged-out");
}

/// Run a worker under [`supervise`] until the signal `asks` gives, and answer
/// how that stop and the worker's own thread ended. `after` runs in between.
fn stopped(
    w: &World,
    asks: impl FnOnce(Sink, &Arc<Stopper>) -> Box<dyn Fn() + Send>,
    after: impl FnOnce(),
) {
    let stopper = Arc::new(Stopper::default());
    let signals = Signals::default();
    let reading = asks(signals.sink(), &stopper);
    let (tell, told) = mpsc::channel();
    let (dir, origin, shared) = (w.dir.clone(), w.origin.clone(), Arc::clone(&stopper));
    let began = Instant::now();
    let stop = supervise(
        &stopper,
        signals,
        |_| (),
        BOUND,
        move || {
            let stop = work(&dir, &origin, &shared, 5, reading);
            tell.send(stop.clone()).unwrap();
            stop
        },
    );
    let signal = Signal::Terminate;
    let asked = Stop::Requested(Asked { signal, unacked: 0 });
    assert_eq!(stop, asked);
    assert!(began.elapsed() < BOUND);
    after();
    assert_eq!(told.recv_timeout(Duration::from_secs(30)).unwrap(), asked);
}

#[test]
fn a_stop_before_a_publish_sends_none() {
    let c = hub(|_| opened());
    let w = World::new(&c);
    let asks = |ask: Sink, stopper: &Arc<Stopper>| -> Box<dyn Fn() + Send> {
        let stopper = Arc::clone(stopper);
        Box::new(move || {
            ask(Signal::Terminate);
            while stopper.requested().is_none() {
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    stopped(&w, asks, || ());
    assert_eq!(sent(&c), ["heartbeat", "ack"]);
    assert_eq!((w.status(), w.ledger()), (json!("none"), None));
}

#[test]
fn a_stop_during_a_publish_abandons_it_and_the_next_worker_sends_it_again() {
    // During the first of two entries, and during the last.
    abandoned_at(0);
    abandoned_at(1);
}

fn abandoned_at(entry: usize) {
    let (arrived, arrival) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let (arrived, released) = (
        std::sync::Mutex::new(arrived),
        std::sync::Mutex::new(released),
    );
    let c = hub(move |n| {
        if n == entry {
            arrived.lock().unwrap().send(()).unwrap();
            released.lock().unwrap().recv().unwrap();
        }
        opened()
    });
    let w = World::new(&c);
    let asks = |ask: Sink, _: &Arc<Stopper>| -> Box<dyn Fn() + Send> {
        std::thread::spawn(move || {
            arrival.recv().unwrap();
            ask(Signal::Terminate);
        });
        Box::new(|| ())
    };
    stopped(&w, asks, || release.send(()).unwrap());
    // The answer came after the stop: nothing of it is kept, and no later
    // question is sent.
    let publishes = sent(&c).iter().filter(|p| *p == "items").count();
    assert_eq!(publishes, entry + 1);
    let ledger = w.ledger().unwrap();
    let pending = ledger.pending.unwrap();
    let question = format!("question-{:06}", entry + 1);
    assert_eq!(pending.source["question"], question);
    assert_eq!((ledger.open.len(), ledger.cursor), (entry, None));
    assert_eq!(w.status(), json!("none"));

    w.run(1);
    let bodies: Vec<Value> = c
        .requests()
        .iter()
        .filter(|r| r.path == ITEMS)
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(bodies[entry], bodies[entry + 1]);
    let ledger = w.ledger().unwrap();
    assert_eq!((ledger.pending, ledger.open.len()), (None, 2));
}
