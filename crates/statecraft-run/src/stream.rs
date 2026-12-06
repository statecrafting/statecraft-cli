//! The `provider-stream` evidence record (spec 102 section 3.2).
//!
//! The supervisor keeps an attempt's provider stream in its launch-record
//! directory and appends this record naming the file's length and digest. A
//! reader decides from the record whether a stream is there and whether the
//! file still matches it. Retention is evidence: nothing here changes an
//! attempt's outcome, candidate or acceptance.

use crate::record::{Chain, Entry, Identity, Kind, RecordError};
use serde::{Deserialize, Serialize};

/// The evidence subject.
pub const SUBJECT: &str = "provider-stream";

/// What the supervisor recorded about an attempt's stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Retention {
    /// `retained`: the stream and the prompt are in the launch records.
    Retained {
        /// The stream file's length in bytes.
        length: u64,
        /// Its SHA-256, lowercase hex.
        digest: String,
        /// The lines the supervisor read, blank ones included; a last line
        /// without a newline counts.
        lines: u64,
        /// Of those, the lines it drained and did not decode: blank lines, an
        /// oversized line, and output after the terminal event.
        undecoded_lines: u64,
        /// The prompt file's length in bytes (spec 102 section 5,
        /// 2026-12-06).
        prompt_length: u64,
        /// Its SHA-256, lowercase hex.
        prompt_digest: String,
    },
    /// `not-retained`: the stream could not be kept; the attempt's outcome is
    /// unchanged.
    NotRetained {
        /// Why.
        reason: String,
    },
}

/// Append the record for an attempt.
///
/// # Errors
///
/// [`RecordError`] when the chain could not be written.
pub fn record(
    chain: &mut Chain,
    run_id: &str,
    attempt: u32,
    retention: &Retention,
    timestamp: &str,
) -> Result<(), RecordError> {
    let entry = Entry {
        kind: Kind::Evidence,
        run_id: run_id.to_string(),
        attempt,
        subject: SUBJECT.to_string(),
        idempotency_key: None,
        detail: serde_json::to_value(retention).unwrap_or_default(),
        effect_id: Identity::Absent,
    };
    let position = chain.records().len();
    chain.append(
        &format!("{run_id}/{attempt}/{SUBJECT}/{position}"),
        timestamp,
        &entry,
    )
}

/// The latest `provider-stream` record of an attempt, or `None` for an
/// attempt that has none (every attempt before spec 102, and one that spawned
/// nothing). A record that does not read is an error, never an absent one.
///
/// # Errors
///
/// What did not read.
pub fn fold(chain: &Chain, run_id: &str, attempt: u32) -> Result<Option<Retention>, String> {
    let Some(entry) = chain.entries().into_iter().rfind(|e| {
        e.kind == Kind::Evidence
            && e.subject == SUBJECT
            && e.run_id == run_id
            && e.attempt == attempt
    }) else {
        return Ok(None);
    };
    serde_json::from_value(entry.detail)
        .map(Some)
        .map_err(|e| format!("the provider-stream record of attempt {attempt} does not read: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r1_a_record_is_read_back_and_an_attempt_without_one_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("t");
        std::fs::create_dir(&target).unwrap();
        let (mut chain, _) = Chain::open(dir.path(), &target).unwrap();
        assert_eq!(fold(&chain, "r", 1).unwrap(), None);
        let kept = Retention::Retained {
            length: 3,
            digest: "d".into(),
            lines: 1,
            undecoded_lines: 0,
            prompt_length: 1,
            prompt_digest: "p".into(),
        };
        record(&mut chain, "r", 1, &kept, "2026-12-06T00:00:00Z").unwrap();
        assert_eq!(fold(&chain, "r", 1).unwrap(), Some(kept));
        assert_eq!(fold(&chain, "r", 2).unwrap(), None);
        let lost = Retention::NotRetained {
            reason: "disk full".into(),
        };
        record(&mut chain, "r", 2, &lost, "2026-12-06T00:00:00Z").unwrap();
        assert_eq!(fold(&chain, "r", 2).unwrap(), Some(lost));
        let words: Vec<String> = chain
            .entries()
            .into_iter()
            .filter(|e| e.subject == SUBJECT)
            .map(|e| e.detail["state"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(words, ["retained", "not-retained"]);
    }
}
