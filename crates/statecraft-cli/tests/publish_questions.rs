//! Spec 129's items over real records: the publisher reads what `record
//! events --json` and `review show --json` of this binary answer for what the
//! product's own entry points recorded.
#![cfg(unix)]

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;
#[path = "../../statecraft-run/tests/support/record_events_fixture.rs"]
mod fixture;
#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::{Fixture, RUN};
use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::publish::{self, Cursor, End, Publisher};
use statecraft_host::state::{Reader, Reason};
use statecraft_host::stop::Stopper;
use statecraft_hosted::http::Http;
use statecraft_hosted::items::{Cite, Cited};
use statecraft_hosted::{Clock, Origin};
use statecraft_loop::record::{Ending, LoopRecord, StepIntent};
use statecraft_run::halt::{self, Scope};
use statecraft_run::loop_record::{append_loop, append_step_intent};
use statecraft_run::question::{self, HeldCall};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::review;
use std::collections::BTreeMap;
use std::path::Path;

/// This binary over a fixture, whose repository is registered at the origin
/// given.
struct Binary<'a>(&'a Fixture, &'a str);

impl Reader for Binary<'_> {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        panic!("publishing does not read the last input")
    }
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.0.cli(&args);
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        match envelope["exitCode"].as_i64() {
            Some(0 | 1) => Ok(envelope["report"].clone()),
            _ => Err("verb-refused"),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        let declaration = json!({ "schemaVersion": 1, "cell": self.1,
            "repository": "ab".repeat(32), "clientId": "statecraft-cli",
            "scopes": ["hub:host"] });
        Ok(Some(serde_json::to_vec(&declaration).unwrap()))
    }
}

fn append(chain: &mut Chain, kind: Kind, subject: &str, detail: Value) {
    let position = chain.records().len();
    let entry = Entry {
        kind,
        run_id: "080-asks".into(),
        attempt: 1,
        subject: subject.into(),
        idempotency_key: None,
        effect_id: Identity::Absent,
        detail,
    };
    chain
        .append(
            &format!("080-asks/{position}"),
            &fixture::at(position),
            &entry,
        )
        .unwrap();
}

#[test]
fn the_publisher_reads_the_products_own_question_records() {
    let f = Fixture::new(None);
    let mut chain = f.chain();
    fixture::populate(&mut chain);
    append(
        &mut chain,
        Kind::Intent,
        "prepare-workspace",
        json!({ "baseCommit": "base", "workOrder": { "operator": "ada" },
            "contract": { "state": "resolved", "request": { "specs": ["080-asks"] } } }),
    );
    let call = HeldCall {
        call: "c".into(),
        call_digest: "a".repeat(64),
        tool_name: "Write".into(),
        tool_use_id: "toolu_9".into(),
        input_digest: "c".repeat(64),
        input: r#"{"file_path":"/etc/private"}"#.into(),
        input_truncated: false,
    };
    let now = fixture::at(9);
    question::raise(
        &mut chain,
        "080-asks",
        1,
        &call,
        fixture::RAISED,
        1800,
        &now,
    )
    .unwrap();

    let read = |cursor: Option<&Cursor>| {
        publish::read(&Binary(&f, ""), &"ab".repeat(32), &f.root(), cursor).unwrap()
    };
    let cite = |chain: &Chain, n: usize| Cite {
        id: chain.records()[n].id.clone(),
        digest: chain.records()[n].record_hash.clone(),
    };
    let fold = read(None);
    let ended: Vec<_> = fold.questions.iter().map(|q| q.ended.clone()).collect();
    assert_eq!(
        ended,
        [
            Some((3, cite(&chain, 3), End::Answered)),
            Some((5, cite(&chain, 5), End::Expired)),
            None,
        ]
    );
    let now = fixture::RAISED as u64;
    let send = publish::compare(&fold, &BTreeMap::new(), false, now).send;
    assert_eq!(send.len(), 1);
    let sent = serde_json::to_value(&send[0]).unwrap();
    assert_eq!(
        sent,
        json!({
            "op": "open", "kind": "question", "repository": "ab".repeat(32), "spec": "080-asks",
            "source": { "run": "080-asks", "attempt": "1", "question": "question-000003" },
            "subject": { "id": chain.records()[9].id, "digest": chain.records()[9].record_hash },
            "assignee": "ada", "expires": (fixture::RAISED + 1800) * 1000,
            "detail": { "tool": "Write", "inputDigest": format!("sha256:{}", "c".repeat(64)) },
        })
    );

    // The attempt ends with the question open: its outcome withdraws it.
    let cursor = fold.head.unwrap();
    let outcome = json!({ "outcome": "interrupted" });
    append(&mut chain, Kind::Outcome, "attempt", outcome);
    let fold = read(Some(&cursor));
    assert!(fold.continues);
    let open = BTreeMap::from([(send[0].key(), send[0].clone())]);
    let close = publish::compare(&fold, &open, false, now).send;
    assert_eq!(close.len(), 1);
    assert_eq!(
        serde_json::to_value(&close[0]).unwrap()["op"],
        json!("withdraw")
    );
    assert_eq!(close[0].record, Some(cite(&chain, 10).into()));
    // A cursor whose hash another record holds is told apart.
    let foreign = Cursor {
        position: 0,
        record_hash: cursor.record_hash,
    };
    assert!(!read(Some(&foreign)).continues);
}

