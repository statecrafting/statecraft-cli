//! Section 3.3's line of a run that landed, over the harness of `publish.rs`.

use super::*;
use statecraft_host::publish::{MAX_LINES, RETENTION_SECS};

type Record = (String, String);

impl Chain {
    /// `run` merged and its loop done, with what a person did on it.
    fn done(&mut self, run: &str, acts: &[&str]) -> (Record, Record) {
        let merged = self.landed(run, "merged");
        (merged, self.closed(run, acts))
    }

    fn closed(&mut self, run: &str, acts: &[&str]) -> Record {
        let closed = self.stop(&format!("loop-{run}"), ("s", run), ("done", None));
        let acts: Vec<Value> = acts
            .iter()
            .map(|kind| json!({ "kind": kind, "record": "because it is safe" }))
            .collect();
        self.records.last_mut().unwrap()["entry"]["detail"]["humanActs"] = json!(acts);
        closed
    }

    /// The time of the last record, seconds before `RAISED`.
    fn aged(&mut self, seconds: u64) {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(RAISED - seconds);
        let at = plist::Date::from(at).to_xml_format();
        self.records.last_mut().unwrap()["at"] = json!(at);
    }
}

/// The runs of the lines sent so far, taken or not.
fn runs(w: &World) -> Vec<String> {
    let moves = |b: &Value| Some(b.get("move")?.as_str()? == "landed");
    w.sent()
        .iter()
        .filter(|b| moves(b) == Some(true))
        .map(|b| b["run"].as_str().unwrap().to_string())
        .collect()
}

/// One line for each run whose loop ended `done`, after the items, citing its
/// two records and naming each kind of act once; no other ending gives one.
#[test]
fn a_run_that_landed_is_sent_once_with_its_two_records() {
    let w = World::new();
    let (alone, _) = {
        let mut c = w.host.alpha.borrow_mut();
        let alone = c.done("r1", &[]);
        let acts = ["decision", "answer", "decision", "it leaks the key"];
        let with = c.done("r2", &acts);
        c.landed("r3", "closed");
        c.stop("i3", ("s3", "r3"), ("operator-required", Some("closed")));
        c.landed("r4", "merged");
        (alone, with)
    };
    let step = w.step();
    assert!(step.refusals.is_empty(), "{:?}", step.refusals);
    assert_eq!((step.acknowledged, step.unacknowledged), (3, 0));
    let sent = w.sent();
    assert_eq!(sent[0]["kind"], "loop-stopped");
    assert_eq!(
        sent[1],
        json!({
            "host": HOST, "move": "landed", "repository": "ab".repeat(32), "run": "r1",
            "loop": { "id": alone.1.0, "digest": alone.1.1 },
            "land": { "id": alone.0.0, "digest": alone.0.1 }, "humanActs": [],
        })
    );
    assert_eq!(
        sent[2]["humanActs"],
        json!(["decision", "answer", "withheld"])
    );
    for r in w.cell.requests() {
        let body = String::from_utf8(r.body.clone()).unwrap();
        for text in PRIVATE {
            assert!(!body.contains(text), "{text} in {body}");
        }
    }
    // Only a run that landed since is sent next.
    w.step();
    w.host.alpha.borrow_mut().done("r5", &[]);
    w.step();
    assert_eq!(runs(&w), ["r1", "r2", "r5"]);
}

/// A line that cannot be made is named, and holds no other.
#[test]
fn a_line_without_its_records_is_refused_here() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        // Nothing says it merged; nothing says whether a person acted.
        c.closed("r1", &[]);
        c.landed("r2", "merged");
        c.stop("i2", ("s", "r2"), ("done", None));
        c.done("two words", &[]);
        c.done("r3", &[]);
    }
    let step = w.step();
    let field = "unpublishable-field";
    assert_eq!(words(&step), ["no-subject", field, field]);
    assert_eq!(runs(&w), ["r3"]);
}

/// Section 3.5 step 2: a replay sends the lines the hub would still keep, and
/// the hub keeps each once. An outage loses none, however old.
#[test]
fn a_replay_sends_the_lines_the_hub_still_keeps() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.done("old", &[]);
        c.aged(RETENTION_SECS + 1);
        c.done("kept", &[]);
        c.aged(RETENTION_SECS);
        c.done("new", &[]);
    }
    w.step();
    assert_eq!(runs(&w), ["kept", "new"]);
    // By its age, by the hub's store, and by a ledger that is gone.
    w.later(REPLAY_SECS);
    w.step();
    assert_eq!(runs(&w)[2..], ["new"]);
    w.cycle_as("fedcba9876543210fedcba9876543210", false);
    std::fs::remove_file(w.ledger_path()).unwrap();
    w.step();
    assert_eq!(runs(&w)[3..], ["new", "new"]);
    assert_eq!(w.hub.lock().unwrap().moves.len(), 2);

    let mut c = w.host.alpha.borrow_mut();
    c.done("late", &[]);
    c.aged(2 * RETENTION_SECS);
    drop(c);
    w.step();
    assert_eq!(runs(&w).last().unwrap(), "late");
}

/// Section 3.7's bound on a replay: the oldest beyond it are not sent, and
/// the count is said until the next replay.
#[test]
fn a_replay_sends_at_most_its_bound() {
    let w = World::new();
    {
        let mut c = w.host.alpha.borrow_mut();
        c.done("first", &[]);
        c.landed("r", "merged");
        for _ in 0..MAX_LINES + 1 {
            c.closed("r", &[]);
        }
    }
    for _ in 0..2 {
        let step = w.step();
        assert_eq!(words(&step), ["moves-not-republished"]);
        assert_eq!(step.refusals[0].waiting, Some(2));
    }
    assert_eq!(runs(&w).len(), MAX_LINES);
    assert!(!runs(&w).contains(&"first".to_string()));
}

/// Section 3.5: a lost answer sends the same line again; one the hub refuses
/// is named and not sent again, and holds no later one.
#[test]
fn a_line_is_sent_until_it_is_answered() {
    let w = World::new();
    w.step();
    let mut c = w.host.alpha.borrow_mut();
    c.done("r1", &[]);
    c.done("r2", &[]);
    c.done("r3", &[]);
    drop(c);
    w.script(true, 200, json!({ "added": 1 }));
    w.script(true, 503, json!({}));
    let step = w.step();
    assert_eq!((step.acknowledged, step.unacknowledged), (1, 2));
    assert_eq!(runs(&w), ["r1", "r2"]);
    w.later(60);
    w.script(false, 422, json!({ "member": "run" }));
    let step = w.step();
    assert_eq!(words(&step), ["refused-422"]);
    assert_eq!((step.acknowledged, step.unacknowledged), (1, 0));
    assert_eq!(runs(&w), ["r1", "r2", "r2", "r3"]);
    let sent = w.sent();
    assert_eq!(sent[1], sent[2]);
    // Nor by a replay, while its records stand.
    w.later(REPLAY_SECS);
    assert_eq!(words(&w.step()), ["refused-422"]);
    assert_eq!(runs(&w)[4..], ["r1", "r3"]);
}

/// A host or a repository the hub does not hold stops the lines as it stops
/// the items.
#[test]
fn a_line_the_hub_answers_404_waits() {
    let w = World::new();
    w.step();
    w.host.alpha.borrow_mut().done("r1", &[]);
    w.hub.lock().unwrap().not_held = Some("ab".repeat(32));
    assert_eq!(words(&w.step()), ["repository-not-held"]);
    w.hub.lock().unwrap().not_held = None;
    w.later(60);
    assert!(w.step().refusals.is_empty());
    assert_eq!(runs(&w), ["r1", "r1"]);
}
