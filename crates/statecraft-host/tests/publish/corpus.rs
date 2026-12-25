//! `ratify` items (spec 192 section 3.3, spec 197 section 3.2): scripted
//! `project specs` answers over a history of numbered commits.

use super::*;

/// What `project specs` answers of one checkout.
#[derive(Clone, Default)]
pub struct Checkout {
    /// Its head's number.
    pub head: usize,
    /// Each spec with its status and its file's text.
    pub specs: Vec<(&'static str, &'static str, &'static str)>,
    /// The word for a tree that is not clean.
    pub absent: Option<&'static str>,
    /// Whether it is on another branch than the default one.
    pub elsewhere: bool,
    /// The specs that are ready.
    pub ready: Vec<&'static str>,
    /// How it stands to any commit given, in place of the numbers' order.
    pub stands: Option<&'static str>,
}

pub fn commit(n: usize) -> String {
    format!("{n:040x}")
}

fn digest(text: &str) -> String {
    format!("sha256:{}", statecraft_hosted::sha256_hex(text.as_bytes()))
}

impl Checkout {
    pub fn answer(&self, against: Option<&str>) -> Value {
        let head = commit(self.head);
        let stands = against.map(|a| {
            self.stands.unwrap_or(match a.cmp(&head) {
                std::cmp::Ordering::Equal => "same",
                std::cmp::Ordering::Less => "descendant",
                std::cmp::Ordering::Greater => "ancestor",
            })
        });
        let specs = match self.absent {
            Some(word) => json!({ "absent": word }),
            None if stands == Some("same") => json!({ "absent": "unchanged" }),
            None => self
                .specs
                .iter()
                .map(|(id, status, text)| {
                    json!({ "id": id, "status": status, "implementation": "pending",
                        "ready": self.ready.contains(id), "digest": digest(text) })
                })
                .collect(),
        };
        let default = if self.elsewhere { 999 } else { self.head };
        let mut v = json!({ "head": head, "defaultHead": commit(default),
            "clean": self.absent.is_none(), "specs": specs });
        if let Some(a) = against {
            v["against"] = json!({ "commit": a, "head": stands });
        }
        v
    }
}

impl World {
    fn checkout(&self, root: &str, head: usize, specs: &[(&'static str, &'static str)]) {
        let specs = specs.iter().map(|(id, status)| (*id, *status, "one"));
        let checkout = Checkout {
            head,
            specs: specs.collect(),
            ..Checkout::default()
        };
        self.with(root, checkout);
    }

    fn with(&self, root: &str, checkout: Checkout) {
        self.host
            .checkouts
            .borrow_mut()
            .insert(root.into(), checkout);
    }

    /// Whether each `project specs` since the last call of this read the
    /// whole corpus.
    fn whole(&self) -> usize {
        self.host.whole.replace(0)
    }

    /// The corpus's lines sent since the first `n` entries.
    fn moves(&self, n: usize) -> Vec<Value> {
        let mut moves = self.posted().split_off(n);
        moves.retain(|b| b["move"] == "ready-set" || b["move"] == "lifecycle");
        for b in &mut moves {
            let b = b.as_object_mut().unwrap();
            assert_eq!(b.remove("host"), Some(json!(HOST)));
            assert_eq!(b.remove("repository"), Some(json!("ab".repeat(32))));
        }
        moves
    }

    fn drafts(&self) -> Vec<String> {
        let hub = self.hub.lock().unwrap();
        let key = |k: &String| serde_json::from_str::<Value>(k).unwrap();
        let ids = hub.open.keys().map(key).filter(|k| k[1] == "ratify");
        ids.map(|k| k[2]["spec"].as_str().unwrap().to_string())
            .collect()
    }

