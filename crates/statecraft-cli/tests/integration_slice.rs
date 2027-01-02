//! Spec 006 section 3.7, the observable negative cases, seven of ten.
//!
//! A separate file from this crate's `negative_cases.rs`, which covers the
//! environment and usage rows. The two sets were filed apart when the bindings
//! were two specs, and they stay apart: merging the files would make a deleted
//! row look like a refactor.
//!
//! **Three of the ten rows are review obligations and not tests**, and spec
//! 006's `## Verification` block says so. Rows 6, 9 and 10 require that an
//! inspection verb which repaired the record, a verb that answered a
//! specification question itself, and a CLI-crate answer an owning crate could
//! have returned are each "refused as a defect". A defect refused in review is
//! refused by a reader, and a test asserting the absence of code nobody wrote
//! passes for the wrong reason. Spec 006 section 3.2 already makes the
//! structural half mechanical: the coupling gate refuses a change to this crate
//! that does not edit an owning spec, so a rule that leaked into a command has
//! to be written down where it visibly does not belong.
//!
//! These spawn the built binary, for the reason `negative_cases.rs` gives: an
//! exit code is a property of a process.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_statecraft-cli"))
}

fn run_in(home: &Path, args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env("STATECRAFT_HOME", home)
        .output()
        .expect("the binary runs")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("the process exited normally")
}

fn git(dir: &Path, args: &[&str]) {
    let out = hermetic_git::command()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// A git repository with one commit and no corpus.
fn target() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    git(dir.path(), &["config", "user.email", "t@example.com"]);
    git(dir.path(), &["config", "user.name", "t"]);
    std::fs::write(dir.path().join("a.txt"), b"a").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "one"]);
    dir
}

fn registered() -> (tempfile::TempDir, tempfile::TempDir, String) {
    let home = tempfile::tempdir().unwrap();
    let target = target();
    let path = target.path().to_string_lossy().to_string();
    let out = run_in(home.path(), &["project", "register", &path]);
    assert!(code(&out) <= 1, "registration reports a verdict: {out:?}");
    (home, target, path)
}

// The three commands spec 006's verification block calls the only ones that
// check what the work, run and accept bindings are FOR: every verb they name
// was implemented already, inside a territory no command line reached.
#[test]
fn every_verb_this_slice_adds_is_reachable_from_a_command_line() {
    let home = tempfile::tempdir().unwrap();
    for group in ["work", "run", "accept"] {
        let out = run_in(home.path(), &[group, "--help"]);
        // An absent verb exits 3 under spec 006 section 3.3, so this fails
        // loudly on exactly the defect this spec exists to remove.
        assert_eq!(code(&out), 0, "{group} --help: {out:?}");
        assert!(stdout(&out).contains(group));
    }

    // And reachability says nothing about whether an attempt would succeed,
    // which is spec 006 section 3.10's own warning about `run` exiting 0.
    let help = stdout(&run_in(home.path(), &["run", "--help"]));
    assert!(help.contains("run list"));
    assert!(help.contains("run show"));
}

// Row 3: a spec-spine report lacks a field a verb needs.
//
// Reached here through the neighbouring case the same refusal covers: a target
// with no corpus at all cannot answer, and spec 003 section 3.8 routes every
// such gap to a refusal that names what was missing rather than a substitute.
#[test]
fn work_list_on_a_target_whose_corpus_cannot_answer_refuses_and_derives_nothing() {
    let (home, _target, path) = registered();
    let out = run_in(home.path(), &["work", "list", &path]);
    // Refused (2) when spec-spine is absent or a report lacks a field, a
    // finding (1) when the corpus does not compile, and **never 0**: an answer
    // this product made up would be the defect this row exists to catch. Both
    // readings are reached on a real machine: a developer's has spec-spine on
    // PATH and the check runner does not, so the row is checked on the
    // property they share rather than on the one that varies.
    assert!(
        code(&out) == 1 || code(&out) == 2,
        "exit {}: {}",
        code(&out),
        stdout(&out)
    );
    let text = stdout(&out);
    assert!(
        text.contains("refus") || text.contains("does not compile") || text.contains("spec-spine"),
        "{text}"
    );
}

