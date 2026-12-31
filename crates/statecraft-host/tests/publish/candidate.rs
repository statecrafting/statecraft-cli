//! Section 3.3's `candidate` row and rule 1, over the harness of `publish.rs`.

use super::*;

/// A candidate's identity: the commit of the attempt's branch.
const C1: &str = "c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1";
const C2: &str = "c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2";

/// Every answer of `review show` the row names.
const PLACED: [(&str, Option<&str>); 6] = [
    ("decide", None),
    ("operator", Some("mode-operator")),
    ("operator", Some("hold-not-reworkable")),
    ("operator", Some("rework-bound")),
    ("operator", Some("authority-change")),
    ("operator", Some("not-accepted")),
];

impl Chain {
    fn attempt(&mut self, run: &str, n: u64) -> (String, String) {
        let detail = json!({
            "prompt": "the prompt", "workOrder": { "operator": "ada" },
            "contract": { "state": "resolved", "request": { "specs": [run] } },
        });
        self.push_at(n, "intent", run, "prepare-workspace", detail)
    }

    /// The acceptance of attempt `n`, naming `candidate`.
    fn accept(&mut self, run: &str, n: u64, candidate: Option<&str>) -> (String, String) {
        let detail = json!({
            "id": format!("acceptance-{:06}", self.records.len()), "word": "accepted",
            "reason": "because it is safe", "candidate": candidate, "tree": "t", "base": "b",
            "authorityPaths": ["src/secret.rs"],
        });
        self.push_at(n, "evidence", run, "acceptance", detail)
    }

    /// Attempt 1 of `run`, accepted at [`C1`].
    fn accepted(&mut self, run: &str) -> (String, String) {
        self.attempt(run, 1);
        self.accept(run, 1, Some(C1))
    }

    /// A decision on the acceptance in force, and what it answers.
    fn judged(&mut self, run: &str, value: &str, result: Option<Value>) -> (String, String) {
        let accepted = self.last(run, "acceptance").unwrap();
        let detail = json!({
            "id": format!("decision-{:06}", self.records.len()), "value": value,
            "by": { "kind": "operator", "name": "eve" }, "reason": "tell the session no",
            "candidate": accepted["detail"]["candidate"], "acceptance": "sha256:payload",
            "findings": [{ "disposition": "carried", "finding": { "summary": "it leaks the key" } }],
            "delivery": result.map(|r| json!({ "result": r })),
        });
        let n = accepted["attempt"].as_u64().unwrap();
        self.push_at(n, "evidence", run, "review-decision", detail)
    }

    fn last(&self, run: &str, subject: &str) -> Option<Value> {
        let entries = self.records.iter().map(|r| &r["entry"]);
        let mut of = entries.filter(|e| e["run_id"] == run && e["subject"] == subject);
        of.next_back().cloned()
    }
}

impl World {
    /// `review show` of `run`, naming the acceptance and the decision the
    /// records now hold in force.
    fn answers(&self, run: &str, next: &str, reason: Option<&str>) {
        self.shows(run, next, reason);
        let c = self.host.alpha.borrow();
        let accepted = c.last(run, "acceptance").unwrap()["detail"]["id"].clone();
        let since = c.records.iter().map(|r| &r["entry"]);
        let since = since.skip_while(|e| e["detail"]["id"] != accepted);
        let decided = since
            .filter(|e| e["run_id"] == run && e["subject"] == "review-decision")
            .last();
        let mut shown = self.host.shown.borrow_mut();
        let shown = shown.get_mut(run).unwrap();
        shown["acceptance"] = json!({ "id": accepted });
        shown["decision"] = match decided {
            Some(e) => json!({ "id": e["detail"]["id"] }),
            None => Value::Null,
        };
    }

    /// Two cycles a settle window apart.
    fn settle(&self) -> Step {
        self.step();
        self.later(SETTLE_SECS);
        self.step()
    }

