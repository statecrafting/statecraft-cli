//! Spec 131 through the built binary: `spec return`, and how a returned draft
//! shows in `work list` and `work show`.
//!
//! The producer is the review fixture's stub with the answers spec 131 asks
//! of spec-spine added (`registry list`, `registry plan`, `content select`).
//! No provider runs: a return is a record in the product home.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/draft_fixture.rs"]
mod draft_fixture;

use draft_fixture::{FILE_ITEM, SPEC, SPEC_ITEM, digest};
use review_fixture::{Fixture, git};
use serde_json::{Value, json};

fn fixture() -> (Fixture, String) {
    let f = Fixture::new(None);
    f.with_draft_answers();
    let text = f.commit_draft("");
    (f, text)
}

fn work(f: &Fixture, verb: &str, rest: &[&str]) -> (i32, Value) {
    let root = f.root();
    let mut args = vec!["work", verb, root.as_str()];
    args.extend(rest);
    f.json(&args)
}

/// What the whole answer says, where a refusal's `error` and `report` live.
fn error_of(answer: &Value) -> String {
    answer.to_string()
}

#[test]
fn a_return_over_the_bytes_read_is_recorded_and_writes_nothing_in_the_repository() {
    let (f, text) = fixture();
    let before = draft_fixture::head(f.target.path());
    let (code, answer) = f.spec_return(
        &digest(&text),
        &[
            "high:R-1:the rule has no bound",
            "low:3-1-the-rule:name the unit",
            "medium:spec:overall",
        ],
    );
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["id"], "return-000001");
    assert_eq!(answer["digest"]["construction"], "file-bytes-sha256");
    assert_eq!(answer["digest"]["value"], digest(&text));
    assert_eq!(answer["findings"].as_array().unwrap().len(), 3);

    // The record: the spec's id, the commit read, both digests, the blob.
    let lines = f.return_lines();
    assert_eq!(lines.len(), 1);
    let entry = &lines[0];
    assert_eq!(entry["spec"], SPEC);
    assert_eq!(entry["commit"], before.as_str());
    assert_eq!(entry["itemDigest"], SPEC_ITEM);
    assert_eq!(entry["operator"], "alice");
    assert_eq!(entry["reason"], "not ready to ratify");
    assert_eq!(entry["replaces"], Value::Null);
    assert_eq!(entry["previous"], Value::Null);
    assert_eq!(entry["recordHash"], answer["recordHash"]);
    assert_eq!(entry["findings"][0]["severity"], "high");
    assert_eq!(entry["findings"][0]["anchor"], "R-1");
    let blob = hermetic_git::command()
        .args(["rev-parse", &format!("HEAD:specs/{SPEC}/spec.md")])
        .current_dir(f.target.path())
        .output()
        .unwrap();
    assert_eq!(
        entry["blob"].as_str().unwrap(),
        String::from_utf8_lossy(&blob.stdout).trim()
    );

    // I-1: nothing changed in the repository: no commit, a clean tree, and
    // the spec still reads draft.
    assert_eq!(draft_fixture::head(f.target.path()), before);
    let status = hermetic_git::command()
        .args(["status", "--porcelain"])
        .current_dir(f.target.path())
        .output()
        .unwrap();
    assert!(
        status.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&status.stdout)
    );
    assert!(
        std::fs::read_to_string(f.target.path().join(format!("specs/{SPEC}/spec.md")))
            .unwrap()
            .contains("status: draft")
    );
}

