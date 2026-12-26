//! Spec 129's question, failed-delivery, loop-stop and candidate items:
//! derived from scripted `record events` answers and published to a fake hub
//! on a loopback port that keeps platform spec 011's open set.

#![cfg(unix)]

#[path = "publish/candidate.rs"]
mod candidate;
#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;
#[path = "publish/corpus.rs"]
mod corpus;
#[path = "publish/landed.rs"]
mod landed;

use cell::{Answer, Cell, json as answer};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::publish::{
    Cycle, Ledger, MAX_OPEN, NO_ITEM_KIND, Publisher, REPLAY_SECS, Report, SETTLE_SECS, Step,
    Stopped,
};
use statecraft_host::state::{Project, Reader, Reason};
use statecraft_host::stop::{BOUND, Signal, Signals, Stopper, supervise};
use statecraft_host::worker::Stop;
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::Publish;
use statecraft_hosted::{Clock, Origin};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const EPOCH: &str = "0123456789abcdef0123456789abcdef";
const RAISED: u64 = 1_793_000_000;
/// When every question expires: past the replay a day brings.
const EXPIRES: u64 = RAISED + 2 * REPLAY_SECS;

/// Text that stands in the records and must reach no request.
const PRIVATE: [&str; 12] = [
    "it leaks the key",
    "src/secret.rs",
    "unit / private",
    "statecraft/r",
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
        self.push_at(1, kind, run, subject, detail)
    }

    fn push_at(
        &mut self,
        attempt: u64,
        kind: &str,
        run: &str,
        subject: &str,
        detail: Value,
    ) -> (String, String) {
        let position = self.records.len();
        let id = format!("{run}/1/{subject}/{position}");
        let hash = hash(&self.name, position);
        self.records.push(json!({
            "position": position, "recordHash": hash, "id": id, "at": "2026-12-22T08:00:00Z",
            "entry": { "kind": kind, "run_id": run, "attempt": attempt, "subject": subject,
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

    /// The pull request of `run` opened or updated at `head`.
    fn deliver(&mut self, run: &str, head: &str) -> (String, String) {
        let n = self.records.len();
        let detail = json!({
            "id": format!("delivery-{n:06}"), "effect": "pull-request", "state": "done",
            "candidate": "c", "facts": { "head": head, "commit": "d".repeat(40), "number": 7,
                "url": "https://code.example/pull/7", "branch": format!("statecraft/{run}") },
        });
        self.push("evidence", run, "delivery", detail)
    }

    /// The outer result of the latest delivery recorded.
    fn result(&mut self, run: &str, result: &str) -> (String, String) {
        let last = self.records.iter().rfind(|r| {
            let e = &r["entry"];
            e["subject"] == "delivery" && e["detail"]["effect"] == "pull-request"
        });
        let delivery = last.unwrap()["entry"]["detail"].clone();
        let n = self.records.len();
        let detail = json!({
            "id": format!("delivery-result-{n:06}"), "delivery": delivery["id"],
            "head": delivery["facts"]["head"], "pullRequest": 7, "review": "findings",
            "findings": [{ "path": "src/secret.rs", "summary": "it leaks the key" }],
            "failedChecks": [{ "name": "unit / private", "conclusion": "failure" }],
            "exceptionWaiting": false, "result": result,
        });
        self.push("evidence", run, "delivery-result", detail)
    }

    /// A delivery at [`HEAD`] whose outer gate failed.
    fn fail(&mut self, run: &str) -> (String, String) {
        self.deliver(run, HEAD);
        self.result(run, "failed")
    }

    fn landed(&mut self, run: &str, state: &str) -> (String, String) {
        let detail = json!({ "id": "delivery-x", "effect": "end", "state": state,
            "candidate": "c", "facts": { "number": 7 } });
        self.push("evidence", run, "delivery", detail)
    }

    fn decide(&mut self, run: &str, result: Option<&str>) -> (String, String) {
        let detail = json!({ "id": "decision-000002", "value": "hold", "reason": "the prompt",
            "delivery": result.map(|r| json!({ "result": r })) });
        self.push("evidence", run, "review-decision", detail)
    }

    fn step(&mut self, run: &str, invocation: &str, operator: Option<&str>) {
        let detail = json!({ "phase": "intent", "invocation": invocation, "operator": operator });
        self.push("evidence", run, "loop-step", detail);
    }

    /// `invocation` stopped on `run` of `spec`, or closed it with `done`.
    fn stop(
        &mut self,
        invocation: &str,
        (spec, run): (&str, &str),
        (word, reason): (&str, Option<&str>),
    ) -> (String, String) {
        let detail = json!({
            "id": "loop-000001", "invocation": invocation, "operator": "ada", "iteration": 1,
            "spec": spec, "run": run, "steps": [], "pullRequest": 7,
            "ended": { "word": word, "reason": reason, "detail": "it leaks the key" },
        });
        self.push("evidence", run, "loop", detail)
    }
}

/// A delivered head.
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// Ask `stopper` to stop, as a signal does.
fn request_stop(stopper: &Arc<Stopper>) {
    let signals = Signals::default();
    signals.sink()(Signal::Terminate);
    let waits = Arc::clone(stopper);
    let work = move || {
        while waits.requested().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        Stop::Bounded
    };
    supervise(stopper, signals, |_| (), BOUND, work);
}

/// Two registered projects; the second has a hosted declaration only while
/// `second` names its repository.
struct Host {
    origin: String,
    alpha: RefCell<Chain>,
    beta: RefCell<Chain>,
    second: Option<String>,
    reads: StdCell<usize>,
    /// What `review show` answers of a run, or `verb-refused`.
    shown: RefCell<BTreeMap<String, Value>>,
    /// The runs it was asked of.
    asked: RefCell<Vec<String>>,
    /// Asked to stop while the next `review show` runs.
    stop: StdCell<Option<Arc<Stopper>>>,
    /// What `project specs` answers of a root, or `verb-refused`.
    checkouts: RefCell<BTreeMap<String, corpus::Checkout>>,
    /// How many of its answers held the whole corpus.
    whole: StdCell<usize>,
}

impl Reader for Host {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        panic!("publishing does not read the last input")
    }
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        if let ["review", "show", "/work/alpha", run] = args {
            self.asked.borrow_mut().push(run.to_string());
            if let Some(stopper) = self.stop.take() {
                request_stop(&stopper);
            }
            return self.shown.borrow().get(*run).cloned().ok_or("verb-refused");
        }
        if let ["project", "specs", root, rest @ ..] = args {
            let against = match rest {
                [] => None,
                ["--against", commit] => Some(*commit),
                other => panic!("{other:?}"),
            };
            let checkouts = self.checkouts.borrow();
            let v = checkouts.get(*root).ok_or("verb-refused")?.answer(against);
            self.whole
                .set(self.whole.get() + usize::from(v["specs"].is_array()));
            return Ok(v);
        }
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
    /// The moved lines it keeps, by repository, run and loop record.
    moves: BTreeSet<String>,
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
        if ["ready-set", "lifecycle"]
            .iter()
            .any(|m| body["move"] == *m)
        {
            return json!({ "added": 0 });
        }
        if body["move"] == "landed" {
            let line = json!([body["repository"], body["run"], body["loop"]["id"]]);
            let added = self.moves.insert(line.to_string());
            return json!({ "added": usize::from(added) });
        }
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
    stopper: Arc<Stopper>,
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
            let body: Value = serde_json::from_slice(&r.body).unwrap();
            let route = match body.get("move") {
                Some(_) => "/api/hub/moves",
                None => "/api/hub/items",
            };
            assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", route));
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
                shown: RefCell::default(),
                asked: RefCell::default(),
                stop: StdCell::default(),
                checkouts: RefCell::new(
                    ["/work/alpha", "/work/beta"]
                        .map(|root| (root.to_string(), corpus::Checkout::default()))
                        .into(),
                ),
                whole: StdCell::default(),
            },
            cell,
            hub,
            now: Now(StdCell::new(RAISED), StdCell::new(0)),
            origin: StdCell::new(None),
            stopper: Arc::default(),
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
            stopper: &self.stopper,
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

    /// Every entry the hub was sent, taken or not, but the corpus's lines.
    fn sent(&self) -> Vec<Value> {
        let mut sent = self.posted();
        sent.retain(|b| b["move"] != "ready-set" && b["move"] != "lifecycle");
        sent
    }

    /// Every entry the hub was sent.
    fn posted(&self) -> Vec<Value> {
        self.cell
            .requests()
            .iter()
            .filter(|r| r.method == "POST")
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }

    /// What `review show` answers of `run` from now on.
    fn shows(&self, run: &str, next: &str, reason: Option<&str>) {
        let mut v = json!({ "run": run, "next": next, "policy": "the prompt" });
        if let Some(reason) = reason {
            v["nextReason"] = json!(reason);
        }
        self.host.shown.borrow_mut().insert(run.into(), v);
    }

    /// The runs `review show` was asked of since the last call of this.
    fn asked(&self) -> Vec<String> {
        self.host.asked.take()
    }

    /// The operations sent, each with its question's last digit or its run.
    fn ops(&self) -> Vec<String> {
        self.sent()
            .iter()
            .map(|b| {
                let source = &b["source"];
                let of = ["question", "invocation", "run", "spec"];
                let of = of.iter().find_map(|m| source[m].as_str());
                format!(
                    "{} {}",
                    b["op"].as_str().unwrap(),
                    of.unwrap().trim_start_matches("question-0000")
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
    // The ready set is the sixth.
    let step = w.step();
    assert_eq!(
        (step.open, step.acknowledged, step.unacknowledged),
        (5, 6, 0)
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
    w.host.alpha.borrow_mut().ask("r1", 3, "Bash");
    let step = w.step();
    let bound: Vec<_> = step
        .refusals
        .iter()
        .filter(|r| r.word == "bound-reached")
        .map(|r| r.waiting)
        .collect();
    assert_eq!(bound, [Some(2)], "how many are not shown");
    assert_eq!((step.open, step.unacknowledged), (MAX_OPEN, 2));
    assert_eq!(step.cursor, None);
    w.host.alpha.borrow_mut().answer("r1", 1);
    assert_eq!(w.step().unacknowledged, 1);
    assert_eq!(w.ops(), ["open 01", "resolve 01", "open 02"]);
}

/// Section 3.3's `delivery-failed` row and rule 1: opened by a second read
/// that finds it placed ten seconds after the first, and closed by the record
/// the row names.
#[test]
fn a_failed_delivery_opens_once_settled_and_is_closed_by_its_record() {
    let w = World::new();
    let runs = ["r1", "r2", "r3", "r4", "r5"];
    let mut failed = Vec::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        for run in runs {
            c.intent(run, "ada");
            failed.push(c.fail(run));
            w.shows(run, "decide", None);
        }
    }
    w.shows("r2", "operator", Some("rework-bound"));
    let step = w.step();
    assert_eq!((step.open, step.unacknowledged), (0, 0));
    w.later(SETTLE_SECS - 1);
    w.step();
    assert_eq!((w.sent().len(), w.ledger().settling.len()), (0, 5));
    w.later(1);
    assert_eq!(w.step().open, 5);
    assert_eq!(
        w.sent()[1],
        json!({
            "host": HOST, "op": "open", "kind": "delivery-failed", "repository": "ab".repeat(32),
            "spec": "r2", "source": { "run": "r2", "head": HEAD },
            "subject": { "id": failed[1].0, "digest": failed[1].1 }, "assignee": "ada",
            "detail": { "result": "failed", "next": "operator", "nextReason": "rework-bound" },
        })
    );
    assert_eq!(
        w.sent()[0]["detail"],
        json!({ "result": "failed", "next": "decide" })
    );
    // Open, it is asked about no more, and an idle cycle only probes.
    assert_eq!(w.asked().len(), 15);
    let reads = w.host.reads.get();
    w.step();
    assert_eq!(w.host.reads.get(), reads + 1);

    let ended = {
        let mut c = w.host.alpha.borrow_mut();
        let id = c.records[2]["entry"]["detail"]["id"].clone();
        let decided = c.decide("r1", id.as_str());
        let closed = c.landed("r2", "closed");
        let merged = c.landed("r3", "merged");
        let moved = c.deliver("r4", &"e".repeat(40));
        // A new attempt, its own decision and its commit end nothing: the row
        // names no such closer, and the delivered head is the same.
        c.push("intent", "r5", "prepare-workspace", json!({}));
        c.decide("r5", None);
        c.deliver("r5", HEAD);
        c.push(
            "evidence",
            "r5",
            "delivery",
            json!({ "id": "delivery-y", "effect": "commit", "state": "done",
                "facts": { "head": "f".repeat(40), "commit": "f".repeat(40) } }),
        );
        let elsewhere = Some("resolved-elsewhere");
        [
            ("resolve", elsewhere, decided),
            ("resolve", elsewhere, closed),
            ("resolve", elsewhere, merged),
            ("withdraw", None, moved),
        ]
    };
    w.shows("r5", "accept", None);
    assert_eq!(w.step().open, 1);
    assert_eq!(
        w.ops()[5..],
        ["resolve r1", "resolve r2", "resolve r3", "withdraw r4"]
    );
    for (body, (op, closes, (record, digest))) in w.sent()[5..].iter().zip(&ended) {
        assert_eq!(body["op"], *op);
        assert_eq!(body.get("as").and_then(Value::as_str), *closes);
        assert_eq!(body["record"], json!({ "id": record, "digest": digest }));
        assert!(body.get("detail").is_none() && body.get("assignee").is_none());
    }
    assert!(w.asked().is_empty());
}

/// Rule 1: a need that goes within the window raises nothing, a restart keeps
/// the time first seen, and a clock set back or a lost ledger starts it again.
#[test]
fn the_settle_window_is_two_reads_on_the_clock_across_cycles() {
    let w = World::new();
    let record = w.host.alpha.borrow_mut().fail("r1").1;
    w.shows("r1", "decide", None);
    w.step();
    // The loop's own decision, before the second read.
    w.later(SETTLE_SECS);
    w.shows("r1", "rework", None);
    w.step();
    assert!(w.sent().is_empty() && w.ledger().settling.is_empty());
    // One that ended while it settled is no longer waited for.
    w.shows("r2", "decide", None);
    w.host.alpha.borrow_mut().fail("r2");
    w.step();
    assert_eq!(w.ledger().settling.len(), 1);
    w.host.alpha.borrow_mut().landed("r2", "merged");
    w.step();
    assert!(w.sent().is_empty() && w.ledger().settling.is_empty());
    // Placed again by a later record, its window starts then.
    w.shows("r1", "decide", None);
    w.host.alpha.borrow_mut().intent("r9", "ada");
    w.step();
    let seen = BTreeMap::from([(record, RAISED + SETTLE_SECS)]);
    assert_eq!(w.ledger().settling, seen);
    w.later(5);
    w.cycle_as(EPOCH, true);
    assert_eq!(w.ledger().settling, seen, "a restart keeps it");
    w.now.0.set(RAISED);
    w.step();
    assert_eq!(w.ledger().settling.values().next(), Some(&RAISED));
    w.later(5);
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.step();
    w.later(5);
    w.step();
    assert!(w.sent().is_empty());
    w.later(5);
    w.step();
    assert_eq!(w.ops(), ["open r1"]);
}

/// Only a result of the head delivered, not passed and with no closer, is
/// asked about, and `next` decides.
#[test]
fn review_show_is_asked_only_where_the_records_leave_a_need() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.deliver("passed", HEAD);
        c.result("passed", "passed");
        c.deliver("waiting", HEAD);
        c.fail("landed");
        c.landed("landed", "merged");
        let (id, _) = c.fail("moved");
        assert!(!id.is_empty());
        // The first head's result read again after the second was delivered.
        let stale = c.records.last().unwrap()["entry"]["detail"].clone();
        c.deliver("moved", &"e".repeat(40));
        c.push("evidence", "moved", "delivery-result", stale);
        c.fail("elsewhere");
        c.deliver("unreviewed", HEAD);
        c.result("unreviewed", "unreviewed");
        c.step("unreviewed", "loop-1", Some("ada"));
    }
    w.shows("elsewhere", "land", None);
    w.shows("unreviewed", "operator", Some("delivery-unreviewed"));
    w.step();
    assert_eq!(w.asked(), ["unreviewed", "elsewhere"]);
    w.later(SETTLE_SECS);
    let step = w.step();
    assert_eq!(
        (w.ops(), words(&step).len()),
        (vec!["open unreviewed".into()], 0)
    );
    assert_eq!(w.sent()[0]["detail"]["result"], "unreviewed");
}

/// Rule 4: a failed or unreviewed delivery opens its item whether or not a
/// loop drove the run. A run no loop drove, waiting on a person for the reason
/// platform spec 011 names no kind for, is named in `host status` and owed
/// nothing.
#[test]
fn a_run_no_loop_drove_raises_no_item_only_for_rule_4s_reason() {
    let w = World::new();
    let hand = {
        let mut c = w.host.alpha.borrow_mut();
        c.fail("looped");
        c.step("looped", "loop-1", None);
        c.fail("bound");
        c.fail("policy");
        c.fail("failed");
        c.fail("unread");
        ["hand", "hand-2"].map(|run| c.fail(run).0)
    };
    w.shows("looped", "operator", Some("delivery-failed"));
    w.shows("bound", "operator", Some("rework-bound"));
    w.shows("policy", "decide", None);
    w.shows("failed", "operator", Some("delivery-failed"));
    w.shows("unread", "operator", Some("delivery-unreviewed"));
    w.shows("hand", "operator", Some("attempt-not-completed"));
    w.shows("hand-2", "operator", Some("attempt-not-completed"));
    w.step();
    w.later(SETTLE_SECS);
    let origin = Origin::parse(&w.cell.origin).unwrap();
    Report::keep(&w.dir, &origin, 5, Ok(w.cycle())).unwrap();
    let opened = ["looped", "bound", "policy", "failed", "unread"];
    assert_eq!(w.ops(), opened.map(|run| format!("open {run}")));
    let status = Report::status(&w.dir, Some(&origin));
    let alpha = &status["projects"][0];
    assert_eq!(
        (&alpha["project"], &alpha["open"]),
        (&json!("alpha"), &json!(5))
    );
    assert_eq!(alpha["unacknowledged"], 0);
    let notes = hand.map(|record| json!({ "word": NO_ITEM_KIND, "record": record }));
    assert_eq!(alpha["refusals"], json!(notes));
    // It stands while nothing changes, and a loop's step makes it an item:
    // the record itself, whatever members it holds.
    assert_eq!(w.step().refusals.len(), 2);
    w.host.alpha.borrow_mut().step("hand", "loop-2", None);
    w.step();
    w.later(SETTLE_SECS);
    assert_eq!(w.step().refusals.len(), 1);
    assert_eq!(w.ops().last().unwrap(), "open hand");
    let bare = json!({ "phase": "intent" });
    let mut c = w.host.alpha.borrow_mut();
    c.push("evidence", "hand-2", "loop-step", bare);
    drop(c);
    w.step();
    w.later(SETTLE_SECS);
    assert_eq!(w.step().refusals.len(), 0);
    assert_eq!(w.ops().last().unwrap(), "open hand-2");
}

/// Section 3.6: the operator of the latest invocation that stepped on the
/// run, by its step or else its `loop` record, else the run's.
#[test]
fn a_failed_delivery_is_assigned_to_the_loops_operator() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        for run in ["r1", "r2", "r3", "r4", "r5"] {
            c.intent(run, if run == "r5" { "not-recorded" } else { "ada" });
            c.fail(run);
            w.shows(run, "decide", None);
        }
        c.step("r1", "loop-1", Some("eve"));
        c.step("r1", "loop-2", Some("bob"));
        c.step("r2", "loop-3", None);
        let ended = json!({ "invocation": "loop-3", "operator": "cy", "run": "r2" });
        c.push("evidence", "r2", "loop", ended);
        c.step("r3", "loop-4", Some("two words"));
        c.step("r4", "loop-5", None);
        // An invocation that stepped on another run only.
        c.step("other", "loop-6", Some("eve"));
    }
    w.step();
    w.later(SETTLE_SECS);
    w.step();
    let sent = w.sent();
    let assigned: Vec<Option<&str>> = sent.iter().map(|b| b["assignee"].as_str()).collect();
    let want = [Some("bob"), Some("cy"), Some("withheld"), Some("ada"), None];
    assert_eq!(assigned, want);
}

/// Closes before opens across kinds, each in the order of the record cited;
/// and no text of a delivery, a finding or a check leaves the host.
#[test]
fn both_kinds_share_one_order_and_no_delivery_text_leaves_the_host() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.ask("r1", 1, "Bash");
        c.fail("r2");
    }
    w.shows("r2", "decide", None);
    w.shows("r3", "operator", Some("a reason in words"));
    w.step();
    // A question is never delayed by a delivery that settles.
    assert_eq!(w.ops(), ["open 01"]);
    w.host.alpha.borrow_mut().fail("r3");
    w.later(SETTLE_SECS);
    w.step();
    w.later(SETTLE_SECS - 1);
    {
        let mut c = w.host.alpha.borrow_mut();
        c.landed("r2", "merged");
        c.answer("r1", 1);
        c.ask("r1", 2, "Bash");
    }
    w.host.alpha.borrow_mut().step("r3", "loop-1", None);
    w.later(1);
    w.step();
    let want = [
        "open 01",
        "open r2",
        "resolve r2",
        "resolve 01",
        "open r3",
        "open 02",
    ];
    assert_eq!(w.ops(), want);
    assert_eq!(w.sent()[4]["detail"]["nextReason"], "withheld");
    let ledger = std::fs::read_to_string(w.ledger_path()).unwrap();
    for text in PRIVATE.iter().chain(&["code.example"]) {
        for r in w.cell.requests() {
            let body = String::from_utf8(r.body.clone()).unwrap();
            assert!(!body.contains(text), "{text} in {body}");
        }
        assert!(!ledger.contains(text), "{text}");
    }
}

