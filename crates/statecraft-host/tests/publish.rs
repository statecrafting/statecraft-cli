//! Spec 129's question items: derived from scripted `record events` answers
//! and published to a fake hub on a loopback port that keeps platform spec
//! 011's open set.

#![cfg(unix)]

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, json as answer};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::publish::{
    Cycle, Ledger, MAX_OPEN, Publisher, REPLAY_SECS, Report, Step, Stopped,
};
use statecraft_host::state::{Project, Reader, Reason};
use statecraft_host::stop::Stopper;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::Publish;
use statecraft_hosted::{Clock, Origin};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const EPOCH: &str = "0123456789abcdef0123456789abcdef";
const RAISED: u64 = 1_793_000_000;
/// When every question expires: past the replay a day brings.
const EXPIRES: u64 = RAISED + 2 * REPLAY_SECS;

/// Text that stands in the records and must reach no request.
const PRIVATE: [&str; 8] = [
    "cargo add serde",
    "the prompt",
    "because it is safe",
    "tell the session no",
    "/work/alpha",
    "subscription-a",
    "toolu_",
    "access-secret",
];

fn hash(chain: &str, position: usize) -> String {
    let digest = statecraft_hosted::sha256_hex(format!("{chain}{position}").as_bytes());
    format!("sha256:{digest}")
}

/// A repository's chain, as `record events` answers it, two records a page.
#[derive(Default)]
struct Chain {
    name: String,
    records: Vec<Value>,
    torn: bool,
}

impl Chain {
    fn push(&mut self, kind: &str, run: &str, subject: &str, detail: Value) -> (String, String) {
        let position = self.records.len();
        let id = format!("{run}/1/{subject}/{position}");
        let hash = hash(&self.name, position);
        self.records.push(json!({
            "position": position, "recordHash": hash, "id": id, "at": "2026-12-22T08:00:00Z",
            "entry": { "kind": kind, "run_id": run, "attempt": 1, "subject": subject,
                "detail": detail },
        }));
        (id, hash)
    }

    fn intent(&mut self, run: &str, operator: &str) {
        let detail = json!({
            "prompt": "the prompt",
            "contract": { "state": "resolved", "request": { "specs": [run] } },
            "workOrder": { "operator": operator, "providerAccount": "subscription-a",
                "questionExpirySeconds": 1800 },
        });
        self.push("intent", run, "prepare-workspace", detail);
    }

    fn ask(&mut self, run: &str, n: usize, tool: &str) -> (String, String) {
        let detail = json!({
            "id": format!("question-{n:06}"), "attestation": "child-attested",
            "raisedAt": RAISED, "expiresAt": EXPIRES,
            "call": { "call": "c", "callDigest": "a".repeat(64), "toolName": tool,
                "toolUseId": "toolu_1", "inputDigest": "b".repeat(64),
                "input": "{\"command\":\"cargo add serde\",\"cwd\":\"/work/alpha\"}",
                "inputTruncated": false },
        });
        self.push("evidence", run, "question", detail)
    }

    fn answer(&mut self, run: &str, n: usize) -> (String, String) {
        let detail = json!({
            "runId": run, "questionId": format!("question-{n:06}"), "decision": "deny",
            "operator": "ada", "reason": "because it is safe", "note": "tell the session no",
        });
        self.push("evidence", run, "question-answer", detail)
    }

    fn expire(&mut self, run: &str, n: usize) -> (String, String) {
        let detail = json!({ "id": format!("question-{n:06}"), "state": "expired",
            "why": "expiry-passed" });
        self.push("evidence", run, "question-state", detail)
    }
}

/// Two registered projects; the second has a hosted declaration only while
/// `second` names its repository.
struct Host {
    origin: String,
    alpha: RefCell<Chain>,
    beta: RefCell<Chain>,
    second: Option<String>,
    reads: StdCell<usize>,
}

impl Reader for Host {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        panic!("publishing does not read the last input")
    }
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        let ["record", "events", root, "--limit", limit, rest @ ..] = args else {
            assert_eq!(args, ["project", "list"], "no other verb is invoked");
            return Ok(json!([{ "path": "/work/alpha" }, { "path": "/work/beta" }]));
        };
        self.reads.set(self.reads.get() + 1);
        let chain = match *root {
            "/work/alpha" => self.alpha.borrow(),
            _ => self.beta.borrow(),
        };
        let cursor =
            |r: &Value| json!({ "position": r["position"], "recordHash": r["recordHash"] });
        let start = match rest {
            [] => 0,
            ["--after", after] => {
                let (position, hash) = after.split_once(':').unwrap();
                let position: usize = position.parse().unwrap();
                // Both cursor refusals exit 2, which this reader calls so.
                match chain.records.get(position) {
                    Some(r) if r["recordHash"] == hash => position + 1,
                    _ => return Err("verb-refused"),
                }
            }
            other => panic!("{other:?}"),
        };
        let page = limit.parse::<usize>().unwrap().min(2);
        let events: Vec<Value> = chain.records[start..].iter().take(page).cloned().collect();
        Ok(json!({
            "more": start + events.len() < chain.records.len(),
            "next": events.last().map(cursor), "head": chain.records.last().map(cursor),
            "events": events,
            "tornTail": chain.torn.then(|| json!({ "offset": 1, "bytes": 2 })),
        }))
    }

    fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
        let repository = match root.to_str().unwrap() {
            "/work/alpha" => "ab".repeat(32),
            _ => match &self.second {
                Some(repository) => repository.clone(),
                None => return Ok(None),
            },
        };
        let declaration = json!({ "schemaVersion": 1, "cell": self.origin,
            "repository": repository, "clientId": "statecraft-cli", "scopes": ["hub:host"] });
        Ok(Some(serde_json::to_vec(&declaration).unwrap()))
    }
}