    /// `run`, accepted, open at the hub under `next` and `reason`.
    fn opened(&self, run: &str, (next, reason): (&str, Option<&str>)) -> (String, String) {
        let accepted = self.host.alpha.borrow_mut().accepted(run);
        self.answers(run, next, reason);
        self.settle();
        assert_eq!(self.ops().last().unwrap(), &format!("open {run}"));
        accepted
    }

    /// The last entry sent: its operation, how it closes, and that it cites
    /// `record`.
    fn closed_by(&self, op: &str, record: &(String, String)) {
        let sent = self.sent();
        let last = sent.last().unwrap();
        let closes = (op == "resolve").then_some("resolved-elsewhere");
        assert_eq!((&last["op"], last["as"].as_str()), (&json!(op), closes));
        assert_eq!(
            last["record"],
            json!({ "id": record.0, "digest": record.1 })
        );
        assert!(last.get("detail").is_none() && last.get("assignee").is_none());
    }
}

#[test]
fn each_next_the_row_names_opens_one_item_after_the_window() {
    let w = World::new();
    let runs: Vec<String> = (0..PLACED.len()).map(|n| format!("r{n}")).collect();
    let mut accepted = Vec::new();
    for (run, (next, reason)) in runs.iter().zip(PLACED) {
        accepted.push(w.host.alpha.borrow_mut().accepted(run));
        w.answers(run, next, reason);
    }
    w.step();
    w.later(SETTLE_SECS - 1);
    assert_eq!((w.step().open, w.sent().len()), (0, 0));
    w.later(1);
    let step = w.step();
    assert_eq!((step.open, step.refusals.len()), (6, 0));
    let sent = w.sent();
    assert_eq!(
        sent[1],
        json!({
            "host": HOST, "op": "open", "kind": "candidate", "repository": "ab".repeat(32),
            "spec": "r1", "source": { "run": "r1", "candidate": C1 },
            "subject": { "id": accepted[1].0, "digest": accepted[1].1 }, "assignee": "ada",
            "detail": { "attempt": "1", "next": "operator", "nextReason": "mode-operator" },
        })
    );
    for (body, (next, reason)) in sent.iter().zip(PLACED) {
        assert_eq!(body["detail"]["next"], next);
        assert_eq!(body["detail"]["nextReason"].as_str(), reason);
        for text in PRIVATE {
            assert!(!body.to_string().contains(text), "{text} in {body}");
        }
    }
    // Open, it is asked about no more, and an idle cycle only probes.
    w.asked();
    let reads = w.host.reads.get();
    w.step();
    w.host.alpha.borrow_mut().intent("r9", "ada");
    w.step();
    assert!(w.asked().is_empty());
    assert!(w.host.reads.get() > reads + 1);
    assert_eq!(w.sent().len(), 6);
}

/// Rule 4 and the row: any other answer raises nothing and is no refusal.
#[test]
fn no_other_next_or_reason_opens_an_item() {
    let w = World::new();
    let others = [
        ("accept", None),
        ("judge", None),
        ("rework", None),
        ("deliver", None),
        ("land", None),
        ("record", None),
        ("done", None),
        ("closed", None),
        ("operator", None),
        ("operator", Some("attempt-not-completed")),
        ("operator", Some("attempt-unresolved")),
        ("operator", Some("delivery-failed")),
        ("operator", Some("delivery-unreviewed")),
        ("operator", Some("a reason in words")),
    ];
    for (n, (next, reason)) in others.iter().enumerate() {
        let run = format!("r{n}");
        w.host.alpha.borrow_mut().accepted(&run);
        w.answers(&run, next, *reason);
    }
    w.step();
    assert_eq!(w.asked().len(), others.len());
    w.later(SETTLE_SECS);
    let step = w.step();
    assert_eq!((step.refusals.len(), step.unacknowledged), (0, 0));
    assert!(w.sent().is_empty() && w.ledger().settling.is_empty());
}