/// A clock the test moves.
struct Now(std::cell::Cell<u64>);

impl Clock for Now {
    fn now(&self) -> u64 {
        self.0.get()
    }
    fn sleep(&self, _: u64) {}
}

#[test]
fn the_publisher_opens_and_closes_the_products_own_failed_delivery() {
    let f = Fixture::accepted(None);
    let mut chain = f.chain();
    let head = "0123456789abcdef0123456789abcdef01234567";
    let step = StepIntent {
        invocation: "loop-1".into(),
        iteration: 1,
        spec: RUN.into(),
        run: RUN.into(),
        step: "deliver".into(),
        selected_by: "review-show".into(),
        run_version: 1,
        argv: Vec::new(),
        operator: Some("ada".into()),
    };
    append_step_intent(&mut chain, &fixture::at(0), &step).unwrap();
    let deliver = |effect, state: &str| {
        let detail = review::Delivery {
            effect,
            state: state.into(),
            candidate: "c".into(),
            facts: BTreeMap::from([("head".to_string(), json!(head))]),
        };
        let (subject, at) = (review::DELIVERY_SUBJECT, fixture::at(1));
        review::append(&mut f.chain(), RUN, 1, subject, "delivery", &detail, &at).unwrap()
    };
    let delivered = deliver(review::Effect::PullRequest, "done");
    let result = review::DeliveryResult {
        delivery: delivered.id,
        head: head.into(),
        pull_request: 7,
        review: "passed".into(),
        check_run: None,
        findings: Vec::new(),
        truncated: false,
        failed_checks: Vec::new(),
        exception_waiting: false,
        result: "failed".into(),
    };
    let (subject, prefix) = (review::DELIVERY_RESULT_SUBJECT, "delivery-result");
    let at = fixture::at(2);
    review::append(&mut f.chain(), RUN, 1, subject, prefix, &result, &at).unwrap();

    let hub = cell::Cell::start(Box::new(|_, r, _| {
        let body = match r.method.as_str() {
            "GET" => json!({ "items": [], "next": null }),
            _ => json!({ "outcome": "opened" }),
        };
        cell::json(200, body)
    }));
    let origin = Origin::parse(&hub.origin).unwrap();
    let credential = serde_json::from_value(json!({
        "origin": origin.as_str(), "accessToken": "a", "expiresIn": 3600, "issuedAt": 1,
        "scope": "hub:host",
    }))
    .unwrap();
    let host = tempfile::tempdir().unwrap();
    let dir = HostDir::new(host.path().join("host"));
    dir.ensure().unwrap();
    let clock = Now(std::cell::Cell::new(1_000));
    let cycle = || {
        let publisher = Publisher {
            dir: &dir,
            http: &Http::new(),
            origin: &origin,
            credential: &credential,
            host_id: "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab",
            reader: &Binary(&f, origin.as_str()),
            clock: &clock,
            period: 15,
            stopper: &Stopper::default(),
        };
        let done = publisher.cycle(&"0".repeat(32), false).unwrap();
        clock.0.set(clock.0.get() + 15);
        // The fixture has no remote, so its corpus is at no default branch.
        let words: Vec<_> = done.steps[0].refusals.iter().map(|r| &*r.word).collect();
        assert_eq!((done.stopped, words), (None, vec!["checkout-not-at-head"]));
        done.steps[0].open
    };
    assert_eq!((cycle(), cycle()), (0, 1));
    let end = deliver(review::Effect::End, "merged");
    assert_eq!(cycle(), 0);

    let chain = f.chain();
    let cite = |n: usize| {
        let record = &chain.records()[n];
        json!({ "id": record.id, "digest": record.record_hash })
    };
    let last = chain.records().len() - 1;
    let sent: Vec<Value> = hub
        .requests()
        .iter()
        .filter(|r| r.method == "POST")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["source"], json!({ "run": RUN, "head": head }));
    assert_eq!(sent[0]["subject"], cite(last - 1));
    assert_eq!(sent[0]["assignee"], "ada");
    let detail = json!({ "result": "failed", "next": "operator", "nextReason": "delivery-failed" });
    assert_eq!(sent[0]["detail"], detail);
    assert_eq!(
        (&sent[1]["op"], &sent[1]["record"]),
        (&json!("resolve"), &cite(last))
    );
    assert_eq!(end.detail.state, "merged");
}

