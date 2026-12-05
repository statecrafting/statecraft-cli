//! Spec 082 through the built binary: the acceptance record `accept` appends,
//! and `review show`, `review decide`, `review land` and `review hold` over
//! it.
//!
//! No provider is launched for a judge here: a verdict is appended to the
//! record as `review run` appends one, and the verbs under test read it. The
//! producer is the stub `contract_binding.rs` uses, and the builder's session
//! is a script that replays a recorded stream.

#![cfg(unix)]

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

/// Spec 105 I-1: the run's own spec text, a spec the candidate adds and a
/// derived shard are not held.
#[test]
fn cross_spec_the_own_spec_a_new_spec_and_derived_shards_are_accepted() {
    let f = with_two_specs(concat!(
        "printf 'decision\\n' >> specs/107-x/spec.md\n",
        "/bin/mkdir -p specs/108-new\n",
        "printf '# new\\n' > specs/108-new/spec.md\n",
        "printf changed > .statecraft/derived/001-other.json\n",
    ));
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