/// Rule 1: `decide`, passed through by a policy, raises nothing; a restart
/// keeps the time first seen.
#[test]
fn a_moment_a_policy_passes_through_raises_nothing() {
    let w = World::new();
    for run in ["r1", "r2"] {
        w.host.alpha.borrow_mut().accepted(run);
        w.answers(run, "decide", None);
    }
    w.step();
    assert_eq!(w.ledger().settling.len(), 2);
    w.host.alpha.borrow_mut().judged("r1", "land", None);
    w.host.alpha.borrow_mut().judged("r2", "hold", None);
    w.answers("r2", "rework", None);
    assert_eq!(w.settle().open, 0);
    assert!(w.sent().is_empty() && w.ledger().settling.is_empty());

    let w = World::new();
    w.host.alpha.borrow_mut().accepted("r1");
    w.answers("r1", "decide", None);
    w.step();
    w.later(5);
    w.cycle_as(EPOCH, true);
    assert!(w.sent().is_empty());
    w.later(5);
    w.step();
    assert_eq!(w.ops(), ["open r1"], "a restart keeps the time first seen");
}

/// The decision in force resolves it once `next` has left the row, and not
/// before.
#[test]
fn the_decision_in_force_resolves_it_once_next_leaves_the_row() {
    let w = World::new();
    w.opened("r1", ("operator", Some("mode-operator")));
    let land = w.host.alpha.borrow_mut().judged("r1", "land", None);
    w.answers("r1", "deliver", None);
    assert_eq!(w.step().open, 0);
    w.closed_by("resolve", &land);

    // A hold a rework takes up.
    w.opened("r2", ("operator", Some("mode-operator")));
    let hold = w.host.alpha.borrow_mut().judged("r2", "hold", None);
    w.answers("r2", "rework", None);
    assert_eq!(w.step().open, 0);
    w.closed_by("resolve", &hold);

    // One at the bound still waits on a person, until an operator lands it.
    w.opened("r3", ("operator", Some("mode-operator")));
    w.host.alpha.borrow_mut().judged("r3", "hold", None);
    w.answers("r3", "operator", Some("rework-bound"));
    let sent = w.sent().len();
    assert_eq!((w.step().open, w.sent().len()), (1, sent));
    // The answer is kept, so the next record has it asked no more.
    w.asked();
    w.host.alpha.borrow_mut().intent("r9", "ada");
    w.step();
    assert!(!w.asked().contains(&"r3".to_string()));
    let land = w.host.alpha.borrow_mut().judged("r3", "land", None);
    assert_eq!(w.step().open, 0);
    w.closed_by("resolve", &land);
    // An operator replaces it before delivery: the need is placed again.
    w.host.alpha.borrow_mut().judged("r3", "hold", None);
    w.answers("r3", "operator", Some("rework-bound"));
    assert_eq!(w.settle().open, 1);
    assert_eq!(w.ops().last().unwrap(), "open r3");

    // A hold that carries nothing, replaced by one a rework takes up.
    w.opened("r4", ("operator", Some("mode-operator")));
    w.host.alpha.borrow_mut().judged("r4", "hold", None);
    let bare = |c: &mut Chain| {
        let last = c.records.last_mut().unwrap();
        last["entry"]["detail"]["findings"] = json!([]);
    };
    bare(&mut w.host.alpha.borrow_mut());
    w.answers("r4", "operator", Some("hold-not-reworkable"));
    assert_eq!(w.step().open, 2);
    let hold = w.host.alpha.borrow_mut().judged("r4", "hold", None);
    w.answers("r4", "rework", None);
    assert_eq!(w.step().open, 1);
    w.closed_by("resolve", &hold);

    // `next` leaves the row and nothing is decided: the item stays.
    let w = World::new();
    w.opened("r1", ("decide", None));
    w.answers("r1", "accept", None);
    w.host.alpha.borrow_mut().intent("r9", "ada");
    assert_eq!((w.settle().open, w.sent().len()), (1, 1));
}

