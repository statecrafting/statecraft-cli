//! Spec 082 through the built binary: the acceptance record `accept` appends,
//! and `review show`, `review decide`, `review land` and `review hold` over
//! it.
//!
//! No provider is launched for a judge here: a verdict is appended to the
//! record as `review run` appends one, and the verbs under test read it. The
//! producer is the stub `contract_binding.rs` uses, and the builder's session
//! is a script that replays a recorded stream.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::*;
use serde_json::{Value, json};
use statecraft_run::review;

/// Section 3.5: `accept` appends what it formed, and a refused `accept`
/// appends nothing.
#[test]
fn accept_appends_the_acceptance_it_forms_and_a_refused_accept_appends_nothing() {
    let f = Fixture::new(None);
    f.run();
    // Before `accept`, the attempt reads `not-recorded` and the next step is
    // to accept it.
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["acceptance"], "not-recorded");
    assert_eq!(shown["next"], "accept");

    let before = f.records();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.records(), before + 1);
    assert_eq!(answer["acceptanceRecord"]["id"], "acceptance-000001");
    let fold = review::fold(&f.chain(), RUN);
    let record = fold.acceptance(1).unwrap();
    assert_eq!(record.detail.word, "accepted");
    assert_eq!(record.digest, answer["acceptanceRecord"]["digest"]);
    assert_eq!(
        record.detail.candidate.as_deref(),
        answer["receipt"]["candidate"].as_str()
    );
    assert_eq!(record.detail.base, answer["receipt"]["base"]);
    assert_eq!(
        record.detail.policy_digest.as_deref(),
        answer["receipt"]["policy_digest"].as_str()
    );
    assert!(record.detail.receipt_digest.is_some());
    assert!(record.detail.tree.is_some());
    assert!(record.detail.authority_paths.is_empty());
    assert_eq!(record.detail.contract["word"], "current");

    // A failing suite is a finding (exit 1) and is recorded as what it is.
    let (code, answer) = f.accept("false");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    assert_eq!(fold.acceptance(1).unwrap().id, "acceptance-000002");
    assert_eq!(fold.acceptance(1).unwrap().detail.word, "failed");
    assert_eq!(f.show().1["next"], "operator");

    // A refused `accept` (exit 2) appends nothing.
    // Spec 084 section 3.7: the candidate is named by its own reference.
    let reference = f
        .target
        .path()
        .join(".git/refs/statecraft/candidates/107-x/1");
    std::fs::remove_file(&reference).unwrap();
    std::os::unix::fs::symlink(f.target.path().join("source.txt"), &reference).unwrap();
    let before = f.records();
    assert_eq!(f.accept("true").0, 2);
    assert_eq!(f.records(), before);
}

/// R-5: without a committed policy no candidate is decided `land` except by
/// a named operator.
#[test]
fn with_no_policy_only_an_operator_lands() {
    let f = Fixture::accepted(None);
    let (code, shown) = f.show();
    assert_eq!(code, 1);
    assert_eq!(shown["next"], "judge", "{shown}");
    assert_eq!(shown["reviewList"][1]["name"], "spec-conformance");
    assert_eq!(shown["reviewList"][1]["defaulted"], true);
    assert_eq!(shown["reviewList"][1]["state"], "missing");

    let before = f.records();
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "operator-required");
    assert_eq!(f.records(), before, "nothing is recorded");

    // An operator may land with no judge run at all; the check that did not
    // return is named.
    let (code, landed) = f.verb(&["review", "land"], &["bart", "read", "the", "diff"]);
    assert_eq!(code, 0, "{landed}");
    let decision = &landed["decision"];
    assert_eq!(decision["id"], "decision-000001");
    assert_eq!(decision["value"], "land");
    assert_eq!(decision["by"], json!({"kind": "operator", "name": "bart"}));
    assert_eq!(decision["reason"], "read the diff");
    assert_eq!(decision["notReturned"], json!(["spec-conformance"]));
    let (code, shown) = f.show();
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["next"], "deliver");
    assert_eq!(shown["decision"]["id"], "decision-000001");

    // A candidate reference that names another commit after the decision:
    // the acceptance is stale, nothing is in force, and the account says so
    // instead of `deliver`. Nothing supervised can move that reference (spec
    // 084 section 3.4); the test moves it as the operator's own Git could.
    git(
        f.target.path(),
        &["update-ref", "refs/statecraft/candidates/107-x/1", "HEAD"],
    );
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["acceptance"]["stale"], true);
    assert_eq!(shown["decision"], Value::Null);
    assert_eq!(shown["next"], "accept");

    // Mode `operator` with every slot returned still needs a person.
    let g = Fixture::accepted(None);
    g.verdict("spec-conformance", no_findings());
    assert_eq!(g.show().1["next"], "operator");
}

/// Issue 778 (spec 083 section 5, 2026-12-17): only a candidate reference
/// that is absent, or at another commit, reads the acceptance stale. One that
/// exists and cannot be read refuses the account, naming the reference and
/// the error, and writes nothing; it is never answered `accept`.
#[test]
fn review_show_refuses_an_unreadable_candidate_reference_and_reads_an_absent_one_stale() {
    let reference = "refs/statecraft/candidates/107-x/1";
    let f = Fixture::accepted(None);
    let loose = f.target.path().join(".git").join(reference);
    let candidate = std::fs::read_to_string(&loose).unwrap();
    std::fs::write(&loose, "ref: /untrusted\n").unwrap();
    let before = f.records();
    let (code, refused) = f.show();
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["outcome"], "refused", "{refused}");
    assert_eq!(refused["reason"], "candidate-unreadable", "{refused}");
    let detail = refused["detail"].as_str().unwrap();
    assert!(
        detail.starts_with(&format!(
            "the candidate reference {reference} cannot be read: "
        )),
        "{detail}"
    );
    assert!(
        detail.contains("private reference is not a bounded object identity"),
        "{detail}"
    );
    assert_eq!(refused.get("next"), None, "{refused}");
    assert_eq!(f.records(), before, "nothing is written");

    // Restored, the same account reads the acceptance in force.
    std::fs::write(&loose, &candidate).unwrap();
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["next"], "judge", "{shown}");

    // Genuinely absent (no loose file, no packed line): stale, `accept`.
    std::fs::remove_file(&loose).unwrap();
    let (code, shown) = f.show();
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown["acceptance"]["stale"], true, "{shown}");
    assert_eq!(shown["next"], "accept", "{shown}");
    assert_eq!(f.records(), before, "nothing is written");
}

/// R-5 and section 3.13: a policy holds before any judge ran, naming what is
/// missing, and lands only on the full condition.
#[test]
fn a_policy_holds_naming_what_failed_and_lands_only_on_the_full_condition() {
    let f = Fixture::accepted(Some(policy()));
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(held["decision"]["value"], "hold");
    assert_eq!(unmet(&held), ["verdict-missing"]);
    assert_eq!(held["decision"]["by"]["kind"], "policy");
    assert_eq!(held["decision"]["policy"]["mode"]["layer"], "project");
    assert_eq!(held["decision"]["policy"]["blocking"]["layer"], "defaulted");
    // A hold for a missing verdict has nothing a builder can act on, and a
    // slot is still owed.
    let (code, shown) = f.show();
    assert_eq!(code, 1);
    assert_eq!(shown["next"], "operator", "{shown}");

    f.verdict("spec-conformance", no_findings());
    let (code, landed) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 0, "{landed}");
    assert_eq!(landed["decision"]["value"], "land");
    assert_eq!(landed["decision"]["considered"][0]["counted"], true);
    assert_eq!(landed["decision"]["unmet"], json!([]));
    let (code, shown) = f.show();
    assert_eq!(
        (code, shown["next"].as_str()),
        (0, Some("deliver")),
        "{shown}"
    );
    assert_eq!(shown["verdicts"][0]["standing"], "counted");
    assert!(shown["verdicts"][0].get("reviewJudge").is_some());
}

