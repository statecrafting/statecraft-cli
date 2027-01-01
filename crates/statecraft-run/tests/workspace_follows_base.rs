//! Spec 093: a run's workspace follows the base while the run has no
//! candidate in force, and a run that has one is refused before its session
//! when its base is not the prepared one.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_environment::time::FixedClock;
use statecraft_run::attempt::Outcome;
use statecraft_run::candidate::{Record, State};
use statecraft_run::record::{Chain, Kind};
use statecraft_run::refusal::Accounting;
use statecraft_run::session::{
    self, IntentDetail, PREPARATION_SUBJECT, Session, SessionError, prepared_base,
};
use std::path::Path;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let f = Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
        };
        let t = f.target.path();
        git(t, &["init", "--quiet"]);
        git(t, &["config", "user.email", "t@example.com"]);
        git(t, &["config", "user.name", "t"]);
        std::fs::write(t.join("a.txt"), "a").unwrap();
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", "one"]);
        f
    }

    fn t(&self) -> &Path {
        self.target.path()
    }

    fn chain(&self) -> Chain {
        Chain::open(self.home.path(), self.t()).unwrap().0
    }

    fn head(&self) -> String {
        git(self.t(), &["rev-parse", "HEAD"])
    }

    /// The base advances, as a fast-forward of the checkout does.
    fn advance(&self, name: &str) -> String {
        std::fs::write(self.t().join(name), name).unwrap();
        git(self.t(), &["add", "."]);
        git(self.t(), &["commit", "--quiet", "-m", name]);
        self.head()
    }

    fn begin(&self, chain: &mut Chain, intent: &IntentDetail<'_>) -> Result<Session, SessionError> {
        session::begin_with(chain, self.t(), "107-x", "HEAD", &FixedClock(0), intent)
    }

    /// Conclude with the adapter's claim and, when the outcome decided is
    /// `completed`, `candidate` as the build's record. The decided outcome.
    fn conclude(
        &self,
        chain: &mut Chain,
        session: &Session,
        claimed: Outcome,
        candidate: Option<Record>,
    ) -> Outcome {
        session::conclude_with_candidate(
            chain,
            self.t(),
            session,
            claimed.into(),
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(1),
            &mut || candidate.clone(),
        )
        .unwrap()
        .outcome
    }

    fn preparations(&self, chain: &Chain) -> Vec<serde_json::Value> {
        chain
            .entries()
            .into_iter()
            .filter(|e| e.kind == Kind::Outcome && e.subject == PREPARATION_SUBJECT)
            .map(|e| e.detail)
            .collect()
    }
}

fn committed(parent: &str) -> Record {
    Record {
        state: State::Committed,
        commit: Some("c0ffee".into()),
        tree: Some("7ree".into()),
        parent: parent.into(),
        reference: Some("refs/statecraft/candidates/107-x/1".into()),
        entries: Some(1),
        bytes: Some(1),
        exclusions: None,
        detail: None,
    }
}

/// Sections 3.2 and 3.3: an interrupted attempt left uncommitted work and the
/// base advanced. The next attempt re-prepares the workspace at its base,
/// discarding that work and naming it, the session sees the new base, the
/// attempt is not interrupted, and the prepared base is the new one.
#[test]
fn an_advanced_base_with_no_candidate_re_prepares_the_workspace_at_the_attempts_base() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let old = f.head();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    std::fs::write(first.workspace.path.join("left.txt"), "dead").unwrap();
    assert_eq!(
        f.conclude(&mut chain, &first, Outcome::Interrupted, None),
        Outcome::Interrupted
    );
    let new = f.advance("b.txt");

    let second = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert_eq!(second.attempt, 2);
    assert_eq!(second.base_commit, new);
    assert_eq!(second.workspace.base_commit, new);
    assert_eq!(git(&second.workspace.path, &["rev-parse", "HEAD"]), new);
    assert!(second.workspace.path.join("b.txt").is_file());
    assert!(!second.workspace.path.join("left.txt").exists());
    assert_eq!(
        prepared_base(&chain, "107-x").as_deref(),
        Some(new.as_str())
    );
    let records = f.preparations(&chain);
    assert_eq!(records.len(), 1, "{records:?}");
    let r = &records[0];
    assert_eq!(r["action"], "re-prepared");
    assert_eq!(r["prepared"], true);
    assert_eq!(r["plannedAttempt"], 2);
    assert_eq!(r["baseCommit"], new.as_str());
    assert_eq!(r["previousBase"], old.as_str());
    assert_eq!(r["previousHead"], old.as_str());
    assert_eq!(r["discarded"], serde_json::json!([1]));

    std::fs::write(second.workspace.path.join("work.txt"), "w").unwrap();
    assert_eq!(
        f.conclude(
            &mut chain,
            &second,
            Outcome::Completed,
            Some(committed(&new))
        ),
        Outcome::Completed
    );
}

