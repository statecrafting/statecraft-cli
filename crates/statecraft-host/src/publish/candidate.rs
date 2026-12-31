//! Section 3.3's `candidate` row: the acceptance in force of a run's latest
//! attempt, from the records alone. Whether it waits on a person is `review
//! show`'s `next`, which the cycle asks for only where the records leave that
//! open.
//!
//! An acceptance's reason and paths, a decision's reason and what a finding
//! says are never bound to a name here.

use super::{Cite, End, Fold, Need, text};
use serde_json::Value;
use statecraft_hosted::items::{self, ATTEMPT, Kind, Op, Publish};
use std::collections::BTreeMap;

/// A `hold` in force, which resolves the item once `next` leaves the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    position: u64,
    record: Cite,
    /// The decision's own identity, as `review show` names it.
    id: String,
    /// Whether it carries a finding, without which no rework takes it up.
    carries: bool,
}

/// What the records say of the candidates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidates {
    /// One for each candidate of a run, the last of a run being its latest.
    pub needs: Vec<Need>,
    /// Where each run's candidate in force is, while its attempt is the
    /// latest.
    latest: BTreeMap<String, usize>,
}

impl Need {
    /// Whether this is of the row here.
    pub(super) fn is_candidate(&self) -> bool {
        matches!(&self.open, Ok(open) if open.kind == Kind::Candidate)
    }

    /// Whether `known`, the item as the ledger holds it, already answers for
    /// the hold in force, so that only a record can change what `next` is.
    pub(super) fn answered(&self, known: &Publish) -> bool {
        let reason = known.detail.get("nextReason").map(String::as_str);
        self.hold.as_ref().is_none_or(|h| match h.carries {
            true => reason == Some("rework-bound"),
            false => reason == Some("hold-not-reworkable"),
        })
    }

    /// `next` has left the row: the decision in force ends the need. With
    /// none, no record did, and an item already open stays.
    pub(super) fn left(&mut self) {
        if let Some(h) = &self.hold {
            self.ended = Some((h.position, h.record.clone(), End::Decided));
        }
    }
}

impl Fold {
    /// Fold one record this row reads: `of` is its kind and its subject.
    /// [`Fold::take_stop`] has already read it.
    pub(super) fn take_candidate(
        &mut self,
        repository: &str,
        of: (&str, &str),
        (run, attempt): (&str, u64),
        detail: &Value,
        at: &(u64, Cite),
    ) {
        let own = |pointer: &str| text(detail, pointer).unwrap_or_default();
        // A record of an attempt before the run's latest is in force nowhere.
        if attempt < self.stops.attempt(run).0 {
            return;
        }
        let latest = self.candidates.latest.get(run).copied();
        let need = latest.map(|n| &mut self.candidates.needs[n]);
        let replaced = Some((at.0, at.1.clone(), End::CandidateReplaced));
        match (of, need) {
            (("intent", "prepare-workspace"), Some(need)) if attempt > need.attempt => {
                need.ended = need.ended.take().or(replaced);
                self.candidates.latest.remove(run);
            }
            (("evidence", "acceptance"), need) => {
                let candidate = own("/candidate");
                let mut earlier = Vec::new();
                match need {
                    // The need is the candidate's: accepted again, it stands
                    // or ends by the new acceptance alone, and an item opened
                    // on an earlier one goes with it.
                    Some(need) if need.head == candidate => {
                        earlier = std::mem::take(&mut need.earlier);
                        earlier.extend(need.open.clone());
                    }
                    Some(need) => need.ended = need.ended.take().or(replaced),
                    None => {}
                }
                let again = latest.filter(|n| self.candidates.needs[*n].head == candidate);
                let need = Need {
                    open: self.accepted(repository, (run, attempt), candidate, &at.1),
                    position: at.0,
                    record: at.1.clone(),
                    run: run.to_string(),
                    ended: None,
                    ready: false,
                    head: candidate.to_string(),
                    result: own("/id").to_string(),
                    attempt,
                    hold: None,
                    earlier,
                };
                let c = &mut self.candidates;
                if let Some(n) = again {
                    c.needs[n] = need;
                } else {
                    c.latest.insert(run.to_string(), c.needs.len());
                    c.needs.push(need);
                }
            }
            // It is bound to the acceptance in force when it was recorded.
            (("evidence", "review-decision"), Some(need)) if own("/candidate") == need.head => {
                let findings = detail.get("findings").and_then(Value::as_array);
                let mut findings = findings.into_iter().flatten();
                let hold = Hold {
                    position: at.0,
                    record: at.1.clone(),
                    id: own("/id").to_string(),
                    carries: findings.any(|f| text(f, "/disposition") == Some("carried")),
                };
                match own("/value") {
                    "land" => {
                        need.hold = None;
                        need.ended = Some((at.0, at.1.clone(), End::Decided));
                    }
                    "hold" => {
                        need.hold = Some(hold);
                        need.ended = None;
                    }
                    _ => {}
                }
            }
            (("evidence", "delivery"), Some(need))
                if own("/effect") == "end" && matches!(own("/state"), "merged" | "closed") =>
            {
                need.left();
            }
            _ => {}
        }
    }

    /// Whether the records leave it to `review show` whether `need` is
    /// placed. Once delivery has begun with no hold in force, `next` is the
    /// delivery's: its `decide` is the `delivery-failed` item's need.
    pub(super) fn open_to_answer(&self, need: &Need) -> bool {
        need.ended.is_none()
            && (!need.is_candidate() || need.hold.is_some() || !self.stops.attempt(&need.run).1)
    }

    /// Whether `review show` answered for `need` as it was read here. One
    /// that names another acceptance or decision saw later records, which the
    /// next cycle reads, or a candidate the run's reference has left. A
    /// `decide` after delivery is a later result's, the `delivery-failed`
    /// item's need.
    pub(super) fn answers_for(&self, need: &Need, shown: &Value) -> bool {
        let hold = need.hold.as_ref().map(|h| h.id.as_str());
        !need.is_candidate()
            || (text(shown, "/acceptance/id") == Some(&need.result)
                && text(shown, "/decision/id") == hold
                && !(text(shown, "/next") == Some("decide") && self.stops.attempt(&need.run).1))
    }

    /// The entry that opens the item, before `next` is known.
    fn accepted(
        &self,
        repository: &str,
        (run, attempt): (&str, u64),
        candidate: &str,
        record: &Cite,
    ) -> Result<Publish, &'static str> {
        if !items::is_ident(&record.id) || !items::is_digest(&record.digest) {
            return Err("no-subject");
        }
        let publish = Publish {
            op: Op::Open,
            kind: Kind::Candidate,
            repository: repository.to_string(),
            spec: self.runs.get(run).and_then(|(_, spec)| spec.clone()),
            source: BTreeMap::from([
                ("run".to_string(), run.to_string()),
                ("candidate".to_string(), candidate.to_string()),
            ]),
            subject: record.clone(),
            assignee: None,
            expires: None,
            recorded_at: None,
            detail: BTreeMap::from([(ATTEMPT.to_string(), attempt.to_string())]),
            record: None,
            closes: None,
        };
        let checked = publish.check();
        checked.map(|()| publish).map_err(|_| "unpublishable-field")
    }
}

/// Whether the row names what `review show` answered. Rule 4: any other
/// reason a person is needed raises nothing here.
pub(super) fn names(next: &str, reason: Option<&str>) -> bool {
    match (next, reason) {
        ("decide", _) => true,
        ("operator", Some(reason)) => items::CANDIDATE_REASONS.contains(&reason),
        _ => false,
    }
}