/// A new attempt's intent, or an acceptance of another candidate, withdraws
/// it; an acceptance of the same one moves its subject.
#[test]
fn a_candidate_no_longer_the_latest_withdraws_it() {
    let w = World::new();
    w.opened("r1", ("decide", None));
    let intent = w.host.alpha.borrow_mut().attempt("r1", 2);
    assert_eq!(w.step().open, 0);
    w.closed_by("withdraw", &intent);

    w.opened("r2", ("operator", Some("not-accepted")));
    let other = w.host.alpha.borrow_mut().accept("r2", 1, Some(C2));
    w.answers("r2", "decide", None);
    assert_eq!(w.step().open, 0);
    w.closed_by("withdraw", &other);
    w.later(SETTLE_SECS);
    assert_eq!(w.step().open, 1);
    assert_eq!(w.sent().last().unwrap()["source"]["candidate"], C2);

    // The same candidate accepted again: one item, whose subject moves only
    // once the new acceptance's own need has settled.
    let w = World::new();
    w.opened("r1", ("operator", Some("not-accepted")));
    let again = w.host.alpha.borrow_mut().accept("r1", 1, Some(C1));
    w.answers("r1", "decide", None);
    assert_eq!((w.step().open, w.sent().len()), (1, 1));
    w.later(SETTLE_SECS);
    assert_eq!((w.step().open, w.hub_open()), (1, 1));
    let sent = w.sent();
    assert_eq!((sent.len(), &sent[1]["op"]), (2, &json!("open")));
    assert_eq!(sent[1]["subject"]["digest"], again.1);
    // Accepted a third time and landed before that opens: the item the hub
    // holds is resolved by the decision, under the subject it was opened on.
    w.host.alpha.borrow_mut().accept("r1", 1, Some(C1));
    let land = w.host.alpha.borrow_mut().judged("r1", "land", None);
    assert_eq!((w.step().open, w.hub_open()), (0, 0));
    w.closed_by("resolve", &land);
    assert_eq!(w.sent().last().unwrap()["subject"]["digest"], again.1);
}

/// One need, one item: a failed delivery waiting on its decision is the
/// `delivery-failed` item's; what the decision leaves is the candidate's.
#[test]
fn a_failed_delivery_and_its_candidate_are_never_both_open() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.accepted("r1");
        c.judged("r1", "land", None);
        c.fail("r1");
    }
    w.answers("r1", "decide", None);
    assert_eq!(w.settle().open, 1);
    assert_eq!(w.sent()[0]["kind"], "delivery-failed");
    let hold = {
        let mut c = w.host.alpha.borrow_mut();
        let result = c.last("r1", "delivery-result").unwrap()["detail"]["id"].clone();
        c.judged("r1", "hold", Some(result))
    };
    w.answers("r1", "operator", Some("rework-bound"));
    w.step();
    w.closed_by("resolve", &hold);
    w.later(SETTLE_SECS);
    assert_eq!(w.step().open, 1);
    assert_eq!(w.sent()[2]["kind"], "candidate");
    // The pull request's end takes `next` to `closed`, and the decision in
    // force is still the hold.
    w.host.alpha.borrow_mut().landed("r1", "closed");
    w.asked();
    assert_eq!((w.step().open, w.hub_open()), (0, 0));
    w.closed_by("resolve", &hold);
    assert!(w.asked().is_empty(), "the records alone say so");

    // Another failed result after the hold is the delivery's again.
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.accepted("r1");
        c.judged("r1", "land", None);
        c.fail("r1");
        let result = c.last("r1", "delivery-result").unwrap()["detail"]["id"].clone();
        c.judged("r1", "hold", Some(result));
        c.result("r1", "failed");
    }
    w.answers("r1", "decide", None);
    w.settle();
    let kinds: Vec<Value> = w.sent().iter().map(|b| b["kind"].clone()).collect();
    assert_eq!(kinds, ["delivery-failed"]);

    // Accepted again after delivery: nothing is decided, and `decide` is
    // still the delivery's.
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.accepted("r1");
        c.judged("r1", "land", None);
        c.fail("r1");
        c.accept("r1", 1, Some(C1));
    }
    w.answers("r1", "decide", None);
    w.settle();
    let kinds: Vec<Value> = w.sent().iter().map(|b| b["kind"].clone()).collect();
    assert_eq!(kinds, ["delivery-failed"]);
}