/// Section 3.2, the first row: the worktree and its branch were removed by
/// hand. The next attempt prepares it afresh at its base and records that,
/// so the prepared base is the new one and not the first attempt's.
#[test]
fn an_absent_workspace_is_prepared_afresh_and_recorded() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let old = f.head();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    f.conclude(&mut chain, &first, Outcome::Interrupted, None);
    git(
        f.t(),
        &[
            "worktree",
            "remove",
            "--force",
            &first.workspace.path.to_string_lossy(),
        ],
    );
    git(f.t(), &["branch", "-D", "statecraft/107-x/work"]);
    let new = f.advance("b.txt");

    let second = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert_eq!(git(&second.workspace.path, &["rev-parse", "HEAD"]), new);
    let records = f.preparations(&chain);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0]["action"], "prepared");
    assert_eq!(records[0]["prepared"], true);
    assert_eq!(records[0]["previousBase"], old.as_str());
    assert_eq!(records[0]["discarded"], serde_json::json!([]));
    assert_eq!(
        prepared_base(&chain, "107-x").as_deref(),
        Some(new.as_str())
    );

    // A directory removed by hand while Git still registers it, and its
    // branch kept, is prepared the same way.
    f.conclude(&mut chain, &second, Outcome::Interrupted, None);
    std::fs::remove_dir_all(&second.workspace.path).unwrap();
    let newer = f.advance("c.txt");
    let third = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert_eq!(git(&third.workspace.path, &["rev-parse", "HEAD"]), newer);
    assert_eq!(f.preparations(&chain)[1]["action"], "prepared");
}

/// Section 3.2, the third row: a workspace already on the attempt's base,
/// whose record names another, is recorded and left untouched.
#[test]
fn a_workspace_already_on_the_base_is_recorded_and_left_as_it_is() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    f.conclude(&mut chain, &first, Outcome::Interrupted, None);
    // As the operator did for run 091: worktree and branch removed, and a
    // fresh one made at the advanced base outside any record.
    git(
        f.t(),
        &[
            "worktree",
            "remove",
            "--force",
            &first.workspace.path.to_string_lossy(),
        ],
    );
    git(f.t(), &["branch", "-D", "statecraft/107-x/work"]);
    let new = f.advance("b.txt");
    statecraft_run::workspace::prepare(f.t(), "107-x", "HEAD").unwrap();
    std::fs::write(first.workspace.path.join("kept.txt"), "kept").unwrap();

    let second = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert!(second.workspace.path.join("kept.txt").is_file());
    let records = f.preparations(&chain);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0]["action"], "recorded");
    assert_eq!(
        prepared_base(&chain, "107-x").as_deref(),
        Some(new.as_str())
    );
}

/// Section 3.5: a run with a committed candidate is never re-based. An
/// attempt on an advanced base is refused before any record is appended,
/// naming both bases, and the workspace keeps its tree.
#[test]
fn a_run_with_a_candidate_in_force_is_refused_naming_both_bases() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let old = f.head();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    std::fs::write(first.workspace.path.join("work.txt"), "w").unwrap();
    f.conclude(
        &mut chain,
        &first,
        Outcome::Completed,
        Some(committed(&old)),
    );
    let new = f.advance("b.txt");
    let before = chain.entries().len();

    match f.begin(&mut chain, &IntentDetail::default()) {
        Err(e @ SessionError::BaseDiffers { .. }) => {
            let text = e.to_string();
            assert!(text.contains(&old) && text.contains(&new), "{text}");
            assert!(text.starts_with("base-differs:"), "{text}");
        }
        other => panic!("expected base-differs, got {other:?}"),
    }
    assert_eq!(chain.entries().len(), before);
    assert!(first.workspace.path.join("work.txt").is_file());
    assert!(f.preparations(&chain).is_empty());

    // An attempt that completed with no candidate member (before spec 084)
    // is in force too.
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    f.conclude(&mut chain, &first, Outcome::Completed, None);
    f.advance("b.txt");
    assert!(matches!(
        f.begin(&mut chain, &IntentDetail::default()),
        Err(SessionError::BaseDiffers { .. })
    ));
}