/// Section 3.13: a file in the workspace changes after `accept`.
#[test]
fn a_candidate_that_moved_after_accept_is_refused_by_every_deciding_verb() {
    let f = Fixture::accepted(Some(policy()));
    f.verdict("spec-conformance", no_findings());
    std::fs::write(f.workspace().join("source.txt"), "changed after accept").unwrap();
    let before = f.records();
    for (verb, rest) in [
        (["review", "decide"], &[][..]),
        (["review", "land"], &["bart", "looks fine"][..]),
    ] {
        let (code, refused) = f.verb(&verb, rest);
        assert_eq!(code, 2, "{refused}");
        assert_eq!(refused["reason"], "candidate-moved", "{refused}");
    }
    assert_eq!(f.records(), before);
    // A hold requires only that the attempt exists.
    assert_eq!(f.verb(&["review", "hold"], &["bart", "it moved"]).0, 0);
}

#[test]
fn an_operator_cannot_land_what_acceptance_did_not_accept() {
    let f = Fixture::new(None);
    f.run();
    let (code, refused) = f.verb(&["review", "land"], &["bart", "trust me"]);
    assert_eq!(code, 2);
    assert_eq!(refused["reason"], "not-accepted", "{refused}");
    assert_eq!(f.accept("false").0, 1);
    let (code, refused) = f.verb(&["review", "land"], &["bart", "trust me"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-accepted"))
    );

    // The refusals of an operator's verbs, each exit 2 and nothing recorded.
    let before = f.records();
    let (code, refused) = f.verb(&["review", "hold"], &["bart"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "operator-and-reason-required");
    let (code, refused) = f.verb(&["review", "hold"], &["bart", "no", "--finding", "nope"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("unknown-finding"))
    );
    let root = f.root();
    let code = |args: &[&str]| f.cli(args).status.code();
    assert_eq!(
        code(&["review", "show", &root, "no-such-run", "--json"]),
        Some(2)
    );
    assert_eq!(
        code(&["review", "hold", &root, "no-such-run", "bart", "no"]),
        Some(2)
    );
    assert_eq!(f.records(), before);
    // A missing operand is usage.
    assert_eq!(f.cli(&["review", "land", &root]).status.code(), Some(3));
    assert_eq!(f.cli(&["review", "show", &root]).status.code(), Some(3));
}

/// Section 3.13: an operator lands over two findings, and both are `waived`
/// under the operator's name. Section 3.6: the policy does not replace an
/// operator's decision.
#[test]
fn findings_hold_a_policy_and_an_operator_lands_over_them() {
    let f = Fixture::accepted(Some(policy()));
    f.verdict("spec-conformance", two_findings());
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(unmet(&held), ["verdict-missing", "findings"]);
    let findings = held["decision"]["findings"].as_array().unwrap();
    assert!(findings.iter().all(|f| f["disposition"] == "carried"));
    let (_, shown) = f.show();
    assert_eq!(shown["next"], "rework", "{shown}");
    assert_eq!(shown["attempts"], json!({"count": 1, "bound": 3}));

    // An operator's hold may carry one finding and waive the other.
    let low = findings[1]["id"].as_str().unwrap();
    let (code, held) = f.verb(
        &["review", "hold"],
        &["bart", "only this", "--finding", low],
    );
    assert_eq!(code, 0, "{held}");
    assert_eq!(held["decision"]["findings"][0]["disposition"], "waived");
    assert_eq!(held["decision"]["findings"][1]["disposition"], "carried");
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("operator-decided"))
    );

    // An operator may replace any decision.
    let (code, landed) = f.verb(&["review", "land"], &["bart", "both are wrong"]);
    assert_eq!(code, 0, "{landed}");
    let findings = landed["decision"]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().all(|f| f["disposition"] == "waived"));
    assert_eq!(landed["decision"]["by"]["name"], "bart");
    assert_eq!(f.show().1["next"], "deliver");
}

/// Section 3.13: accepting the same bytes again stops the earlier
/// `no-findings` counting, and the finding still holds a policy decision.
#[test]
fn accepting_again_supersedes_a_pass_and_a_finding_still_holds() {
    let review =
        json!({"decision": {"mode": "policy", "requires": ["spec-conformance", "coverage"]}});
    let f = Fixture::accepted(Some(review));
    f.verdict("spec-conformance", no_findings());
    f.verdict("coverage", two_findings());
    assert_eq!(f.accept("true").0, 0);
    let (_, shown) = f.show();
    assert_eq!(shown["verdicts"][0]["standing"], "superseded", "{shown}");
    assert_eq!(shown["verdicts"][1]["standing"], "holds");
    assert_eq!(
        shown["decision"],
        Value::Null,
        "a new acceptance leaves the run undecided"
    );
    assert_eq!(shown["next"], "judge");
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert!(unmet(&held).contains(&"findings"), "{held}");
    assert!(unmet(&held).contains(&"verdict-missing"), "{held}");
}

/// Section 3.13: a candidate that edits `.statecraft/environment.json` is
/// held by the policy, `authority-change`, whatever the verdicts; and an
/// operator cannot land what acceptance did not accept.
#[test]
fn a_candidate_that_edits_the_declaration_is_held_authority_change() {
    let f = Fixture::new(Some(policy()));
    let weaker =
        json!({"decision": {"mode": "policy", "requires": ["coverage"], "blocking": "high"}});
    // The session weakens the policy that judges it. The candidate is what
    // the workspace holds when the attempt completes (spec 084 section 3.1),
    // so the edit is made by the session and not after it.
    std::fs::write(f.bin.path().join("weaker.json"), declaration(&weaker)).unwrap();
    std::fs::write(
        f.bin.path().join("session.sh"),
        "/bin/cat \"$(dirname \"$0\")/weaker.json\" > .statecraft/environment.json\n",
    )
    .unwrap();
    f.run();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    let record = &fold.acceptance(1).unwrap().detail;
    assert_eq!(record.word, "failed");
    assert_eq!(record.authority_paths, [".statecraft/environment.json"]);

    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(held["decision"]["value"], "hold");
    assert!(unmet(&held).contains(&"authority-change"), "{held}");
    // The policy evaluated is the base's, not the candidate's.
    assert_eq!(
        held["decision"]["policy"]["requires"]["value"],
        json!(["spec-conformance"])
    );
    let (code, refused) = f.verb(&["review", "land"], &["bart", "I read it"]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-accepted"))
    );
}

/// Spec 105: a base that carries the run's own spec text and another's,
/// and a builder's session that runs `session`.
fn with_two_specs(session: &str) -> Fixture {
    let f = Fixture::new(Some(policy()));
    let t = f.target.path();
    for spec in ["001-other", RUN] {
        std::fs::create_dir_all(t.join("specs").join(spec)).unwrap();
        std::fs::write(t.join("specs").join(spec).join("spec.md"), "# base\n").unwrap();
    }
    std::fs::create_dir_all(t.join(".statecraft/derived")).unwrap();
    std::fs::write(t.join(".statecraft/derived/001-other.json"), "{}").unwrap();
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "two specs"]);
    std::fs::write(f.bin.path().join("session.sh"), session).unwrap();
    f.run();
    f
}