/// The time, and how far each reading of it moves it on.
struct Now(StdCell<u64>, StdCell<u64>);

impl Clock for Now {
    fn now(&self) -> u64 {
        self.0.set(self.0.get() + self.1.get());
        self.0.get()
    }
    fn sleep(&self, _: u64) {}
}

/// The hub: its open items by key with their subject digest, every entry it
/// took, and what it answers instead of the next requests.
#[derive(Default)]
struct Hub {
    open: BTreeMap<String, String>,
    taken: Vec<Value>,
    /// `(take it first, the answer)`.
    script: Vec<(bool, u16, Value)>,
    /// Whether it does not hold this host.
    host_unknown: bool,
    /// A repository it answers `404`.
    not_held: Option<String>,
    /// What it answers instead of the next reads of its open items.
    reads: Vec<(u16, Value)>,
}

impl Hub {
    /// Its open items, in one page.
    fn list(&mut self) -> Answer {
        if self.host_unknown {
            return answer(404, json!({ "error": "not found" }));
        }
        if !self.reads.is_empty() {
            let (status, reply) = self.reads.remove(0);
            return answer(status, reply);
        }
        let items: Vec<Value> = self
            .open
            .iter()
            .enumerate()
            .map(|(n, (key, digest))| {
                let key: Value = serde_json::from_str(key).unwrap();
                json!({
                    "item": format!("{n:08x}-0000-4000-8000-000000000000"), "kind": key[1],
                    "key": { "repository": key[0], "source": key[2] }, "subjectDigest": digest,
                })
            })
            .collect();
        answer(200, json!({ "items": items, "next": null }))
    }

    fn take(&mut self, body: &Value) -> Value {
        self.taken.push(body.clone());
        let key = json!([body["repository"], body["kind"], body["source"]]).to_string();
        let digest = body["subject"]["digest"].as_str().unwrap().to_string();
        let outcome = match body["op"].as_str().unwrap() {
            "open" => match self.open.insert(key, digest.clone()) {
                None => "opened",
                Some(held) if held == digest => "unchanged",
                Some(_) => "superseded",
            },
            _ if self.open.remove(&key).is_none() => "none",
            "withdraw" => "withdrawn",
            _ if body["as"] == "expired" => "expired",
            _ => "resolved",
        };
        json!({ "outcome": outcome })
    }
}

struct World {
    _tmp: tempfile::TempDir,
    dir: HostDir,
    cell: Cell,
    hub: Arc<Mutex<Hub>>,
    host: Host,
    now: Now,
    origin: StdCell<Option<Origin>>,
}

impl World {
    fn new() -> World {
        let hub: Arc<Mutex<Hub>> = Arc::default();
        let shared = hub.clone();
        let cell = Cell::start(Box::new(move |_, r, _| -> Answer {
            let mut hub = shared.lock().unwrap();
            if r.method == "GET" {
                let path = format!("/api/hub/items/published?state=open&host={HOST}");
                assert_eq!((&r.path, r.body.len()), (&path, 0));
                return hub.list();
            }
            assert_eq!(
                (r.method.as_str(), r.path.as_str()),
                ("POST", "/api/hub/items")
            );
            let body: Value = serde_json::from_slice(&r.body).unwrap();
            if hub.host_unknown || body["repository"].as_str() == hub.not_held.as_deref() {
                return answer(404, json!({ "error": "not found" }));
            }
            if hub.script.is_empty() {
                let done = hub.take(&body);
                return answer(200, done);
            }
            let (take, status, reply) = hub.script.remove(0);
            if take {
                hub.take(&body);
            }
            answer(status, reply)
        }));
        let tmp = tempfile::tempdir().unwrap();
        let dir = HostDir::new(tmp.path().join(".statecraft-host"));
        dir.ensure().unwrap();
        let chain = |name: &str| {
            RefCell::new(Chain {
                name: name.into(),
                ..Chain::default()
            })
        };
        World {
            _tmp: tmp,
            dir,
            host: Host {
                origin: cell.origin.clone(),
                alpha: chain("alpha"),
                beta: chain("beta"),
                second: None,
                reads: StdCell::new(0),
            },
            cell,
            hub,
            now: Now(StdCell::new(RAISED), StdCell::new(0)),
            origin: StdCell::new(None),
        }
    }

