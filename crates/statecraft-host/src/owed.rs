//! The acts the host still owes the hub an answer for (spec 189).
//!
//! `run answer`, `halt` and `resume` exit 0 when they only queue a change for
//! the supervisor of a live run, which can still refuse it. So a relayed act
//! of those verbs is written to [`FILE`] before its verb runs, and answered
//! once the repository's own record says what became of it. The file is what a
//! restarted worker goes on from; the worker's lock is the one it is written
//! under.

use crate::dir::HostDir;
use crate::publish::{self, Cursor};
use crate::state::Reader;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use statecraft_hosted::hub::{Acked, Delivery, Outcome};
use std::collections::BTreeMap;

/// The file, beside [`crate::relay::ANSWERED`].
pub const FILE: &str = "acts-pending";

/// The largest file read or written. An act that would not fit is refused as
/// one that cannot be recorded.
const MAX: u64 = 1 << 20;

/// The act kinds whose verb can queue (section 3.4 rule 1).
pub fn can_queue(kind: &str) -> bool {
    matches!(
        kind,
        "call.allow" | "call.deny" | "repository.halt" | "repository.resume"
    )
}

/// An answer as it is kept until the hub has taken it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

/// One act owed. It holds no note and no operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    /// The act's id.
    pub act_id: String,
    /// The delivery it came in.
    pub delivery_id: String,
    /// When that delivery expires, Unix milliseconds.
    pub expires: u64,
    /// The act's kind.
    pub kind: String,
    /// The cell it came from, the only one its answer is sent to.
    pub origin: String,
    /// The assurance word its reason ends with, for a granting act.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance: Option<String>,
    /// The project's root; none for an act refused before one was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The run, for an answer to a question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The question, for an answer to one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    /// The record's head before the verb ran; none for an empty record, or
    /// one whose head could not be read, which is then read from its start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Cursor>,
    /// The answer, once known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answer: Option<Answer>,
}

impl Entry {
    /// An act no answer is known for.
    pub fn new(act_id: &str, kind: &str, origin: &str, d: &Delivery) -> Entry {
        Entry {
            act_id: act_id.to_string(),
            delivery_id: d.delivery_id.clone(),
            expires: d.expires,
            kind: kind.to_string(),
            origin: origin.to_string(),
            assurance: None,
            project: None,
            run: None,
            question: None,
            head: None,
            answer: None,
        }
    }

    /// The answer, if one is known.
    pub fn answer(&self) -> Option<Acked> {
        let a = self.answer.as_ref()?;
        let reason = a.reason.as_deref().unwrap_or_default();
        Some(Acked::new(&self.delivery_id, a.outcome, reason))
    }

    /// Give the act its answer.
    pub fn answered(&mut self, answer: &Acked) {
        self.answer = Some(Answer {
            outcome: answer.outcome(),
            reason: answer.reason().map(str::to_string),
        });
    }
}

/// The text the worker ends an act's reason with (spec 121 section 3.6 rules
/// 1 and 4), and by which its record is known.
pub fn mark(act_id: &str, origin: &str, assurance: Option<&str>) -> String {
    let mut mark = format!("relayed {act_id} from {origin}");
    if let Some(word) = assurance {
        mark.push_str(" assurance ");
        mark.push_str(word);
    }
    mark
}

/// The acts owed, as the file holds them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owed {
    acts: Vec<Entry>,
}

impl Owed {
    /// Read the file; an absent one owes nothing.
    pub fn read(dir: &HostDir) -> Result<Owed, String> {
        match crate::read_owner_only(&dir.file(FILE), MAX)? {
            None => Ok(Owed::default()),
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("{FILE} is malformed: {e}"))
            }
        }
    }

    fn write(&self, dir: &HostDir) -> std::io::Result<()> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX {
            return Err(std::io::Error::other("too many acts are owed"));
        }
        crate::write_owner_only(&dir.file(FILE), &bytes)
    }

    /// The entry of this act under this delivery.
    pub fn find(&self, act_id: &str, delivery_id: &str) -> Option<&Entry> {
        self.acts
            .iter()
            .find(|e| e.act_id == act_id && e.delivery_id == delivery_id)
    }

    /// Keep `entry`, in place of the one this act had.
    pub fn keep(&mut self, dir: &HostDir, entry: Entry) -> std::io::Result<()> {
        self.acts.retain(|e| e.act_id != entry.act_id);
        self.acts.push(entry);
        self.write(dir)
    }
}

/// The hub took these answers: their acts are no longer owed. A file that
/// cannot be read or written keeps them, and the hub is told again, which it
/// keeps once per delivery.
pub fn taken<'a>(dir: &HostDir, origin: &str, answers: impl IntoIterator<Item = &'a Acked>) {
    let ids: Vec<&str> = answers.into_iter().map(Acked::delivery_id).collect();
    if ids.is_empty() {
        return;
    }
    let Ok(mut owed) = Owed::read(dir) else {
        return;
    };
    let before = owed.acts.len();
    owed.acts
        .retain(|e| e.origin != origin || !ids.contains(&e.delivery_id.as_str()));
    if owed.acts.len() != before {
        let _ = owed.write(dir);
    }
}

/// The head of the record at `root`, to look on from.
pub fn head(reader: &dyn Reader, root: &str) -> Option<Cursor> {
    let page = reader
        .report(&["record", "events", root, "--limit", "1"])
        .ok()?;
    serde_json::from_value(page.get("head")?.clone()).ok()
}