/// Spec 105 R-1 and R-2: a candidate that changes another spec's text is an
/// authority change. Acceptance withholds the receipt, the record lists the
/// path, the account stops for the operator and the policy holds it.
#[test]
fn cross_spec_a_candidate_that_edits_another_specs_text_is_held_authority_change() {
    let f = with_two_specs("printf 'a row\\n' >> specs/001-other/spec.md\n");
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    assert!(answer["receipt"].is_null(), "{answer}");
    let note = answer.to_string();
    assert!(note.contains("specs/001-other/spec.md"), "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    let record = &fold.acceptance(1).unwrap().detail;
    assert_eq!(record.word, "failed");
    assert_eq!(record.authority_paths, ["specs/001-other/spec.md"]);
    assert!(record.authority_change());

    let (_, shown) = f.show();
    assert_eq!(shown["next"], "operator", "{shown}");
    assert_eq!(shown["nextReason"], "authority-change", "{shown}");

    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    assert_eq!(held["decision"]["value"], "hold");
    assert!(unmet(&held).contains(&"authority-change"), "{held}");

    // Removing another spec's text is held the same way.
    let f = with_two_specs("/bin/rm specs/001-other/spec.md\n");
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    assert_eq!(
        fold.acceptance(1).unwrap().detail.authority_paths,
        ["specs/001-other/spec.md"]
    );
}

/// Spec 105 I-1: the run's own spec text is not held.
#[test]
fn cross_spec_the_own_spec_is_accepted() {
    let f = with_two_specs("printf 'decision\\n' >> specs/107-x/spec.md\n");
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    let record = &fold.acceptance(1).unwrap().detail;
    assert_eq!(record.word, "accepted");
    assert!(
        record.authority_paths.is_empty(),
        "{:?}",
        record.authority_paths
    );
}

/// Spec 128: a base that owns `theirs/` through another spec and declares its
/// derived shards generated when `generated` says so.
fn scoped(generated: bool, session: &str) -> Fixture {
    let landing = json!({"default_branch": "main", "generated": [
        {"paths": [".statecraft/derived/**"], "regenerate": ["true"]}]});
    let mut project = json!({ "review": policy() });
    if generated {
        project["landing"] = landing;
    }
    let f = Fixture::with_project(Some(project));
    let t = f.target.path();
    for (path, text) in [
        ("theirs/a.txt", "base\n"),
        ("specs/107-x/spec.md", "# base\n"),
        (".statecraft/derived/107-x.json", "{}"),
    ] {
        std::fs::create_dir_all(t.join(path).parent().unwrap()).unwrap();
        std::fs::write(t.join(path), text).unwrap();
    }
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "another spec's file"]);
    std::fs::write(f.bin.path().join("session.sh"), session).unwrap();
    f.run();
    f
}

/// The scope the acceptance in force records, and `review show`'s answer.
fn scope_of(f: &Fixture) -> (Value, Value) {
    let fold = review::fold(&f.chain(), RUN);
    let record = fold.acceptance(1).unwrap();
    let recorded = serde_json::to_value(&record.detail.scope).unwrap();
    let (_, shown) = f.show();
    assert_eq!(shown["acceptance"]["scope"], recorded, "{shown}");
    (recorded, shown)
}

/// Spec 128 V-1: inside its territory, with its shards declared generated and
/// a new file its own spec claims, a candidate is accepted with scope held.
#[test]
fn scope_a_candidate_inside_its_territory_is_accepted_and_reads_held() {
    let f = scoped(
        true,
        concat!(
            "printf more >> specs/107-x/spec.md\n",
            "printf changed > .statecraft/derived/107-x.json\n",
            "/bin/mkdir -p claimed\nprintf new > claimed/new.rs\n",
        ),
    );
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    let (scope, _) = scope_of(&f);
    assert_eq!(scope["verdict"], "held");
    assert_eq!(scope["indexHash"], "stub-index");
    assert_eq!(scope["sharedOutputs"], json!([".statecraft/derived/**"]));
    assert_eq!(
        scope["paths"],
        json!([
            {"path": ".statecraft/derived/107-x.json", "change": "modified",
             "class": "shared-output", "owners": []},
            {"path": "claimed/new.rs", "change": "added", "class": "unclaimed",
             "owners": [], "claimedByCandidate": true},
            {"path": "session-work.txt", "change": "added", "class": "own", "owners": [RUN]},
            {"path": "specs/107-x/spec.md", "change": "modified", "class": "own", "owners": []},
        ])
    );
}

/// Spec 128 V-1: another spec's file edited or removed, an unclaimed document,
/// an added spec and an undeclared shard each go to a person.
#[test]
fn scope_a_candidate_outside_its_territory_goes_to_a_person() {
    for (generated, session, path, class) in [
        (
            true,
            "printf x >> theirs/a.txt\n",
            "theirs/a.txt",
            "other-spec",
        ),
        (true, "/bin/rm theirs/a.txt\n", "theirs/a.txt", "other-spec"),
        (
            true,
            "/bin/mkdir -p nobodys\nprintf x > nobodys/notes.md\n",
            "nobodys/notes.md",
            "unclaimed",
        ),
        (
            true,
            "/bin/mkdir -p specs/999-new\nprintf x > specs/999-new/spec.md\n",
            "specs/999-new/spec.md",
            "unclaimed",
        ),
        (
            false,
            "printf x > .statecraft/derived/107-x.json\n",
            ".statecraft/derived/107-x.json",
            "unclaimed",
        ),
    ] {
        let f = scoped(generated, session);
        let (code, answer) = f.accept("true");
        assert_eq!(code, 1, "{path}: {answer}");
        assert!(answer["receipt"].is_null(), "{answer}");
        assert!(answer.to_string().contains(path), "{answer}");
        let fold = review::fold(&f.chain(), RUN);
        let record = &fold.acceptance(1).unwrap().detail;
        assert_eq!(record.word, "failed");
        assert_eq!(record.reason.as_deref(), Some("authority-change"));
        assert_eq!(record.authority_paths, [path]);
        let (scope, shown) = scope_of(&f);
        assert_eq!(scope["verdict"], "strayed");
        let paths = scope["paths"].as_array().unwrap();
        let named = paths.iter().find(|p| p["path"] == path).unwrap();
        assert_eq!(named["class"], class, "{named}");
        if !generated {
            assert_eq!(scope["sharedOutputs"], "not-declared");
        }
        assert_eq!(shown["next"], "operator", "{shown}");
        assert_eq!(shown["nextReason"], "authority-change", "{shown}");
    }
}

/// Spec 128 V-1 and I-1: owners that cannot be read are `unknown` and refuse;
/// a record with no scope reads `not-recorded`.
#[test]
fn scope_an_unreadable_index_is_unknown_and_an_old_record_not_recorded() {
    let f = scoped(true, "");
    std::fs::write(
        f.bin.path().join("scope-refusal"),
        r#"{"error":{"kind":"stale","message":"index is stale"},"schemaVersion":"1.1.0"}"#,
    )
    .unwrap();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    let fold = review::fold(&f.chain(), RUN);
    let detail = &fold.acceptance(1).unwrap().detail;
    assert_eq!(detail.reason.as_deref(), Some("authority-change"));
    assert!(detail.authority_paths.is_empty());
    let (scope, _) = scope_of(&f);
    assert_eq!(scope["verdict"], "unknown");
    assert!(
        scope["reason"].as_str().unwrap().contains("index is stale"),
        "{scope}"
    );
    assert_eq!(scope["paths"], json!([]));

    let mut older = serde_json::to_value(detail).unwrap();
    older.as_object_mut().unwrap().remove("scope");
    let older: review::Acceptance = serde_json::from_value(older).unwrap();
    assert!(older.scope.is_none());
    review::append(
        &mut f.chain(),
        RUN,
        1,
        review::ACCEPTANCE_SUBJECT,
        "acceptance",
        &older,
        "2026-12-05T00:00:00Z",
    )
    .unwrap();
    let (_, shown) = f.show();
    assert_eq!(shown["acceptance"]["scope"], "not-recorded", "{shown}");
}

/// Spec 107: a base that declares `check` as its delivery check, and an
/// attempt that ran.
fn with_delivery_check(check: Value, session: &str) -> Fixture {
    let f = Fixture::with_project(Some(json!({"acceptance": {"delivery_check": check}})));
    std::fs::write(f.bin.path().join("session.sh"), session).unwrap();
    f.run();
    f
}

/// The acceptance in force's delivery check, as the record holds it.
fn recorded_check(f: &Fixture) -> Option<review::DeliveryCheck> {
    review::fold(&f.chain(), RUN)
        .acceptance(f.attempt())
        .unwrap()
        .detail
        .delivery_check
        .clone()
}

/// Spec 107 R-1: with nothing declared, `accept` is as before and the record
/// carries no `deliveryCheck`.
#[test]
fn delivery_check_absent_changes_nothing_and_records_no_member() {
    let f = Fixture::new(None);
    f.run();
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    assert_eq!(recorded_check(&f), None);
    let (_, shown) = f.show();
    assert!(
        shown["acceptance"].get("deliveryCheck").is_none(),
        "{shown}"
    );
}