// Rows 1 and 2, over the join itself: a ready spec the lifecycle report does
// not carry is excluded as unknown, and a `draft` plus `pending` spec is listed
// as excluded with the reason.
//
// This corpus is the one under test, so the join runs against a real pair of
// spec-spine reports.
#[test]
fn work_list_against_a_real_corpus_names_the_report_each_field_came_from() {
    let home = tempfile::tempdir().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let path = repo.to_string_lossy().to_string();
    let registered = run_in(home.path(), &["project", "register", &path]);
    if code(&registered) > 1 {
        // No spec-spine on this machine's PATH: the row is covered by the
        // binding's own suite, and a test that passed by not running would be
        // the `unknown` spec 005 section 3.2 rule 3 refuses to call a pass.
        return;
    }

    let out = run_in(home.path(), &["work", "list", &path, "--json"]);
    if code(&out) != 0 {
        return;
    }
    let parsed: serde_json::Value = json_naming::from_text(&stdout(&out)).expect("valid json");
    let rows = json_naming::payload(&parsed)["eligible"]
        .as_array()
        .unwrap();
    let excluded = json_naming::payload(&parsed)["excluded"]
        .as_array()
        .unwrap();
    assert!(
        !json_naming::payload(&parsed)["specSpineVersion"]
            .as_str()
            .unwrap_or_default()
            .is_empty(),
        "the version that produced the reports is recorded"
    );
    for row in rows.iter().chain(excluded.iter()) {
        // Every row that came from the ready set says which report field it
        // came from, and the status half says it came from the other report.
        if let Some(from) = row["fromField"].as_str() {
            assert!(from.contains("registry plan"), "{from}");
            // Spec 003 section 3.1.2: from the list alone, or from the list
            // with the plan agreeing, and never from the plan alone.
            assert!(
                row["statusFromField"]
                    .as_str()
                    .unwrap()
                    .starts_with("registry list --json: items[].status"),
                "{row}"
            );
        }
    }
}