    fn cycle_as(&self, epoch: &str, started: bool) -> Cycle {
        let own = Origin::parse(&self.cell.origin).unwrap();
        let origin = self.origin.take().unwrap_or(own);
        let credential: Credential = serde_json::from_value(json!({
            "origin": origin.as_str(), "accessToken": "access-secret", "expiresIn": 3600,
            "issuedAt": 1, "scope": "hub:host",
        }))
        .unwrap();
        Publisher {
            dir: &self.dir,
            http: &Http::new(),
            origin: &origin,
            credential: &credential,
            host_id: HOST,
            reader: &self.host,
            clock: &self.now,
            period: 15,
            stopper: &Stopper::default(),
        }
        .cycle(epoch, started)
        .unwrap()
    }

    fn cycle(&self) -> Cycle {
        self.cycle_as(EPOCH, false)
    }

    /// One cycle's step for the first project.
    fn step(&self) -> Step {
        self.cycle().steps.remove(0)
    }

    fn later(&self, seconds: u64) {
        self.now.0.set(self.now.0.get() + seconds);
    }

    fn ledger_path(&self) -> PathBuf {
        let project = Project {
            root: "/work/alpha".into(),
            name: "alpha".into(),
            repository_id: None,
        };
        let origin = Origin::parse(&self.cell.origin).unwrap();
        Ledger::path(&self.dir, &origin, &project)
    }

    fn ledger(&self) -> Ledger {
        Ledger::read(&self.ledger_path()).unwrap()
    }

    /// Every entry the hub was sent, taken or not.
    fn sent(&self) -> Vec<Value> {
        self.cell
            .requests()
            .iter()
            .filter(|r| r.method == "POST")
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }

    /// The operations sent, each with its question's last digit.
    fn ops(&self) -> Vec<String> {
        self.sent()
            .iter()
            .map(|b| {
                let question = b["source"]["question"].as_str().unwrap();
                format!(
                    "{} {}",
                    b["op"].as_str().unwrap(),
                    question.trim_start_matches("question-0000")
                )
            })
            .collect()
    }

    fn hub_open(&self) -> usize {
        self.hub.lock().unwrap().open.len()
    }

    /// An open item the hub holds that this host's ledger does not name.
    fn plant(&self, repository: &str, run: &str) -> String {
        let source = json!({ "run": run, "attempt": "1", "question": "question-000001" });
        let key = json!([repository, "question", source]).to_string();
        let digest = hash(run, 0);
        self.hub.lock().unwrap().open.insert(key, digest.clone());
        digest
    }

    fn script(&self, take: bool, status: u16, reply: Value) {
        self.hub.lock().unwrap().script.push((take, status, reply));
    }
}

/// The publish id of a request body.
fn id(body: &Value) -> String {
    serde_json::from_value::<Publish>(body.clone())
        .unwrap()
        .id()
}

fn words(step: &Step) -> Vec<&str> {
    step.refusals.iter().map(|r| r.word.as_str()).collect()
}

