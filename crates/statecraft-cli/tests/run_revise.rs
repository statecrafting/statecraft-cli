//! Spec 131 sections 3.7 and 3.8 through the built binary: `run --revise
//! <return-id>` dispatches one attempt against a returned draft, and its
//! acceptance is the spec-spine edit plan, not the declared suite.
//!
//! The builder's session is the review fixture's script, which replays a
//! recorded stream and then runs `session.sh` in the workspace; no provider
//! is spawned. The producer's `edit-plan` answer is a file the test writes.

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

use draft_fixture::{FILE_ITEM, SPEC, digest, ready_plan, refused_plan, text};
use review_fixture::{Fixture, RUN, git};
use serde_json::{Value, json};
use statecraft_run::review;

/// A returned draft: committed, returned over its bytes, then the checkout
/// moved on with a commit that leaves the draft alone.
fn returned() -> (Fixture, String, String) {
    let f = Fixture::new(None);
    f.with_draft_answers();
    let original = f.commit_draft("");
    let at = draft_fixture::head(f.target.path());
    let (code, answer) = f.spec_return(
        &digest(&original),
        &["high:R-1:the rule has no bound", "low:spec:tidy"],
    );
    assert_eq!(code, 0, "{answer}");
    f.commit_elsewhere("later.txt");
    assert_ne!(draft_fixture::head(f.target.path()), at);
    (f, original, at)
}

fn revise(f: &Fixture, id: &str) -> (i32, Value) {
    f.json(&["run", &f.root(), RUN, "--revise", id])
}

/// The run a revision of the fixture's draft against its first return
/// belongs to (spec 135 section 3.4): never the run named after the spec.
const REVISION: &str = "107-x.return-000001";

/// The first attempt's intent detail.
fn intent(f: &Fixture) -> Value {
    f.chain()
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::record::Kind::Intent
                && e.subject == statecraft_run::session::INTENT_SUBJECT
                && e.run_id == REVISION
        })
        .expect("an intent")
        .detail
}

#[test]
fn a_revision_starts_at_the_returns_commit_with_the_findings_in_its_prompt() {
    let (f, _, at) = returned();
    // A draft is not scheduled for building, and a return changes nothing in
    // that.
    let out = f.cli(&["run", &f.root(), RUN]);
    assert_ne!(out.status.code(), Some(0));
    assert!(f.chain().records().is_empty());

    std::fs::write(f.bin.path().join("keep-prompt"), "").unwrap();
    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 0, "{answer}");

    let detail = intent(&f);
    let entry = &f.return_lines()[0];
    // The work order names the return and its record hash.
    assert_eq!(detail["workOrder"]["revise"]["return"], "return-000001");
    assert_eq!(
        detail["workOrder"]["revise"]["recordHash"],
        entry["recordHash"]
    );
    // The attempt starts from the commit the return read, not from HEAD.
    assert_eq!(detail["baseCommit"], at.as_str());
    assert_ne!(
        detail["baseCommit"],
        draft_fixture::head(f.target.path()).as_str()
    );
    // The intent records the return, the finding ids and the block's digest.
    assert_eq!(detail["revise"]["return"], "return-000001");
    let ids: Vec<&str> = entry["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(detail["revise"]["findings"], json!(ids));
    assert_eq!(detail["revise"]["blockDigest"].as_str().unwrap().len(), 64);
    assert_eq!(detail["admission"]["by"], "revise");
    assert!(detail.get("rework").is_none());

    // The prompt the session was given: the revision text, then the block.
    let prompt = std::fs::read_to_string(
        statecraft_run::workspace::workspace_path(f.target.path(), REVISION).join("prompt.txt"),
    )
    .unwrap();
    assert!(prompt.contains("declined to ratify"), "{prompt}");
    assert!(
        prompt.contains(&format!("specs/{SPEC}/spec.md")),
        "{prompt}"
    );
    let block: Vec<&str> = prompt
        .lines()
        .skip_while(|l| *l != statecraft_run::rework::BEGIN)
        .skip(1)
        .take_while(|l| *l != statecraft_run::rework::END)
        .collect();
    assert_eq!(block.len(), 3, "two findings and the reason: {prompt}");
    let first: Value = serde_json::from_str(block[0]).unwrap();
    assert_eq!(first["id"], ids[0]);
    assert_eq!(first["severity"], "high");
    assert_eq!(first["anchor"], "R-1");
    assert_eq!(first["summary"], "the rule has no bound");
    assert_eq!(
        serde_json::from_str::<Value>(block[2]).unwrap()["operatorReason"],
        "not ready to ratify"
    );
}