#[test]
fn a_draft_that_moved_refuses_stale_naming_both_digests_and_appends_nothing() {
    let (f, text) = fixture();
    let read = digest(&text);
    let moved = f.commit_draft(" Changed after the operator read it.");
    let out = f.cli(&[
        "spec",
        "return",
        &f.root(),
        SPEC,
        "alice",
        "why",
        "--expect-digest",
        &read,
        "--finding",
        "low:spec:x",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let envelope = json_naming::from_output(&out.stdout).unwrap();
    let said = envelope.to_string();
    assert!(said.contains("stale-draft"), "{said}");
    assert!(
        said.contains(&read) && said.contains(&digest(&moved)),
        "{said}"
    );
    assert_eq!(envelope["error"]["kind"], "stale", "{said}");
    assert!(f.return_lines().is_empty());
}

#[test]
fn a_finding_that_fails_any_rule_refuses_the_whole_return() {
    let (f, text) = fixture();
    let guard = digest(&text);
    for (findings, word) in [
        (
            vec!["low:spec:fine", "high:3-9-nowhere:x"],
            "finding-anchor-unknown",
        ),
        (
            vec!["low:spec:fine", "urgent:spec:x"],
            "finding-severity-unknown",
        ),
        (vec!["low:R-9:x"], "finding-anchor-unknown"),
        (vec![], "no-findings"),
    ] {
        let (code, answer) = f.spec_return(&guard, &findings);
        assert_eq!(code, 2, "{findings:?}: {answer}");
        assert!(error_of(&answer).contains(word), "{findings:?}: {answer}");
    }
    let too_many: Vec<&str> = vec!["low:spec:x"; 51];
    let (code, answer) = f.spec_return(&guard, &too_many);
    assert_eq!(code, 2);
    assert!(error_of(&answer).contains("too-many-findings"), "{answer}");
    assert!(f.return_lines().is_empty(), "nothing was appended");
}

#[test]
fn the_draft_is_checked_in_the_order_of_section_3_2() {
    let (f, text) = fixture();
    let guard = digest(&text);
    // An unknown spec id.
    let root = f.root();
    let out = f.json(&[
        "spec",
        "return",
        &root,
        "999-none",
        "alice",
        "why",
        "--expect-digest",
        &guard,
        "--finding",
        "low:spec:x",
    ]);
    assert_eq!(out.0, 2);
    assert!(error_of(&out.1).contains("unknown-spec"), "{}", out.1);

    // An uncommitted edit of the draft.
    let path = f.target.path().join(format!("specs/{SPEC}/spec.md"));
    std::fs::write(&path, format!("{text}\nuncommitted\n")).unwrap();
    let (code, answer) = f.spec_return(&guard, &["low:spec:x"]);
    assert_eq!(code, 2);
    assert!(error_of(&answer).contains("uncommitted-draft"), "{answer}");
    git(f.target.path(), &["checkout", "--quiet", "--", "."]);

    // A spec that is not a draft.
    let approved = text.replace("status: draft", "status: approved");
    f.write_and_commit(&approved);
    let (code, answer) = f.spec_return(&digest(&approved), &["low:spec:x"]);
    assert_eq!(code, 2);
    let said = error_of(&answer);
    assert!(
        said.contains("not-draft") && said.contains("approved"),
        "{said}"
    );

    // The planner cannot read the item digest.
    f.write_and_commit(&text);
    std::fs::write(f.bin.path().join("content-refusal"), "").unwrap();
    let (code, answer) = f.spec_return(&guard, &["low:spec:x"]);
    assert_eq!(code, 2);
    assert!(error_of(&answer).contains("digest-unavailable"), "{answer}");
    assert!(f.return_lines().is_empty());
}

/// Spec 135 section 3.1: the return records the `file` selector's item
/// digest beside the `spec` selector's, read at return time, and a file
/// item that cannot be read refuses the return.
#[test]
fn file_item_digest_is_read_at_return_time_and_recorded() {
    let (f, text) = fixture();
    let guard = digest(&text);

    std::fs::write(f.bin.path().join("file-item-refusal"), "").unwrap();
    let (code, answer) = f.spec_return(&guard, &["low:spec:x"]);
    assert_eq!(code, 2, "{answer}");
    let said = error_of(&answer);
    assert!(
        said.contains("digest-unavailable") && said.contains("no such file item"),
        "{said}"
    );
    assert!(f.return_lines().is_empty(), "nothing was appended");
    std::fs::remove_file(f.bin.path().join("file-item-refusal")).unwrap();

    let (code, answer) = f.spec_return(&guard, &["low:spec:x"]);
    assert_eq!(code, 0, "{answer}");
    let entry = &f.return_lines()[0];
    assert_eq!(entry["fileItemDigest"], FILE_ITEM);
    assert_eq!(entry["itemDigest"], SPEC_ITEM);
    assert_ne!(entry["fileItemDigest"], entry["itemDigest"]);
    // The file item was asked for by path, at the commit the return read.
    let request: Value = serde_json::from_str(
        &std::fs::read_to_string(f.bin.path().join("last-select-request")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        request["selectors"][0],
        json!({"kind": "file", "path": format!("specs/{SPEC}/spec.md"), "projection": "full"})
    );
    // `work show` prints the entry as recorded.
    let (_, shown) = work(&f, "show", &[SPEC]);
    assert_eq!(shown["return"]["record"]["fileItemDigest"], FILE_ITEM);
}

#[test]
fn a_return_needs_its_guard_and_its_operands() {
    let (f, _) = fixture();
    let root = f.root();
    for args in [
        vec![
            "spec",
            "return",
            root.as_str(),
            SPEC,
            "alice",
            "why",
            "--finding",
            "low:spec:x",
        ],
        vec!["spec", "return", root.as_str(), SPEC],
        vec!["spec", "return", root.as_str()],
        vec![
            "spec",
            "return",
            root.as_str(),
            SPEC,
            "alice",
            "--expect-digest",
            "d",
            "--finding",
            "low:spec:x",
        ],
    ] {
        let out = f.cli(&args);
        assert_eq!(out.status.code(), Some(3), "{args:?}");
    }
    assert!(f.return_lines().is_empty());
}

#[test]
fn work_list_and_show_name_a_returned_draft_awaiting_revision_and_it_stays_ineligible() {
    let (f, text) = fixture();
    let guard = digest(&text);
    let (code, _) = f.spec_return(
        &guard,
        &["high:R-1:needs a bound", "low:spec:tidy", "low:spec:more"],
    );
    assert_eq!(code, 0);
    let recorded = f.return_lines()[0]["recordHash"]
        .as_str()
        .unwrap()
        .to_string();

    // Not ready: listed under `returned`, so the return is not invisible.
    let (code, list) = work(&f, "list", &[]);
    assert_eq!(code, 0, "{list}");
    assert!(list["eligible"].as_array().unwrap().is_empty());
    assert!(list["excluded"].as_array().unwrap().is_empty());
    let returned = &list["returned"][0];
    assert_eq!(returned["id"], SPEC);
    assert_eq!(returned["return"]["id"], "return-000001");
    assert_eq!(returned["return"]["recordHash"], recorded.as_str());
    assert_eq!(returned["return"]["state"], "awaiting-revision");
    assert_eq!(returned["return"]["findings"]["count"], 3);
    assert_eq!(
        returned["return"]["findings"]["bySeverity"],
        json!({"low": 2, "medium": 0, "high": 1})
    );
    assert!(returned["return"].get("revisedBy").is_none());

    // Ready: it is excluded by the lifecycle policy, and the member is on that row.
    std::fs::write(f.bin.path().join("ready"), "").unwrap();
    let (code, list) = work(&f, "list", &[]);
    assert_eq!(code, 0, "{list}");
    assert!(
        list["eligible"].as_array().unwrap().is_empty(),
        "a return never makes it eligible"
    );
    assert!(list.get("returned").is_none());
    assert_eq!(list["excluded"][0]["id"], SPEC);
    assert_eq!(list["excluded"][0]["return"]["state"], "awaiting-revision");

    // `work show` prints the return in full, with the digest to pass back.
    let (code, shown) = work(&f, "show", &[SPEC]);
    assert_eq!(code, 1, "excluded is a finding: {shown}");
    assert_eq!(shown["eligibility"], "excluded");
    assert_eq!(shown["return"]["headDigest"], guard.as_str());
    assert_eq!(
        shown["return"]["record"]["findings"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(shown["return"]["record"]["operator"], "alice");
    assert_eq!(shown["return"]["state"], "awaiting-revision");
    let human = f.cli(&["work", "show", &f.root(), SPEC]);
    let human = String::from_utf8_lossy(&human.stdout).to_string();
    assert!(
        human.contains(&guard) && human.contains("needs a bound"),
        "{human}"
    );
}

#[test]
fn a_draft_whose_text_moved_is_revised_by_outside_and_a_new_return_replaces_the_old() {
    let (f, text) = fixture();
    assert_eq!(f.spec_return(&digest(&text), &["low:spec:first"]).0, 0);
    let moved = f.commit_draft(" Revised by hand.");
    let (_, list) = work(&f, "list", &[]);
    let state = &list["returned"][0]["return"];
    assert_eq!(state["state"], "revised");
    assert_eq!(state["revisedBy"], "outside");

    // The reviewer returns it again over the new text; the first is replaced.
    let (code, answer) = f.spec_return(&digest(&moved), &["high:spec:still not right"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["id"], "return-000002");
    assert_eq!(answer["replaces"], "return-000001");
    let lines = f.return_lines();
    assert_eq!(lines[1]["replaces"], "return-000001");
    assert_eq!(lines[1]["previous"], lines[0]["recordHash"]);
    let (_, list) = work(&f, "list", &[]);
    let now = &list["returned"][0]["return"];
    assert_eq!(now["id"], "return-000002");
    assert_eq!(now["state"], "awaiting-revision");

    // Ratified (the draft now reads approved at HEAD): no return is in force.
    f.write_and_commit(&moved.replace("status: draft", "status: approved"));
    let (_, list) = work(&f, "list", &[]);
    assert!(list.get("returned").is_none(), "{list}");
}