/// Section 3.1: an attempt reconciled `confirmed` keeps its workspace (spec
/// 003 section 3.6.1 rule 4), so the run is not re-based.
#[test]
fn a_confirmed_reconciliation_keeps_the_workspace_and_refuses_an_advanced_base() {
    use statecraft_run::reconcile::{LaunchState, Observation, Request, reconcile};
    use statecraft_run::recovery::Verdict;
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    reconcile(
        &mut chain,
        &Request {
            run_id: "107-x",
            attempt: first.attempt,
            finding: Verdict::Confirmed,
            inspected: LaunchState::Unrecorded.word(),
            operator: "operator",
            reason: "the session wrote its work",
            evidence: Vec::new(),
            not_the_provider: false,
            at: "t",
        },
        Observation {
            launch_state: LaunchState::Unrecorded,
            gate_released_tool_call: false,
            confirmed_pid: None,
            pid_exists: None,
            provider: None,
            confirmed_at: None,
            files: Vec::new(),
        },
    )
    .unwrap();
    f.advance("b.txt");
    assert!(matches!(
        f.begin(&mut chain, &IntentDetail::default()),
        Err(SessionError::BaseDiffers { .. })
    ));
}

/// Section 3.5: a rework begins on the run's recorded base in the workspace
/// the candidate left, whatever the checkout's base has become, and nothing
/// is prepared or recorded.
#[test]
fn a_rework_is_unchanged() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let old = f.head();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    std::fs::write(first.workspace.path.join("work.txt"), "w").unwrap();
    f.conclude(
        &mut chain,
        &first,
        Outcome::Completed,
        Some(committed(&old)),
    );
    f.advance("b.txt");

    let rework = serde_json::json!({"decision": "decision-000001", "findings": ["f1"]});
    let recorded = prepared_base(&chain, "107-x").unwrap();
    let second = session::begin_with(
        &mut chain,
        f.t(),
        "107-x",
        &recorded,
        &FixedClock(0),
        &IntentDetail {
            rework: Some(&rework),
            ..IntentDetail::default()
        },
    )
    .unwrap();
    assert_eq!(second.base_commit, old);
    assert_eq!(second.workspace.base_commit, old);
    assert!(second.workspace.path.join("work.txt").is_file());
    assert!(f.preparations(&chain).is_empty());
    assert_eq!(
        f.conclude(
            &mut chain,
            &second,
            Outcome::Completed,
            Some(committed(&old))
        ),
        Outcome::Completed
    );
}

/// Section 3.6: a base that moves while the attempt runs still makes it
/// `interrupted`, after a re-preparation as before one.
#[test]
fn a_base_that_moves_during_the_attempt_is_still_interrupted() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    f.advance("b.txt");
    assert_eq!(
        f.conclude(&mut chain, &first, Outcome::Completed, None),
        Outcome::Interrupted
    );
    // The provider claimed `completed`, so a person says to discard it (spec
    // 214 section 3.1).
    let discard = IntentDetail {
        discard_work: true,
        ..IntentDetail::default()
    };
    let second = f.begin(&mut chain, &discard).unwrap();
    assert_eq!(f.preparations(&chain)[0]["action"], "re-prepared");
    f.advance("c.txt");
    assert_eq!(
        f.conclude(&mut chain, &second, Outcome::Completed, None),
        Outcome::Interrupted
    );
}

// ------------------------------------------------------------- spec 214

const DISCARD: IntentDetail<'static> = IntentDetail {
    discard_work: true,
    spec: None,
    provider_account: None,
    contract: None,
    admission: None,
    posture_coverage: None,
    judge: None,
    proposal: None,
    context_manifest: None,
    context_policy: None,
    documentation_task: None,
    work_order: None,
    rework: None,
    revise: None,
    trace_context: None,
};

/// A file the provider committed and one it did not.
fn work_in(session: &Session) {
    let w = &session.workspace.path;
    std::fs::write(w.join("done.txt"), "done").unwrap();
    git(w, &["add", "done.txt"]);
    git(w, &["commit", "--quiet", "-m", "the provider's"]);
    std::fs::write(w.join("loose.txt"), "loose").unwrap();
}

/// What the supervisor concludes when the provider says `completed` and a
/// call was refused: `refused`, with the refusal in the accounting.
fn refused_after_completing(f: &Fixture, chain: &mut Chain, session: &Session) {
    let mut accounting = Accounting::default();
    accounting.observe(statecraft_run::refusal::RefusalEvent {
        guard: "object-transfer".into(),
        detail: "the check before the import\nfailed".into(),
    });
    let concluded = session::conclude(
        chain,
        f.t(),
        session,
        Outcome::Completed,
        &accounting,
        serde_json::json!({}),
        &FixedClock(1),
    )
    .unwrap();
    assert_eq!(concluded.outcome, Outcome::Refused);
    assert_eq!(concluded.candidate, None);
}