/// Spec 107 R-2 and R-4: a declared check that passes is accepted, and the
/// record names what ran.
#[test]
fn delivery_check_a_passing_check_is_accepted_and_recorded() {
    let f = with_delivery_check(json!(["test", "-f", "session-work.txt"]), "");
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    let check = recorded_check(&f).unwrap();
    assert_eq!(check.command, ["test", "-f", "session-work.txt"]);
    assert_eq!(check.state, review::DeliveryCheckState::Passed);
    assert_eq!(check.exit_code, Some(0));
    let (_, shown) = f.show();
    assert_eq!(shown["acceptance"]["deliveryCheck"]["state"], "passed");
    assert_eq!(shown["acceptance"]["deliveryCheck"]["exitCode"], 0);
}

/// Spec 107 R-3: a check that fails is not accepted, with a reason no failing
/// Verification command produces; a failing Verification runs no check.
#[test]
fn delivery_check_a_failing_check_is_not_accepted_with_its_own_reason() {
    let f = with_delivery_check(json!(["sh", "-c", "exit 3"]), "");
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    assert!(answer["receipt"].is_null(), "{answer}");
    assert_eq!(answer["reason"]["reason"], "delivery-check-did-not-pass");
    assert_eq!(answer["reason"]["check"]["exitCode"], 3, "{answer}");
    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    assert_eq!(record.detail.word, "failed");
    assert_eq!(
        record.detail.reason.as_deref(),
        Some("delivery-check-did-not-pass")
    );
    let check = record.detail.delivery_check.unwrap();
    assert_eq!(check.state, review::DeliveryCheckState::Failed);
    assert_eq!(check.exit_code, Some(3));
    let (_, shown) = f.show();
    assert_eq!(shown["next"], "operator", "{shown}");
    assert_eq!(shown["nextReason"], "not-accepted", "{shown}");
    assert_eq!(shown["acceptance"]["reason"], "delivery-check-did-not-pass");

    // The spec's own Verification failing is `suite-did-not-pass`, and the
    // check is not run.
    let (code, _) = f.accept("false");
    assert_eq!(code, 1);
    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    assert_eq!(record.detail.reason.as_deref(), Some("suite-did-not-pass"));
    assert_eq!(record.detail.delivery_check, None);
}

/// Spec 107 R-3: a check that cannot be started, or a declaration that is
/// malformed, fails closed as `unknown`.
#[test]
fn delivery_check_that_cannot_start_or_is_malformed_fails_closed() {
    for (check, says) in [
        (json!(["no-such-program-107"]), "does not resolve"),
        (json!(["./check.sh"]), "does not resolve"),
        (json!("make code"), "not a list"),
        (json!([]), "is empty"),
    ] {
        let f = with_delivery_check(check.clone(), "");
        let (code, answer) = f.accept("true");
        assert_eq!(code, 1, "{check}: {answer}");
        assert_eq!(answer["reason"]["reason"], "delivery-check-did-not-pass");
        let recorded = recorded_check(&f).unwrap();
        assert_eq!(recorded.state, review::DeliveryCheckState::Unknown);
        assert_eq!(recorded.exit_code, None);
        let reason = recorded.reason.unwrap_or_default();
        assert!(reason.contains(says), "{check}: {reason}");
    }
}

/// Spec 107 section 3.1: the check is the base's. A candidate that removes
/// its declaration is still judged by it, and is held as an authority change.
#[test]
fn delivery_check_the_bases_check_runs_when_the_candidate_removes_it() {
    let f = with_delivery_check(
        json!(["sh", "-c", "exit 4"]),
        "printf '{\"version\":2}' > .statecraft/environment.json\n",
    );
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    assert!(record.detail.authority_change(), "{answer}");
    let check = record.detail.delivery_check.unwrap();
    assert_eq!(check.command, ["sh", "-c", "exit 4"]);
    assert_eq!(check.exit_code, Some(4));
}

#[test]
fn a_malformed_policy_at_the_base_refuses_the_decision_naming_the_entry() {
    let f = Fixture::accepted(Some(json!({"decision": {"mode": "policy"}})));
    let (code, refused) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "malformed-policy");
    assert!(refused["detail"].as_str().unwrap().contains("requires"));
    let (_, shown) = f.show();
    assert!(shown["policy"]["malformed"].is_string(), "{shown}");
}

/// The rework attempt's intent, as the record holds it.
fn rework_intent(f: &Fixture, attempt: u32) -> Value {
    f.chain()
        .entries()
        .iter()
        .find(|e| {
            e.kind == statecraft_run::Kind::Intent
                && e.run_id == RUN
                && e.attempt == attempt
                && e.subject == statecraft_run::session::INTENT_SUBJECT
        })
        .map(|e| e.detail.clone())
        .unwrap()
}

/// Section 3.8 and section 3.13: a rework is a new attempt on the run's base
/// whose prompt carries the held findings as data, and it is refused at the
/// bound. Spec 083 section 3.14: the account names why a person is needed.
#[test]
fn rework_carries_the_findings_to_a_new_attempt_and_is_refused_at_the_bound() {
    let f = Fixture::accepted(None);
    let root = f.root();
    let rework = |spec: &str| f.json(&["run", &root, spec, "--rework", RUN]);
    // Nothing is held yet.
    let before = f.records();
    let (code, refused) = rework(RUN);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-held")),
        "{refused}"
    );
    assert_eq!(f.records(), before);
    // A rework copies the run's work order and takes no other flag.
    let usage = f.cli(&["run", &root, RUN, "--rework", RUN, "--budget", "60s"]);
    assert_eq!(usage.status.code(), Some(3));

    std::fs::write(f.bin.path().join("keep-prompt"), "").unwrap();
    for attempt in 1..=3u32 {
        f.verdict("spec-conformance", two_findings());
        let (code, held) = f.verb(&["review", "hold"], &["bart", "fix", "both"]);
        assert_eq!(code, 0, "{held}");
        let (_, shown) = f.show();
        if attempt == 3 {
            assert_eq!(shown["next"], "operator", "{shown}");
            assert_eq!(shown["nextReason"], "rework-bound");
            break;
        }
        assert_eq!(shown["next"], "rework", "{shown}");
        assert!(shown.get("nextReason").is_none());
        // The run is named after its spec, and a rework names that spec.
        let (code, refused) = rework("108-other");
        assert_eq!((code, refused["reason"].as_str()), (2, Some("not-held")));

        // `run` plans the suite the producer names; the fixture's accepting
        // suite is named only while `accept` runs.
        std::fs::remove_file(f.bin.path().join("suite")).unwrap();
        let (code, answer) = rework(RUN);
        assert_eq!(code, 0, "{answer}");
        assert_eq!(f.attempt(), attempt + 1);
        let intent = rework_intent(&f, attempt + 1);
        let carried = &intent["rework"];
        assert_eq!(carried["findings"].as_array().unwrap().len(), 2, "{intent}");
        assert!(
            carried["decision"]
                .as_str()
                .unwrap()
                .starts_with("decision-")
        );
        assert!(carried["blockDigest"].is_string());
        // The run's recorded base, so the candidate stays one change.
        assert_eq!(
            intent["baseCommit"],
            rework_intent(&f, 1)["baseCommit"],
            "{intent}"
        );
        // The findings reached the session as data, after the run's prompt.
        let prompt = std::fs::read_to_string(f.workspace().join("prompt.txt")).unwrap();
        assert!(
            prompt.contains("BEGIN STATECRAFT REVIEW FINDINGS"),
            "{prompt}"
        );
        assert!(prompt.contains("Spec-Drift-Waiver: wrong"), "{prompt}");
        assert!(prompt.contains("fix both"), "{prompt}");
        // A rework attempt is accepted as any attempt is.
        let (code, accepted) = f.accept("true");
        assert_eq!(code, 0, "{accepted}");
    }
    assert_eq!(f.attempt(), 3);
    let before = f.records();
    let (code, refused) = rework(RUN);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("rework-bound")),
        "{refused}"
    );
    assert_eq!(f.records(), before, "a refused rework appends nothing");
}

