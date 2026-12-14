//! Spec 130 through the built binary: `spec ratify` (sections 3.1 to 3.3 and
//! 3.8; R-1, R-2, R-7, the desk half of V-1 and of V-2).
//!
//! The repository is the review fixture's, declaring
//! `landing.default_branch`, with a draft spec on the `main` of a local bare
//! `origin` (`support/ratify_fixture.rs`). Every refusal is asserted by its
//! exit code and its reason word, and by the chain file holding no new line.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

#[path = "support/ratify_fixture.rs"]
mod ratify_fixture;

use ratify_fixture::{SPEC, out, sha256, text};
use review_fixture::Fixture;
use serde_json::Value;

/// A refusal: exit 2, the reason word, and nothing appended.
fn refuses(f: &Fixture, answer: &(i32, Value), reason: &str, lines: usize) {
    assert_eq!(answer.0, 2, "{}", answer.1);
    assert_eq!(answer.1["outcome"], "refused", "{}", answer.1);
    assert_eq!(answer.1["reason"], reason, "{}", answer.1);
    assert_eq!(f.chain_lines(), lines, "a refusal appends nothing");
}

#[test]
fn ratify_records_a_binding_whose_sha256_and_blob_match_the_file_at_the_named_head() {
    let (f, text) = Fixture::ratifiable();
    let head = f.head();
    let before = f.chain_lines();
    let (code, answer) = f.ratify(&head, &[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["outcome"], "recorded");
    assert_eq!(answer["sha256"], sha256(&text));
    assert_eq!(answer["construction"], "file-bytes-sha256");
    assert_eq!(answer["replaces"], Value::Null);

    // R-1: exactly one record appended, and nothing else.
    assert_eq!(f.chain_lines(), before + 1);
    let records = f.ratifications();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    // R-2: every member of section 3.3.
    assert_eq!(record["spec"], SPEC);
    assert_eq!(record["head"], head.as_str());
    assert_eq!(record["sha256"], sha256(&text));
    assert_eq!(
        record["blob"].as_str().unwrap(),
        out(
            f.target.path(),
            &["rev-parse", &format!("{head}:specs/{SPEC}/spec.md")]
        )
    );
    assert_eq!(record["operator"], "bart");
    assert_eq!(record["reason"], "read and agreed");
    assert_eq!(record["act"], "not-recorded");
    assert!(record["at"].as_str().unwrap().ends_with('Z'), "{record}");
    // The answer is the record, with its digest.
    for member in [
        "spec", "head", "sha256", "blob", "operator", "reason", "act", "at",
    ] {
        assert_eq!(answer[member], record[member], "{member}");
    }
    assert_eq!(answer["digest"].as_str().unwrap().len(), 64);

    // I-1: nothing changed in the repository: no commit, a clean tree, the
    // spec still a draft, and nothing pushed.
    assert_eq!(f.head(), head);
    assert_eq!(out(f.target.path(), &["status", "--porcelain"]), "");
    assert_eq!(out(&f.origin(), &["rev-parse", "refs/heads/main"]), head);
    assert_eq!(
        out(&f.origin(), &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );
    // R-2: the run fold skips the kind, so a ratification is no run.
    assert!(statecraft_run::runs(&f.chain()).is_empty());
}

#[test]
fn ratify_with_the_digest_read_is_recorded_and_a_wrong_expect_digest_refuses_stale() {
    let (f, text) = Fixture::ratifiable();
    let head = f.head();
    let lines = f.chain_lines();
    let wrong = sha256("other bytes");
    let root = f.root();
    let (code, envelope) = f.envelope(&[
        "spec",
        "ratify",
        &root,
        SPEC,
        "--head",
        &head,
        "--expect-digest",
        &wrong,
        "bart",
        "why",
    ]);
    assert_eq!(code, 2, "{envelope}");
    // R-1: error kind `stale`, reason `stale-draft`, naming both digests.
    assert_eq!(envelope["error"]["kind"], "stale", "{envelope}");
    let details = &envelope["error"]["details"];
    assert_eq!(details["reason"], "stale-draft", "{envelope}");
    let detail = details["detail"].as_str().unwrap();
    assert!(
        detail.contains(&wrong) && detail.contains(&sha256(&text)),
        "{detail}"
    );
    assert_eq!(f.chain_lines(), lines);
    assert!(f.ratifications().is_empty());

    let (code, answer) = f.ratify(&head, &["--expect-digest", &sha256(&text)]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.ratifications().len(), 1);
}

#[test]
fn ratify_refuses_an_approved_spec_as_not_draft_naming_the_status() {
    let (f, _) = Fixture::ratifiable();
    f.commit_spec(&text("").replace("status: draft", "status: approved"));
    f.publish();
    let lines = f.chain_lines();
    let answer = f.ratify(&f.head(), &[]);
    refuses(&f, &answer, "not-draft", lines);
    assert!(
        answer.1["detail"].as_str().unwrap().contains("approved"),
        "{}",
        answer.1
    );
}

#[test]
fn ratify_refuses_a_head_off_the_default_branch_and_admits_an_ancestor_of_its_tip() {
    let (f, text) = Fixture::ratifiable();
    let published = f.head();
    // A local commit `origin`'s `main` does not hold.
    f.commit_spec(&ratify_fixture::text(" And more."));
    let lines = f.chain_lines();
    let answer = f.ratify(&f.head(), &[]);
    refuses(&f, &answer, "head-not-on-default-branch", lines);

    // The tip advances past the head named: the head is an ancestor, and
    // the binding is the text at the head named, not at the tip.
    f.publish();
    let (code, answer) = f.ratify(&published, &[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["head"], published.as_str());
    assert_eq!(answer["sha256"], sha256(&text));
}

#[test]
fn ratify_refuses_a_head_that_resolves_to_no_commit_and_a_spec_the_head_does_not_hold() {
    let (f, _) = Fixture::ratifiable();
    let lines = f.chain_lines();
    for head in [
        "0000000000000000000000000000000000000000",
        "no-such-ref",
        "--all",
    ] {
        let root = f.root();
        // The flag's value follows `--head=`-less, so a value that looks
        // like an option is still its value.
        let answer = f.json(&["spec", "ratify", &root, SPEC, "bart", "why", "--head", head]);
        refuses(&f, &answer, "unknown-head", lines);
    }
    let head = f.head();
    let root = f.root();
    for spec in ["999-none", "../107-x", "107-x/../107-x"] {
        let answer = f.json(&[
            "spec", "ratify", &root, spec, "--head", &head, "bart", "why",
        ]);
        refuses(&f, &answer, "unknown-spec", lines);
    }
    // A file whose front matter names another spec is not the spec named.
    f.commit_spec(&text("").replace("id: \"107-x\"", "id: \"108-y\""));
    f.publish();
    let answer = f.ratify(&f.head(), &[]);
    refuses(&f, &answer, "unknown-spec", lines);
}

#[test]
fn ratify_reads_the_object_database_so_an_uncommitted_edit_is_not_ratified() {
    let (f, text) = Fixture::ratifiable();
    let edited = ratify_fixture::text(" Edited and not committed.");
    std::fs::write(
        f.target.path().join(format!("specs/{SPEC}/spec.md")),
        &edited,
    )
    .unwrap();
    let (code, answer) = f.ratify(&f.head(), &[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["sha256"], sha256(&text));
    // And the edit's digest is not the text at the head.
    let lines = f.chain_lines();
    let answer = f.ratify(&f.head(), &["--expect-digest", &sha256(&edited)]);
    refuses(&f, &answer, "stale-draft", lines);
}

#[test]
fn ratify_again_after_the_text_moved_replaces_the_record_in_force() {
    let (f, text) = Fixture::ratifiable();
    let (code, first) = f.ratify(&f.head(), &[]);
    assert_eq!(code, 0, "{first}");
    let moved = f.commit_spec(&ratify_fixture::text(" Changed after the first reading."));
    f.publish();
    let (code, second) = f.ratify(&f.head(), &[]);
    assert_eq!(code, 0, "{second}");
    assert_eq!(second["replaces"], first["digest"]);
    assert_eq!(second["sha256"], sha256(&moved));
    let folded = statecraft_run::ratification::fold(&f.chain()).unwrap();
    assert_eq!(folded.len(), 2);
    assert_eq!(folded[0].detail.sha256, sha256(&text));
    let in_force = statecraft_run::ratification::in_force(&folded, SPEC).unwrap();
    assert_eq!(in_force.detail.sha256, sha256(&moved));
    assert_eq!(in_force.digest, second["digest"].as_str().unwrap());
}

#[test]
fn ratify_refuses_without_a_supplied_default_branch_naming_the_key() {
    // The review fixture with no declaration: no layer supplies the key.
    let f = Fixture::new(None);
    f.commit_spec(&text(""));
    let lines = f.chain_lines();
    let answer = f.ratify(&f.head(), &[]);
    assert_eq!(answer.0, 2, "{}", answer.1);
    assert!(
        answer.1.to_string().contains("landing.default_branch"),
        "{}",
        answer.1
    );
    assert_eq!(f.chain_lines(), lines);
}

#[test]
fn ratify_inside_a_run_attempt_refuses_before_usage_and_writes_nothing() {
    let (f, _) = Fixture::ratifiable();
    let head = f.head();
    let lines = f.chain_lines();
    let root = f.root();
    for key in ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"] {
        // With every operand, and with none: the binding is read first, so
        // neither usage nor any other read answers.
        for args in [
            vec![
                "spec", "ratify", &root, SPEC, "--head", &head, "bart", "why", "--json",
            ],
            vec!["spec", "ratify", "--json"],
        ] {
            // Present, even empty, is inside an attempt.
            let out = f.command(&args).env(key, "").output().unwrap();
            assert_eq!(out.status.code(), Some(2), "{key} {args:?}");
            let v = json_naming::from_output(&out.stdout).unwrap();
            assert_eq!(
                json_naming::payload(&v)["reason"],
                "inside-run-attempt",
                "{v}"
            );
        }
    }
    assert_eq!(f.chain_lines(), lines);
    assert!(f.ratifications().is_empty());
}

#[test]
fn ratify_without_a_head_an_operator_or_a_reason_is_usage_and_an_act_is_not_yet_taken() {
    let (f, _) = Fixture::ratifiable();
    let head = f.head();
    let root = f.root();
    let lines = f.chain_lines();
    for args in [
        vec!["spec", "ratify", &root, SPEC, "bart", "why"],
        vec!["spec", "ratify", &root, SPEC, "--head", &head, "bart"],
        vec!["spec", "ratify", &root, SPEC, "--head", &head],
        vec!["spec", "ratify", &root, SPEC, "--head"],
        vec![
            "spec", "ratify", &root, SPEC, "--head", &head, "--head", &head, "bart", "why",
        ],
        vec![
            "spec", "ratify", &root, SPEC, "--head", &head, "--blob", "x", "bart", "why",
        ],
        // `--act` (section 3.4) is a later part of spec 130's implementation:
        // until then the flag is unknown, never silently ignored.
        vec![
            "spec", "ratify", &root, SPEC, "--head", &head, "--act", "f", "bart", "why",
        ],
    ] {
        let out = f.cli(&args);
        assert_eq!(out.status.code(), Some(3), "{args:?}");
    }
    assert_eq!(f.chain_lines(), lines);
}