/// A candidate member that built nothing.
fn without(state: State, parent: &str) -> Option<Record> {
    Some(Record::without_commit(state, parent, "why it is so"))
}

/// The start is refused `work-not-taken-over`, naming `attempt`, and nothing
/// of the record, the branch or the files changed. Its text.
fn keeps(f: &Fixture, chain: &mut Chain, intent: &IntentDetail<'_>, attempt: u32) -> String {
    let path = statecraft_run::workspace::workspace_path(f.t(), "107-x");
    let seen = |chain: &Chain| {
        (
            chain.records().len(),
            git(&path, &["rev-parse", "HEAD"]),
            git(&path, &["status", "--porcelain"]),
            git(f.t(), &["for-each-ref"]),
        )
    };
    let before = seen(chain);
    let text = match f.begin(chain, intent) {
        Err(e @ SessionError::WorkNotTakenOver { attempt: named, .. }) => {
            assert_eq!(named, attempt);
            e.to_string()
        }
        other => panic!("expected work-not-taken-over, got {other:?}"),
    };
    assert_eq!(seen(chain), before);
    assert!(text.starts_with("work-not-taken-over: "), "{text}");
    assert!(!text.contains('\n'), "{text}");
    let copy = text
        .find(&path.display().to_string())
        .expect("the workspace");
    let flag = text.find("--discard-work").expect("the flag");
    assert!(copy < flag, "the safe way on comes first: {text}");
    text
}

/// Section 3.6, rows one to three: finished work that was not taken over is
/// kept, whatever the decided outcome, until a person says to discard it, and
/// the preparation record then says that.
#[test]
fn finished_work_no_candidate_holds_is_kept_until_a_person_discards_it() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    work_in(&first);
    refused_after_completing(&f, &mut chain, &first);

    let text = keeps(&f, &mut chain, &IntentDetail::default(), 1);
    assert!(
        text.contains("object-transfer: the check before the import failed"),
        "{text}"
    );
    assert!(text.contains("run <path> 107-x --discard-work"), "{text}");
    let ask = |chain: &Chain, discard| {
        session::admit_removal(chain, f.t(), "107-x", "HEAD", false, discard)
    };
    assert!(ask(&chain, false).is_err());
    let removal = ask(&chain, true).unwrap().unwrap();
    assert_eq!(removal.attempts, [1]);
    assert_eq!(removal.workspace, first.workspace.path);
    assert!(first.workspace.path.join("loose.txt").is_file());

    let second = f.begin(&mut chain, &DISCARD).unwrap();
    assert_eq!(second.attempt, 2);
    assert!(!second.workspace.path.join("done.txt").exists());
    assert!(!second.workspace.path.join("loose.txt").exists());
    let records = f.preparations(&chain);
    assert_eq!(records[0]["discardAsked"], true);
    assert_eq!(records[0]["discarded"], serde_json::json!([1]));

    // That work is gone with its preparation: a later dead attempt is
    // discarded without a question, and the flag then records nothing.
    std::fs::write(second.workspace.path.join("half.txt"), "half").unwrap();
    f.conclude(&mut chain, &second, Outcome::Interrupted, None);
    f.advance("b.txt");
    let third = f.begin(&mut chain, &DISCARD).unwrap();
    assert!(!third.workspace.path.join("half.txt").exists());
    assert!(f.preparations(&chain)[1].get("discardAsked").is_none());
}

/// Section 3.6, rows four to six: a completed attempt that left no candidate
/// keeps its work when the base moves, unless the record says `empty`; an
/// earlier `empty` says nothing of a later attempt.
#[test]
fn only_a_recorded_empty_candidate_says_that_no_work_was_left() {
    for state in [State::Unreadable, State::BaseDiffers, State::NotBuilt] {
        let f = Fixture::new();
        let mut chain = f.chain();
        let base = f.head();
        let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
        std::fs::write(first.workspace.path.join("loose.txt"), "loose").unwrap();
        let ended = f.conclude(
            &mut chain,
            &first,
            Outcome::Completed,
            without(state, &base),
        );
        assert_eq!(ended, Outcome::Completed);
        f.advance("b.txt");
        let text = keeps(&f, &mut chain, &IntentDetail::default(), 1);
        assert!(
            text.contains(&format!("{}: why it is so", state.word())),
            "{text}"
        );
    }

    let f = Fixture::new();
    let mut chain = f.chain();
    let base = f.head();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    refused_after_completing(&f, &mut chain, &first);
    let second = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    f.conclude(
        &mut chain,
        &second,
        Outcome::Completed,
        without(State::Empty, &base),
    );
    let moved = f.advance("b.txt");
    // Attempts 1 and 2: the read of the second found the base's own tree.
    let third = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert_eq!(third.base_commit, moved);
    assert!(f.preparations(&chain)[0].get("discardAsked").is_none());

    f.conclude(
        &mut chain,
        &third,
        Outcome::Completed,
        without(State::Empty, &moved),
    );
    let fourth = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    work_in(&fourth);
    refused_after_completing(&f, &mut chain, &fourth);
    keeps(&f, &mut chain, &IntentDetail::default(), 4);
}

