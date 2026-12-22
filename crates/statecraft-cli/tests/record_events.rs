//! Spec 125 section 3.5 through the binary: `record events`, and that it
//! changes no byte of the target or the product home.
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
use statecraft_run::record::{Chain, chain_path};
use std::path::{Path, PathBuf};

fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    fn walk(path: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.push((path.clone(), None));
                walk(&path, out);
            } else {
                out.push((path.clone(), Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort();
    out
}

/// `record events <root> <rest...> --json`: its exit and its envelope. Every
/// call asserts the target and the home are byte-identical after it.
fn events(f: &Fixture, rest: &[&str]) -> (i32, Value) {
    let root = f.root();
    let mut args = vec!["record", "events", root.as_str()];
    args.extend(rest);
    args.push("--json");
    // Constructing the command prepares the fixture's token first.
    let mut command = f.command(&args);
    let before = (tree(f.home.path()), tree(f.target.path()));
    let out = command.output().unwrap();
    assert_eq!(
        before,
        (tree(f.home.path()), tree(f.target.path())),
        "{args:?} changed a file"
    );
    let envelope =
        json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {out:?}"));
    assert_eq!(envelope["verb"], "record.events");
    (out.status.code().unwrap(), envelope)
}

fn spelled(cursor: &Value) -> String {
    format!(
        "{}:{}",
        cursor["position"],
        cursor["recordHash"].as_str().unwrap()
    )
}

fn cursor(chain: &Chain, position: usize) -> Value {
    json!({ "position": position, "recordHash": chain.records()[position].record_hash })
}

/// A chain longer than the limit pages to its head by `next`; the first page
/// has exactly the members section 3.5 shows; and every record is there: two
/// runs', the loop's with no run, and the halt's.
#[test]
fn record_events_pages_the_whole_chain_and_writes_nothing() {
    let f = Fixture::new(None);
    fixture::populate(&mut f.chain());
    let chain = f.chain();
    let mut after: Option<String> = None;
    let mut seen = Vec::new();
    loop {
        let mut rest = vec!["--limit", "3"];
        if let Some(after) = &after {
            rest.extend(["--after", after.as_str()]);
        }
        let (code, envelope) = events(&f, &rest);
        assert_eq!(code, 0, "{envelope}");
        let report = &envelope["report"];
        assert_eq!(
            report.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["after", "events", "head", "more", "next", "tornTail"]
        );
        assert_eq!(report["head"], cursor(&chain, 7));
        assert_eq!(report["tornTail"], Value::Null);
        assert_eq!(
            report["after"],
            seen.len()
                .checked_sub(1)
                .map_or(Value::Null, |last| cursor(&chain, last))
        );
        seen.extend(report["events"].as_array().unwrap().iter().cloned());
        assert_eq!(report["next"], cursor(&chain, seen.len() - 1));
        assert_eq!(report["more"], seen.len() < 8);
        if seen.len() >= 8 {
            break;
        }
        after = Some(spelled(&report["next"]));
    }
    let expected: Vec<Value> = chain
        .records()
        .iter()
        .enumerate()
        .map(|(position, r)| {
            json!({ "position": position, "recordHash": r.record_hash, "id": r.id,
                "at": r.timestamp, "entry": chain.entries()[position] })
        })
        .collect();
    assert_eq!(seen, expected);
    let of = |member: &str| -> Vec<String> {
        seen.iter()
            .map(|e| e["entry"][member].as_str().unwrap().to_string())
            .collect()
    };
    for run in ["asking", "other", "none"] {
        assert!(
            of("run_id").iter().any(|r| r == run),
            "no record of {run:?}"
        );
    }
    for subject in ["loop-step", "halt"] {
        assert!(of("subject").iter().any(|s| s == subject), "no {subject}");
    }
    // Without a limit, one answer holds it all.
    let (_, all) = events(&f, &[]);
    assert_eq!(all["report"]["events"], json!(expected));
}

/// Spec 129 cites a question's record, the record of its answer and the
/// record of its expiry by identity and hash: each is answered with them.
#[test]
fn record_events_answers_a_question_its_answer_and_its_expiry_by_hash() {
    let f = Fixture::new(None);
    let questions = fixture::populate(&mut f.chain());
    let chain = f.chain();
    let (_, envelope) = events(&f, &[]);
    let events = envelope["report"]["events"].as_array().unwrap();
    let find = |subject: &str, member: &str, question: &str| -> &Value {
        events
            .iter()
            .find(|e| e["entry"]["subject"] == subject && e["entry"]["detail"][member] == question)
            .unwrap_or_else(|| panic!("no {subject} record of {question}"))
    };
    let asked = find("question", "id", &questions.answered);
    let answer = find("question-answer", "questionId", &questions.answered);
    let expired = find("question-state", "id", &questions.expired);
    find("question", "id", &questions.expired);
    assert_eq!(asked["entry"]["run_id"], "asking");
    assert_eq!(asked["entry"]["attempt"], 1);
    assert_eq!(answer["entry"]["detail"]["decision"], "allow");
    assert_eq!(expired["entry"]["detail"]["state"], "expired");
    for event in [asked, answer, expired] {
        let record = &chain.records()[event["position"].as_u64().unwrap() as usize];
        assert_eq!(event["recordHash"], record.record_hash);
        assert_eq!(event["id"], record.id);
        assert_eq!(event["entry"], record.payload);
    }
}

#[test]
fn record_events_refuses_a_mismatched_and_an_ahead_cursor() {
    let f = Fixture::new(None);
    fixture::populate(&mut f.chain());
    let chain = f.chain();
    let wrong = json!({ "position": 2, "recordHash": chain.records()[3].record_hash });
    let (code, envelope) = events(&f, &["--after", &spelled(&wrong)]);
    assert_eq!(code, 2, "{envelope}");
    let error = &envelope["error"];
    assert_eq!(error["kind"], "refused");
    assert_eq!(error["details"]["reason"], "cursor-mismatch");
    assert_eq!(error["details"]["cursor"], wrong);
    assert_eq!(error["details"]["found"], cursor(&chain, 2));
    let message = error["message"].as_str().unwrap();
    for position in [2, 3] {
        assert!(message.contains(&chain.records()[position].record_hash));
    }

    let ahead = json!({ "position": 8, "recordHash": chain.records()[7].record_hash });
    let (code, envelope) = events(&f, &["--after", &spelled(&ahead)]);
    assert_eq!(code, 2, "{envelope}");
    let details = &envelope["error"]["details"];
    assert_eq!(details["reason"], "cursor-ahead");
    assert_eq!(details["cursor"], ahead);
    assert_eq!(details["head"], cursor(&chain, 7));
}

#[test]
fn record_events_usage_unregistered_and_unreadable_exits() {
    let f = Fixture::new(None);
    fixture::populate(&mut f.chain());
    let good = spelled(&cursor(&f.chain(), 0));
    for rest in [
        vec!["--after", "3"],
        vec!["--after", "3:abc"],
        vec!["--after"],
        vec!["--after", &good, "--after", &good],
        vec!["--limit", "0"],
        vec!["--limit", "10001"],
        vec!["--limit", "-1"],
        vec!["--limit", "many"],
        vec!["--limit"],
        vec!["--limit", "1", "--limit", "1"],
        vec!["--since", "1"],
        vec!["extra"],
    ] {
        let (code, envelope) = events(&f, &rest);
        assert_eq!(code, 3, "{rest:?}: {envelope}");
        assert_eq!(envelope["error"]["kind"], "usage");
    }
    assert_eq!(f.cli(&["record", "events"]).status.code(), Some(3));
    for limit in ["1", "10000"] {
        assert_eq!(events(&f, &["--limit", limit]).0, 0);
    }
    let other = tempfile::tempdir().unwrap();
    let unregistered = other.path().to_str().unwrap();
    let out = f.cli(&["record", "events", unregistered, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");

    // A chain whose links do not hold is not read past.
    let path = chain_path(f.home.path(), f.target.path());
    let bytes = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, bytes.replacen("maintenance", "maintenancE", 1)).unwrap();
    assert_eq!(events(&f, &[]).0, 4);
}

/// The default limit is 1000 records.
#[test]
fn record_events_answers_a_thousand_by_default() {
    let f = Fixture::new(None);
    // Written in one piece: a durable append each would take minutes.
    let mut lines = String::new();
    let mut previous = "statecraft:fixture".to_string();
    for position in 0..1001 {
        let (line, hash) = fixture::line(
            &format!("r/{position}"),
            &fixture::at(0),
            &previous,
            &json!({ "kind": "accounting", "run_id": "r", "attempt": 1, "subject": "s",
                "detail": null }),
        );
        lines.push_str(&line);
        previous = hash;
    }
    drop(f.chain());
    std::fs::write(chain_path(f.home.path(), f.target.path()), lines).unwrap();
    let (code, envelope) = events(&f, &[]);
    assert_eq!(code, 0, "{envelope}");
    let report = &envelope["report"];
    assert_eq!(report["events"].as_array().unwrap().len(), 1000);
    assert_eq!(report["next"]["position"], 999);
    assert_eq!(report["head"]["position"], 1000);
    assert_eq!(report["more"], true);
    let (_, last) = events(&f, &["--after", &spelled(&report["next"])]);
    assert_eq!(last["report"]["events"].as_array().unwrap().len(), 1);
    assert_eq!(last["report"]["more"], false);
}

/// An undecodable record is marked and never stepped over; a torn tail is
/// reported by offset and length and left where it is.
#[test]
fn record_events_marks_an_undecodable_record_and_a_torn_tail() {
    let f = Fixture::new(None);
    fixture::populate(&mut f.chain());
    fixture::append_undecodable(f.home.path(), f.target.path());
    let path = chain_path(f.home.path(), f.target.path());
    let complete = std::fs::metadata(&path).unwrap().len();
    fixture::write_bytes(f.home.path(), f.target.path(), b"{\"partial\":");
    let chain = Chain::read(f.home.path(), f.target.path()).unwrap().0;
    let (code, envelope) = events(&f, &["--after", &spelled(&cursor(&chain, 7))]);
    assert_eq!(code, 0, "{envelope}");
    let report = &envelope["report"];
    assert_eq!(
        report["events"],
        json!([{ "position": 8, "recordHash": chain.records()[8].record_hash,
            "id": "later-build", "at": fixture::at(8), "entry": null, "undecodable": true }])
    );
    assert_eq!(report["next"], cursor(&chain, 8));
    assert_eq!(report["head"], cursor(&chain, 8));
    assert_eq!(
        report["tornTail"],
        json!({ "offset": complete, "bytes": 11 })
    );
    let human = f.cli(&["record", "events", &f.root()]);
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(text.contains("1 of them do not decode"), "{text}");
    assert!(text.contains("torn tail: 11 byte(s)"), "{text}");
}

/// A repository with no record yet: no cursor, and no file is created for it.
#[test]
fn record_events_of_an_empty_chain_creates_nothing() {
    let f = Fixture::new(None);
    let (code, envelope) = events(&f, &[]);
    assert_eq!(code, 0, "{envelope}");
    assert_eq!(
        envelope["report"],
        json!({ "after": null, "events": [], "next": null, "head": null, "more": false,
            "tornTail": null })
    );
    assert!(!chain_path(f.home.path(), f.target.path()).exists());
}

/// It takes no lock: it answers while a writer holds the repository's, and
/// (spec 040) the operation called in process answers the verb's bytes.
#[test]
fn record_events_answers_beside_a_writer_and_as_the_library_does() {
    use statecraft_cli::application::{Context, process_clock, record_events};
    use statecraft_cli::commands::Verb;
    use statecraft_cli::render::Format;
    let f = Fixture::new(None);
    fixture::populate(&mut f.chain());
    let held = statecraft_run::lock::try_acquire(f.home.path(), f.target.path()).unwrap();
    let registry = statecraft_environment::registry::Registry::read(f.home.path()).unwrap();
    let clock = process_clock();
    let ctx = Context {
        home: f.home.path(),
        registry: &registry,
        clock: clock.as_ref(),
    };
    let good = spelled(&cursor(&f.chain(), 1));
    let absent = good.replacen("1:", "99:", 1);
    for after in [good.as_str(), absent.as_str()] {
        let library = record_events(&ctx, f.target.path(), Some(after), Some("2"))
            .unwrap()
            .render(Format::Json(Verb::RecordEvents));
        let out = f.cli(&[
            "record",
            "events",
            &f.root(),
            "--after",
            after,
            "--limit",
            "2",
            "--json",
        ]);
        assert_eq!(String::from_utf8(out.stdout).unwrap(), library);
    }
    drop(held);
}