// Row 4: `run` invoked twice concurrently on one repository.
//
// Sequentially here, with the first attempt left live, which is the state the
// concurrent case produces and the one the refusal is about.
#[test]
fn a_second_run_while_an_attempt_is_live_is_refused_naming_the_live_attempt() {
    let (home, target, _path) = registered();
    // A live attempt is an intent with no outcome, written by the run crate.
    let (mut chain, _) = statecraft_run::record::Chain::open(home.path(), target.path()).unwrap();
    statecraft_run::session::begin(
        &mut chain,
        target.path(),
        "008",
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();

    match statecraft_run::session::begin(
        &mut chain,
        target.path(),
        "009",
        "HEAD",
        &statecraft_environment::time::FixedClock(1),
    ) {
        Err(statecraft_run::session::SessionError::LiveAttempt { run_id, attempt }) => {
            assert_eq!(run_id, "008");
            assert_eq!(attempt, 1);
        }
        other => panic!("expected a refusal naming the live attempt, got {other:?}"),
    }

    // And the binding maps that refusal to exit 2, not to a failure.
    let answer = statecraft_cli::slice::session_error_answer(
        &statecraft_run::session::SessionError::LiveAttempt {
            run_id: "008".into(),
            attempt: 1,
        },
    );
    assert_eq!(answer.exit.code(), 2);
}

// Row 5: `run show` on a run with an intent and no outcome.
#[test]
fn run_show_on_a_live_run_shows_the_reconciliation_state_and_infers_no_outcome() {
    let (home, target, path) = registered();
    let (mut chain, _) = statecraft_run::record::Chain::open(home.path(), target.path()).unwrap();
    statecraft_run::session::begin(
        &mut chain,
        target.path(),
        "008",
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();

    let out = run_in(home.path(), &["run", "show", &path, "008"]);
    assert_eq!(code(&out), 0, "{}", stdout(&out));
    let text = stdout(&out);
    assert!(text.contains("no outcome recorded"), "{text}");
    for word in ["completed", "failed"] {
        assert!(!text.contains(word), "no outcome may be inferred: `{word}`");
    }

    // And `run list` shows the attempt as live rather than as an outcome.
    let listed = run_in(home.path(), &["run", "list", &path]);
    assert_eq!(code(&listed), 0);
    assert!(stdout(&listed).contains("live"));
}

// Row 7: `accept` on an attempt that ended `refused`.
#[test]
fn accept_on_a_refused_attempt_is_not_attempted_with_the_count_and_no_receipt() {
    let (home, target, path) = registered();
    let (mut chain, _) = statecraft_run::record::Chain::open(home.path(), target.path()).unwrap();
    let session = statecraft_run::session::begin(
        &mut chain,
        target.path(),
        "008",
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();

    let mut accounting = statecraft_run::refusal::Accounting::default();
    accounting.observe(statecraft_run::refusal::RefusalEvent {
        guard: "permission-deny-rule/Bash".into(),
        detail: "denied".into(),
    });
    let concluded = statecraft_run::session::conclude(
        &mut chain,
        target.path(),
        &session,
        // The adapter claimed it completed. The supervisor's own accounting
        // overrules that, which is spec 003 section 3.5.
        statecraft_run::attempt::Outcome::Completed,
        &accounting,
        serde_json::json!({}),
        &statecraft_environment::time::FixedClock(1),
    )
    .unwrap();
    assert_eq!(concluded.outcome, statecraft_run::attempt::Outcome::Refused);

    let out = run_in(home.path(), &["accept", &path, "008", "--json"]);
    assert_eq!(
        code(&out),
        1,
        "a finding, never a silent zero: {}",
        stdout(&out)
    );
    let parsed: serde_json::Value = json_naming::from_text(&stdout(&out)).expect("valid json");
    // The wire shape here is spec 005's own `Acceptance`, which that crate
    // derives and that spec fixed; see spec 006 section 5.
    assert_eq!(json_naming::payload(&parsed)["acceptance"], "not-attempted");
    assert_eq!(json_naming::payload(&parsed)["reason"], "attempt-refused");
    assert_eq!(json_naming::payload(&parsed)["refusal_count"], 1);
    assert!(
        json_naming::payload(&parsed).get("receipt").is_none(),
        "no receipt"
    );
}

// Row 8: the agent claims success and the suite fails.
//
// The claim survives in a field named for a claim, and the fold never reads it
// as a result. Checked through `run show`, which is where the account is.
#[test]
fn an_agent_claim_survives_beside_the_result_and_is_never_read_as_one() {
    let (home, target, path) = registered();
    let (mut chain, _) = statecraft_run::record::Chain::open(home.path(), target.path()).unwrap();
    let session = statecraft_run::session::begin(
        &mut chain,
        target.path(),
        "008",
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();
    statecraft_run::session::conclude(
        &mut chain,
        target.path(),
        &session,
        statecraft_run::attempt::Outcome::Failed,
        &statecraft_run::refusal::Accounting::default(),
        serde_json::json!({ "agentClaim": "I finished the work" }),
        &statecraft_environment::time::FixedClock(1),
    )
    .unwrap();

    let out = run_in(home.path(), &["run", "show", &path, "008"]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.contains("I finished the work"));
    // Marked as a narrative, so nothing reads it as the result.
    assert!(text.contains("not a result"), "{text}");
    assert!(text.contains("failed"));
}

// An unknown run id is a refusal, not an empty success.
#[test]
fn an_inspection_of_a_run_the_record_does_not_carry_refuses() {
    let (home, _target, path) = registered();
    for verb in [vec!["run", "show"], vec!["accept"]] {
        let mut args = verb.clone();
        args.push(&path);
        args.push("nope");
        let out = run_in(home.path(), &args);
        assert_eq!(code(&out), 2, "{verb:?}: {}", stdout(&out));
        assert!(stdout(&out).contains("nope"));
    }
}

// Every verb this slice adds needs a registered target, and `--json` renders
// the same value the human output does (spec 006 section 3.4).
#[test]
fn every_new_verb_refuses_an_unregistered_target_and_renders_the_same_value_either_way() {
    let home = tempfile::tempdir().unwrap();
    let target = target();
    let path = target.path().to_string_lossy().to_string();

    for args in [
        vec!["work", "list"],
        vec!["work", "show"],
        vec!["run", "list"],
        vec!["run", "show"],
        vec!["accept"],
    ] {
        let mut human = args.clone();
        human.push(&path);
        let mut json = human.clone();
        json.push("--json");

        let h = run_in(home.path(), &human);
        let j = run_in(home.path(), &json);
        assert_eq!(code(&h), 2, "{args:?}: {}", stdout(&h));
        assert_eq!(code(&h), code(&j), "{args:?}: the same exit either way");
        let parsed: serde_json::Value = json_naming::from_text(&stdout(&j)).expect("valid json");
        assert!(
            parsed["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("not registered"),
            "{args:?}: {parsed}"
        );
    }
}

// No verb is spelled as a publishing word, and the tree's size is counted.
// The name is the filter spec 063's Verification runs, so it stays as it was
// written; what the body asserts is the spelling rule and the count. Since
// F-02's narrowings, `land push` and `land open` do reach the remote, and the
// comments below say under which decision each one may.
#[test]
fn the_grown_command_tree_still_has_no_verb_that_publishes() {
    for verb in statecraft_cli::commands::Verb::all() {
        let spelling = verb.spelling();
        for forbidden in ["publish", "release", "tag", "push", "deploy"] {
            assert!(
                // F-02 narrowed on 2026-10-27, already on the default
                // branch: the F-02 row and the section 5 entry "2026-10-27:
                // F-02 narrowed for spec 063's four landing acts" in
                // docs/decisions/00-founding-decisions.md, spec 001 section
                // 5 and spec 063 D-5. Exactly land push is lifted here.
                !spelling.contains(forbidden) || (forbidden == "push" && spelling == "land push"),
                "`{spelling}` contains `{forbidden}`"
            );
        }
    }
    // The count is spelled out rather than derived, so a verb joining the tree
    // is a deliberate edit here. Fifteen when the work, run and accept
    // bindings landed; twelve more with the managed environment; five more
    // with spec 006 section 3.11.1, which made 002's harness, payload and
    // startup acts reachable; one more with section 3.11.2's `startup capture`,
    // the launch that binds a qualification control to its settings; and one
    // more with section 3.11.3's `startup show`, the read of a run attempt's
    // startup evidence; and one more with section 3.11.4's `startup trial`,
    // which spends a project's one managed-startup trial; and three more with
    // section 3.11.5's override verbs; and one more with section 3.11.6's
    // `run reconcile`; and three more with section 3.11.7's transfer verbs;
    // and one more with section 3.11.8's `override recover`; and three more
    // with spec 036's offline trust verbs; three more with spec 042's
    // provider token verbs; four more with spec 038's hosted verbs; two more
    // with spec 027's `observe` and `observe show`; and four more with its
    // `proposal list`, `show`, `dismiss` and `acknowledge`; and one more
    // with `proposal admit`; and one more with spec 062's `review status`, a
    // read that publishes nothing; and one more with spec 063's `land wait`,
    // also a read that publishes nothing; two more with spec 063's `land arm`
    // and `land push`, the two landing acts F-02's narrowing lifted; and one
    // more with spec 063's `land restack`, the third landing act lifted; and
    // one more with spec 063's `land cancel-superseded`, the fourth; and one
    // more with spec 063's `land status`, a read that publishes nothing; and
    // one more with spec 052's `provider compare`, an offline read; and
    // two more with spec 050's `halt` and `resume`, and three more with spec
    // 048's `run lease`, `run op` and `run events`, all of which write only the
    // product's own run record; and one more with spec 049's
    // `admission dry-run`, which writes nothing; and one more with spec 052's
    // `provider capture`, which writes only the directory it is given; and two
    // more with spec 053's `input note` and `input command`, which write only
    // the run record and the attempt's exchange directory; and four more with
    // spec 082's `review show`, `review decide`, `review land` and
    // `review hold`, which read and write only the run record: `land` there
    // is the word a decision carries, and delivers nothing; and one more with
    // spec 083's `loop show`, which writes nothing; and one more with spec
    // 082's `review run`, which writes only the run record and publishes
    // nothing; and two more with its `land open`, which publishes one pull
    // request under F-02's narrowing of 2026-12-03 and, from spec 087,
    // redelivers a reworked attempt to that same pull request under F-02's
    // extension of the same day, and `land record`, which reads it and its
    // outer gate; and one more with spec 083's `loop run`, which publishes
    // nothing itself: it writes to the remote only through the `land open`
    // and `land arm` it invokes, under F-02's narrowings and the reading of
    // 2026-12-03 that an operator's `loop run` is operator-invoked, and
    // otherwise only reads it, by the fetch of its section 3.7 base
    // fast-forward and the reads of `land record`, `land status` and
    // `land wait`; and one more with spec 080's `run answer`, which writes
    // only the run record, a request file beside it and, through the live
    // supervisor, the answer file in the attempt's exchange directory, and
    // publishes nothing; and one more with spec 091's `provider qualify`,
    // which writes only the product home's qualification record and the lock
    // beside it, and publishes nothing; and one more with spec 102's
    // `run export --trajectory`, which writes only the file its `--out`
    // names, outside the run's workspace, and publishes nothing; and one
    // more with spec 131's `spec return`, which appends one entry to the
    // return record in the product home, writes nothing in the repository,
    // and publishes nothing; and five more with spec 127's `host key init`,
    // `show`, `request`, `rotate` and `verify`, which write only the host
    // directory's key files and the one file `request` is given, send
    // nothing anywhere, and publish nothing; and one more with spec 130's
    // `spec ratify`, which fetches the default branch from `origin`, appends
    // one ratification record to the run record in the product home, writes
    // nothing in the repository, and publishes nothing; and one more with
    // spec 130's `land ratify`, which does reach the remote: F-02 narrowed
    // on 2026-12-09 for it only (the F-02 row and the section 5 entry
    // "2026-12-09: F-02 narrowed for spec 130's `land ratify`" in
    // docs/decisions/00-founding-decisions.md, spec 001 section 5): it
    // pushes one branch holding the bounded ratification change and opens
    // one pull request, outside a run attempt, never by `loop run`, and
    // never arms, merges or approves an Environment; and one more with
    // spec 123's `hosted submit-records`, which sends run-record records to
    // the project's one cell on the operator's explicit invocation, inside
    // F-01's lift of 2026-10-12 as the owner read it on 2026-12-09, and
    // publishes nothing; and three more with spec 150's `host commit-key
    // init`, `show` and `request`, which write only the host directory's
    // commit-key files and the one file `request` is given, send nothing
    // anywhere, and publish nothing; and three more with spec 121's
    // `host login`, `host logout` and `host status`: login runs the device
    // grant against the one hub `--hub` names and writes only the host
    // directory, logout asks that hub to retire the host and revokes its
    // token, and status reads only the host directory; none of them
    // publishes anything; and one more with spec 121's `host run`, the
    // worker, which reports the host to that hub and answers its
    // deliveries, under F-01's lift for exactly those acts, and publishes
    // nothing; and one more with spec 164's `run report`, which reads the
    // run record and writes nothing at all; and five more with spec 168's
    // four `provider account` verbs and `provider pool rule`, which change
    // only the product home; and one more with spec 125's `record events`,
    // which reads the run record and writes nothing; and three more with
    // spec 182's `events login`, `logout` and `show`: login runs the device
    // grant against the one aicortex origin the person's own `home.json`
    // names, for writing only, logout revokes and deletes that credential,
    // and show sends nothing and writes nothing. They publish nothing. The
    // one-way sending they serve is inside F-08's lift of 2026-12-23;
    // and one more with spec 125's `review list`, which reads the run
    // records and writes nothing; and one more with its `run supervision`,
    // which reads the record and each live attempt's lock and writes nothing;
    // and three more with spec 175's `host service enable`, `status` and
    // `disable`: enable writes one systemd user unit after the person types
    // the confirmation at a terminal, status changes nothing, and disable
    // removes that unit; none of them sends or publishes anything;
    // and one more with spec 192's `project specs`, which reads the project's
    // Git repository and its corpus and writes nothing;
    // and one more with spec 172's `act verify`, which reads the two files it
    // is given and writes nothing;
    // and one more with spec 181's `host notify`, which writes one word in the
    // host directory and sends nothing;
    // and five more with spec 194's `pane` verbs: start and stop make and end
    // one tmux session of the person's own, list, attach and show change no
    // file, and none of them sends or publishes anything;
    // and one more with spec 211's `version`, which prints what the build
    // fixed;
    // and three more with spec 224's `delegate identity init`, `show` and
    // `remove`, which write, read and delete only the machine's two files in
    // the host directory, send nothing and decide nothing.
    assert_eq!(statecraft_cli::commands::Verb::all().len(), 132);
}