#[test]
fn the_publisher_opens_and_settles_the_products_own_loop_stops() {
    let f = Fixture::accepted(None);
    let stop = |invocation: &str, spec: &str, run: &str, word: &str, reason: &str| {
        let record = LoopRecord {
            invocation: invocation.into(),
            operator: "ada".into(),
            iteration: 1,
            spec: spec.into(),
            picked_from: "committed-tree".into(),
            run: run.into(),
            origin: "started".into(),
            loop_digest: "d".into(),
            loop_layer: "project-requirement".into(),
            work_order_digest: None,
            steps: Vec::new(),
            ended: Ending {
                word: word.into(),
                reason: Some(reason.into()),
                detail: Some("halted by ada: a typed reason".into()),
            },
            pull_request: None,
            merge_commit: None,
            human_acts: Vec::new(),
        };
        append_loop(&mut f.chain(), &fixture::at(1), &record).unwrap();
    };
    let at = fixture::at(1);
    let scopes = [Scope::RunAdmission];
    let request = halt::Request {
        scopes: &scopes,
        operator: "ada",
        reason: "a typed reason",
        at: &at,
    };
    halt::halt(&mut f.chain(), &request).unwrap();
    stop("loop-1", "900-other", "none", "halted", "run-admission");
    stop("loop-2", RUN, RUN, "operator-required", "mode-operator");
    let fold = || publish::read(&Binary(&f, ""), &"ab".repeat(32), &f.root(), None).unwrap();
    let opened = publish::compare(&fold(), &BTreeMap::new(), false, 1).send;
    let sources: Vec<&str> = opened.iter().map(|p| &*p.source["invocation"]).collect();
    assert_eq!(sources, ["loop-1", "loop-2"]);
    assert_eq!(opened[0].detail["reason"], "run-admission");
    assert_eq!(opened[1].detail["run"], RUN);
    assert!(!format!("{opened:?}").contains("typed"));

    halt::resume(&mut f.chain(), &request).unwrap();
    let detail = review::Delivery {
        effect: review::Effect::Commit,
        state: "intent".into(),
        candidate: "c".into(),
        facts: BTreeMap::new(),
    };
    let subject = review::DELIVERY_SUBJECT;
    review::append(&mut f.chain(), RUN, 1, subject, "delivery", &detail, &at).unwrap();
    let open = opened.into_iter().map(|p| (p.key(), p)).collect();
    let closed = publish::compare(&fold(), &open, false, 1).send;
    let chain = f.chain();
    let last = chain.records().len() - 1;
    let cited: Vec<_> = closed
        .iter()
        .map(|p| match p.record.clone() {
            Some(Cited::Record(record)) => record.id,
            other => panic!("{other:?}"),
        })
        .collect();
    let ids = [last - 1, last].map(|n| chain.records()[n].id.clone());
    assert_eq!(cited, ids);
    assert!(closed.iter().all(|p| p.check().is_ok()), "{closed:?}");
}