    /// A world whose second project is another checkout of the repository.
    fn twice() -> World {
        let mut w = World::new();
        w.host.second = Some("ab".repeat(32));
        w
    }
}

const A: &str = "/work/alpha";
const B: &str = "/work/beta";

#[test]
fn a_draft_opens_and_closes_by_the_commit_it_was_read_at() {
    let w = World::new();
    w.checkout(
        A,
        1,
        &[
            ("1-a", "draft"),
            ("2-b", "draft"),
            ("3-c", "approved"),
            ("4-d", "draft"),
        ],
    );
    let step = w.step();
    assert_eq!(
        (step.open, step.acknowledged, step.refusals),
        (3, 4, vec![])
    );
    assert_eq!(w.ops(), ["open 1-a", "open 2-b", "open 4-d"]);
    assert_eq!(
        w.sent()[0],
        json!({
            "host": HOST, "op": "open", "kind": "ratify", "repository": "ab".repeat(32),
            "spec": "1-a", "source": { "spec": "1-a" },
            "subject": { "id": "1-a", "digest": digest("one") },
            "detail": { "commit": commit(1) },
        })
    );
    // The head did not move: nothing is read whole, sent or closed.
    assert_eq!(w.whole(), 1);
    assert_eq!((w.step().acknowledged, w.whole()), (0, 0));

    // One ratified, one gone, one edited.
    w.with(
        A,
        Checkout {
            head: 2,
            specs: vec![("1-a", "approved", "two"), ("4-d", "draft", "two")],
            ..Checkout::default()
        },
    );
    // Three items, the ready set and the line of the one ratified.
    assert_eq!(w.step().acknowledged, 5);
    let sent = w.sent().split_off(3);
    let of = |b: &Value| (b["op"].clone(), b["spec"].clone(), b["record"].clone());
    let at = json!({ "commit": commit(2) });
    assert_eq!(
        sent.iter().map(of).collect::<Vec<_>>(),
        [
            (json!("resolve"), json!("1-a"), at.clone()),
            (json!("withdraw"), json!("2-b"), at),
            (json!("open"), json!("4-d"), Value::Null),
        ]
    );
    assert_eq!(sent[0]["as"], "resolved-elsewhere");
    assert_eq!(w.drafts(), ["4-d"]);
}

#[test]
fn a_checkout_that_may_not_publish_closes_nothing_and_says_why() {
    let w = World::new();
    w.checkout(A, 5, &[("1-a", "draft")]);
    w.step();
    let base = Checkout {
        head: 6,
        ..Checkout::default()
    };
    for (word, checkout) in [
        (
            "checkout-not-at-head",
            Checkout {
                absent: Some("tree-not-clean"),
                ..base.clone()
            },
        ),
        (
            "checkout-not-at-head",
            Checkout {
                elsewhere: true,
                ..base.clone()
            },
        ),
        (
            "commit-regressed",
            Checkout {
                head: 4,
                ..base.clone()
            },
        ),
        (
            "commit-unknown",
            Checkout {
                stands: Some("unknown"),
                ..base.clone()
            },
        ),
    ] {
        w.with(A, checkout);
        let step = w.step();
        assert_eq!((words(&step), step.open), (vec![word], 1));
        let ledger =
            (word != "checkout-not-at-head").then(|| w.ledger_path().display().to_string());
        assert_eq!(step.refusals[0].ledger, ledger);
    }
    // A verb that fails is no empty corpus.
    w.host.checkouts.borrow_mut().remove(A);
    assert_eq!(words(&w.step()), ["verb-refused"]);
    assert_eq!((w.sent().len(), w.drafts().len()), (1, 1));
    // A default branch that was rewritten is what the repository holds.
    let rewritten = Checkout {
        stands: Some("unrelated"),
        ..base
    };
    w.with(A, rewritten);
    assert_eq!((words(&w.step()).len(), w.drafts().len()), (0, 0));
}

#[test]
fn a_checkout_behind_another_one_sends_nothing_until_it_moves_on() {
    let w = World::twice();
    w.checkout(A, 1, &[("1-a", "draft")]);
    w.checkout(B, 2, &[("1-a", "approved"), ("2-b", "draft")]);
    w.cycle();
    assert_eq!(w.ops(), ["open 1-a", "resolve 1-a", "open 2-b"]);
    let done = w.cycle();
    assert_eq!(words(&done.steps[0]), ["commit-regressed"]);
    assert_eq!((done.steps[0].open, done.steps[1].open), (0, 1));
    assert_eq!(w.sent().len(), 3);
    // It fetched, and closes what the other opened.
    w.checkout(A, 3, &[("1-a", "approved"), ("2-b", "approved")]);
    let done = w.cycle();
    assert_eq!(words(&done.steps[0]), Vec::<&str>::new());
    assert_eq!(words(&done.steps[1]), ["commit-regressed"]);
    assert_eq!(w.ops()[3..], ["resolve 2-b"]);
    w.checkout(B, 3, &[]);
    w.whole();
    let done = w.cycle();
    assert_eq!(done.steps.iter().map(|s| s.open).sum::<usize>(), 0);
    assert_eq!((w.sent().len(), w.whole()), (4, 0));
}

#[test]
fn a_lost_answer_is_read_and_sent_again_and_its_item_never_forgotten() {
    // Taken, and the answer lost; the spec is ratified before the next read.
    let w = World::new();
    w.checkout(A, 1, &[("1-a", "draft"), ("2-b", "draft")]);
    w.script(true, 503, json!({}));
    let step = w.step();
    assert_eq!(step.unacknowledged, 2);
    assert_eq!(w.ledger().corpus.commit, None);
    w.later(600);
    w.checkout(A, 2, &[("1-a", "approved"), ("2-b", "draft")]);
    w.step();
    assert_eq!(w.ops(), ["open 1-a", "resolve 1-a", "open 2-b"]);
    assert_eq!(w.drafts(), ["2-b"]);
    // A resolve whose answer is lost at a head that then stays.
    w.checkout(A, 3, &[("2-b", "approved")]);
    w.script(false, 429, json!({}));
    w.step();
    assert_eq!(w.drafts(), ["2-b"]);
    w.later(600);
    w.step();
    assert_eq!(w.drafts(), Vec::<String>::new());
    w.whole();
    w.step();
    assert_eq!(w.whole(), 0);
}

#[test]
fn a_refused_draft_is_named_and_the_corpus_not_read_again() {
    let w = World::new();
    w.checkout(A, 1, &[("1-a", "draft"), ("2-b", "draft")]);
    w.script(false, 422, json!({ "member": "source" }));
    let step = w.step();
    assert_eq!((words(&step), step.open), (vec!["refused-422"], 1));
    w.whole();
    let step = w.step();
    assert_eq!((words(&step), w.whole()), (vec!["refused-422"], 0));
    // At the next head the same draft is not sent again.
    w.checkout(A, 2, &[("1-a", "draft"), ("2-b", "draft")]);
    assert_eq!(words(&w.step()), ["refused-422"]);
    assert_eq!(w.sent().len(), 2);
    // Gone, it is not named.
    w.checkout(A, 3, &[("2-b", "draft")]);
    assert_eq!(words(&w.step()), Vec::<&str>::new());
}

#[test]
fn a_replay_sends_the_drafts_again_and_a_deleted_ledger_leaves_none_open() {
    let w = World::twice();
    let all = [("1-a", "draft"), ("2-b", "draft"), ("3-c", "draft")];
    w.checkout(A, 1, &all);
    w.checkout(B, 1, &all);
    w.cycle();
    assert_eq!(w.drafts().len(), 3);
    // Every ledger is deleted, and meanwhile one draft was ratified and one
    // removed.
    std::fs::remove_dir_all(w.dir.file("publish")).unwrap();
    let now = [("1-a", "approved"), ("3-c", "draft")];
    w.checkout(A, 2, &now);
    w.checkout(B, 2, &now);
    let before = w.sent().len();
    let done = w.cycle_as(EPOCH, true);
    assert_eq!(words(&done.steps[0]), Vec::<&str>::new());
    assert_eq!(w.ops()[before..before + 2], ["resolve 1-a", "withdraw 2-b"]);
    assert_eq!(w.drafts(), ["3-c"]);

    // A new store: a replay sends what stands though the head did not move.
    w.hub.lock().unwrap().open.clear();
    w.cycle_as(&"f".repeat(32), false);
    assert_eq!(w.drafts(), ["3-c"]);
}

#[test]
fn a_default_branch_moved_back_is_published_once_the_ledger_is_deleted() {
    let w = World::new();
    w.checkout(A, 2, &[("1-a", "approved"), ("2-b", "draft")]);
    w.step();
    w.checkout(A, 1, &[("1-a", "draft")]);
    let step = w.step();
    assert_eq!(words(&step), ["commit-regressed"]);
    assert_eq!(w.drafts(), ["2-b"]);
    std::fs::remove_file(step.refusals[0].ledger.as_ref().unwrap()).unwrap();
    assert_eq!(words(&w.cycle_as(EPOCH, true).steps[0]), Vec::<&str>::new());
    assert_eq!(w.drafts(), ["1-a"]);
}

/// A checkout whose declaration names another repository from now on closes
/// nothing of the one before, which its corpus says nothing of.
#[test]
fn a_changed_repository_closes_no_draft_of_the_one_before() {
    let mut w = World::new();
    w.host.second = Some("cd".repeat(32));
    w.checkout(B, 1, &[("1-a", "draft"), ("2-b", "draft")]);
    w.cycle();
    assert_eq!(w.drafts(), ["1-a", "2-b"]);
    w.host.second = Some("ef".repeat(32));
    w.checkout(B, 2, &[("1-a", "approved"), ("3-c", "draft")]);
    let done = w.cycle();
    assert_eq!(words(&done.steps[1]), Vec::<&str>::new());
    assert_eq!(w.ops()[2..], ["open 3-c"]);
    assert_eq!(w.drafts(), ["1-a", "2-b", "3-c"]);
}

fn ready_set(at: usize, ready: &[&str]) -> Value {
    json!({ "move": "ready-set", "commit": commit(at), "ready": ready })
}

fn approved(at: usize, spec: &str) -> Value {
    json!({ "move": "lifecycle", "commit": commit(at), "spec": spec, "to": "approved" })
}

fn corpus(head: usize, specs: &[(&'static str, &'static str)], ready: &[&'static str]) -> Checkout {
    Checkout {
        head,
        specs: specs.iter().map(|(id, s)| (*id, *s, "one")).collect(),
        ready: ready.to_vec(),
        ..Checkout::default()
    }
}

#[test]
fn a_new_head_sends_its_ready_set_and_each_spec_that_became_approved() {
    let w = World::new();
    let first = [("1-a", "approved"), ("2-b", "draft"), ("3-c", "draft")];
    w.with(A, corpus(1, &first, &["1-a"]));
    w.step();
    // The first list gives no lifecycle line. The set follows the items.
    assert_eq!(w.moves(0), [ready_set(1, &["1-a"])]);
    assert_eq!(w.posted().last().unwrap()["move"], "ready-set");
    let n = w.posted().len();
    w.step();
    assert_eq!(w.posted().len(), n);

    // One ratified, one that arrives approved; the third is still a draft.
    let next = [
        ("1-a", "approved"),
        ("2-b", "approved"),
        ("3-c", "draft"),
        ("4-d", "approved"),
    ];
    w.with(A, corpus(2, &next, &["2-b", "4-d"]));
    let step = w.step();
    assert_eq!((step.unacknowledged, step.refusals), (0, vec![]));
    assert_eq!(
        w.moves(n),
        [
            ready_set(2, &["2-b", "4-d"]),
            approved(2, "2-b"),
            approved(2, "4-d")
        ]
    );
    // Withdrawn from approval and approved again is a second line.
    w.with(A, corpus(3, &[("1-a", "draft")], &[]));
    w.step();
    let n = w.posted().len();
    w.with(A, corpus(4, &[("1-a", "approved")], &[]));
    w.step();
    assert_eq!(w.moves(n), [ready_set(4, &[]), approved(4, "1-a")]);
    // A new store is sent the set again, and no line.
    let n = w.posted().len();
    w.cycle_as(&"f".repeat(32), false);
    assert_eq!(w.moves(n), [ready_set(4, &[])]);
}

#[test]
fn a_line_whose_answer_was_lost_is_the_same_line_at_a_later_head() {
    let w = World::new();
    w.with(A, corpus(1, &[("1-a", "draft")], &[]));
    w.step();
    let n = w.posted().len();
    w.with(A, corpus(2, &[("1-a", "approved")], &[]));
    // The close and the set are answered, the line's answer is lost.
    w.script(true, 200, json!({ "outcome": "resolved" }));
    w.script(true, 200, json!({ "added": 0 }));
    w.script(true, 503, json!({}));
    assert_eq!(w.step().unacknowledged, 1);
    assert_eq!(w.moves(n), [ready_set(2, &[]), approved(2, "1-a")]);
    let n = w.posted().len();
    w.later(600);
    w.with(A, corpus(3, &[("1-a", "approved")], &[]));
    assert_eq!(w.step().unacknowledged, 0);
    assert_eq!(w.moves(n), [ready_set(3, &[]), approved(2, "1-a")]);
    // The set's own answer lost, at a head that stays: it alone is sent.
    w.with(A, corpus(4, &[("1-a", "approved")], &["1-a"]));
    w.script(false, 429, json!({}));
    w.step();
    let n = w.posted().len();
    w.later(600);
    w.step();
    assert_eq!(w.moves(n), [ready_set(4, &["1-a"])]);
}

#[test]
fn two_checkouts_share_what_was_approved() {
    let w = World::twice();
    let draft = [("1-a", "draft")];
    let ratified = [("1-a", "approved")];
    w.with(A, corpus(1, &draft, &[]));
    w.with(B, corpus(1, &draft, &[]));
    w.cycle();
    let n = w.posted().len();
    w.with(B, corpus(2, &ratified, &[]));
    w.cycle();
    // The other one fetches: the line is not sent again.
    w.with(A, corpus(3, &ratified, &[]));
    w.cycle();
    assert_eq!(
        w.moves(n),
        [ready_set(2, &[]), approved(2, "1-a"), ready_set(3, &[])]
    );
}

#[test]
fn a_ready_set_over_its_bound_or_refused_is_named_once_and_not_sent_again() {
    let w = World::new();
    let ids: Vec<&'static str> = (0..=statecraft_hosted::moves::MAX_READY)
        .map(|n| &*format!("{n}-x").leak())
        .collect();
    let specs: Vec<_> = ids.iter().map(|id| (*id, "approved")).collect();
    w.with(A, corpus(1, &specs, &ids));
    let step = w.step();
    assert_eq!(words(&step), ["snapshot-too-large"]);
    assert_eq!(step.refusals[0].waiting, Some(ids.len()));
    assert_eq!((w.moves(0), w.whole()), (vec![], 1));
    assert_eq!((words(&w.step()).len(), w.whole()), (1, 0));

    w.with(A, corpus(2, &specs[..1], &ids[..1]));
    w.script(false, 422, json!({ "member": "ready[0]" }));
    let step = w.step();
    assert_eq!(words(&step), ["refused-422"]);
    assert_eq!(step.refusals[0].member, None);
    w.whole();
    w.step();
    assert_eq!((w.moves(0).len(), w.whole()), (1, 0));
    w.with(A, corpus(3, &specs[..1], &ids[..1]));
    assert_eq!(words(&w.step()), Vec::<&str>::new());
}

/// The set last sent is the repository's and not one checkout's: a branch
/// rewritten and then moved back sends the first commit's set again.
#[test]
fn a_branch_moved_back_sends_the_ready_set_another_checkout_replaced() {
    let w = World::twice();
    let specs = [("1-a", "approved")];
    let rewritten = |head, ready: &[&'static str]| Checkout {
        stands: Some("unrelated"),
        ..corpus(head, &specs, ready)
    };
    w.with(A, rewritten(1, &["1-a"]));
    w.with(B, rewritten(2, &[]));
    w.cycle();
    assert_eq!(w.moves(0), [ready_set(1, &["1-a"]), ready_set(2, &[])]);
    let n = w.posted().len();
    w.with(B, corpus(1, &specs, &["1-a"]));
    w.cycle();
    assert_eq!(w.moves(n), [ready_set(1, &["1-a"])]);
    // Neither sends it again.
    let n = w.posted().len();
    w.with(A, corpus(1, &specs, &["1-a"]));
    w.cycle();
    assert_eq!(w.posted().len(), n);
}
