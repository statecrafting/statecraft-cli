//! Spec 129's question items over real records: the publisher's fold reads
//! what `record events --json` of this binary answers for questions the
//! product's own entry points recorded.
#![cfg(unix)]

#[path = "../../statecraft-run/tests/support/record_events_fixture.rs"]
mod fixture;
#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::Fixture;
use serde_json::{Value, json};
use statecraft_host::publish::{self, Cursor, End};
use statecraft_host::state::{Reader, Reason};
use statecraft_hosted::items::Cite;
use statecraft_run::question::{self, HeldCall};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use std::collections::BTreeMap;
use std::path::Path;

struct Binary<'a>(&'a Fixture);

impl Reader for Binary<'_> {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        panic!("publishing does not read the last input")
    }
    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.0.cli(&args);
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        match envelope["exitCode"].as_i64() {
            Some(0 | 1) => Ok(envelope["report"].clone()),
            _ => Err("verb-refused"),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        Ok(None)
    }
}

fn append(chain: &mut Chain, kind: Kind, subject: &str, detail: Value) {
    let position = chain.records().len();
    let entry = Entry {
        kind,
        run_id: "080-asks".into(),
        attempt: 1,
        subject: subject.into(),
        idempotency_key: None,
        effect_id: Identity::Absent,
        detail,
    };
    chain
        .append(
            &format!("080-asks/{position}"),
            &fixture::at(position),
            &entry,
        )
        .unwrap();
}

#[test]
fn the_publisher_reads_the_products_own_question_records() {
    let f = Fixture::new(None);
    let mut chain = f.chain();
    fixture::populate(&mut chain);
    append(
        &mut chain,
        Kind::Intent,
        "prepare-workspace",
        json!({ "baseCommit": "base", "workOrder": { "operator": "ada" },
            "contract": { "state": "resolved", "request": { "specs": ["080-asks"] } } }),
    );
    let call = HeldCall {
        call: "c".into(),
        call_digest: "a".repeat(64),
        tool_name: "Write".into(),
        tool_use_id: "toolu_9".into(),
        input_digest: "c".repeat(64),
        input: r#"{"file_path":"/etc/private"}"#.into(),
        input_truncated: false,
    };
    let now = fixture::at(9);
    question::raise(
        &mut chain,
        "080-asks",
        1,
        &call,
        fixture::RAISED,
        1800,
        &now,
    )
    .unwrap();

    let read = |cursor: Option<&Cursor>| {
        publish::read(&Binary(&f), &"ab".repeat(32), &f.root(), cursor).unwrap()
    };
    let cite = |chain: &Chain, n: usize| Cite {
        id: chain.records()[n].id.clone(),
        digest: chain.records()[n].record_hash.clone(),
    };
    let fold = read(None);
    let ended: Vec<_> = fold.questions.iter().map(|q| q.ended.clone()).collect();
    assert_eq!(
        ended,
        [
            Some((3, cite(&chain, 3), End::Answered)),
            Some((5, cite(&chain, 5), End::Expired)),
            None,
        ]
    );
    let now = fixture::RAISED as u64;
    let send = publish::compare(&fold, &BTreeMap::new(), false, now).send;
    assert_eq!(send.len(), 1);
    let sent = serde_json::to_value(&send[0]).unwrap();
    assert_eq!(
        sent,
        json!({
            "op": "open", "kind": "question", "repository": "ab".repeat(32), "spec": "080-asks",
            "source": { "run": "080-asks", "attempt": "1", "question": "question-000003" },
            "subject": { "id": chain.records()[9].id, "digest": chain.records()[9].record_hash },
            "assignee": "ada", "expires": (fixture::RAISED + 1800) * 1000,
            "detail": { "tool": "Write", "inputDigest": format!("sha256:{}", "c".repeat(64)) },
        })
    );

    // The attempt ends with the question open: its outcome withdraws it.
    let cursor = fold.head.unwrap();
    let outcome = json!({ "outcome": "interrupted" });
    append(&mut chain, Kind::Outcome, "attempt", outcome);
    let fold = read(Some(&cursor));
    assert!(fold.continues);
    let open = BTreeMap::from([(send[0].key(), send[0].clone())]);
    let close = publish::compare(&fold, &open, false, now).send;
    assert_eq!(close.len(), 1);
    assert_eq!(
        serde_json::to_value(&close[0]).unwrap()["op"],
        json!("withdraw")
    );
    assert_eq!(close[0].record, Some(cite(&chain, 10)));
    // A cursor whose hash another record holds is told apart.
    let foreign = Cursor {
        position: 0,
        record_hash: cursor.record_hash,
    };
    assert!(!read(Some(&foreign)).continues);
}
