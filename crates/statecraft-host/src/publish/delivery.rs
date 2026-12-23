//! Section 3.3's `delivery-failed` row: a delivered head whose outer result
//! is `failed` or `unreviewed`, from the records alone. Whether such a need
//! is placed is `review show`'s `next`, which the cycle asks for only where a
//! need here still stands.
//!
//! A result's findings, failed checks and pull request, and a delivery's
//! branch and URL, are never bound to a name here.

use super::candidate::{Hold, names};
use super::{Cite, End, Ended, Fold, assignee, text};
use serde_json::Value;
use statecraft_hosted::items::{self, Kind, Op, Publish, WITHHELD};
use std::collections::BTreeMap;

/// The word a run is named under where rule 4 gives it no item.
pub const NO_ITEM_KIND: &str = "no-item-kind";

/// A need that `review show` answers for: a `delivery-result` of `failed` or
/// `unreviewed` for the head delivered when it was recorded, or a candidate's
/// acceptance in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    /// The entry that opens it, or the word it is refused under.
    pub open: Result<Publish, &'static str>,
    /// Its record's position.
    pub position: u64,
    /// Its record.
    pub record: Cite,
    /// The run delivered or accepted.
    pub run: String,
    /// The record that ended it, once one did.
    pub ended: Option<Ended>,
    /// Whether the cycle found it placed for the settle window.
    pub ready: bool,
    /// The head delivered, or the candidate, which key the item.
    pub(super) head: String,
    /// The result's or the acceptance's own identity, which a decision or
    /// `review show` names.
    pub(super) result: String,
    /// Its record's attempt.
    pub(super) attempt: u64,
    /// The hold in force on a candidate.
    pub(super) hold: Option<Hold>,
    /// The entries that opened a candidate's item on an earlier acceptance.
    pub(super) earlier: Vec<Publish>,
}

/// What the records say of deliveries, and of the loops that made them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deliveries {
    /// Every need, in the order recorded.
    pub needs: Vec<Need>,
    /// Each run's latest delivery: its identity and its head.
    latest: BTreeMap<String, (String, String)>,
    /// Each run a `loop-step` record names, with the latest invocation those
    /// records hold. Such a record alone says that a loop drove the run (spec
    /// 129 section 5), so one that held no invocation would count too.
    loops: BTreeMap<String, Option<String>>,
    /// Each invocation's operator.
    operators: BTreeMap<String, String>,
}

impl Deliveries {
    fn end(&mut self, at: (u64, Cite), how: End, which: impl Fn(&Need) -> bool) {
        for n in &mut self.needs {
            if n.ended.is_none() && which(n) {
                n.ended = Some((at.0, at.1.clone(), how));
            }
        }
    }
}

impl Fold {
    /// Fold one `evidence` record of `run` this row or its assignee reads.
    pub(super) fn take_delivery(
        &mut self,
        repository: &str,
        (run, attempt): (&str, u64),
        subject: &str,
        detail: &Value,
        at: (u64, Cite),
    ) {
        let own = |pointer: &str| text(detail, pointer).unwrap_or_default().to_string();
        let d = &mut self.deliveries;
        match subject {
            "delivery" => match (own("/effect").as_str(), own("/state").as_str()) {
                // The record that names a delivered head (spec 087 section
                // 3.2) is the opened or updated pull request's.
                ("pull-request", "done") => {
                    let facts = |key| text(detail, key);
                    let Some(head) = facts("/facts/head").or_else(|| facts("/facts/commit")) else {
                        return;
                    };
                    d.latest
                        .insert(run.to_string(), (own("/id"), head.to_string()));
                    d.end(at, End::HeadReplaced, |n| n.run == run && n.head != head);
                }
                ("end", "merged" | "closed") => d.end(at, End::Landed, |n| n.run == run),
                _ => {}
            },
            "delivery-result" => {
                let result = own("/result");
                let of = (own("/delivery"), own("/head"));
                if !matches!(result.as_str(), "failed" | "unreviewed")
                    || d.latest.get(run) != Some(&of)
                {
                    return;
                }
                let open = self.failed(repository, run, &of.1, &result, &at.1);
                self.deliveries.needs.push(Need {
                    open,
                    position: at.0,
                    record: at.1,
                    run: run.to_string(),
                    ended: None,
                    ready: false,
                    head: of.1,
                    result: own("/id"),
                    attempt,
                    hold: None,
                    earlier: Vec::new(),
                });
            }
            // The decision of spec 087 section 3.3 names the result it holds.
            "review-decision" => {
                let result = own("/delivery/result");
                d.end(at, End::Decided, |n| n.run == run && n.result == result);
            }
            "loop-step" => {
                let latest = d.loops.entry(run.to_string()).or_default();
                if let Some(invocation) = text(detail, "/invocation") {
                    *latest = Some(invocation.to_string());
                    if let Some(operator) = text(detail, "/operator") {
                        d.operators
                            .insert(invocation.to_string(), operator.to_string());
                    }
                }
            }
            "loop" => {
                if let Some(operator) = text(detail, "/operator") {
                    d.operators
                        .entry(own("/invocation"))
                        .or_insert_with(|| operator.to_string());
                }
            }
            _ => {}
        }
    }