/// Spec 108: run 091's shape. Three attempts produce nothing a review can
/// decide on (refused, interrupted, completed with an empty candidate) and
/// spend none of the bound; the fourth, the first with a candidate, is held
/// and reworked.
#[test]
fn counted_three_dead_attempts_spend_none_of_the_bound() {
    let f = Fixture::new(None);
    let root = f.root();
    let stream = |name: &str| {
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../statecraft-adapter-claude-code/testdata/stream")
                .join(name),
            f.bin.path().join("native.jsonl"),
        )
        .unwrap();
    };
    let outcome = |n: usize| {
        statecraft_run::session::runs(&f.chain())
            .into_iter()
            .find(|r| r.id == RUN)
            .unwrap()
            .attempts[n - 1]
            .clone()
    };
    use statecraft_run::attempt::Outcome;
    stream("denied.jsonl");
    f.json(&["run", &root, RUN]);
    assert_eq!(outcome(1).outcome, Some(Outcome::Refused));
    stream("api-error.jsonl");
    f.json(&["run", &root, RUN]);
    assert_eq!(outcome(2).outcome, Some(Outcome::Interrupted));
    // The session leaves the workspace as the base had it: an empty
    // candidate (spec 084 section 3.5).
    stream("success.jsonl");
    std::fs::write(
        f.bin.path().join("session.sh"),
        "/bin/rm -f session-work.txt\n",
    )
    .unwrap();
    f.run();
    let third = outcome(3);
    assert_eq!(third.outcome, Some(Outcome::Completed));
    assert_eq!(
        third.candidate.map(|c| c.state),
        Some(statecraft_run::candidate::State::Empty)
    );
    std::fs::remove_file(f.bin.path().join("session.sh")).unwrap();
    f.run();
    assert_eq!(f.attempt(), 4);
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    f.verdict("spec-conformance", two_findings());
    let (code, held) = f.verb(&["review", "hold"], &["bart", "fix", "both"]);
    assert_eq!(code, 0, "{held}");

    let (_, shown) = f.show();
    assert_eq!(shown["attempt"], 4, "{shown}");
    assert_eq!(
        shown["attempts"],
        json!({"count": 1, "bound": 3}),
        "{shown}"
    );
    assert_eq!(shown["next"], "rework", "{shown}");
    let text = f.cli(&["review", "show", &root, RUN]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains(&format!("run {RUN} attempt 4, 1 of at most 3 counted")),
        "{text}"
    );

    std::fs::remove_file(f.bin.path().join("suite")).unwrap();
    let (code, answer) = f.json(&["run", &root, RUN, "--rework", RUN]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.attempt(), 5);
}

/// Section 3.13: a hold whose only reason is a missing verdict has nothing a
/// builder can act on.
#[test]
fn a_rework_of_a_hold_with_no_finding_has_nothing_to_rework() {
    let f = Fixture::accepted(Some(policy()));
    let (code, held) = f.verb(&["review", "decide"], &[]);
    assert_eq!(code, 1, "{held}");
    let (_, shown) = f.show();
    assert_eq!(shown["next"], "operator");
    assert_eq!(shown["nextReason"], "hold-not-reworkable", "{shown}");
    let root = f.root();
    let (code, refused) = f.json(&["run", &root, RUN, "--rework", RUN]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("nothing-to-rework")),
        "{refused}"
    );
    assert_eq!(f.attempt(), 1);
    // A candidate that moved after the hold is refused before any attempt.
    let g = Fixture::accepted(None);
    g.verdict("spec-conformance", two_findings());
    assert_eq!(g.verb(&["review", "hold"], &["bart", "fix"]).0, 0);
    std::fs::write(g.workspace().join("source.txt"), "moved").unwrap();
    let root = g.root();
    let (code, refused) = g.json(&["run", &root, RUN, "--rework", RUN]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("candidate-moved")),
        "{refused}"
    );
    assert_eq!(g.attempt(), 1);
}