/// R-5 for this kind: a replay sends the same ids, with the ledger or without
/// it, waits for no new window, and closes what a record ended meanwhile.
#[test]
fn a_replay_republishes_and_closes_failed_deliveries() {
    let w = World::new();
    for run in ["r1", "r2", "r3"] {
        w.host.alpha.borrow_mut().fail(run);
        w.shows(run, "decide", None);
    }
    w.step();
    w.later(SETTLE_SECS);
    w.step();
    let first: Vec<String> = w.sent().iter().map(id).collect();
    w.asked();
    w.cycle_as(EPOCH, true);
    assert!(w.asked().is_empty(), "the ledger holds what it opened");
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.step();
    let again: Vec<String> = w.sent()[3..].iter().map(id).collect();
    assert_eq!(again, [first.clone(), first].concat());
    assert_eq!(w.sent()[6]["detail"]["next"], "decide");

    std::fs::remove_file(w.ledger_path()).unwrap();
    let ghost = {
        let source = json!({ "run": "gone", "head": HEAD });
        let key = json!(["ab".repeat(32), "delivery-failed", source]).to_string();
        let digest = hash("gone", 0);
        w.hub.lock().unwrap().open.insert(key, digest.clone());
        digest
    };
    w.host.alpha.borrow_mut().landed("r1", "closed");
    // The hub holds the second; its run now waits on nobody.
    w.shows("r2", "land", None);
    let step = w.step();
    assert_eq!(w.ops()[9..], ["resolve r1", "open r3"]);
    assert_eq!(words(&step), ["unexplained"]);
    assert_eq!(step.refusals[0].record.as_deref(), Some(&*ghost));
    assert_eq!((step.open, w.hub_open()), (3, 3));
    assert!(w.ledger().open.iter().all(|(key, item)| *key == item.key()));
    // Nothing is asked of what the hub already holds, outside a replay.
    w.asked();
    w.host.alpha.borrow_mut().intent("r9", "ada");
    w.step();
    assert!(w.asked().is_empty());
    // Of an unregistered repository, it is named with its own source.
    let source = json!({ "run": "gone", "head": HEAD });
    let key = json!(["ef".repeat(32), "delivery-failed", source]).to_string();
    w.hub.lock().unwrap().open.insert(key, hash("gone", 1));
    let origin = Origin::parse(&w.cell.origin).unwrap();
    Report::keep(&w.dir, &origin, 5, Ok(w.cycle_as(EPOCH, true))).unwrap();
    let status = Report::status(&w.dir, Some(&origin));
    assert_eq!(status["unregistered"][0]["source"], source);
    let kept = std::fs::read_to_string(w.ledger_path().with_file_name("report.json")).unwrap();
    assert!(kept.contains(r#""kind": "delivery-failed""#), "{kept}");
}

/// A `review show` that is refused holds no other run, keeps the time first
/// seen, and is asked again though no record follows.
#[test]
fn a_run_that_cannot_be_read_is_named_and_asked_again() {
    let w = World::new();
    let record = w.host.alpha.borrow_mut().fail("r1").0;
    w.host.alpha.borrow_mut().fail("r2");
    w.shows("r2", "decide", None);
    let step = w.step();
    assert_eq!(words(&step), ["verb-refused"]);
    assert_eq!(step.refusals[0].record.as_ref(), Some(&record));
    w.later(SETTLE_SECS);
    w.shows("r1", "decide", None);
    assert!(w.step().refusals.is_empty());
    assert_eq!(w.ops(), ["open r2"]);
    w.host.shown.borrow_mut().remove("r1");
    w.later(SETTLE_SECS);
    w.step();
    w.shows("r1", "decide", None);
    w.step();
    assert_eq!(w.ops(), ["open r2", "open r1"]);

    // Nothing else is waited for: the refusal alone has it asked again.
    let w = World::new();
    w.host.alpha.borrow_mut().fail("r1");
    w.step();
    w.step();
    assert_eq!(w.asked(), ["r1", "r1"]);
}

/// The reads end at half of the time left, so what is known is still sent,
/// and none starts, nor is an answer used, after a requested stop.
#[test]
fn the_reads_leave_time_to_send_and_end_at_a_stop() {
    let w = World::new();
    for n in 0..9 {
        let run = format!("r{n}");
        w.host.alpha.borrow_mut().fail(&run);
        w.shows(&run, "decide", None);
    }
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.now.1.set(1);
    w.step();
    assert_eq!(w.ops(), ["open 01"]);
    let first = w.asked();
    assert!(!first.is_empty() && first.len() < 9, "{first:?}");
    // The latest first: old ones left open cannot hold it back.
    assert_eq!(first[0], "r8");
    for _ in 0..12 {
        w.later(SETTLE_SECS);
        w.step();
    }
    assert_eq!((w.ops().len(), w.hub_open()), (10, 10));

    let w = World::new();
    for run in ["r1", "r2"] {
        w.host.alpha.borrow_mut().fail(run);
        w.shows(run, "decide", None);
    }
    w.step();
    w.later(SETTLE_SECS);
    let before = w.ledger();
    w.asked();
    w.host.stop.set(Some(w.stopper.clone()));
    assert_eq!(w.cycle().stopped, Some(Stopped::Asked));
    assert_eq!(w.asked(), ["r2"]);
    assert!(w.sent().is_empty());
    assert_eq!(w.ledger(), before);
}

/// An open the hub did not take keeps its place without a new window; one it
/// refused is not asked about or sent again.
#[test]
fn a_settled_need_not_taken_is_sent_again_and_one_refused_is_not() {
    let w = World::new();
    for run in ["r1", "r2"] {
        w.host.alpha.borrow_mut().fail(run);
        w.shows(run, "decide", None);
    }
    w.step();
    w.later(SETTLE_SECS);
    w.script(false, 429, json!({}));
    assert_eq!(w.step().unacknowledged, 2);
    w.later(30);
    w.script(false, 422, json!({ "member": "source.head" }));
    assert_eq!(words(&w.step()), ["refused-422"]);
    assert_eq!(w.ops(), ["open r1", "open r1", "open r2"]);
    w.asked();
    w.host.alpha.borrow_mut().intent("r9", "ada");
    assert_eq!(words(&w.step()), ["refused-422"]);
    assert_eq!((w.asked().len(), w.sent().len()), (0, 3));
}

/// A ledger the build before this kind wrote is read, and one with nothing
/// settling is written as that build reads it.
#[test]
fn a_ledger_from_before_this_kind_is_still_read() {
    let w = World::new();
    w.host.alpha.borrow_mut().ask("r1", 1, "Bash");
    w.step();
    let text = std::fs::read_to_string(w.ledger_path()).unwrap();
    assert!(!text.contains("settling"), "{text}");
    let replayed = w.ledger().replayed_at;
    w.later(5);
    w.host.alpha.borrow_mut().fail("r2");
    w.shows("r2", "decide", None);
    assert_eq!(w.step().replayed_at, replayed, "no replay is owed for it");
    assert_eq!((w.sent().len(), w.ledger().settling.len()), (1, 1));
}

/// Section 3.3's `loop-stopped` row: each stop it names raises an item at
/// once, keyed by the invocation, and no other ending does.
#[test]
fn a_loops_stop_opens_one_item_with_closed_words_only() {
    let w = World::new();
    let stopped = {
        let mut c = w.host.alpha.borrow_mut();
        let stopped = c.stop("i1", ("s1", "none"), ("refused", Some("run: exit 3")));
        c.stop("i2", ("s2", "r2"), ("operator-required", Some("closed")));
        c.stop("i3", ("s3", "r3"), ("waiting", Some("running")));
        c.stop("i4", ("s4", "r4"), ("delivery-failed", Some("fix")));
        c.stop("i5", ("s5", "r5"), ("halted", Some("dispatch")));
        c.stop("i6", ("s6", "r6"), ("failed", None));
        for (n, word) in ["done", "idle", "bound", "not-armed", "not-configured"]
            .iter()
            .enumerate()
        {
            let spec = format!("t{n}");
            c.stop(&spec, (&spec, "none"), (word, None));
        }
        // One whose operator or invocation cannot be sent.
        c.stop("i7", ("s7", "none"), ("failed", None));
        c.records.last_mut().unwrap()["entry"]["detail"]["operator"] = json!("two words");
        c.stop("two words", ("s8", "none"), ("failed", None));
        // An invocation stops once.
        c.stop("i1", ("s1", "none"), ("waiting", None));
        stopped
    };
    let step = w.step();
    assert_eq!(words(&step), ["unpublishable-field"]);
    assert_eq!((step.open, step.unacknowledged), (7, 0));
    let sent = w.sent();
    assert_eq!(sent.len(), 7);
    assert_eq!(
        sent[0],
        json!({
            "host": HOST, "op": "open", "kind": "loop-stopped", "repository": "ab".repeat(32),
            "spec": "s1", "source": { "invocation": "i1" },
            "subject": { "id": stopped.0, "digest": stopped.1 }, "assignee": "ada",
            "recordedAt": 1_797_926_400_000_u64,
            "detail": { "stop": "refused", "reason": "withheld" },
        })
    );
    let detail = json!({ "stop": "operator-required", "reason": "closed", "run": "r2" });
    assert_eq!(sent[1]["detail"], detail);
    assert_eq!(sent[5]["detail"], json!({ "stop": "failed", "run": "r6" }));
    assert_eq!(sent[6]["assignee"], "withheld");
    for r in w.cell.requests() {
        let body = String::from_utf8(r.body.clone()).unwrap();
        for text in PRIVATE {
            assert!(!body.contains(text), "{text} in {body}");
        }
    }
    // Nothing about them is asked of `review show`.
    assert!(w.asked().is_empty());
}

/// `body`'s source member and the time it gives, if any.
fn dated(body: &Value) -> (&str, Option<u64>) {
    let time = body.get("recordedAt").map(|t| t.as_u64().unwrap());
    (body["source"]["invocation"].as_str().unwrap(), time)
}

/// Platform spec 011 section 5, 2026-12-23: a stop carries its record's time;
/// one that does not read is left out, and a close carries none.
#[test]
fn a_stop_carries_its_records_time_where_that_reads() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        for (n, at) in [
            json!("2026-12-22T08:00:00.250Z"),
            json!("yesterday"),
            json!("1969-12-31T23:59:59Z"),
            Value::Null,
        ]
        .into_iter()
        .enumerate()
        {
            c.stop(
                &format!("i{n}"),
                (&format!("s{n}"), "none"),
                ("failed", None),
            );
            c.records.last_mut().unwrap()["at"] = at;
        }
        c.ask("r1", 1, "Bash");
    }
    assert!(w.step().refusals.is_empty());
    let sent = w.sent();
    let times: Vec<_> = sent[..4].iter().map(dated).collect();
    let first = Some(1_797_926_400_250);
    assert_eq!(
        times,
        [("i0", first), ("i1", None), ("i2", None), ("i3", None)]
    );
    // No other kind has one.
    assert!(sent[4].get("recordedAt").is_none());
    let mut c = w.host.alpha.borrow_mut();
    c.stop("later", ("s0", "none"), ("done", None));
    drop(c);
    w.step();
    assert_eq!(w.sent()[5]["op"], "withdraw");
    assert_eq!(dated(&w.sent()[5]), ("i0", None));
}