    /// The entry that opens the item, before `next` is known.
    fn failed(
        &self,
        repository: &str,
        run: &str,
        head: &str,
        result: &str,
        record: &Cite,
    ) -> Result<Publish, &'static str> {
        if !items::is_ident(&record.id) || !items::is_digest(&record.digest) {
            return Err("no-subject");
        }
        let publish = Publish {
            op: Op::Open,
            kind: Kind::DeliveryFailed,
            repository: repository.to_string(),
            spec: self.runs.get(run).and_then(|(_, spec)| spec.clone()),
            source: BTreeMap::from([
                ("run".to_string(), run.to_string()),
                ("head".to_string(), head.to_string()),
            ]),
            subject: record.clone(),
            assignee: None,
            expires: None,
            recorded_at: None,
            detail: BTreeMap::from([("result".to_string(), result.to_string())]),
            record: None,
            closes: None,
        };
        let checked = publish.check();
        checked.map(|()| publish).map_err(|_| "unpublishable-field")
    }

    /// Section 3.6: the operator of the latest loop invocation that stepped
    /// on the run, else the run's.
    fn driver(&self, run: &str) -> Option<String> {
        let d = &self.deliveries;
        let looped = d
            .loops
            .get(run)
            .and_then(|invocation| d.operators.get(invocation.as_ref()?))
            .cloned();
        assignee(looped.or_else(|| self.runs.get(run)?.0.clone()))
    }

    /// Rule 4: the needs platform spec 011 names no kind for, on a run no
    /// loop drove. This goes once 011's `candidate` is widened to them
    /// (section 5, 2026-12-09). `reason` is `nextReason`, where `next` is
    /// `operator`.
    fn names_no_kind(&self, run: &str, reason: Option<&str>) -> bool {
        matches!(
            reason,
            Some(
                "attempt-not-completed"
                    | "attempt-unresolved"
                    | "delivery-failed"
                    | "delivery-unreviewed"
            )
        ) && !self.deliveries.loops.contains_key(run)
    }

    /// Read what `review show` answered for `need`: `Ok(None)` when it places
    /// no need, the entry to open when it does, or rule 4's word.
    pub(super) fn placed(
        &self,
        need: &Need,
        shown: &Value,
    ) -> Result<Option<Publish>, &'static str> {
        let Some(next) = text(shown, "/next") else {
            return Err("verb-unreadable");
        };
        let reason = text(shown, "/nextReason").filter(|_| next == "operator");
        let Some(mut open) = need.open.clone().ok() else {
            return Ok(None);
        };
        let row = match need.is_candidate() {
            true => names(next, reason),
            false => matches!(next, "decide" | "operator"),
        };
        if !row {
            return Ok(None);
        }
        if !need.is_candidate() && self.names_no_kind(&need.run, reason) {
            return Err(NO_ITEM_KIND);
        }
        open.detail.insert("next".into(), next.into());
        if let Some(reason) = reason {
            let word = if items::is_word(reason) {
                reason
            } else {
                WITHHELD
            };
            open.detail.insert("nextReason".into(), word.into());
        }
        open.assignee = self.driver(&need.run);
        Ok(Some(open))
    }
}
