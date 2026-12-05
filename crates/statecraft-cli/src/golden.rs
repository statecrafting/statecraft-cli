//! `provider compare <captures-dir> --corpus <corpus-dir>` (spec 052 section
//! 3.4).
//!
//! A binding onto [`statecraft_adapter_claude_code::golden`]: it reads the two
//! directories through that module's loaders, calls [`compare`] once and
//! renders the comparison. It reads no product home and no project, spawns
//! nothing and opens no connection (R-3), so it is dispatched before either
//! is consulted.

use serde_json::{Value, json};
use statecraft_adapter_claude_code::golden::Comparison;
use statecraft_adapter_claude_code::golden::{CaptureSet, Corpus, GoldenError, compare};
use statecraft_adapter_claude_code::qualification::{AppendError, Appended, PairedRecord, append};
use std::path::{Path, PathBuf};

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};

const USAGE: &str = "usage: provider compare <captures-dir> --corpus <corpus-dir>";

fn arguments(rest: &[String]) -> Result<(PathBuf, PathBuf), String> {
    let (mut captures, mut corpus) = (None, None);
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--corpus" if corpus.is_none() => {
                corpus = Some(PathBuf::from(words.next().ok_or(USAGE)?));
            }
            w if !w.starts_with('-') && captures.is_none() => captures = Some(PathBuf::from(w)),
            _ => return Err(USAGE.to_string()),
        }
    }
    match (captures, corpus) {
        (Some(captures), Some(corpus)) => Ok((captures, corpus)),
        _ => Err(USAGE.to_string()),
    }
}

fn refusal(e: &GoldenError) -> Answer<Value> {
    let (exit, kind) = match e {
        GoldenError::Read { .. } => (Exit::Failed, ErrorKind::Io),
        GoldenError::Schema { .. } => (Exit::Refused, ErrorKind::Schema),
        GoldenError::Invalid(_) => (Exit::Refused, ErrorKind::Validation),
        GoldenError::Refused(_) => (Exit::Refused, ErrorKind::Refused),
    };
    Answer::new(json!({}), exit, e.to_string()).with_kind(kind)
}

/// `provider compare`: one version's captures against the goldens.
///
/// Exit 0 when the version is qualifiable, 1 when a scenario diverges
/// unreviewed or is missing, naming them, and 2 when a capture or the corpus
/// cannot be compared at all.
pub fn compare_verb(rest: &[String]) -> Result<Answer<Value>, String> {
    let (captures, corpus) = arguments(rest)?;
    let loaded = Corpus::from_dir(&corpus).and_then(|corpus| {
        let set = CaptureSet::from_dir(&captures)?;
        compare(&corpus, &set)
    });
    let comparison = match loaded {
        Ok(c) => c,
        Err(e) => return Ok(refusal(&e)),
    };
    let mut summary = String::new();
    for row in &comparison.rows {
        let status = serde_json::to_value(row.status).unwrap_or(Value::Null);
        let status = status.as_str().unwrap_or("unknown");
        if row.differing_fields.is_empty() {
            summary.push_str(&format!("{}: {status}\n", row.scenario));
        } else {
            summary.push_str(&format!(
                "{}: {status} ({})\n",
                row.scenario,
                row.differing_fields.join(", ")
            ));
        }
    }
    let exit = if comparison.qualifiable {
        summary.push_str(&format!(
            "provider {} is qualifiable against the goldens",
            comparison.provider_version
        ));
        Exit::Ok
    } else {
        summary.push_str(&format!(
            "provider {} is not qualifiable: {}",
            comparison.provider_version,
            comparison.blocking.join(", ")
        ));
        Exit::Finding
    };
    let value = serde_json::to_value(&comparison).unwrap_or(Value::Null);
    Ok(Answer::new(value, exit, summary))
}

const QUALIFY_USAGE: &str = "usage: provider qualify <captures-dir> --corpus <corpus-dir>";