#[test]
fn a_question_opens_then_resolves_expires_or_is_withdrawn_by_its_record() {
    let w = World::new();
    let mut raised = Vec::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        for (n, run) in [(1, "r1"), (2, "r2"), (3, "r3"), (4, "r4"), (5, "r5")] {
            c.intent(run, "ada");
            raised.push(c.ask(run, n, "Bash"));
        }
        // Raised and answered between two cycles: never published.
        c.ask("r1", 6, "Bash");
        c.answer("r1", 6);
    }
    let step = w.step();
    assert_eq!(
        (step.open, step.acknowledged, step.unacknowledged),
        (5, 5, 0)
    );
    assert_eq!(
        w.ops(),
        ["open 01", "open 02", "open 03", "open 04", "open 05"]
    );
    assert_eq!(
        w.sent()[0],
        json!({
            "host": HOST, "op": "open", "kind": "question", "repository": "ab".repeat(32),
            "spec": "r1",
            "source": { "run": "r1", "attempt": "1", "question": "question-000001" },
            "subject": { "id": raised[0].0, "digest": raised[0].1 },
            "assignee": "ada", "expires": EXPIRES * 1000,
            "detail": { "tool": "Bash", "inputDigest": format!("sha256:{}", "b".repeat(64)) },
        })
    );
    // Nothing new: one probe of the record, and no request.
    let reads = w.host.reads.get();
    assert_eq!(w.step().acknowledged, 0);
    assert_eq!((w.host.reads.get(), w.sent().len()), (reads + 1, 5));

    let ended = {
        let mut c = w.host.alpha.borrow_mut();
        let expired = c.expire("r2", 2);
        // An `unknown` reconciliation and one of the older shape end nothing.
        for detail in [
            json!({ "basis": "operator-inspected", "verdict": "unknown" }),
            json!({ "verdict": "absent" }),
        ] {
            c.push("reconciliation", "r5", "prepare-workspace", detail);
        }
        let outcome = c.push(
            "outcome",
            "r3",
            "attempt",
            json!({ "outcome": "interrupted" }),
        );
        let reconciled = c.push(
            "reconciliation",
            "r4",
            "prepare-workspace",
            json!({ "basis": "operator-inspected", "verdict": "absent" }),
        );
        let answered = c.answer("r1", 1);
        c.ask("r5", 7, "Edit");
        [
            ("resolve", Some("expired"), "r2", expired),
            ("withdraw", None, "r3", outcome),
            ("withdraw", None, "r4", reconciled),
            ("resolve", Some("resolved-elsewhere"), "r1", answered),
        ]
    };
    assert_eq!(w.step().open, 2);
    let sent = w.sent();
    // Closes first, in the order of the records cited; then the open.
    for (body, (op, closes, run, (record, digest))) in sent[5..].iter().zip(&ended) {
        assert_eq!(body["op"], *op);
        assert_eq!(body.get("as").and_then(Value::as_str), *closes);
        assert_eq!(body["source"]["run"], *run);
        assert_eq!(body["record"], json!({ "id": record, "digest": digest }));
        assert!(body.get("detail").is_none() && body.get("expires").is_none());
    }
    assert_eq!(w.ops().last().unwrap(), "open 07");
    assert_eq!((sent.len(), w.hub_open()), (10, 2));
}

/// I-1: nothing the records hold as text is in any request, and a name or a
/// tool outside its pattern is sent as `withheld`.
#[test]
fn no_question_text_prompt_path_or_account_leaves_the_host() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.intent("r1", "Ada of /work/alpha");
        c.ask("r1", 1, "cargo add serde");
        c.intent("r2", "not-recorded");
        c.ask("r2", 2, "mcp__x__y");
        // A record whose identity is no identifier is no subject, and a
        // question whose own name is none has no key.
        c.ask("a run", 3, "Bash");
        c.ask("r2", 4, "Bash");
        c.records.last_mut().unwrap()["entry"]["detail"]["id"] = json!("a name");
    }
    let step = w.step();
    assert_eq!(words(&step), ["no-subject", "unpublishable-field"]);
    w.host.alpha.borrow_mut().answer("r1", 1);
    w.step();
    let sent = w.sent();
    assert_eq!(sent[0]["assignee"], "withheld");
    assert_eq!(sent[0]["detail"]["tool"], "withheld");
    assert!(sent[1].get("assignee").is_none());
    assert_eq!(sent[1]["detail"]["tool"], "mcp__x__y");
    assert_eq!(w.ops(), ["open 01", "open 02", "resolve 01"]);
    let ledger = std::fs::read_to_string(w.ledger_path()).unwrap();
    for text in PRIVATE {
        for r in w.cell.requests() {
            let body = String::from_utf8(r.body.clone()).unwrap();
            assert!(!body.contains(text), "{text} in {body}");
        }
        assert!(!ledger.contains(text), "{text}");
    }
}

/// R-4 and R-5: a lost or unreadable ledger, a worker start, a new store
/// epoch and a day each replay the same publish ids, and the hub's open set
/// ends equal to the one the records place.
#[test]
fn a_replay_sends_the_same_ids_and_leaves_the_same_open_set() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.intent("r1", "ada");
        c.ask("r1", 1, "Bash");
        c.ask("r1", 2, "Bash");
    }
    w.step();
    let first: Vec<String> = w.sent().iter().map(id).collect();
    let replays: [&dyn Fn() -> Cycle; 5] = [
        &|| {
            std::fs::remove_file(w.ledger_path()).unwrap();
            w.cycle()
        },
        &|| {
            std::fs::write(w.ledger_path(), "not a ledger").unwrap();
            w.cycle()
        },
        &|| w.cycle_as(EPOCH, true),
        &|| w.cycle_as(&"f".repeat(32), false),
        &|| {
            w.later(REPLAY_SECS);
            w.cycle_as(&"f".repeat(32), false)
        },
    ];
    for (n, replay) in replays.iter().enumerate() {
        let before = w.sent().len();
        let step = replay().steps.remove(0);
        let again: Vec<String> = w.sent()[before..].iter().map(id).collect();
        assert_eq!(again, first, "replay {n}");
        assert_eq!(step.replayed_at, Some(w.now.0.get()), "replay {n}");
        assert_eq!((w.hub_open(), step.open), (2, 2), "replay {n}");
    }
    // A hub that lost its store is rebuilt by its new epoch.
    w.hub.lock().unwrap().open.clear();
    w.cycle_as(EPOCH, false);
    assert_eq!(w.hub_open(), 2);
}

