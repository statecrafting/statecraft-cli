//! The chain of spec 125 section 3.5's suites, shared by the fold's and the
//! binary's: records of two runs, of the loop with no run, a halt, and two
//! questions, one answered and one expired.
#![allow(dead_code)]

use serde_json::{Value, json};
use statecraft_run::halt;
use statecraft_run::input::Origin;
use statecraft_run::loop_record::{self, NO_RUN, StepIntent};
use statecraft_run::question::{self, Answer, Decision, EXPIRY_PASSED, HeldCall, Raise};
use statecraft_run::record::{Chain, Entry, Identity, Kind, chain_path};
use std::io::Write;
use std::path::Path;

/// When the questions are raised, in seconds since the Unix epoch.
pub const RAISED: i64 = 1_793_000_000;

/// The timestamp of the record at `position`.
pub fn at(position: usize) -> String {
    format!("2026-12-22T08:00:{position:02}Z")
}

/// The identities of the questions [`populate`] raises.
pub struct Questions {
    pub answered: String,
    pub expired: String,
}

fn raise(chain: &mut Chain, call: &str) -> String {
    let call = HeldCall {
        call: format!("{}.42.{call}", "a".repeat(64)),
        call_digest: "a".repeat(64),
        tool_name: "Bash".into(),
        tool_use_id: format!("toolu_{call}"),
        input_digest: "b".repeat(64),
        input: r#"{"command":"cargo add serde"}"#.into(),
        input_truncated: false,
    };
    let now = at(chain.records().len());
    match question::raise(chain, "asking", 1, &call, RAISED, 1800, &now).unwrap() {
        Raise::Question(id) => id,
        Raise::Defect(why) => panic!("{why}"),
    }
}

/// Append an attempt's intent.
pub fn intent(chain: &mut Chain, run: &str) {
    let position = chain.records().len();
    chain
        .append(
            &format!("{run}/{position}"),
            &at(position),
            &Entry {
                kind: Kind::Intent,
                run_id: run.into(),
                attempt: 1,
                subject: statecraft_run::session::INTENT_SUBJECT.into(),
                idempotency_key: None,
                effect_id: Identity::Absent,
                detail: json!({ "baseCommit": "base" }),
            },
        )
        .unwrap();
}

/// Eight records, each by the entry point that writes it in the product.
pub fn populate(chain: &mut Chain) -> Questions {
    intent(chain, "asking");
    intent(chain, "other");
    let answered = raise(chain, "1");
    let answer = Answer {
        run_id: "asking".into(),
        question_id: answered.clone(),
        decision: Decision::Allow,
        operator: "ada".into(),
        reason: "approved".into(),
        note: None,
        origin: Some(Origin::Cli),
        at: at(3),
        answerer: None,
    };
    question::record_answer(chain, &answer, RAISED + 1, &at(3)).unwrap();
    let expired = raise(chain, "2");
    assert!(question::expire(chain, &expired, EXPIRY_PASSED, &at(5)).unwrap());
    let step = StepIntent {
        invocation: "loop-invocation".into(),
        iteration: 1,
        spec: String::new(),
        run: NO_RUN.into(),
        step: "base".into(),
        selected_by: "land status".into(),
        run_version: 0,
        argv: vec!["land".into(), "status".into()],
        operator: Some("ada".into()),
    };
    loop_record::append_step_intent(chain, &at(6), &step).unwrap();
    halt::halt(
        chain,
        &halt::Request {
            scopes: &[],
            operator: "ada",
            reason: "maintenance",
            at: &at(7),
        },
    )
    .unwrap();
    assert_eq!(chain.records().len(), 8);
    Questions { answered, expired }
}

/// One chain line and its hash, for a payload the chain's own appender would
/// not write: the hash is over the key-sorted compact JSON without it.
pub fn line(id: &str, timestamp: &str, previous: &str, payload: &Value) -> (String, String) {
    let mut record: std::collections::BTreeMap<&str, Value> = [
        ("id", json!(id)),
        ("timestamp", json!(timestamp)),
        ("previous_record_hash", json!(previous)),
        ("payload", payload.clone()),
    ]
    .into();
    let digest = statecraft_environment::digest::digest_bytes(
        serde_json::to_string(&record).unwrap().as_bytes(),
    );
    let hash = format!("sha256:{digest}");
    record.insert("record_hash", json!(hash));
    (
        format!("{}\n", serde_json::to_string(&record).unwrap()),
        hash,
    )
}

/// Append a record whose hashes hold and whose payload is no entry, as a
/// later build could write one.
pub fn append_undecodable(home: &Path, target: &Path) {
    let (chain, _) = Chain::read(home, target).unwrap();
    let (line, _) = line(
        "later-build",
        &at(chain.records().len()),
        &chain.records().last().unwrap().record_hash,
        &json!({ "kind": "a-kind-of-a-later-build" }),
    );
    write_bytes(home, target, line.as_bytes());
    // The reader verifies the links, so a wrong digest fails here.
    let (chain, _) = Chain::read(home, target).unwrap();
    assert_eq!(chain.entries().len() + 1, chain.records().len());
}

/// Append raw bytes to the chain file: a torn tail, where they end no line.
pub fn write_bytes(home: &Path, target: &Path, bytes: &[u8]) {
    std::fs::OpenOptions::new()
        .append(true)
        .open(chain_path(home, target))
        .unwrap()
        .write_all(bytes)
        .unwrap();
}