/// A cell from before the member refuses it by name, and takes the same item
/// without it, once. Any other refusal is kept as it always was.
#[test]
fn a_stop_is_opened_undated_where_the_cell_does_not_know_the_time() {
    let w = World::new();
    let stop = |n: usize| {
        let mut c = w.host.alpha.borrow_mut();
        c.stop(
            &format!("i{n}"),
            (&format!("s{n}"), "none"),
            ("failed", None),
        );
    };
    let at = Some(1_797_926_400_000);
    let unknown = json!({ "member": "recordedAt" });
    stop(1);
    w.script(false, 422, unknown.clone());
    let step = w.step();
    assert_eq!((step.open, step.unacknowledged), (1, 0));
    assert!(step.refusals.is_empty());
    let sent = w.sent();
    assert_eq!(
        [dated(&sent[0]), dated(&sent[1])],
        [("i1", at), ("i1", None)]
    );
    let mut undated = sent[0].clone();
    undated.as_object_mut().unwrap().remove("recordedAt");
    assert_eq!((undated, id(&sent[0])), (sent[1].clone(), id(&sent[1])));
    // It is held, so nothing more is sent for it.
    w.step();
    assert_eq!(w.sent().len(), 2);

    // Refused by that name again, with no such member in it: not sent again.
    stop(2);
    w.script(false, 422, unknown.clone());
    w.script(false, 422, unknown);
    assert_eq!(words(&w.step()), ["refused-422"]);
    assert_eq!(w.sent().len(), 4);

    // Another status naming it, or another member, is no such answer.
    for (n, status, member) in [(3, 413, "recordedAt"), (4, 422, "spec")] {
        stop(n);
        w.script(false, status, json!({ "member": member }));
        w.step();
        assert_eq!(w.sent().len(), n + 2, "{status} {member}");
    }

    // The undated entry's answer was lost: that entry is owed, as sent.
    stop(5);
    w.script(false, 422, json!({ "member": "recordedAt" }));
    w.script(true, 503, json!({}));
    w.step();
    assert!(w.ledger().pending.is_some_and(|p| p.recorded_at.is_none()));
    w.later(30);
    w.step();
    let sent = w.sent();
    assert_eq!(sent.len(), 9);
    assert_eq!((&sent[7], dated(&sent[8])), (&sent[8], ("i5", None)));
}