#[test]
fn the_ledger_is_owner_only_and_a_directory_open_to_others_sends_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    let path = w.ledger_path();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    let parent = path.parent().unwrap();
    assert_eq!(
        (mode(parent), mode(parent.parent().unwrap())),
        (0o700, 0o700)
    );
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755)).unwrap();
    w.host.alpha.borrow_mut().ask("r1", 2, "Bash");
    assert_eq!(words(&w.step()), ["ledger-unwritable"]);
    assert_eq!(w.sent().len(), 1);
}

/// A chain that is not the cursor's publishes nothing until a replay, which
/// opens what the new chain places and leaves what it cannot explain open.
#[test]
fn a_chain_replaced_under_the_cursor_waits_for_a_replay() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.ask("r1", 1, "Bash");
        c.ask("r1", 2, "Bash");
    }
    w.step();
    *w.host.alpha.borrow_mut() = Chain {
        name: "another".into(),
        ..Chain::default()
    };
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    for _ in 0..2 {
        let step = w.step();
        assert_eq!(words(&step), ["chain-mismatch"]);
        assert_eq!((step.open, w.sent().len()), (2, 2));
    }
    let step = w.cycle_as(EPOCH, true).steps.remove(0);
    assert_eq!(words(&step), ["unexplained"]);
    // The first question's key now has another subject; the second stays.
    assert_eq!(w.ops()[2..], ["open 01"]);
    assert_eq!((step.open, w.hub_open()), (2, 2));
    assert_eq!(w.sent()[2]["subject"]["digest"], hash("another", 0));
    // The cursor is the new chain's: the next cycle is an ordinary one.
    assert_eq!(words(&w.step()), ["unexplained"]);
    assert_eq!(w.sent().len(), 3);
}

/// An undecodable record ends nothing and is named; an incomplete one is not
/// a record until it is complete.
#[test]
fn an_undecodable_record_and_a_torn_tail_change_no_item() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.push("evidence", "r1", "question-answer", json!({}));
        let last = c.records.last_mut().unwrap();
        last["entry"] = Value::Null;
        last["undecodable"] = json!(true);
        last["id"] = json!("later-build");
        c.torn = true;
    }
    let step = w.step();
    assert_eq!(step.undecodable, ["later-build"]);
    assert!(step.torn);
    assert_eq!((step.cursor.unwrap().position, w.sent().len()), (1, 1));
    {
        let mut c = w.host.alpha.borrow_mut();
        c.torn = false;
        c.answer("r1", 1);
    }
    assert!(!w.step().torn);
    assert_eq!(w.ops(), ["open 01", "resolve 01"]);
}

/// No connection: nothing is queued, no other repository is tried, and the
/// next call waits for the backoff.
#[test]
fn an_unreachable_hub_queues_nothing_and_stops_the_cycle() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let away = Origin::parse(&format!("http://127.0.0.1:{port}")).unwrap();
    let mut w = World::new();
    w.host.origin = away.to_string();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.origin.set(Some(away.clone()));
    let done = w.cycle();
    assert_eq!(done.stopped, Some(Stopped::Unreachable));
    assert!(done.steps[1].refusals.is_empty(), "no other is tried");
    let project = Project {
        root: "/work/alpha".into(),
        name: "alpha".into(),
        repository_id: None,
    };
    let ledger = Ledger::read(&Ledger::path(&w.dir, &away, &project)).unwrap();
    assert_eq!((ledger.pending, ledger.open.len()), (None, 0));
    assert!(ledger.replay_due && ledger.cursor.is_none());
    let reads = w.host.reads.get();
    w.origin.set(Some(away));
    assert_eq!(w.cycle().stopped, None);
    assert_eq!(w.host.reads.get(), reads, "the backoff holds");
}

/// A question asked and answered while the hub took nothing raises no item.
#[test]
fn an_outage_leaves_only_what_stands_when_the_hub_returns() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.script(false, 429, json!({}));
    assert_eq!(w.step().unacknowledged, 1);
    {
        let mut c = w.host.alpha.borrow_mut();
        c.answer("r1", 1);
        c.ask("r1", 2, "Bash");
    }
    assert_eq!(w.step().acknowledged, 0);
    assert_eq!(w.sent().len(), 1, "the backoff holds");
    w.later(30);
    w.step();
    assert_eq!(w.ops(), ["open 01", "open 02"]);
    assert_eq!((w.hub_open(), w.ledger().failures), (1, 0));
}