/// Look for the fate of each act owed to `origin` (sections 3.2 and 3.3), and
/// answer every one the hub has not taken whose fate is known. What is found
/// is in the file before it is answered here. An act whose delivery has
/// expired is looked for once more and then dropped (section 5 item 1).
///
/// One read runs per repository with an act of unknown fate. `stopped` says
/// that a stop ended a read, which then says nothing: the file stays as it is.
pub fn look(
    dir: &HostDir,
    reader: &dyn Reader,
    origin: &str,
    now: u64,
    stopped: impl Fn() -> bool,
) -> Vec<Acked> {
    let Ok(mut owed) = Owed::read(dir) else {
        return Vec::new();
    };
    let before = owed.clone();
    let mut unknown: BTreeMap<String, Vec<&mut Entry>> = BTreeMap::new();
    for e in &mut owed.acts {
        if e.origin == origin
            && e.answer.is_none()
            && let Some(root) = e.project.clone()
        {
            unknown.entry(root).or_default().push(e);
        }
    }
    for (root, entries) in unknown {
        fates(reader, &root, entries);
        if stopped() {
            return Vec::new();
        }
    }
    let answers = owed
        .acts
        .iter()
        .filter(|e| e.origin == origin)
        .filter_map(Entry::answer)
        .collect();
    owed.acts.retain(|e| e.expires > now.saturating_mul(1000));
    // An answer that could not be kept is still sent; without it a restart
    // looks again and finds the same.
    if owed != before {
        let _ = owed.write(dir);
    }
    answers
}

/// What the record says of one act so far.
struct Search<'a> {
    entry: &'a mut Entry,
    mark: String,
    /// Past the head noted, on the chain it was noted on.
    begun: bool,
    /// The question stands in what was read, so an outcome of its run that
    /// follows is its attempt's.
    raised: bool,
    fate: Option<Fate>,
}

/// Section 3.2's rows that decide, the first that holds first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fate {
    Recorded,
    StaleHalt,
    NotOpen,
    AttemptEnded,
}

/// Read the record at `root` and answer each entry it decides. A record that
/// cannot be read to its end, or that does not continue from an entry's head,
/// decides nothing for it.
fn fates(reader: &dyn Reader, root: &str, entries: Vec<&mut Entry>) {
    // From the earliest head; none is the start, and sorts first.
    let from = entries
        .iter()
        .map(|e| e.head.clone())
        .min_by_key(|h| h.as_ref().map(|c| c.position))
        .flatten();
    let mut searches: Vec<Search<'_>> = entries
        .into_iter()
        .map(|entry| Search {
            mark: mark(&entry.act_id, &entry.origin, entry.assurance.as_deref()),
            begun: entry.head == from,
            raised: entry.head.is_some(),
            fate: None,
            entry,
        })
        .collect();
    let read = publish::events(reader, root, from, |at, event| {
        for s in &mut searches {
            if s.begun {
                s.take(event);
            } else {
                s.begun = s.entry.head.as_ref() == Some(at);
            }
        }
        Some(())
    });
    if read.is_err() {
        return;
    }
    for s in searches {
        let id = &s.entry.delivery_id;
        let answer = match s.fate {
            None => continue,
            Some(Fate::Recorded) => Acked::new(id, Outcome::Ok, ""),
            Some(Fate::StaleHalt) => Acked::new(id, Outcome::Refused, "stale-halt"),
            Some(Fate::NotOpen) => Acked::new(id, Outcome::Refused, "question-not-open"),
            Some(Fate::AttemptEnded) => Acked::new(id, Outcome::Refused, "attempt-ended"),
        };
        s.entry.answered(&answer);
    }
}

impl Search<'_> {
    /// One record. A record that does not decode is nobody's.
    fn take(&mut self, event: &Value) {
        let text = |at: &str| event.pointer(at).and_then(Value::as_str);
        let (Some(kind), Some(subject)) = (text("/entry/kind"), text("/entry/subject")) else {
            return;
        };
        let detail = event.pointer("/entry/detail").unwrap_or(&Value::Null);
        // The end of the reason and no other part: a note stands before it
        // and can quote another act's (section 3.2 rule 1).
        let own = text("/entry/detail/reason").is_some_and(|r| r.ends_with(&self.mark));
        let question = self.entry.question.as_deref();
        let its = |id: Option<&str>| question.is_some() && id == question;
        let fate = match (kind, subject) {
            ("evidence", "question") => {
                self.raised |= its(text("/entry/detail/id"));
                None
            }
            ("evidence", "question-answer") if question.is_some() && own => Some(Fate::Recorded),
            ("evidence", "question-answer") if its(text("/entry/detail/questionId")) => {
                Some(Fate::NotOpen)
            }
            ("evidence", "question-state")
                if its(text("/entry/detail/id"))
                    && text("/entry/detail/state") == Some("expired") =>
            {
                Some(Fate::NotOpen)
            }
            (_, "halt" | "resume") if question.is_none() && own => Some(Fate::Recorded),
            ("evidence", "halt-request-stale") if question.is_none() && own => {
                Some(Fate::StaleHalt)
            }
            // A run has one live attempt at a time, so the first outcome after
            // the question is its attempt's.
            of if self.raised
                && question.is_some()
                && text("/entry/run_id") == self.entry.run.as_deref()
                && publish::ends_attempt(of, detail) =>
            {
                Some(Fate::AttemptEnded)
            }
            _ => None,
        };
        self.fate = match (self.fate, fate) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}