/// Whether the record `closer` appends after a stop withdraws its item. The
/// close is checked to cite that record.
fn closes(
    before: impl Fn(&mut Chain),
    (word, reason): (&str, &str),
    closer: impl Fn(&mut Chain) -> (String, String),
) -> bool {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        before(&mut c);
        c.stop("i1", ("s1", "r1"), (word, Some(reason)));
    }
    w.step();
    assert_eq!(w.ops(), ["open i1"]);
    let (id, digest) = closer(&mut w.host.alpha.borrow_mut());
    assert!(w.step().refusals.is_empty());
    let sent = w.sent();
    let Some(close) = sent.iter().find(|b| b["op"] != "open") else {
        assert_eq!(w.ledger().open.len(), sent.len());
        return false;
    };
    assert_eq!((&close["op"], close.get("as")), (&json!("withdraw"), None));
    assert_eq!(close["source"], json!({ "invocation": "i1" }));
    assert_eq!(close["record"], json!({ "id": id, "digest": digest }));
    true
}

fn step_of(c: &mut Chain, invocation: &str, spec: &str, run: &str) -> (String, String) {
    let detail = json!({ "phase": "intent", "invocation": invocation, "spec": spec, "run": run });
    c.push("evidence", run, "loop-step", detail)
}

/// A later invocation's step or `loop` record on the same run or spec ends a
/// stop, whatever its word.
#[test]
fn a_later_invocation_on_the_same_run_or_spec_withdraws_the_stop() {
    type Closer = fn(&mut Chain) -> (String, String);
    let cases: [(bool, Closer); 11] = [
        (true, |c| step_of(c, "i2", "s1", "none")),
        (true, |c| step_of(c, "i2", "s9", "r1")),
        (true, |c| c.stop("i2", ("s1", "none"), ("done", None))),
        (true, |c| {
            c.stop("i2", ("s9", "r1"), ("waiting", Some("running")))
        }),
        // Another run and spec, the base step's names, and no invocation.
        (false, |c| step_of(c, "i2", "s9", "r9")),
        (false, |c| step_of(c, "i2", "", "none")),
        (false, |c| c.stop("i2", ("s9", "none"), ("failed", None))),
        // The same invocation, and one already running when this one stopped.
        (false, |c| step_of(c, "i1", "s1", "r1")),
        (false, |c| step_of(c, "i0", "s1", "r1")),
        (false, |c| {
            let detail = json!({ "phase": "outcome", "invocation": "i2", "run": "r1" });
            c.push("evidence", "r1", "loop-step", detail)
        }),
        (false, |c| {
            c.push("evidence", "r1", "loop-step", json!({ "phase": "intent" }))
        }),
    ];
    for word in [("waiting", "running"), ("operator-required", "land-draft")] {
        for (n, (ends, closer)) in cases.iter().enumerate() {
            let before = |c: &mut Chain| {
                step_of(c, "i0", "s0", "r0");
            };
            assert_eq!(closes(before, word, closer), *ends, "{word:?} {n}");
        }
    }
}