#[test]
fn a_revision_is_refused_unless_its_return_is_in_force_over_the_bytes_that_were_returned() {
    let (f, original, _) = returned();
    let refused = |f: &Fixture, args: &[&str]| {
        let before = f.chain().records().len();
        let root = f.root();
        let mut all = vec!["run", root.as_str()];
        all.extend(args);
        let (code, answer) = f.json(&all);
        assert_eq!(code, 2, "{args:?}: {answer}");
        assert_eq!(f.chain().records().len(), before, "nothing was appended");
        answer.to_string()
    };
    assert!(refused(&f, &[RUN, "--revise", "return-000009"]).contains("unknown-return"));
    // `list` is reserved after `run`; a return of another spec is the mismatch.
    assert!(
        refused(&f, &["108-other", "--revise", "return-000001"]).contains("return-spec-mismatch")
    );

    // A second return replaces the first, and the first is no longer in force.
    let (code, _) = f.spec_return(&digest(&original), &["low:spec:second"]);
    assert_eq!(code, 0);
    let said = refused(&f, &[RUN, "--revise", "return-000001"]);
    assert!(
        said.contains("return-not-in-force") && said.contains("return-000002"),
        "{said}"
    );

    // The draft moved: stale, and kind `stale` in the envelope.
    let moved = f.commit_draft(" Moved.");
    let out = f.cli(&["run", &f.root(), RUN, "--revise", "return-000002", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let envelope = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(envelope["error"]["kind"], "stale", "{envelope}");
    assert!(envelope.to_string().contains("stale-draft"));

    // Ratified: no return is in force.
    f.write_and_commit(&moved.replace("status: draft", "status: approved"));
    let said = refused(&f, &[RUN, "--revise", "return-000002"]);
    assert!(
        said.contains("return-not-in-force") && said.contains("none"),
        "{said}"
    );
    assert!(f.chain().records().is_empty());

    // `--revise` is not `--rework`, and a dry run builds nothing to revise.
    let out = f.cli(&[
        "run",
        &f.root(),
        RUN,
        "--revise",
        "return-000002",
        "--rework",
        RUN,
    ]);
    assert_eq!(out.status.code(), Some(3));
}

/// The revised text the session writes, and the plan that agrees with it.
fn revised() -> String {
    text(" The rule now has a bound.")
}

/// A returned draft whose revise attempt ran with `session`, a script run in
/// the workspace after the stub's own write.
fn attempted(session: &str) -> Fixture {
    let (f, _, _) = returned();
    std::fs::write(f.bin.path().join("revised.md"), revised()).unwrap();
    std::fs::write(
        f.bin.path().join("approved.md"),
        revised().replace("status: draft", "status: approved"),
    )
    .unwrap();
    std::fs::write(f.bin.path().join("session.sh"), session).unwrap();
    f.plan(&ready_plan(&revised(), "none"));
    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 0, "{answer}");
    f
}

const OWN_TEXT_ONLY: &str = r#"
/bin/rm -f session-work.txt
/bin/cp "$(dirname "$0")/revised.md" specs/107-x/spec.md
"#;

fn accept(f: &Fixture) -> (i32, Value) {
    f.json(&["accept", &f.root(), REVISION])
}

fn word_of(f: &Fixture) -> (String, Option<String>) {
    let fold = review::fold(&f.chain(), REVISION);
    let record = fold.acceptance(1).expect("an acceptance record");
    (record.detail.word.clone(), record.detail.reason.clone())
}

#[test]
fn an_accepted_revision_is_a_governed_edit_of_the_returned_text_and_moves_work_list_to_revised() {
    let f = attempted(OWN_TEXT_ONLY);
    let (code, answer) = accept(&f);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(word_of(&f).0, "accepted");
    // The suite the spec declares did not run: the receipt's checks are the
    // revision's, the last naming the plan's digest.
    let suite: Vec<String> = answer["receipt"]["suite"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["command"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(suite.len(), 3, "{suite:?}");
    assert_eq!(suite[0], "revise-scope");
    assert_eq!(suite[1], "revise-status");
    assert!(suite[2].contains("sha256:plan-digest"), "{suite:?}");

    // The request spec-spine was given: one replace-unit of the subject's
    // spec.md as a file selector, guarded by the returned text's digest, over
    // the return's commit, with the candidate's bytes as content.
    let request: Value = serde_json::from_str(
        &std::fs::read_to_string(f.bin.path().join("last-plan-request")).unwrap(),
    )
    .unwrap();
    let ops = request["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["op"], "replace-unit");
    assert_eq!(
        ops[0]["target"],
        json!({"kind": "file", "path": format!("specs/{SPEC}/spec.md")})
    );
    assert_eq!(ops[0]["expected"], FILE_ITEM);
    assert_eq!(ops[0]["content"], revised());
    assert_eq!(request["scope"]["ownSpec"], SPEC);

    // The reviewer merges the revision: HEAD now holds the candidate's text.
    f.write_and_commit(&revised());
    let (code, list) = f.json(&["work", "list", &f.root()]);
    assert_eq!(code, 0, "{list}");
    let state = &list["returned"][0]["return"];
    assert_eq!(state["state"], "revised", "{list}");
    assert_eq!(state["revisedBy"], json!({"run": REVISION, "attempt": 1}));

    // A hand edit that is not the accepted candidate's text is `outside`.
    f.write_and_commit(&text(" By hand."));
    let (_, list) = f.json(&["work", "list", &f.root()]);
    assert_eq!(list["returned"][0]["return"]["revisedBy"], "outside");
}

#[test]
fn a_revision_that_touches_another_path_is_not_accepted_naming_the_word() {
    // The stub's own `session-work.txt` stays: a path that is not the spec's.
    let f = attempted("/bin/cp \"$(dirname \"$0\")/revised.md\" specs/107-x/spec.md\n");
    let (code, answer) = accept(&f);
    assert_eq!(code, 1, "{answer}");
    assert!(
        answer.to_string().contains("revise-out-of-scope"),
        "{answer}"
    );
    assert!(answer.to_string().contains("session-work.txt"), "{answer}");
    assert_eq!(
        word_of(&f),
        ("failed".into(), Some("revise-out-of-scope".into()))
    );
}

#[test]
fn a_revision_that_moves_a_file_under_the_derived_directory_is_out_of_scope_where_it_was() {
    // Git's rename detection lists a moved file only where it went, and a
    // path under the derived directory is one check 1 allows: the listing is
    // read with detection off, so `source.txt` is named as changed.
    let f = attempted(
        "/bin/rm -f session-work.txt\n/bin/mkdir -p .statecraft/derived\n\
         /bin/mv source.txt .statecraft/derived/source.txt\n\
         /bin/cp \"$(dirname \"$0\")/revised.md\" specs/107-x/spec.md\n",
    );
    let (code, answer) = accept(&f);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(
        word_of(&f),
        ("failed".into(), Some("revise-out-of-scope".into()))
    );
    assert!(
        answer
            .to_string()
            .contains("the candidate changes source.txt"),
        "{answer}"
    );
    assert!(
        !f.bin.path().join("last-plan-request").exists(),
        "no plan is asked for a candidate that is out of scope"
    );
}

#[test]
fn a_revision_that_changes_status_is_not_accepted_even_when_the_plan_would_pass() {
    let f = attempted(
        "/bin/rm -f session-work.txt\n/bin/cp \"$(dirname \"$0\")/approved.md\" specs/107-x/spec.md\n",
    );
    // The planner has no quarrel with the bytes; the status rule does.
    f.plan(&ready_plan(
        &revised().replace("status: draft", "status: approved"),
        "none",
    ));
    let (code, answer) = accept(&f);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(word_of(&f).1.as_deref(), Some("revise-status-changed"));
    assert!(
        !f.bin.path().join("last-plan-request").exists(),
        "the plan is asked for only after the cheaper checks held"
    );
}

#[test]
fn a_plan_that_refuses_is_not_accepted_naming_the_plans_word() {
    let f = attempted(OWN_TEXT_ONLY);
    f.plan(&refused_plan("stale-target"));
    let (code, answer) = accept(&f);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(word_of(&f), ("failed".into(), Some("stale-target".into())));
    assert!(answer.to_string().contains("planned against"), "{answer}");

    f.plan(&refused_plan("approved-spec-text"));
    assert_eq!(accept(&f).0, 1);
    let fold = review::fold(&f.chain(), REVISION);
    assert_eq!(
        fold.acceptance(1).unwrap().detail.reason.as_deref(),
        Some("approved-spec-text")
    );
}

#[test]
fn a_plan_that_differs_from_the_candidate_or_reaches_past_a_drafts_text_is_not_accepted() {
    let f = attempted(OWN_TEXT_ONLY);
    f.plan(&ready_plan(&text(" Some other post-image."), "none"));
    assert_eq!(accept(&f).0, 1);
    assert_eq!(word_of(&f).1.as_deref(), Some("revise-plan-mismatch"));

    f.plan(&ready_plan(&revised(), "claims-territory"));
    let (code, answer) = accept(&f);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(word_of(&f).1.as_deref(), Some("revise-authority"));
    assert!(answer.to_string().contains("claims-territory"), "{answer}");
}

#[test]
fn the_revision_work_order_is_the_only_thing_the_member_admits() {
    // Nothing else is admitted by `--revise`: a spec that is not a draft with
    // a return in force is refused, and the run record is untouched.
    let f = Fixture::new(None);
    f.with_draft_answers();
    f.commit_draft("");
    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 2, "{answer}");
    assert!(answer.to_string().contains("unknown-return"));
    git(f.target.path(), &["status", "--short"]);
    assert!(f.chain().records().is_empty());
}

/// The attempts the record holds for `run`.
fn attempts(f: &Fixture, run: &str) -> usize {
    statecraft_run::session::runs(&f.chain())
        .into_iter()
        .find(|r| r.id == run)
        .map_or(0, |r| r.attempts.len())
}

/// The intent detail of `run`'s attempt `n`.
fn intent_of(f: &Fixture, run: &str, n: u32) -> Value {
    f.chain()
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::record::Kind::Intent
                && e.subject == statecraft_run::session::INTENT_SUBJECT
                && e.run_id == run
                && e.attempt == n
        })
        .unwrap_or_else(|| panic!("no intent for {run}/{n}"))
        .detail
}

fn select_calls(f: &Fixture) -> usize {
    std::fs::read_to_string(f.bin.path().join("select-calls")).map_or(0, |t| t.lines().count())
}

/// Spec 135 I-1, and the measurement its section 1 records. With a revise
/// attempt as an attempt of the run named after the spec, each of the three
/// `run`s below was refused: `base-differs` twice and `work-order-refused`
/// once. A revision is its own run, so the build of the ratified spec is
/// the first attempt of the spec's run.
#[test]
fn revision_run_leaves_the_specs_run_free_for_the_build_after_ratification() {
    let f = attempted(OWN_TEXT_ONLY);
    assert_eq!(attempts(&f, REVISION), 1);
    assert_eq!(attempts(&f, RUN), 0, "the spec's run holds no attempt");

    // Spec 135 section 3.2: acceptance asks `content select` for nothing; the
    // plan is guarded by the digest the return recorded.
    let asked = select_calls(&f);
    let (code, answer) = accept(&f);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(select_calls(&f), asked, "acceptance read no item digest");
    let request: Value = serde_json::from_str(
        &std::fs::read_to_string(f.bin.path().join("last-plan-request")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        request["operations"][0]["expected"],
        f.return_lines()[0]["fileItemDigest"]
    );
    // The spec's run has nothing to accept.
    assert_ne!(f.cli(&["accept", &f.root(), RUN]).status.code(), Some(0));

    // Ratified by a person: a later commit reads `approved`, and the
    // producer answers as the review fixture's own does.
    // Only the spec is staged: the revision's workspace lives under the
    // target, and a person's commit does not carry it.
    let own = format!("specs/{SPEC}/spec.md");
    std::fs::write(
        f.target.path().join(&own),
        revised().replace("status: draft", "status: approved"),
    )
    .unwrap();
    git(f.target.path(), &["add", "--", &own]);
    git(f.target.path(), &["commit", "--quiet", "-m", "ratified"]);
    std::fs::remove_file(f.bin.path().join("producer.sh")).unwrap();
    std::fs::write(f.bin.path().join("session.sh"), "").unwrap();
    let head = draft_fixture::head(f.target.path());
    let root = f.root();

    // The build states a budget the revision did not, and is admitted: its
    // order is its own, and it starts at HEAD, not at the return's commit.
    let (code, answer) = f.json(&["run", &root, RUN, "--budget", "20m"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(attempts(&f, RUN), 1, "the build is the run's first attempt");
    let build = intent_of(&f, RUN, 1);
    assert_eq!(build["baseCommit"], head.as_str());
    assert_eq!(build["workOrder"]["budgetSeconds"], 1200);
    assert!(build["workOrder"].get("revise").is_none());
    assert!(build.get("revise").is_none());
    assert_ne!(build["admission"]["by"], "revise");
    assert_ne!(
        intent_of(&f, REVISION, 1)["baseCommit"],
        build["baseCommit"]
    );

    // A retry is compared with the build's own first order, not with the
    // revision's: the revision's budget is now the one refused.
    let (code, answer) = f.json(&["run", &root, RUN, "--budget", "15m"]);
    assert_eq!(code, 2, "{answer}");
    let said = answer.to_string();
    assert!(
        said.contains("work-order-refused") && said.contains("1200"),
        "{said}"
    );
    let (code, answer) = f.json(&["run", &root, RUN]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(attempts(&f, RUN), 2);
    assert_eq!(intent_of(&f, RUN, 2)["workOrder"]["budgetSeconds"], 1200);
    assert_eq!(attempts(&f, REVISION), 1, "the revision's run is untouched");
}

/// Spec 135 section 3.4: the answer names the run, a second `run --revise`
/// for the same return is that run's next attempt from the same commit, and
/// `--rework` does not take a revision's run.
#[test]
fn revision_run_is_named_after_the_spec_and_the_return_and_is_not_reworked() {
    let (f, _, at) = returned();
    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["runId"], REVISION, "{answer}");
    assert_eq!(attempts(&f, REVISION), 1);
    assert_eq!(attempts(&f, RUN), 0);

    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 0, "{answer}");
    assert_eq!(attempts(&f, REVISION), 2);
    assert_eq!(attempts(&f, RUN), 0);
    let second = intent_of(&f, REVISION, 2);
    assert_eq!(second["baseCommit"], at.as_str());
    assert_eq!(second["revise"]["return"], "return-000001");
    assert_eq!(second["workOrder"]["revise"]["return"], "return-000001");

    let before = f.chain().records().len();
    for spec in [RUN, REVISION] {
        let (code, answer) = f.json(&["run", &f.root(), spec, "--rework", REVISION]);
        assert_eq!(code, 2, "{spec}: {answer}");
        let said = answer.to_string();
        assert!(
            said.contains("not-held") && said.contains("revision"),
            "{said}"
        );
    }
    assert_eq!(f.chain().records().len(), before, "nothing was appended");
}

/// Spec 135 section 3.4: a revision's run is never a spec's. Where the
/// corpus holds a spec whose id is the name the run would take, the revision
/// is refused before anything is appended.
#[test]
fn revision_run_is_refused_where_its_name_is_a_spec_id() {
    let (f, _, _) = returned();
    let producer = f.bin.path().join("producer.sh");
    let listed = std::fs::read_to_string(&producer).unwrap();
    let one = r#"{"id":"107-x","status":"draft","implementation":"pending"}"#;
    assert!(listed.contains(one), "the fixture's listing moved");
    let other = one.replace("107-x", REVISION);
    std::fs::write(&producer, listed.replace(one, &format!("{one},{other}"))).unwrap();

    let before = f.chain().records().len();
    let (code, answer) = revise(&f, "return-000001");
    assert_eq!(code, 2, "{answer}");
    let said = answer.to_string();
    assert!(
        said.contains("run-id-taken") && said.contains(REVISION),
        "{said}"
    );
    assert_eq!(f.chain().records().len(), before, "nothing was appended");
    assert_eq!(attempts(&f, REVISION), 0);
}