/// Section 3.6, and an acceptance that names no candidate has no key.
#[test]
fn the_assignee_is_the_loops_operator_and_no_candidate_is_refused() {
    let w = World::new();
    let nameless = {
        let mut c = w.host.alpha.borrow_mut();
        c.accepted("r1");
        c.step("r1", "loop-1", Some("bob"));
        c.accepted("r2");
        c.step("r2", "loop-2", Some("two words"));
        c.attempt("r3", 1);
        c.accept("r3", 1, None)
    };
    for run in ["r1", "r2", "r3"] {
        w.answers(run, "operator", Some("not-accepted"));
    }
    let step = w.settle();
    assert_eq!(words(&step), ["unpublishable-field"]);
    assert_eq!(step.refusals[0].record.as_ref(), Some(&nameless.0));
    let sent = w.sent();
    let assigned: Vec<_> = sent.iter().map(|b| b["assignee"].as_str()).collect();
    assert_eq!(assigned, [Some("bob"), Some("withheld")]);
}

/// An answer about another acceptance or decision than the records read here
/// say nothing of this one: the records have moved, and are read again.
#[test]
fn an_answer_about_later_records_opens_and_closes_nothing() {
    let w = World::new();
    w.host.alpha.borrow_mut().accepted("r1");
    w.shows("r1", "decide", None);
    w.host.shown.borrow_mut().get_mut("r1").unwrap()["acceptance"] =
        json!({ "id": "acceptance-000099" });
    w.settle();
    assert!(w.sent().is_empty());
    w.opened("r2", ("operator", Some("mode-operator")));
    w.answers("r2", "rework", None);
    w.host.alpha.borrow_mut().judged("r2", "hold", None);
    assert_eq!(w.step().open, 1, "the answer names no decision");
    w.answers("r2", "rework", None);
    w.host.alpha.borrow_mut().intent("r9", "ada");
    assert_eq!(w.step().open, 0);
}

/// R-4 and R-5 for this kind: the same ids from any replay, with the ledger
/// or without it, and what ended meanwhile is closed by its record.
#[test]
fn a_replay_republishes_and_closes_candidates() {
    let w = World::new();
    for run in ["r1", "r2", "r3"] {
        w.host.alpha.borrow_mut().accepted(run);
        w.answers(run, "operator", Some("mode-operator"));
    }
    w.settle();
    let first: Vec<String> = w.sent().iter().map(id).collect();
    assert_eq!(first.len(), 3);
    w.cycle_as(EPOCH, true);
    w.cycle_as(&"f".repeat(32), false);
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.step();
    let again: Vec<String> = w.sent()[3..].iter().map(id).collect();
    assert_eq!(again, [first.clone(), first.clone(), first].concat());

    std::fs::remove_file(w.ledger_path()).unwrap();
    w.host.alpha.borrow_mut().judged("r1", "land", None);
    w.host.alpha.borrow_mut().attempt("r2", 2);
    let sent = w.sent().len();
    let step = w.step();
    assert_eq!(w.ops()[sent..], ["resolve r1", "withdraw r2", "open r3"]);
    assert_eq!((step.refusals.len(), step.open, w.hub_open()), (0, 1, 1));
}