/// An open at or past its expiry is never sent, by a cycle, a replay or as an
/// entry owed; an item already open is still closed by its record alone.
#[test]
fn a_question_past_its_expiry_is_not_opened_and_is_closed_by_its_record() {
    let w = World::new();
    w.now.0.set(EXPIRES - 1);
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    w.host.alpha.borrow_mut().ask("r1", 2, "Bash");
    w.script(false, 503, json!({}));
    assert_eq!(w.step().unacknowledged, 1);
    assert_eq!(w.ops(), ["open 01", "open 02"]);
    w.later(30);
    w.host.alpha.borrow_mut().ask("r1", 3, "Bash");
    for started in [false, true] {
        let step = w.cycle_as(EPOCH, started).steps.remove(0);
        assert_eq!((step.open, step.unacknowledged), (1, 0));
        assert!(step.refusals.is_empty());
        assert_eq!(w.sent().len(), 2);
    }
    // At the expiry itself, a lost ledger opens nothing either.
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.now.0.set(EXPIRES);
    assert_eq!((w.step().unacknowledged, w.sent().len()), (0, 2));

    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    w.now.0.set(EXPIRES);
    w.host.alpha.borrow_mut().expire("r1", 1);
    w.cycle_as(EPOCH, true);
    assert_eq!(w.ops(), ["open 01", "resolve 01"]);
}

/// A lost answer: the hub may hold the item, so the same entry goes again
/// before the close its answer now asks for.
#[test]
fn an_entry_whose_answer_was_lost_is_sent_again_unchanged_first() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.script(true, 503, json!({}));
    assert_eq!(w.step().unacknowledged, 1);
    assert!(w.ledger().pending.is_some());
    w.host.alpha.borrow_mut().answer("r1", 1);
    // Refused for the caller now, it may still stand from the first time.
    w.later(30);
    w.script(false, 401, json!({}));
    assert_eq!(w.cycle().stopped, Some(Stopped::LoggedOut));
    assert!(w.ledger().pending.is_some());
    w.step();
    assert_eq!(w.ops(), ["open 01", "open 01", "open 01", "resolve 01"]);
    let sent = w.sent();
    assert_eq!((&sent[0], &sent[0]), (&sent[1], &sent[2]));
    assert_eq!((w.hub_open(), w.ledger().pending), (0, None));
}

#[test]
fn an_entry_the_hub_refuses_is_kept_against_its_id_and_never_retried() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.ask("r1", 1, "Bash");
        c.ask("r1", 2, "Bash");
    }
    w.script(false, 422, json!({ "member": "detail.tool" }));
    let step = w.step();
    // The refused entry holds nothing behind it.
    assert_eq!((step.open, step.unacknowledged), (1, 0));
    let refused = &step.refusals[0];
    assert_eq!(refused.word, "refused-422");
    assert_eq!(refused.member.as_deref(), Some("detail.tool"));
    assert_eq!(refused.publish_id.as_deref(), Some(&*id(&w.sent()[0])));
    // Not by another record, nor by a replay.
    w.host.alpha.borrow_mut().intent("r2", "ada");
    assert_eq!(words(&w.step()), ["refused-422"]);
    w.cycle_as(EPOCH, true);
    assert_eq!(w.ops(), ["open 01", "open 02", "open 02"]);
    // Its question answered, the need and the refusal are gone.
    w.host.alpha.borrow_mut().answer("r1", 1);
    assert!(w.step().refusals.is_empty());
    assert_eq!(w.sent().len(), 3);
}

/// One repository's failure holds no other; a `404` or a `403` stops all.
#[test]
fn a_stuck_repository_holds_no_other_and_a_refused_host_stops_all() {
    let mut w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.host.beta.borrow_mut().ask("r9", 1, "Bash");
    let cycle = w.cycle();
    assert_eq!(words(&cycle.steps[1]), ["no-repository"]);
    assert_eq!(w.sent().len(), 1);
    w.host.second = Some("cd".repeat(32));
    w.host.alpha.borrow_mut().ask("r1", 2, "Bash");
    w.hub.lock().unwrap().host_unknown = true;
    let cycle = w.cycle();
    w.hub.lock().unwrap().host_unknown = false;
    assert_eq!(cycle.stopped, Some(Stopped::HostNotRegistered));
    assert_eq!(words(&cycle.steps[0]), ["host-not-registered"]);
    assert_eq!(cycle.steps.len(), 2);
    assert!(words(&cycle.steps[1]).is_empty());
    w.script(false, 403, json!({}));
    assert_eq!(w.cycle().stopped, Some(Stopped::CallerRefused(403)));
    w.script(false, 503, json!({}));
    let cycle = w.cycle();
    assert_eq!((cycle.stopped, cycle.steps[1].open), (None, 1));
    assert_eq!((w.sent().len(), w.hub_open()), (5, 2));
    assert_eq!(w.sent()[4]["repository"], "cd".repeat(32));
}