/// Section 3.4: an attempt that did not claim `completed` is discarded as
/// before, and a start that removes nothing asks nothing.
#[test]
fn partial_work_and_an_unmoved_workspace_ask_no_question() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let first = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    work_in(&first);
    f.conclude(&mut chain, &first, Outcome::Interrupted, None);
    let second = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert!(!second.workspace.path.join("done.txt").exists());

    std::fs::write(second.workspace.path.join("loose.txt"), "loose").unwrap();
    refused_after_completing(&f, &mut chain, &second);
    let third = f.begin(&mut chain, &IntentDetail::default()).unwrap();
    assert!(third.workspace.path.join("loose.txt").is_file());
    assert_eq!(f.preparations(&chain).len(), 1);
}

/// Section 3.2: a revision is refused by the same word, and is told its own
/// way on, since its verb takes no flag.
#[test]
fn a_revision_is_refused_by_the_same_word() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let detail = serde_json::json!({"return": "return-000001"});
    let intent = IntentDetail {
        revise: Some(&detail),
        ..IntentDetail::default()
    };
    let run = "107-x.return-000001";
    let begin =
        |chain: &mut Chain| session::begin_with(chain, f.t(), run, "HEAD", &FixedClock(0), &intent);
    let first = begin(&mut chain).unwrap();
    work_in(&first);
    refused_after_completing(&f, &mut chain, &first);
    let text = begin(&mut chain).unwrap_err().to_string();
    assert!(text.starts_with("work-not-taken-over: attempt 1 of run 107-x.return-000001"));
    assert!(text.contains("return the draft again"), "{text}");
    assert!(first.workspace.path.join("loose.txt").is_file());
}

/// A run that is not named after its spec (spec 154 section 3.11) is not sent
/// to a command that would reach the run of the spec's name instead.
#[test]
fn a_run_with_an_id_of_its_own_is_offered_no_flag() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let intent = IntentDetail {
        spec: Some("107-x"),
        ..IntentDetail::default()
    };
    let run = "107-x.0123456789abcdef0123456789abcdef";
    let begin =
        |chain: &mut Chain| session::begin_with(chain, f.t(), run, "HEAD", &FixedClock(0), &intent);
    let first = begin(&mut chain).unwrap();
    work_in(&first);
    refused_after_completing(&f, &mut chain, &first);
    let text = begin(&mut chain).unwrap_err().to_string();
    assert!(text.starts_with(&format!("work-not-taken-over: attempt 1 of run {run}")));
    assert!(text.ends_with("a new run starts afresh"), "{text}");
    assert!(!text.contains("--discard-work"), "{text}");
    assert!(first.workspace.path.join("loose.txt").is_file());
}

/// Under a delegation the command names it, and so reaches the run.
#[test]
fn a_delegated_run_is_offered_the_flag_with_its_delegation() {
    let f = Fixture::new();
    let mut chain = f.chain();
    let intent = IntentDetail {
        spec: Some("107-x"),
        ..IntentDetail::default()
    };
    let begin = |chain: &mut Chain| {
        session::begin_checked(
            chain,
            f.t(),
            "107-x.0123456789abcdef0123456789abcdef",
            "HEAD",
            &FixedClock(0),
            &intent,
            None,
            Some(session::Mint {
                sent: 0,
                ask: &mut |_| Ok(serde_json::json!({"id": "d1"})),
            }),
        )
    };
    let first = begin(&mut chain).unwrap();
    work_in(&first);
    refused_after_completing(&f, &mut chain, &first);
    let text = begin(&mut chain).unwrap_err().to_string();
    assert!(
        text.ends_with("run <path> 107-x --delegation d1 --discard-work"),
        "{text}"
    );
    assert!(first.workspace.path.join("loose.txt").is_file());
}