/// Section 3.7: this kind shares the host's bound and the order of the
/// others, and a close still goes at the bound.
#[test]
fn it_shares_the_bound_and_the_order_of_the_other_kinds() {
    let w = World::new();
    w.opened("r1", ("decide", None));
    let mut ledger = w.ledger();
    let item = ledger.open.values().next().unwrap().clone();
    for n in ledger.open.len()..MAX_OPEN {
        let mut other = item.clone();
        other.source.insert("run".into(), format!("old-{n}"));
        ledger.open.insert(other.key(), other);
    }
    std::fs::write(w.ledger_path(), serde_json::to_vec(&ledger).unwrap()).unwrap();
    w.host.alpha.borrow_mut().accepted("r2");
    w.answers("r2", "decide", None);
    let step = w.settle();
    let bound = step.refusals.iter().find(|r| r.word == "bound-reached");
    assert_eq!(bound.unwrap().waiting, Some(1));
    {
        let mut c = w.host.alpha.borrow_mut();
        c.ask("r3", 1, "Bash");
        c.judged("r1", "land", None);
    }
    w.step();
    // The one place freed goes to the earlier record.
    assert_eq!(w.ops(), ["open r1", "resolve r1", "open r2"]);
}

/// What a hub that does not know the member answers (spec 209 section 3.2).
/// A test scripts it after a first cycle, whose corpus entries would take it.
fn unknown() -> Value {
    json!({ "error": "any words", "member": "detail.attempt" })
}

/// The attempt each candidate entry carries, in the order sent.
fn attempts(w: &World) -> Vec<Option<String>> {
    let of = |b: &Value| b["detail"]["attempt"].as_str().map(str::to_string);
    w.sent().iter().map(of).collect()
}

/// What `host status` says of items sent without their attempt.
fn unadmitted(step: &Step) -> Vec<(Option<&str>, Option<&str>)> {
    let said = step.refusals.iter();
    said.filter(|r| r.word == "attempt-not-admitted")
        .map(|r| (r.member.as_deref(), r.record.as_deref()))
        .collect()
}

/// Spec 209 R-1: the item names the attempt whose acceptance it cites, and no
/// other kind of item names one.
#[test]
fn a_candidate_carries_the_attempt_its_acceptance_is_of() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.accepted("r1");
        c.attempt("r1", 2);
        c.accept("r1", 2, Some(C2));
        c.ask("r2", 1, "Bash");
        c.stop("i1", ("s1", "none"), ("failed", None));
        c.fail("r3");
    }
    w.answers("r1", "decide", None);
    w.shows("r3", "decide", None);
    let step = w.settle();
    assert_eq!((step.open, step.refusals.len()), (4, 0));
    for body in w.sent() {
        let want = (body["kind"] == "candidate").then_some("2");
        assert_eq!(body["detail"]["attempt"].as_str(), want, "{body}");
    }
}

/// Spec 209 R-2 and R-3: refused by the member's name, the item is sent once
/// more without it in the same cycle, and that is said while it is open.
#[test]
fn a_hub_that_does_not_know_the_attempt_is_sent_the_item_without_it() {
    let w = World::new();
    let accepted = w.host.alpha.borrow_mut().accepted("r1");
    w.answers("r1", "decide", None);
    w.step();
    w.script(false, 422, unknown());
    let step = w.settle();
    let first = Some("1".to_string());
    assert_eq!(attempts(&w), [first.clone(), None]);
    let sent = w.sent();
    let mut without = sent[0].clone();
    without["detail"].as_object_mut().unwrap().remove("attempt");
    assert_eq!((without, id(&sent[0])), (sent[1].clone(), id(&sent[1])));
    let said = [(Some("detail.attempt"), Some(&*accepted.0))];
    assert_eq!((step.open, unadmitted(&step)), (1, said.to_vec()));

    // It is said by later cycles and after a restart, whose replay sends the
    // item as the ledger holds it.
    assert_eq!(unadmitted(&w.step()), said);
    let step = w.cycle_as(EPOCH, true).steps.remove(0);
    assert_eq!(unadmitted(&step), said);
    assert_eq!(attempts(&w), [first.clone(), None, None]);

    // Accepted again, the hub knowing the member by now: a new subject, sent
    // with its attempt, and nothing is left to say.
    w.host.alpha.borrow_mut().accept("r1", 1, Some(C1));
    w.answers("r1", "decide", None);
    let step = w.settle();
    assert_eq!((step.open, step.refusals.len()), (1, 0));
    assert_eq!(attempts(&w), [first.clone(), None, None, first]);
    assert!(w.ledger().unadmitted.is_empty());
}