/// A repeated `loop run` on a waiting run leaves one item open, not one more
/// each time.
#[test]
fn a_repeated_stop_replaces_the_item_before_it() {
    let w = World::new();
    let again = |n: usize| {
        let mut c = w.host.alpha.borrow_mut();
        c.stop(
            &format!("i{n}"),
            ("s1", "r1"),
            ("operator-required", Some("mode-operator")),
        );
    };
    again(1);
    w.step();
    again(2);
    // The next is recorded before a cycle saw this one.
    again(3);
    w.step();
    assert_eq!(w.ops(), ["open i1", "withdraw i1", "open i3"]);
    assert_eq!((w.hub_open(), w.ledger().open.len()), (1, 1));
}

fn attempt(c: &mut Chain, n: u64) -> (String, String) {
    c.push_at(n, "intent", "r1", "prepare-workspace", json!({}))
}

fn delivery(c: &mut Chain, n: u64, effect: &str, state: &str) -> (String, String) {
    let detail = json!({ "id": "delivery-x", "effect": effect, "state": state, "facts": {} });
    c.push_at(n, "evidence", "r1", "delivery", detail)
}

/// Rule 8: `operator-required` is settled by a new attempt, the stopped
/// attempt's first delivery or the pull request's end, and by no record that
/// `review show` may or may not have answered to.
#[test]
fn an_operators_stop_is_settled_by_rule_8_alone() {
    let ends = |delivered: bool, closer: &dyn Fn(&mut Chain) -> (String, String)| {
        let before = |c: &mut Chain| {
            attempt(c, 1);
            delivery(c, 1, "commit", "done");
            attempt(c, 2);
            // Of the attempt before: it is not this one's delivery.
            delivery(c, 1, "disarm", "done");
            if delivered {
                delivery(c, 2, "pull-request", "done");
                // Read again, an attempt's intent makes no new attempt.
                attempt(c, 2);
            }
        };
        closes(before, ("operator-required", "mode-operator"), closer)
    };
    for delivered in [false, true] {
        assert!(ends(delivered, &|c| attempt(c, 3)));
        assert!(ends(delivered, &|c| delivery(c, 2, "end", "merged")));
        assert!(ends(delivered, &|c| delivery(c, 1, "end", "closed")));
        assert!(!ends(delivered, &|c| attempt(c, 2)));
        assert!(!ends(delivered, &|c| delivery(c, 1, "push", "done")));
        // A hand decision, acceptance or resume; another run's records.
        assert!(!ends(delivered, &|c| c.decide("r1", None)));
        assert!(!ends(delivered, &|c| c.push(
            "evidence",
            "r1",
            "acceptance",
            json!({})
        )));
        let resume = json!({ "scopes": ["dispatch", "mode-operator"] });
        assert!(!ends(delivered, &|c| c.push(
            "halt",
            "halt",
            "resume",
            resume.clone()
        )));
        assert!(!ends(delivered, &|c| c.landed("r9", "merged")));
        assert!(!ends(delivered, &|c| c.push_at(
            3,
            "intent",
            "r9",
            "prepare-workspace",
            json!({})
        )));
    }
    // Any first record of a delivery, and no later one.
    assert!(ends(false, &|c| delivery(c, 2, "commit", "intent")));
    assert!(!ends(true, &|c| delivery(c, 2, "disarm", "done")));
}

