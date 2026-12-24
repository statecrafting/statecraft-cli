//! Section 3.3's `loop-stopped` row, from the records alone: a `loop` record
//! that closed on a stop, and the record that settled it.
//!
//! A stop's detail, which can hold what a verb or an operator wrote, is never
//! bound to a name here.

use super::{Cite, End, Ended, Fold, assignee, cursor_of, held, text};
use serde_json::Value;
use statecraft_hosted::items::{self, Kind, Op, Publish};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// The stops of spec 083 section 3.8 that raise an item.
const RAISED: [&str; 6] = [
    "waiting",
    "operator-required",
    "delivery-failed",
    "halted",
    "refused",
    "failed",
];

/// What a loop record names as its run before one exists.
pub(super) const NO_RUN: &str = "none";

/// A `loop` record whose stop raises an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    /// The entry that opens it, or the word it is refused under.
    pub open: Result<Publish, &'static str>,
    /// Its record's position.
    pub position: u64,
    /// Its record's identity.
    pub record: String,
    /// The record that ended it, once one did.
    pub ended: Option<Ended>,
    invocation: String,
    spec: String,
    run: String,
    /// The run's latest attempt when it stopped, none being 0, and whether a
    /// `delivery` record of that attempt stood already.
    attempt: u64,
    delivered: bool,
    stop: String,
    reason: String,
}

/// What the records say of the loop's stops.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stops {
    /// Every one, in the order recorded.
    pub needs: Vec<Stopped>,
    /// The position of each invocation's first record.
    invocations: BTreeMap<String, u64>,
    /// Each run's latest attempt, and whether it has a `delivery` record.
    attempts: BTreeMap<String, (u64, bool)>,
}

/// Each stop that raises an item, by its `loop` record, with the record that
/// settled it or none while it stands: the publisher's own fold, over the
/// events `record events` answers from the chain's start. `None` when they are
/// not that.
#[must_use]
pub fn settled(events: &[Value]) -> Option<BTreeMap<String, Option<String>>> {
    let mut fold = Fold::default();
    for (position, event) in (0..).zip(events) {
        let at = cursor_of(event).filter(|at| at.position == position)?;
        fold.take("", &at, event, None)?;
    }
    let settled = |n: Stopped| (n.record, n.ended.map(|(_, by, _)| by.id));
    Some(fold.stops.needs.into_iter().map(settled).collect())
}

impl Stops {
    /// The run's latest attempt, none being 0, and whether it has a
    /// `delivery` record.
    pub(super) fn attempt(&self, run: &str) -> (u64, bool) {
        self.attempts.get(run).copied().unwrap_or_default()
    }

    fn end(&mut self, at: &(u64, Cite), which: impl Fn(&Stopped) -> bool) {
        for n in &mut self.needs {
            if n.ended.is_none() && which(n) {
                n.ended = Some((at.0, at.1.clone(), End::StopSettled));
            }
        }
    }

    /// A `loop-step` intent or `loop` record of `invocation`: it ends each
    /// earlier invocation's stop on the same run or spec. An invocation with
    /// a record before the stop is not a later one.
    fn again(&mut self, invocation: &str, run: &str, spec: &str, at: &(u64, Cite)) {
        let first = *self
            .invocations
            .entry(invocation.to_string())
            .or_insert(at.0);
        self.end(at, |n| {
            first > n.position
                && ((run != NO_RUN && n.run == run) || (!spec.is_empty() && n.spec == spec))
        });
    }
}