/// R-5 step 3: with the ledger lost, what ended meanwhile is closed by the
/// record that ended it, and what no record explains is left open.
#[test]
fn a_lost_ledger_closes_what_the_records_show_has_ended() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        for n in 1..=4 {
            c.ask("r1", n, "Bash");
        }
    }
    w.step();
    let ghost = w.plant(&"ab".repeat(32), "gone");
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.now.0.set(EXPIRES);
    let ended = {
        let mut c = w.host.alpha.borrow_mut();
        let answered = c.answer("r1", 1);
        let expired = c.expire("r1", 2);
        let outcome = json!({ "outcome": "interrupted" });
        c.push("outcome", "r2", "attempt", outcome);
        [("resolved-elsewhere", answered), ("expired", expired)]
    };
    let step = w.step();
    // Two are past their expiry with no record yet: neither opened nor closed.
    assert_eq!(w.ops()[4..], ["resolve 01", "resolve 02"]);
    for (body, (closes, (record, digest))) in w.sent()[4..].iter().zip(&ended) {
        assert_eq!(body["as"], *closes);
        assert_eq!(body["record"], json!({ "id": record, "digest": digest }));
    }
    assert_eq!(words(&step), ["unexplained"]);
    assert_eq!(step.refusals[0].record.as_deref(), Some(&*ghost));
    assert_eq!((step.open, w.hub_open()), (3, 3));
    // It is still named by the cycles after, and gone once the hub's is.
    assert_eq!(words(&w.step()), ["unexplained"]);
    w.hub
        .lock()
        .unwrap()
        .open
        .retain(|_, digest| *digest != ghost);
    let step = w.cycle_as(EPOCH, true).steps.remove(0);
    assert_eq!((step.refusals.len(), step.open), (0, 2));
    assert_eq!(w.sent().len(), 6);
}

/// A read that fails holds the replay; one that is not the platform's page
/// is named, and the opens still go.
#[test]
fn a_replay_waits_for_the_read_and_names_one_it_cannot_read() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.hub.lock().unwrap().reads = vec![(503, json!({})), (200, json!({ "items": [] }))];
    assert_eq!(w.step().replayed_at, None);
    assert!(w.sent().is_empty() && w.ledger().replay_due);
    w.later(30);
    let step = w.step();
    assert_eq!(words(&step), ["published-unreadable"]);
    assert_eq!((step.open, step.replayed_at), (1, Some(RAISED + 30)));
    // A host the hub does not hold stops the cycle at the read.
    w.hub.lock().unwrap().host_unknown = true;
    let cycle = w.cycle_as(EPOCH, true);
    assert_eq!(cycle.stopped, Some(Stopped::HostNotRegistered));
    assert_eq!(w.sent().len(), 1);
}

/// A `404` whose host the hub holds is the repository's: it alone waits.
#[test]
fn a_repository_the_hub_does_not_hold_is_skipped_and_the_others_go_on() {
    let mut w = World::new();
    w.host.second = Some("cd".repeat(32));
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.host.beta.borrow_mut().ask("r9", 2, "Bash");
    w.hub.lock().unwrap().not_held = Some("ab".repeat(32));
    let cycle = w.cycle();
    assert_eq!((cycle.stopped, cycle.steps[1].open), (None, 1));
    assert_eq!(words(&cycle.steps[0]), ["repository-not-held"]);
    assert_eq!(w.ops(), ["open 01", "open 02"]);
    // It says so while it waits, and asks again after the backoff.
    assert_eq!(words(&w.step()), ["repository-not-held"]);
    assert_eq!(w.sent().len(), 2);
    w.hub.lock().unwrap().not_held = None;
    w.later(30);
    let step = w.step();
    assert_eq!((step.refusals.len(), step.open), (0, 1));
}

/// Items of a repository no registered project names are reported from the
/// hub's own list, whether or not any project is left, and never closed.
#[test]
fn an_unregistered_projects_items_are_named_and_left_open() {
    let mut w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    let digest = w.plant(&"ef".repeat(32), "gone");
    let named = |cycle: Cycle| -> Option<Vec<String>> {
        let items = cycle.unregistered?;
        Some(items.into_iter().map(|q| q.subject_digest).collect())
    };
    let cycle = w.cycle();
    assert!(cycle.steps[0].refusals.is_empty());
    assert_eq!(named(cycle), Some(vec![digest.clone()]));
    assert_eq!(named(w.cycle()), None, "no replay, no read");
    // Alpha's declaration is gone, its ledger not: its item is not foreign.
    w.host.origin = "https://elsewhere.example".into();
    assert_eq!(named(w.cycle_as(EPOCH, true)), Some(vec![digest]));
    assert_eq!((w.ops().len(), w.hub_open()), (1, 2));
}

/// Two projects may name one repository: neither takes the other's item for
/// one no record explains.
#[test]
fn a_repository_two_projects_name_is_not_unexplained() {
    let mut w = World::new();
    w.host.second = Some("ab".repeat(32));
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.host.beta.borrow_mut().ask("r9", 2, "Bash");
    for _ in 0..2 {
        let cycle = w.cycle_as(EPOCH, true);
        assert_eq!(words(&cycle.steps[1]), ["repository-shared"]);
        assert_eq!((cycle.steps[0].open, cycle.steps[1].open), (1, 1));
    }
    assert_eq!(w.hub_open(), 2);
}