/// Spec 138 through the verbs: a suite check that fails is named in the
/// record with the size and digest of its tails, the bytes are in files
/// under the product home and in no JSON answer, and `review show --output`
/// prints only bytes that match the record.
#[test]
fn suite_detail_a_failed_check_is_named_and_its_tails_are_shown_only_on_request() {
    let f = Fixture::new(None);
    f.run();
    let suite = "printf 'TAIL%sOUT' -; printf 'TAIL%sERR' - >&2; exit 7";
    let (code, answer) = f.accept(suite);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["reason"]["reason"], "suite-did-not-pass", "{answer}");
    assert!(!answer.to_string().contains("TAIL-"), "{answer}");

    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    let entries = record.detail.suite.clone().expect("the suite was reached");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].command, suite);
    assert_eq!(entries[0].state, review::DeliveryCheckState::Failed);
    assert_eq!(entries[0].exit_code, Some(7));
    let output = entries[0]
        .output
        .clone()
        .expect("a failed check keeps tails");
    assert_eq!((output.stdout.bytes, output.stdout.kept), (8, 8));
    assert_eq!((output.stderr.bytes, output.stderr.kept), (8, 8));
    assert!(
        !serde_json::to_string(&record).unwrap().contains("TAIL-"),
        "no tail byte in the run record"
    );

    // The files are beside the chain, in the product home.
    let dir = review::output_dir(f.home.path(), f.target.path(), RUN, 1);
    assert_eq!(std::fs::read(dir.join("1.stdout")).unwrap(), b"TAIL-OUT");
    assert_eq!(std::fs::read(dir.join("1.stderr")).unwrap(), b"TAIL-ERR");

    // `review show --json` passes the entries through, without a byte.
    let (_, shown) = f.show();
    assert_eq!(shown["acceptance"]["suite"][0]["state"], "failed");
    assert_eq!(shown["acceptance"]["suite"][0]["exitCode"], 7);
    assert_eq!(
        shown["acceptance"]["suite"][0]["output"]["stdout"]["sha256"],
        output.stdout.sha256
    );
    assert_eq!(shown["next"], "operator", "{shown}");
    assert_eq!(shown["nextReason"], "not-accepted", "{shown}");
    assert!(!shown.to_string().contains("TAIL-"), "{shown}");

    // Its human output names the first check that did not pass and where
    // its tails are, and prints no byte of them.
    let root = f.root();
    let human = |rest: &[&str]| {
        let mut args = vec!["review", "show", root.as_str(), RUN];
        args.extend_from_slice(rest);
        let out = f.cli(&args);
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let (_, text) = human(&[]);
    assert!(
        text.contains(&format!(
            "Suite: 1 of 1 did not pass: `{suite}` failed, exit 7\n"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "  stdout tail: {} (8 of 8 bytes)\n",
            dir.join("1.stdout").display()
        )),
        "{text}"
    );
    assert!(
        !text.contains("TAIL-OUT") && !text.contains("TAIL-ERR"),
        "{text}"
    );

    // `--output 1` prints the two tails; with `--json`, no byte of them.
    let (code, text) = human(&["--output", "1"]);
    assert_eq!(code, 0, "{text}");
    let (out, err) = (
        text.find("TAIL-OUT").unwrap(),
        text.find("TAIL-ERR").unwrap(),
    );
    assert!(out < err, "stdout then stderr: {text}");
    let (code, answer) = f.verb(&["review", "show"], &["--output", "1"]);
    assert_eq!(
        (code, &answer),
        (f.show().0, &shown),
        "the record and no more"
    );
    assert!(!answer.to_string().contains("TAIL-"), "{answer}");

    // An operand that names no entry is refused.
    for operand in ["2", "0", "x", "delivery-check"] {
        let out = f.cli(&["review", "show", &root, RUN, "--output", operand, "--json"]);
        assert_eq!(out.status.code(), Some(2), "{operand}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("no-such-entry"),
            "{operand}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    // A tail altered after the record was written is a finding, and its
    // bytes are not printed as the check's output.
    std::fs::write(dir.join("1.stderr"), b"FORGED!!").unwrap();
    let (code, text) = human(&["--output", "1"]);
    assert_eq!(code, 1, "{text}");
    assert!(!text.contains("FORGED"), "{text}");
    let (_, text) = human(&[]);
    assert!(
        text.contains("  stderr tail: tail does not match the record\n"),
        "{text}"
    );
    std::fs::remove_file(dir.join("1.stdout")).unwrap();
    let (_, text) = human(&[]);
    assert!(text.contains("  stdout tail: tail missing\n"), "{text}");

    // Accepting again replaces the attempt's files: a check that passes
    // keeps nothing, and there is then no output to print.
    let (code, answer) = f.accept("true");
    assert_eq!(code, 0, "{answer}");
    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    let entries = record.detail.suite.expect("the suite was reached");
    assert_eq!(entries[0].state, review::DeliveryCheckState::Passed);
    assert!(entries[0].output.is_none());
    assert!(!dir.exists(), "the earlier tails are gone");
    let out = f.cli(&["review", "show", &root, RUN, "--output", "1", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("no-output"));
}

/// Spec 138 section 3.3: a declared delivery check that fails keeps its
/// tails under the same rule, and the suite's entries beside it passed.
#[test]
fn suite_detail_a_failed_delivery_check_keeps_its_tails() {
    let f = with_delivery_check(
        json!([
            "sh",
            "-c",
            "printf 'CHECK%sOUT' -; printf 'CHECK%sERR' - >&2; exit 3"
        ]),
        "",
    );
    let (code, answer) = f.accept("true");
    assert_eq!(code, 1, "{answer}");
    assert!(!answer.to_string().contains("CHECK-"), "{answer}");
    let record = review::fold(&f.chain(), RUN).acceptance(1).unwrap().clone();
    let entries = record.detail.suite.clone().expect("the suite was reached");
    assert_eq!(entries[0].state, review::DeliveryCheckState::Passed);
    let check = record.detail.delivery_check.clone().unwrap();
    let output = check.output.expect("a failed check keeps tails");
    assert_eq!((output.stdout.bytes, output.stdout.kept), (9, 9));
    let dir = review::output_dir(f.home.path(), f.target.path(), RUN, 1);
    assert_eq!(
        std::fs::read(dir.join("delivery-check.stdout")).unwrap(),
        b"CHECK-OUT"
    );
    assert_eq!(
        std::fs::read(dir.join("delivery-check.stderr")).unwrap(),
        b"CHECK-ERR"
    );
    let root = f.root();
    let out = f.cli(&["review", "show", &root, RUN]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("Delivery check: `sh -c printf 'CHECK%sOUT' -; printf 'CHECK%sERR' - >&2; exit 3` failed, exit 3\n"),
        "{text}"
    );
    assert!(!text.contains("CHECK-OUT"), "{text}");
    let out = f.cli(&["review", "show", &root, RUN, "--output", "delivery-check"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("CHECK-OUT") && text.contains("CHECK-ERR"),
        "{text}"
    );
    // The suite's own entry passed, so it has no output to print.
    let out = f.cli(&["review", "show", &root, RUN, "--output", "1", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("no-output"));
}

// ---------------------------------------------------------------------------
// Spec 126: expected-state operands on `review land` and `review hold`.
// ---------------------------------------------------------------------------

/// The verb with `--json`: its exit code, the envelope's error kind and the
/// payload.
fn expecting(f: &Fixture, verb: &str, rest: &[&str]) -> (i32, Option<String>, Value) {
    let root = f.root();
    let mut args = vec!["review", verb, root.as_str(), RUN];
    args.extend(rest);
    args.push("--json");
    let out = f.cli(&args);
    let v = json_naming::from_output(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
    let kind = v["error"]["kind"].as_str().map(str::to_string);
    (
        out.status.code().unwrap(),
        kind,
        json_naming::payload(&v).clone(),
    )
}

/// Spec 126 section 3.7 rows 1 and 2: a hold recorded after the caller read
/// `decision: null` refuses that caller's land, naming the hold and its
/// operator, and appends nothing; the hold's digest is the expectation that
/// records the land, as today.
#[test]
fn expect_decision_refuses_a_land_over_a_hold_the_caller_did_not_see() {
    let f = Fixture::accepted(None);
    let (_, shown) = f.show();
    assert_eq!(shown["decision"], Value::Null, "{shown}");
    let acceptance = shown["acceptance"]["digest"].as_str().unwrap().to_string();

    let (code, held) = f.verb(&["review", "hold"], &["ana", "not", "yet"]);
    assert_eq!(code, 0, "{held}");
    let hold = &held["decision"];

    let before = f.records();
    let (code, kind, refused) = expecting(
        &f,
        "land",
        &["bart", "ship", "it", "--expect-decision", "none"],
    );
    assert_eq!(code, 2, "{refused}");
    assert_eq!(kind.as_deref(), Some("stale"));
    assert_eq!(refused["outcome"], "refused");
    assert_eq!(refused["reason"], "stale-decision");
    assert_eq!(refused["expected"], "none");
    assert_eq!(refused["current"], hold["digest"]);
    assert_eq!(refused["decision"]["id"], hold["id"]);
    assert_eq!(refused["decision"]["digest"], hold["digest"]);
    assert_eq!(refused["decision"]["value"], "hold");
    assert_eq!(
        refused["decision"]["by"],
        json!({"kind": "operator", "name": "ana"})
    );
    let detail = refused["detail"].as_str().unwrap();
    assert!(
        detail.contains("decision-000001") && detail.contains("ana"),
        "{detail}"
    );
    assert_eq!(f.records(), before, "a stale expectation appends nothing");

    // Every operand that holds: the land is recorded as it is today.
    let digest = hold["digest"].as_str().unwrap();
    let (code, kind, landed) = expecting(
        &f,
        "land",
        &[
            "--expect-attempt=1",
            "bart",
            "--expect-acceptance",
            &acceptance,
            "ship",
            "it",
            &format!("--expect-decision={digest}"),
        ],
    );
    assert_eq!((code, kind), (0, None), "{landed}");
    assert_eq!(landed["decision"]["value"], "land");
    assert_eq!(landed["decision"]["reason"], "ship it");
    assert_eq!(f.records(), before + 1);

    // A stale hold too: the land is in force now.
    let (code, _, refused) = expecting(
        &f,
        "hold",
        &["ana", "wait", &format!("--expect-decision={digest}")],
    );
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("stale-decision"))
    );
    assert_eq!(refused["current"], landed["decision"]["digest"]);
    assert_eq!(f.records(), before + 1);
}

/// Spec 126 section 3.2: the decision compared is the one `review show`
/// reports, so a decision bound to a candidate the branch has left is not in
/// force and `none` holds.
#[test]
fn expect_decision_reads_the_decision_in_force_as_review_show_does() {
    let f = Fixture::accepted(None);
    assert_eq!(f.verb(&["review", "hold"], &["ana", "wait"]).0, 0);
    git(
        f.target.path(),
        &["update-ref", "refs/statecraft/candidates/107-x/1", "HEAD"],
    );
    assert_eq!(f.show().1["decision"], Value::Null);
    let (code, _, held) = expecting(&f, "hold", &["ana", "again", "--expect-decision", "none"]);
    assert_eq!(code, 0, "{held}");
}

/// Spec 126 section 3.7 row 4: an acceptance formed after the caller read
/// the account refuses `stale-acceptance`, and not `not-accepted`, whatever
/// the new one reads.
#[test]
fn expect_acceptance_refuses_before_not_accepted() {
    let f = Fixture::accepted(None);
    let old = f.show().1["acceptance"]["digest"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, answer) = f.accept("false");
    assert_ne!(code, 0, "{answer}");
    let (_, shown) = f.show();
    let current = shown["acceptance"]["digest"].as_str().unwrap().to_string();
    assert_ne!(current, old);

    let before = f.records();
    let (code, kind, refused) = expecting(&f, "land", &["bart", "ok", "--expect-acceptance", &old]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(kind.as_deref(), Some("stale"));
    assert_eq!(refused["reason"], "stale-acceptance");
    assert_eq!(refused["expected"], old.as_str());
    assert_eq!(refused["current"], current.as_str());
    assert_eq!(refused["acceptance"]["digest"], current.as_str());
    assert_eq!(f.records(), before);
    // With the current digest the verb reaches its own refusal, as today.
    let (code, _, refused) =
        expecting(&f, "land", &["bart", "ok", "--expect-acceptance", &current]);
    assert_eq!(
        (code, refused["reason"].as_str()),
        (2, Some("not-accepted"))
    );
    // `none` is stale where an acceptance is in force.
    let (_, _, refused) = expecting(&f, "hold", &["bart", "no", "--expect-acceptance=none"]);
    assert_eq!(refused["reason"], "stale-acceptance");
    assert_eq!(f.records(), before);
}

/// Spec 126 section 3.2: the expectations are checked first, in the order
/// attempt, acceptance, decision, before `operator-and-reason-required`.
#[test]
fn expectations_are_checked_first_and_in_order() {
    let f = Fixture::accepted(None);
    let before = f.records();
    let (code, kind, refused) = expecting(
        &f,
        "hold",
        &[
            " ",
            " ",
            "--expect-decision=sha256:x",
            "--expect-acceptance=none",
            "--expect-attempt=2",
        ],
    );
    assert_eq!(code, 2, "{refused}");
    assert_eq!(kind.as_deref(), Some("stale"));
    assert_eq!(refused["reason"], "stale-attempt");
    assert_eq!(refused["current"], "1");
    assert_eq!(refused["attempt"], 1);
    let (_, _, refused) = expecting(
        &f,
        "hold",
        &[
            " ",
            " ",
            "--expect-decision=sha256:x",
            "--expect-acceptance=none",
        ],
    );
    assert_eq!(refused["reason"], "stale-acceptance");
    let (_, _, refused) = expecting(&f, "hold", &[" ", " ", "--expect-decision=sha256:x"]);
    assert_eq!(refused["reason"], "stale-decision");
    assert!(refused.get("decision").is_none(), "{refused}");
    assert_eq!(refused["current"], "none");
    let (_, _, refused) = expecting(&f, "hold", &[" ", " ", "--expect-decision=none"]);
    assert_eq!(refused["reason"], "operator-and-reason-required");
    assert_eq!(f.records(), before);
}

/// Spec 126 section 3.7 row 5: on a delivered run whose decision in force is
/// the caller's expectation, the verb refuses `delivered`, as today.
#[test]
fn expect_decision_that_holds_on_a_delivered_run_is_refused_delivered() {
    let f = Fixture::accepted(None);
    let (code, landed) = f.verb(&["review", "land"], &["bart", "ship"]);
    assert_eq!(code, 0, "{landed}");
    let digest = landed["decision"]["digest"].as_str().unwrap().to_string();
    // Delivery has begun: what `land open` records before its first effect.
    let mut chain = f.chain();
    let candidate = review::fold(&chain, RUN).binding(1).candidate.unwrap();
    review::append(
        &mut chain,
        RUN,
        1,
        review::DELIVERY_SUBJECT,
        "delivery",
        &review::Delivery {
            effect: review::Effect::Commit,
            state: "intent".into(),
            candidate,
            facts: Default::default(),
        },
        "t",
    )
    .unwrap();
    let before = f.records();
    let (code, kind, refused) =
        expecting(&f, "land", &["bart", "again", "--expect-decision", &digest]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(kind.as_deref(), Some("refused"));
    assert_eq!(refused["reason"], "delivered");
    assert_eq!(f.records(), before);
}

/// Spec 126 section 3.7 row 3: a rework attempt refuses the expectation of
/// the earlier one, naming the current attempt.
#[test]
fn expect_attempt_refuses_a_hold_meant_for_an_earlier_attempt() {
    let f = Fixture::accepted(None);
    f.verdict("spec-conformance", two_findings());
    assert_eq!(f.verb(&["review", "hold"], &["bart", "fix", "both"]).0, 0);
    std::fs::remove_file(f.bin.path().join("suite")).unwrap();
    let root = f.root();
    let (code, answer) = f.json(&["run", &root, RUN, "--rework", RUN]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(f.attempt(), 2);
    let before = f.records();
    let (code, kind, refused) = expecting(&f, "hold", &["bart", "late", "--expect-attempt", "1"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(kind.as_deref(), Some("stale"));
    assert_eq!(refused["reason"], "stale-attempt");
    assert_eq!(
        (&refused["expected"], &refused["current"]),
        (&json!("1"), &json!("2"))
    );
    assert_eq!(f.records(), before);
    let (code, _, held) = expecting(&f, "hold", &["bart", "now", "--expect-attempt", "2"]);
    assert_eq!(code, 0, "{held}");
}

/// Spec 126 section 3.7 row 10: an operand with no value, or given twice, is
/// usage, and nothing is read or appended.
#[test]
fn expect_operand_without_a_value_or_twice_is_usage() {
    let f = Fixture::accepted(None);
    let root = f.root();
    let before = f.records();
    for rest in [
        &["bart", "ok", "--expect-decision"][..],
        &["bart", "ok", "--expect-decision="][..],
        &["bart", "--expect-decision", "--expect-attempt=1", "ok"][..],
        &[
            "bart",
            "ok",
            "--expect-decision=none",
            "--expect-decision",
            "none",
        ][..],
        &["bart", "ok", "--expect-attempt=1", "--expect-attempt=1"][..],
    ] {
        for verb in ["land", "hold"] {
            let mut args = vec!["review", verb, root.as_str(), RUN];
            args.extend(rest);
            let out = f.cli(&args);
            assert_eq!(out.status.code(), Some(3), "{verb} {rest:?}");
        }
    }
    // `review show` and `review decide` take none of them.
    for verb in ["show", "decide"] {
        let out = f.cli(&["review", verb, &root, RUN, "--expect-decision=none"]);
        assert_eq!(out.status.code(), Some(3), "{verb}");
    }
    assert_eq!(f.records(), before);
}

/// Spec 183 sections 3.1 and 3.2.
fn chain_bytes(f: &Fixture) -> Vec<u8> {
    std::fs::read(f.chain().path()).unwrap()
}

/// Spec 183 section 3.2.
fn stale_land(f: &Fixture, operands: &[&str], reason: &str) -> Value {
    let before = chain_bytes(f);
    let mut args = vec!["bart", "read"];
    args.extend_from_slice(operands);
    let (code, kind, answer) = expecting(f, "land", &args);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(kind.as_deref(), Some("stale"), "{answer}");
    assert_eq!(answer["reason"], reason, "{answer}");
    assert_eq!(chain_bytes(f), before);
    answer
}

/// Spec 183 section 3.1.
#[test]
fn show_reports_all_three_tamper_words() {
    let f = Fixture::accepted(None);
    for (answer, word) in [
        ("unknown", "unchecked"),
        ("observed", "found"),
        ("none-observed", "clean"),
    ] {
        let mut chain = f.chain();
        let mut entry = chain
            .entries()
            .into_iter()
            .rfind(|e| e.subject == statecraft_run::session::ACCOUNTING_SUBJECT)
            .unwrap();
        entry.detail["tamperFindings"] = json!([]);
        entry.detail["tamperAnswers"] = json!({
            "writeRequest": answer, "recordChange": "none-observed",
        });
        chain
            .append(&format!("tamper-{word}"), "2026-12-25T00:00:00Z", &entry)
            .unwrap();
        let before = chain_bytes(&f);
        assert_eq!(f.show().1["tamper"], word);
        let out = f.cli(&["review", "show", &f.root(), RUN]);
        assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("tamper      {word}")));
        assert_eq!(chain_bytes(&f), before);
    }
    f.verdict("spec-conformance", no_findings());
    let mut chain = f.chain();
    let mut intent = chain
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::record::Kind::Intent
                && e.subject == statecraft_run::session::INTENT_SUBJECT
        })
        .unwrap();
    intent.attempt = 2;
    chain
        .append("next-attempt", "2026-12-25T01:00:00Z", &intent)
        .unwrap();
    let shown = f.show().1;
    assert_eq!(shown["attempt"], 2);
    assert_eq!(shown["tamper"], "unchecked");
    assert_eq!(shown["verdictsDigest"], "none");
    assert_eq!(shown["verdicts"], json!([]));
}

/// Spec 183 sections 3.1 and 3.6.
#[test]
fn verdicts_digest_binds_record_order_and_standing_without_a_new_verdict() {
    use statecraft_environment::digest::digest_bytes;
    let f = Fixture::accepted(None);
    assert_eq!(f.show().1["verdictsDigest"], "none");
    f.verdict("spec-conformance", no_findings());
    let shown = f.show().1;
    let digest = shown["verdicts"][0]["digest"].as_str().unwrap();
    let expected = digest_bytes(format!("{digest} counted\n").as_bytes());
    assert_eq!(shown["verdictsDigest"], expected);
    assert_eq!(expected.len(), 64);
    assert!(
        expected
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let out = f.cli(&["review", "show", &f.root(), RUN]);
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("verdictsDigest {expected}")));
    let answer = stale_land(&f, &["--expect-verdicts", "none"], "stale-verdicts");
    assert_eq!(answer["expected"], "none");
    assert_eq!(answer["current"], expected);

    f.verdict("another-check", two_findings());
    let before = f.show().1;
    assert_ne!(before["verdictsDigest"], expected);
    stale_land(&f, &["--expect-verdicts", &expected], "stale-verdicts");
    assert_eq!(f.accept("false").0, 1);
    let after = f.show().1;
    assert_eq!(after["verdicts"].as_array().unwrap().len(), 2);
    assert_eq!(after["verdicts"][0]["standing"], "superseded");
    assert_eq!(after["verdicts"][1]["standing"], "holds");
    let second = before["verdicts"][1]["digest"].as_str().unwrap();
    assert_eq!(
        after["verdictsDigest"],
        digest_bytes(format!("{digest} superseded\n{second} holds\n").as_bytes())
    );
    assert_ne!(before["verdictsDigest"], after["verdictsDigest"]);
    let old_acceptance = before["acceptance"]["digest"].as_str().unwrap();
    let old_verdicts = before["verdictsDigest"].as_str().unwrap();
    stale_land(
        &f,
        &[
            "--expect-verdicts",
            old_verdicts,
            "--expect-acceptance",
            old_acceptance,
        ],
        "stale-acceptance",
    );
    stale_land(&f, &["--expect-verdicts", old_verdicts], "stale-verdicts");
}

/// Spec 183 section 3.2.
#[test]
fn expect_head_and_verdicts_match_in_both_operand_forms() {
    for equals in [false, true] {
        let f = Fixture::accepted(None);
        for with_verdict in [false, true] {
            if with_verdict {
                f.verdict("spec-conformance", no_findings());
            }
            let shown = f.show().1;
            let head = shown["candidate"]["branchHead"].as_str().unwrap();
            let verdicts = shown["verdictsDigest"].as_str().unwrap();
            let acceptance = shown["acceptance"]["digest"].as_str().unwrap();
            let decision = shown["decision"]["digest"].as_str().unwrap_or("none");
            let before = f.records();
            let operands = if equals {
                vec![
                    format!("--expect-head={head}"),
                    format!("--expect-verdicts={verdicts}"),
                ]
            } else {
                vec![
                    "--expect-head".into(),
                    head.into(),
                    "--expect-verdicts".into(),
                    verdicts.into(),
                ]
            };
            let mut args = vec![
                "bart",
                "read",
                "--expect-attempt=1",
                "--expect-acceptance",
                acceptance,
                "--expect-decision",
                decision,
            ];
            args.extend(operands.iter().map(String::as_str));
            let (code, kind, landed) = expecting(&f, "land", &args);
            assert_eq!((code, kind), (0, None), "{landed}");
            assert_eq!(landed["decision"]["value"], "land");
            assert_eq!(f.records(), before + 1);
        }
    }
}

/// Spec 183 section 3.2.
#[test]
fn expect_operands_compare_attempt_head_acceptance_verdicts_decision_in_order() {
    let f = Fixture::accepted(None);
    let operands = [
        "--expect-attempt=2",
        "--expect-head=wrong",
        "--expect-acceptance=wrong",
        "--expect-verdicts=wrong",
        "--expect-decision=wrong",
    ];
    for (i, reason) in [
        "stale-attempt",
        "stale-head",
        "stale-acceptance",
        "stale-verdicts",
        "stale-decision",
    ]
    .iter()
    .enumerate()
    {
        stale_land(&f, &operands[i..], reason);
    }
    let shown = f.show().1;
    let answer = stale_land(&f, &["--expect-head=wrong"], "stale-head");
    assert_eq!(answer["expected"], "wrong");
    assert_eq!(answer["current"], shown["candidate"]["branchHead"]);
    stale_land(&f, &["--expect-head=none"], "stale-head");
    let base = statecraft_run::session::runs(&f.chain())[0].attempts[0]
        .base_commit
        .clone();
    stale_land(&f, &["--expect-head", &base], "stale-head");
    let head = shown["candidate"]["branchHead"].as_str().unwrap();
    git(
        f.target.path(),
        &["update-ref", "-d", "refs/statecraft/candidates/107-x/1"],
    );
    assert_eq!(f.show().1["candidate"]["branchHead"], Value::Null);
    for given in [head, "none"] {
        let answer = stale_land(&f, &["--expect-head", given], "stale-head");
        assert_eq!(answer["current"], Value::Null);
    }
}

/// Spec 183 section 3.2.
#[test]
fn expect_head_with_no_candidate_and_unreadable_reference() {
    let f = Fixture::new(None);
    let mut chain = f.chain();
    let entry = statecraft_run::record::Entry {
        kind: statecraft_run::record::Kind::Intent,
        run_id: RUN.into(),
        attempt: 1,
        subject: statecraft_run::session::INTENT_SUBJECT.into(),
        idempotency_key: None,
        effect_id: Default::default(),
        detail: json!({"baseCommit": "HEAD"}),
    };
    chain
        .append("no-candidate", "2026-12-25T00:00:00Z", &entry)
        .unwrap();
    assert_eq!(f.show().1["candidate"], Value::Null);
    assert_eq!(f.show().1["tamper"], "unchecked");
    assert!(
        statecraft_run::session::runs(&chain)[0].attempts[0]
            .candidate
            .is_none()
    );
    for given in ["none", "not-this-head"] {
        assert_eq!(
            stale_land(&f, &["--expect-head", given], "stale-head")["current"],
            Value::Null
        );
    }

    let f = Fixture::accepted(None);
    std::fs::write(
        f.target
            .path()
            .join(".git/refs/statecraft/candidates/107-x/1"),
        "ref: /untrusted\n",
    )
    .unwrap();
    for operand in ["--expect-head=wrong", "--expect-verdicts=wrong"] {
        let before = chain_bytes(&f);
        let (code, _, answer) =
            expecting(&f, "land", &["bart", "read", "--expect-attempt=2", operand]);
        assert_eq!(code, 2, "{answer}");
        assert_eq!(answer["reason"], "candidate-unreadable");
        assert_eq!(chain_bytes(&f), before);
    }
}

/// Spec 183 section 3.2.
#[test]
fn expect_new_operands_reject_hold_repetition_and_empty_or_missing_values() {
    let f = Fixture::accepted(None);
    let before = chain_bytes(&f);
    for flag in ["--expect-head", "--expect-verdicts"] {
        for operands in [
            vec![flag.to_string()],
            vec![format!("{flag}=")],
            vec![flag.into(), "".into()],
            vec![flag.into(), "--expect-attempt=1".into()],
            vec![format!("{flag}=none"), flag.into(), "none".into()],
            vec![flag.into(), "none".into(), format!("{flag}=none")],
        ] {
            let root = f.root();
            let mut args = vec!["review", "land", &root, RUN, "bart", "read"];
            args.extend(operands.iter().map(String::as_str));
            assert_eq!(f.cli(&args).status.code(), Some(3), "{args:?}");
        }
        for operands in [
            vec![flag.into(), "none".into()],
            vec![format!("{flag}=none")],
        ] {
            let root = f.root();
            let mut args = vec!["review", "hold", &root, RUN, "bart", "read"];
            args.extend(operands.iter().map(String::as_str));
            let out = f.cli(&args);
            assert_eq!(out.status.code(), Some(3), "{args:?}");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("unknown"),
                "{out:?}"
            );
        }
    }
    assert_eq!(chain_bytes(&f), before);
}
