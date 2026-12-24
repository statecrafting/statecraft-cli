//! Section 3.3's moved line of a run that landed: a `loop` record ending
//! `done`, and the `delivery` record of the run's pull request merged.
//!
//! Of a person's act only its kind is read, never its record.

use super::stopped::{NO_RUN, unix_ms};
use super::{Cite, Fold, held, text};
use serde_json::Value;
use statecraft_hosted::items;
use statecraft_hosted::moves::Landed;
use std::collections::BTreeMap;

/// How long the hub keeps a closed item, seconds, and so how old a line a
/// replay sends again (section 3.5 R-5 step 2).
pub const RETENTION_SECS: u64 = 30 * 24 * 3600;

/// The most lines a replay sends again for one repository (section 3.7).
pub const MAX_LINES: usize = 2000;

/// A run that landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The line, or the word it is refused under.
    pub line: Result<Landed, &'static str>,
    /// Its `loop` record's position.
    pub position: u64,
    /// That record's identity.
    pub record: String,
    /// That record's time, Unix milliseconds, where it reads.
    at: Option<u64>,
}

/// What the records say of runs that landed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lines {
    /// Every one, in the order recorded.
    pub all: Vec<Line>,
    /// Each run's latest record of its pull request merged.
    merged: BTreeMap<String, Cite>,
}

impl Lines {
    /// The lines to send after the one at `sent`, oldest first, and how many
    /// more there are than are sent. With none sent, as when a replay
    /// starts, a line the hub would no longer keep at `now`, Unix seconds, is
    /// passed over.
    pub(super) fn owed(&self, sent: Option<u64>, now: u64) -> (Vec<(u64, Landed)>, usize) {
        let kept = |l: &&Line| match sent {
            Some(sent) => l.position > sent,
            None => {
                l.at.is_none_or(|at| at / 1000 >= now.saturating_sub(RETENTION_SECS))
            }
        };
        let mut owed: Vec<_> = self
            .all
            .iter()
            .filter(kept)
            .filter_map(|l| Some((l.position, l.line.clone().ok()?)))
            .collect();
        let over = match sent {
            Some(_) => 0,
            None => owed.len().saturating_sub(MAX_LINES),
        };
        owed.drain(..over);
        (owed, over)
    }
}

impl Fold {
    /// Fold one record this line reads: `of` is its kind and its subject.
    pub(super) fn take_landed(
        &mut self,
        repository: &str,
        of: (&str, &str),
        run: &str,
        detail: &Value,
        (position, record): &(u64, Cite),
        time: Option<&str>,
    ) {
        let own = |pointer: &str| text(detail, pointer).unwrap_or_default();
        match of {
            ("evidence", "delivery") if own("/effect") == "end" && own("/state") == "merged" => {
                self.landed.merged.insert(run.to_string(), record.clone());
            }
            ("evidence", "loop") if own("/ended/word") == "done" && own("/run") != NO_RUN => {
                let merged = self.landed.merged.get(own("/run"));
                self.landed.all.push(Line {
                    line: landed(repository, detail, record, merged),
                    position: *position,
                    record: record.id.clone(),
                    at: time.and_then(unix_ms),
                });
            }
            _ => {}
        }
    }
}

fn landed(
    repository: &str,
    detail: &Value,
    record: &Cite,
    merged: Option<&Cite>,
) -> Result<Landed, &'static str> {
    const FIELD: &str = "unpublishable-field";
    let land = merged.ok_or("no-subject")?;
    // Without the list, nothing says that no person acted.
    let acts = detail.get("humanActs").and_then(Value::as_array);
    let mut human_acts: Vec<String> = Vec::new();
    for act in acts.ok_or(FIELD)? {
        let kind = held(text(act, "/kind").unwrap_or_default(), items::is_word);
        if !human_acts.contains(&kind) {
            human_acts.push(kind);
        }
    }
    let line = Landed {
        repository: repository.to_string(),
        run: text(detail, "/run").unwrap_or_default().to_string(),
        loop_record: record.clone(),
        land: land.clone(),
        human_acts,
    };
    line.check().map(|()| line).map_err(|member| match member {
        "loop" | "land" => "no-subject",
        _ => FIELD,
    })
}