/// A cycle sends for no longer than the period; a replay that needs more
/// goes on in the next cycles, sends nothing twice and then ends.
#[test]
fn a_replay_longer_than_the_period_goes_on_in_the_next_cycle() {
    let w = World::new();
    for n in 1..=9 {
        w.host.alpha.borrow_mut().ask("r1", n, "Bash");
    }
    w.script(false, 422, json!({ "member": "spec" }));
    w.now.1.set(2);
    let first = w.cycle_as(EPOCH, true);
    assert_eq!(first.stopped, Some(Stopped::PeriodUsed));
    let sent = w.sent().len();
    assert!(0 < sent && sent < 9, "{sent}");
    assert_eq!(first.steps[0].replayed_at, None);
    for _ in 0..8 {
        w.cycle();
    }
    let step = w.step();
    assert!(step.replayed_at.is_some());
    // The entry refused in the first cycle is still reported by the last.
    assert_eq!(words(&step), ["refused-422"]);
    assert_eq!((step.open, step.unacknowledged), (8, 0));
    let ids: std::collections::BTreeSet<String> = w.sent().iter().map(id).collect();
    assert_eq!((ids.len(), w.sent().len()), (9, 9));
    let reads = w
        .cell
        .requests()
        .iter()
        .filter(|r| r.method == "GET")
        .count();
    assert_eq!(reads, 1);
}

/// What `host status` answers: nothing before a cycle, then what each cycle
/// left, and what a failed one could not learn as it was last known.
#[test]
fn the_report_is_none_then_follows_each_cycle() {
    let w = World::new();
    let origin = Origin::parse(&w.cell.origin).unwrap();
    let status = || Report::status(&w.dir, Some(&origin));
    assert_eq!(status(), json!("none"));
    let keep = |at, done| Report::keep(&w.dir, &origin, at, done).unwrap();
    let (_, asked) = w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    let ghost = w.plant(&"ef".repeat(32), "gone");
    keep(5, Ok(w.cycle_as(EPOCH, true)));
    let alpha = json!({
        "project": "alpha", "cursor": { "position": 0, "recordHash": asked }, "open": 1,
        "unacknowledged": 0, "lastReplay": RAISED, "refusals": [],
    });
    let beta = json!({
        "project": "beta", "cursor": "none", "open": 0, "unacknowledged": 0,
        "lastReplay": "none", "refusals": [{ "word": "no-repository" }],
    });
    let unregistered = json!([{
        "word": "unexplained", "repository": "ef".repeat(32), "record": ghost,
        "source": { "run": "gone", "attempt": "1", "question": "question-000001" },
    }]);
    let want = json!({ "at": 5, "stopped": "none", "projects": [alpha, beta],
        "unregistered": unregistered });
    assert_eq!(status(), want);
    // The projects could not be read: they stand as last known.
    keep(6, Err("verb-refused"));
    let mut failed = want.clone();
    failed["at"] = json!(6);
    failed["stopped"] = json!("verb-refused");
    assert_eq!(status(), failed);
    // The hub took nothing.
    w.host.alpha.borrow_mut().ask("r1", 2, "Bash");
    w.script(false, 403, json!({}));
    keep(7, Ok(w.cycle()));
    let now = status();
    assert_eq!(now["stopped"], "refused-403");
    assert_eq!(now["projects"][0]["unacknowledged"], 1);
    assert_eq!(now["unregistered"], unregistered);
    assert_eq!(Report::status(&w.dir, None), json!("none"));
    let path = w.ledger_path().with_file_name("report.json");
    std::fs::write(path, "not a report").unwrap();
    assert_eq!(status(), json!({ "absent": "report-unreadable" }));
}

/// At the bound new opens wait and closes still go.
#[test]
fn at_the_bound_opens_wait_and_closes_go() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    // A ledger already at the bound, its other items held open.
    let mut ledger = w.ledger();
    let item = ledger.open.values().next().unwrap().clone();
    for n in ledger.open.len()..MAX_OPEN {
        let mut other = item.clone();
        other.source.insert("run".into(), format!("old-{n}"));
        ledger.open.insert(other.key(), other);
    }
    std::fs::write(w.ledger_path(), serde_json::to_vec(&ledger).unwrap()).unwrap();
    w.host.alpha.borrow_mut().ask("r1", 2, "Bash");
    let step = w.step();
    assert!(words(&step).contains(&"bound-reached"));
    assert_eq!((step.open, step.unacknowledged), (MAX_OPEN, 1));
    assert_eq!(step.cursor, None);
    w.host.alpha.borrow_mut().answer("r1", 1);
    assert_eq!(w.step().unacknowledged, 0);
    assert_eq!(w.ops(), ["open 01", "resolve 01", "open 02"]);
}