/// Any other stop goes when `next` reaches `done` or `closed`, which `review
/// show` reads from the run's latest attempt; `halted` also when its scope is
/// resumed.
#[test]
fn other_stops_are_settled_by_the_runs_end_and_halted_by_its_resume() {
    let before = |c: &mut Chain| {
        attempt(c, 1);
        attempt(c, 2);
    };
    let resume = |scopes: Value| {
        move |c: &mut Chain| {
            c.push(
                "halt",
                "halt",
                "resume",
                json!({ "scopes": scopes.clone() }),
            )
        }
    };
    for word in ["waiting", "delivery-failed", "halted", "refused", "failed"] {
        let stop = (word, "run-admission");
        assert!(
            closes(before, stop, |c| delivery(c, 2, "end", "merged")),
            "{word}"
        );
        assert!(
            closes(before, stop, |c| delivery(c, 2, "end", "closed")),
            "{word}"
        );
        assert!(
            !closes(before, stop, |c| delivery(c, 1, "end", "merged")),
            "{word}"
        );
        assert!(
            !closes(before, stop, |c| delivery(c, 2, "pull-request", "done")),
            "{word}"
        );
        assert!(!closes(before, stop, |c| attempt(c, 3)), "{word}");
        let all = json!(["tool-effects", "run-admission"]);
        assert_eq!(
            closes(before, stop, resume(all)),
            word == "halted",
            "{word}"
        );
        let other = json!(["tool-effects", "dispatch"]);
        assert!(!closes(before, stop, resume(other)), "{word}");
        let halt = |c: &mut Chain| {
            c.push(
                "halt",
                "halt",
                "halt",
                json!({ "scopes": ["run-admission"] }),
            )
        };
        assert!(!closes(before, stop, halt), "{word}");
    }
}

/// R-5 and section 3.7 for this kind: its closes and opens share the order,
/// and with the ledger lost a stop settled meanwhile is still withdrawn.
#[test]
fn a_replay_republishes_and_withdraws_stops() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.stop("i1", ("s1", "r1"), ("waiting", Some("running")));
        c.ask("r2", 1, "Bash");
        c.stop("i2", ("s2", "r2"), ("failed", None));
    }
    w.step();
    assert_eq!(w.ops(), ["open i1", "open 01", "open i2"]);
    let first: Vec<String> = w.sent().iter().map(id).collect();
    w.cycle_as(EPOCH, true);
    let again: Vec<String> = w.sent()[3..].iter().map(id).collect();
    assert_eq!(again, first);
    std::fs::remove_file(w.ledger_path()).unwrap();
    {
        let mut c = w.host.alpha.borrow_mut();
        step_of(&mut c, "i3", "s1", "none");
        c.answer("r2", 1);
    }
    let step = w.step();
    assert_eq!(w.ops()[6..], ["withdraw i1", "resolve 01", "open i2"]);
    assert_eq!((step.refusals.len(), step.open, w.hub_open()), (0, 1, 1));
}