impl Fold {
    /// Fold one record this row reads: `of` is its kind and its subject.
    pub(super) fn take_stop(
        &mut self,
        repository: &str,
        of: (&str, &str),
        (run, attempt): (&str, u64),
        detail: &Value,
        at: &(u64, Cite),
        time: Option<&str>,
    ) {
        let own = |pointer: &str| text(detail, pointer).unwrap_or_default();
        let s = &mut self.stops;
        match of {
            ("intent", "prepare-workspace") => {
                let latest = s.attempts.entry(run.to_string()).or_default();
                if attempt > latest.0 {
                    *latest = (attempt, false);
                    // Rule 8: a new attempt.
                    s.end(at, |n| {
                        n.run == run && n.stop == "operator-required" && attempt > n.attempt
                    });
                }
            }
            ("evidence", "delivery") => {
                let latest = s.attempts.entry(run.to_string()).or_default();
                let current = latest.0 == attempt;
                latest.1 |= current;
                let over = own("/effect") == "end" && matches!(own("/state"), "merged" | "closed");
                s.end(at, |n| {
                    n.run == run
                        && match n.stop.as_str() {
                            // Rule 8: the stopped attempt's first delivery, or
                            // the pull request's end, whichever attempt's.
                            "operator-required" => over || (!n.delivered && n.attempt == attempt),
                            // `next` is read from the run's latest attempt.
                            _ => over && current,
                        }
                });
            }
            ("halt", "resume") => {
                let scopes = detail.get("scopes").and_then(Value::as_array);
                let lifts = |scope: &str| {
                    let mut scopes = scopes.into_iter().flatten();
                    scopes.any(|s| s.as_str() == Some(scope))
                };
                s.end(at, |n| n.stop == "halted" && lifts(&n.reason));
            }
            ("evidence", "loop-step") if own("/phase") == "intent" => {
                if let Some(invocation) = text(detail, "/invocation") {
                    s.again(invocation, own("/run"), own("/spec"), at);
                }
            }
            ("evidence", "loop") => {
                let invocation = own("/invocation");
                if !invocation.is_empty() {
                    s.again(invocation, own("/run"), own("/spec"), at);
                }
                // An invocation stops once.
                if !RAISED.contains(&own("/ended/word"))
                    || s.needs.iter().any(|n| n.invocation == invocation)
                {
                    return;
                }
                let run = own("/run");
                let (attempt, delivered) = s.attempts.get(run).copied().unwrap_or_default();
                let open = stopped(repository, detail, &at.1, time);
                s.needs.push(Stopped {
                    open,
                    position: at.0,
                    record: at.1.id.clone(),
                    ended: None,
                    invocation: invocation.to_string(),
                    spec: own("/spec").to_string(),
                    run: run.to_string(),
                    attempt,
                    delivered,
                    stop: own("/ended/word").to_string(),
                    reason: own("/ended/reason").to_string(),
                });
            }
            _ => {}
        }
    }
}

/// Unix milliseconds of an RFC 3339 timestamp from 1970 on. The property-list
/// date is one, and its reader is the one this crate already has.
pub(super) fn unix_ms(timestamp: &str) -> Option<u64> {
    let time: SystemTime = plist::Date::from_xml_format(timestamp).ok()?.into();
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// The entry that opens the item of the `loop` record `detail` is of.
///
/// `time` is the record's timestamp; one that does not read is not sent.
fn stopped(
    repository: &str,
    detail: &Value,
    record: &Cite,
    time: Option<&str>,
) -> Result<Publish, &'static str> {
    if !items::is_ident(&record.id) || !items::is_digest(&record.digest) {
        return Err("no-subject");
    }
    let own = |pointer: &str| text(detail, pointer).unwrap_or_default();
    let mut words = BTreeMap::from([("stop".to_string(), own("/ended/word").to_string())]);
    if let Some(reason) = text(detail, "/ended/reason") {
        words.insert("reason".into(), held(reason, items::is_word));
    }
    let run = own("/run");
    if run != NO_RUN {
        words.insert("run".into(), held(run, items::is_ident));
    }
    let publish = Publish {
        op: Op::Open,
        kind: Kind::LoopStopped,
        repository: repository.to_string(),
        spec: text(detail, "/spec")
            .filter(|s| items::is_ident(s))
            .map(str::to_string),
        source: BTreeMap::from([("invocation".to_string(), own("/invocation").to_string())]),
        subject: record.clone(),
        assignee: assignee(text(detail, "/operator").map(str::to_string)),
        expires: None,
        recorded_at: time.and_then(unix_ms),
        detail: words,
        record: None,
        closes: None,
    };
    let checked = publish.check();
    checked.map(|()| publish).map_err(|_| "unpublishable-field")
}
