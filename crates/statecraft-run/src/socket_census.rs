//! Spec 096 section 3.3: the `socket-census` evidence record.
//!
//! The supervisor takes a census of an attempt's process group immediately
//! before it ends the group, and returns it with the supervision; the caller
//! that records the attempt's outcome appends it here first, so the outcome's
//! chain position follows it. One attempt has at most one.
//!
//! The census itself is the adapter's value (spec 004's crate depends on this
//! one, not the other way), so the record carries it as the detail the
//! adapter serialized, and the fold returns it as written. It is evidence:
//! no fold of an outcome, a candidate or an acceptance reads it.

use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde_json::Value;

/// The subject of a census record.
pub const SUBJECT: &str = "socket-census";

/// Append `census` for `run_id`'s attempt `attempt`, before its outcome.
///
/// # Errors
///
/// The chain could not be appended to.
pub fn record(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    census: Value,
    timestamp: &str,
) -> Result<(), RecordError> {
    chain.append(
        &format!("{run_id}/{attempt}/{SUBJECT}"),
        timestamp,
        &Entry {
            kind: Kind::Evidence,
            run_id: run_id.to_string(),
            attempt,
            subject: SUBJECT.to_string(),
            idempotency_key: None,
            detail: census,
            effect_id: Identity::Absent,
        },
    )
}

/// The census recorded for `run_id`'s attempt `attempt`, or `None`: none was
/// recorded, which `run show` renders `not-recorded`. Were there more than
/// one, the first is the attempt's.
#[must_use]
pub fn of_attempt(entries: &[Entry], run_id: &str, attempt: u32) -> Option<Value> {
    entries
        .iter()
        .find(|e| {
            e.kind == Kind::Evidence
                && e.subject == SUBJECT
                && e.run_id == run_id
                && e.attempt == attempt
        })
        .map(|e| e.detail.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R-3: the record is evidence for its attempt, read back as written,
    /// and an attempt with none reads `None`.
    #[test]
    fn census_r3_the_record_is_evidence_for_its_attempt() {
        let home = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let (mut chain, _) = Chain::open(home.path(), target.path()).unwrap();
        let census = serde_json::json!({ "state": "taken", "entries": [], "group": 7 });
        record(&mut chain, "r", 2, census.clone(), "2026-12-05T00:00:00Z").unwrap();
        let entries = chain.entries();
        assert_eq!(entries[0].kind, Kind::Evidence);
        assert_eq!(entries[0].subject, SUBJECT);
        assert_eq!(of_attempt(&entries, "r", 2), Some(census));
        assert_eq!(of_attempt(&entries, "r", 1), None);
        assert_eq!(of_attempt(&entries, "s", 2), None);
        // No run fold reads it as an attempt: the record alone is none.
        assert!(
            crate::session::runs(&chain)
                .iter()
                .all(|r| r.attempts.is_empty())
        );
    }
}