/// The answer of `provider qualify` (spec 091 section 3.6).
fn qualify_answer(
    result: &str,
    exit: Exit,
    summary: String,
    record: Option<&PairedRecord>,
    blocking: &[String],
    comparison: Option<&Comparison>,
) -> Answer<Value> {
    let mut value = json!({
        "result": result,
        "blocking": blocking,
    });
    if let Some(r) = record {
        value["providerVersion"] = json!(r.provider_version);
        value["adapter"] = json!(r.adapter.adapter);
        value["adapterVersion"] = json!(r.adapter.binary_version);
        value["suiteVersion"] = json!(r.adapter.suite_version);
        value["date"] = json!(r.adapter.date);
    }
    if let Some(c) = comparison {
        value["comparison"] = serde_json::to_value(c).unwrap_or(Value::Null);
    }
    let answer = Answer::new(value, exit, summary);
    match exit {
        Exit::Ok => answer,
        Exit::Failed => answer.with_kind(ErrorKind::Io),
        _ => answer.with_kind(ErrorKind::Refused),
    }
}

/// `provider qualify`: `provider compare`'s comparison, and when the version
/// is qualifiable, one appended record (spec 091).
///
/// Spawns nothing, opens no connection and reads no credential; it refuses
/// inside a run attempt before any other read.
///
/// `inside_attempt` is the caller's reading of the attempt binding: this file
/// names no environment API (spec 052 R-3, held by `provider_compare.rs`).
pub fn qualify_verb(
    rest: &[String],
    home: &Path,
    inside_attempt: bool,
) -> Result<Answer<Value>, String> {
    if inside_attempt {
        return Ok(qualify_answer(
            "inside-run-attempt",
            Exit::Refused,
            "provider qualify is refused inside a run attempt".to_string(),
            None,
            &[],
            None,
        ));
    }
    let (captures, corpus) = arguments(rest).map_err(|_| QUALIFY_USAGE.to_string())?;
    let loaded = Corpus::from_dir(&corpus).and_then(|corpus| {
        let set = CaptureSet::from_dir(&captures)?;
        compare(&corpus, &set)
    });
    let comparison = match loaded {
        Ok(c) => c,
        Err(e) => {
            let exit = match e {
                GoldenError::Read { .. } => Exit::Failed,
                _ => Exit::Refused,
            };
            return Ok(qualify_answer(
                "not-comparable",
                exit,
                e.to_string(),
                None,
                &[],
                None,
            ));
        }
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let date = statecraft_environment::time::rfc3339_utc(now);
    let outcome = append(
        home,
        &comparison,
        statecraft_adapter::manifest::SUITE_VERSION,
        &date,
    );
    let refusal = |result: &str, exit, summary: String, blocking: &[String]| {
        qualify_answer(result, exit, summary, None, blocking, Some(&comparison))
    };
    let found = |word: &str, r: &PairedRecord, summary: String| {
        qualify_answer(word, Exit::Ok, summary, Some(r), &[], Some(&comparison))
    };
    Ok(match outcome {
        Ok(Appended::Qualified(r)) => {
            let summary = format!(
                "provider {} is qualified for {} {} (suite {})",
                r.provider_version,
                r.adapter.adapter,
                r.adapter.binary_version,
                r.adapter.suite_version
            );
            found("qualified", &r, summary)
        }
        Ok(Appended::AlreadyQualified(r)) => {
            let summary = format!(
                "provider {} is already qualified for {} {} (suite {}) since {}",
                r.provider_version,
                r.adapter.adapter,
                r.adapter.binary_version,
                r.adapter.suite_version,
                r.adapter.date
            );
            found("already-qualified", &r, summary)
        }
        Err(AppendError::NotQualifiable(n)) => refusal(
            "not-qualifiable",
            Exit::Refused,
            n.to_string(),
            &n.scenarios,
        ),
        Err(e @ AppendError::Busy(_)) => {
            refusal("qualifications-busy", Exit::Refused, e.to_string(), &[])
        }
        Err(e @ AppendError::Unreadable { .. }) => refusal(
            "qualifications-unreadable",
            Exit::Failed,
            e.to_string(),
            &[],
        ),
        Err(e @ AppendError::NotWritten(_)) => {
            refusal("not-written", Exit::Failed, e.to_string(), &[])
        }
    })
}