/// What is said ends with the item.
#[test]
fn an_item_sent_without_its_attempt_is_named_only_while_it_is_open() {
    let w = World::new();
    w.host.alpha.borrow_mut().accepted("r1");
    w.answers("r1", "decide", None);
    w.step();
    w.script(false, 422, unknown());
    assert_eq!(unadmitted(&w.settle()).len(), 1);
    let land = w.host.alpha.borrow_mut().judged("r1", "land", None);
    w.answers("r1", "deliver", None);
    let step = w.step();
    w.closed_by("resolve", &land);
    assert_eq!((step.open, step.refusals.len()), (0, 0));
    assert!(w.ledger().unadmitted.is_empty());
}

/// Any other refusal is kept as it was, the second entry's included: no third
/// entry, and nothing is said of an item that is not open.
#[test]
fn only_a_422_naming_the_attempt_is_answered_with_a_second_entry() {
    for (n, (first, entries)) in [
        ((422, json!({ "member": "spec" })), 1),
        ((422, json!({ "error": "detail.attempt" })), 1),
        ((413, unknown()), 1),
        ((422, unknown()), 2),
    ]
    .into_iter()
    .enumerate()
    {
        let w = World::new();
        w.host.alpha.borrow_mut().accepted("r1");
        w.answers("r1", "decide", None);
        w.step();
        w.script(false, first.0, first.1);
        if entries == 2 {
            w.script(false, 422, unknown());
        }
        let step = w.settle();
        let word = format!("refused-{}", if n == 2 { 413 } else { 422 });
        assert_eq!((words(&step), step.open), (vec![&*word], 0), "case {n}");
        assert_eq!(w.sent().len(), entries, "case {n}");
        assert_eq!(words(&w.step()), [&*word], "case {n}");
        assert_eq!(w.sent().len(), entries, "case {n}: sent again");
    }
}

/// A lost answer leaves the entry owed as it was sent: with the attempt, or
/// without it once the hub has refused that.
#[test]
fn an_answer_that_was_lost_is_asked_for_with_the_same_entry() {
    for refused_first in [false, true] {
        let w = World::new();
        w.host.alpha.borrow_mut().accepted("r1");
        w.answers("r1", "decide", None);
        w.step();
        if refused_first {
            w.script(false, 422, unknown());
        }
        w.script(true, 503, json!({}));
        let step = w.settle();
        assert_eq!((step.open, unadmitted(&step).len()), (0, 0));
        w.later(30);
        let step = w.step();
        let last = (!refused_first).then(|| "1".to_string());
        let sent = attempts(&w);
        assert_eq!(sent[sent.len() - 2..], [last.clone(), last]);
        assert_eq!(sent.len(), 2 + usize::from(refused_first));
        let said = unadmitted(&step).len();
        assert_eq!((step.open, said), (1, usize::from(refused_first)));
    }
}

/// Spec 209 I-1: an item the ledger holds without an attempt, from an earlier
/// release or taken from the hub's own list, is replayed without one.
#[test]
fn an_item_already_open_gains_no_attempt() {
    let w = World::new();
    w.opened("r1", ("operator", Some("mode-operator")));
    let path = w.ledger_path();
    let mut ledger = w.ledger();
    for item in ledger.open.values_mut() {
        assert!(item.detail.remove("attempt").is_some());
    }
    std::fs::write(&path, serde_json::to_vec(&ledger).unwrap()).unwrap();
    w.cycle_as(EPOCH, true);
    std::fs::remove_file(&path).unwrap();
    w.step();
    assert_eq!(attempts(&w), [Some("1".to_string()), None, None]);
    assert!(w.sent().iter().all(|b| b["detail"]["next"] == "operator"));
    assert_eq!(w.hub_open(), 1);
}