/// Over the product's own acceptance, decision and `review show`: an
/// operator's candidate opens once settled and is resolved by `review land`.
#[test]
fn the_publisher_opens_and_resolves_the_products_own_candidate() {
    let f = Fixture::accepted(None);
    let accepted = f.chain().records().len() - 1;
    let hub = cell::Cell::start(Box::new(|_, r, _| {
        let body = match r.method.as_str() {
            "GET" => json!({ "items": [], "next": null }),
            _ => json!({ "outcome": "opened" }),
        };
        cell::json(200, body)
    }));
    let origin = Origin::parse(&hub.origin).unwrap();
    let credential = serde_json::from_value(json!({
        "origin": origin.as_str(), "accessToken": "a", "expiresIn": 3600, "issuedAt": 1,
        "scope": "hub:host",
    }))
    .unwrap();
    let host = tempfile::tempdir().unwrap();
    let dir = HostDir::new(host.path().join("host"));
    dir.ensure().unwrap();
    let clock = Now(std::cell::Cell::new(1_000));
    let cycle = || {
        let publisher = Publisher {
            dir: &dir,
            http: &Http::new(),
            origin: &origin,
            credential: &credential,
            host_id: "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab",
            reader: &Binary(&f, origin.as_str()),
            clock: &clock,
            period: 15,
            stopper: &Stopper::default(),
        };
        let done = publisher.cycle(&"0".repeat(32), false).unwrap();
        clock.0.set(clock.0.get() + 15);
        // The fixture has no remote, so its corpus is at no default branch.
        let words: Vec<_> = done.steps[0].refusals.iter().map(|r| &*r.word).collect();
        assert_eq!((done.stopped, words), (None, vec!["checkout-not-at-head"]));
        done.steps[0].open
    };
    // A judge slot is owed: nobody is waited on yet.
    assert_eq!((cycle(), cycle()), (0, 0));
    f.verdict("spec-conformance", review_fixture::no_findings());
    assert_eq!((cycle(), cycle()), (0, 1));
    let by = ["ada", "a typed reason"];
    // A hold that carries nothing leaves `next` at the operator.
    f.verb(&["review", "hold"], &by);
    assert_eq!(f.show().1["nextReason"], "hold-not-reworkable");
    assert_eq!(cycle(), 1);
    let (code, landed) = f.verb(&["review", "land"], &by);
    assert_eq!(code, 0, "{landed}");
    assert_eq!(cycle(), 0);

    let chain = f.chain();
    let cite = |n: usize| {
        let record = &chain.records()[n];
        json!({ "id": record.id, "digest": record.record_hash })
    };
    let sent: Vec<Value> = hub
        .requests()
        .iter()
        .filter(|r| r.method == "POST")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(sent.len(), 2, "{sent:?}");
    let identity = &f.show().1["candidate"]["identity"];
    assert!(identity.is_string());
    let source = json!({ "run": RUN, "candidate": identity });
    assert_eq!(
        (&sent[0]["kind"], &sent[0]["source"]),
        (&json!("candidate"), &source)
    );
    assert_eq!(sent[0]["subject"], cite(accepted));
    let detail = json!({ "attempt": "1", "next": "operator", "nextReason": "mode-operator" });
    assert_eq!(sent[0]["detail"], detail);
    let end = (&sent[1]["op"], &sent[1]["record"]);
    assert_eq!(end, (&json!("resolve"), &cite(chain.records().len() - 1)));
    assert!(!format!("{sent:?}").contains("typed"));
}
