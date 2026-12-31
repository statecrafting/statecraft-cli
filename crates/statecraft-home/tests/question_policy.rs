//! Spec 100 V-1: a committed question policy answers a held call, by a rule
//! or by a read-only judge, and a question it cannot answer stays a person's.
//!
//! The gate script runs as a program, as a provider runs it for a
//! `PreToolUse` hook, against the supervisor's desk over a real exchange
//! directory and a real run record. The judge is a stub that answers what
//! each test gives it, so what is asserted is the desk's handling of every
//! end a judge session can come to, with no provider.

use serde_json::json;
use statecraft_home::launch::GATE_SCRIPT;
use statecraft_home::question::{ANSWERS, Asks, CALL_SUFFIX, Desk, Exchange, QUESTIONS, Tick};
use statecraft_home::question_policy::{
    AuthorityPaths, JudgeEnded, JudgeRequest, QuestionJudge, QuestionPolicy,
};
use statecraft_run::question::{self, Answerer, JudgeWord, NoAnswer, State};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::session::INTENT_SUBJECT;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RUN: &str = "run-1";
const NOW: i64 = 1_793_000_000;
const EXPIRY: u64 = 1800;

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
    exchange: tempfile::TempDir,
    workspace: tempfile::TempDir,
}

impl Fixture {
    /// A live attempt 1 of `run-1` that can ask, its gate written and its
    /// startup decision admitted.
    fn new() -> Self {
        let f = Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
            exchange: tempfile::tempdir().unwrap(),
            workspace: tempfile::tempdir().unwrap(),
        };
        f.open()
            .append(
                "run-1/1/intent",
                "t0",
                &Entry {
                    kind: Kind::Intent,
                    run_id: RUN.to_string(),
                    attempt: 1,
                    subject: INTENT_SUBJECT.to_string(),
                    effect_id: Identity::Absent,
                    idempotency_key: None,
                    detail: json!({ "baseCommit": "abc" }),
                },
            )
            .unwrap();
        let gate = f.exchange.path().join("admission-gate");
        std::fs::write(&gate, GATE_SCRIPT).unwrap();
        std::fs::set_permissions(&gate, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(f.exchange.path().join("gate.log"), b"").unwrap();
        // Its supervisor is this test, for as long as it runs.
        std::mem::forget(statecraft_home::sign::Sign::keep(f.exchange.path()).unwrap());
        std::fs::write(
            f.exchange.path().join("admission.json"),
            b"{\"decision\":\"admitted\"}\n",
        )
        .unwrap();
        Exchange::create(f.exchange.path()).unwrap();
        f
    }

    fn open(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.exchange.path().join("gate.log"))
            .unwrap()
            .lines()
            .filter(|l| !statecraft_home::hook_failure::is_call_line(l))
            .map(|l| format!("{l}\n"))
            .collect()
    }

    fn desk(&self, judge: Option<Arc<dyn QuestionJudge>>) -> Desk {
        Desk::new(
            RUN,
            1,
            Asks::Changing(statecraft_home::question::ToolClasses {
                writing: vec!["Write".into(), "Edit".into()],
                executing: vec!["Bash".into()],
                reading: vec!["Read".into()],
            }),
            self.workspace.path(),
            self.exchange.path(),
            EXPIRY,
        )
        .with_policy(policy(), authority(), judge)
    }

    fn tick(&self, desk: &mut Desk, now: i64) -> Tick {
        desk.tick(
            &mut self.open(),
            self.home.path(),
            self.target.path(),
            now,
            Instant::now(),
            "t",
        )
        .unwrap()
    }

    fn gate(&self, payload: &serde_json::Value, hold: u64) -> Child {
        let mut child = Command::new("/bin/sh")
            .arg(self.exchange.path().join("admission-gate"))
            .arg("50")
            .arg(hold.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        child
    }

    /// Tick the desk until the gate exits.
    fn supervise(&self, desk: &mut Desk, mut child: Child) -> Output {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.tick(desk, NOW);
            if child.try_wait().unwrap().is_some() {
                return child.wait_with_output().unwrap();
            }
            assert!(Instant::now() < deadline, "the gate never exited");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn calls(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.exchange.path().join(QUESTIONS))
            .unwrap()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_string_lossy()
                    .strip_suffix(CALL_SUFFIX)
                    .map(str::to_string)
            })
            .collect();
        names.sort();
        names
    }

    fn answers(&self) -> usize {
        std::fs::read_dir(self.exchange.path().join(ANSWERS))
            .unwrap()
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .count()
    }

    fn question(&self, id: &str) -> question::Question {
        question::fold(&self.open()).get(id).cloned().unwrap()
    }
}

/// The fixture policy: the example of section 3.1, with a rule that would
/// allow everything else, so only the authority set keeps a question open.
fn policy_value() -> serde_json::Value {
    json!({
        "rules": [
            { "tool": "write", "path": "Cargo.lock", "answer": "allow" },
            { "tool": "write", "path": "**/Cargo.toml", "answer": "judge" },
            { "tool": "execute", "answer": "deny" },
            { "tool": "write", "path": "**", "answer": "allow" }
        ],
        "judge": { "adapter": "codex", "budgetSeconds": 120 }
    })
}

fn policy() -> QuestionPolicy {
    QuestionPolicy::parse(&policy_value(), &["claude-code".into(), "codex".into()]).unwrap()
}

fn authority() -> AuthorityPaths {
    AuthorityPaths::new(&[
        "Makefile",
        ".github/workflows/",
        "scripts/",
        ".claude/",
        "spec-spine.toml",
        ".statecraft/",
        "specs/",
    ])
}

fn write(path: &str, id: &str) -> serde_json::Value {
    json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Write",
        "tool_input": { "file_path": path, "content": "x" },
        "tool_use_id": id,
    })
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What a stub judge answers with.
type Script = Box<dyn Fn(&JudgeRequest, &AtomicBool) -> JudgeEnded + Send + Sync>;

/// A judge that answers from a script, and remembers what it was asked.
struct Stub {
    answer: Script,
    asked: Mutex<Vec<JudgeRequest>>,
    runs: AtomicUsize,
}

impl Stub {
    fn new(
        answer: impl Fn(&JudgeRequest, &AtomicBool) -> JudgeEnded + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            answer: Box::new(answer),
            asked: Mutex::new(Vec::new()),
            runs: AtomicUsize::new(0),
        })
    }

    fn saying(message: &str) -> Arc<Self> {
        let message = message.to_string();
        Self::new(move |_, _| JudgeEnded {
            session: Some("judge-session-1".into()),
            model: Some("judge-model".into()),
            completed: true,
            final_message: Some(message.clone()),
            ..JudgeEnded::default()
        })
    }
}

impl QuestionJudge for Stub {
    fn judge(&self, request: &JudgeRequest, cancel: &AtomicBool) -> JudgeEnded {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.asked.lock().unwrap().push(request.clone());
        (self.answer)(request, cancel)
    }
}

fn block(answer: &str, reason: &str) -> String {
    format!(
        "I read the call.\n\n```json\n{{ \"answer\": \"{answer}\", \"reason\": \"{reason}\" }}\n```\n"
    )
}

#[test]
fn a_call_an_allow_rule_matches_is_answered_allow_and_recorded_with_the_rule_index() {
    let f = Fixture::new();
    let mut desk = f.desk(None);
    let out = f.supervise(&mut desk, f.gate(&write("Cargo.lock", "toolu_1"), 20));
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let name = f.calls()[0].clone();
    assert_eq!(f.log(), format!("answer {name} allow\nadmitted\n"));
    f.tick(&mut desk, NOW);
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Allowed);
    let answer = q.answer.unwrap();
    assert_eq!(answer.answerer_kind(), "rule");
    assert_eq!(
        answer.answerer,
        Some(Answerer::Rule {
            policy_digest: policy().digest,
            rule_index: 0,
        })
    );
    assert!(answer.operator.is_empty() && answer.origin.is_none());
    assert!(q.answer_delivered_at.is_some());
    // A rule answers without waiting, so the budget is charged nothing.
    assert!(desk.waiting(Instant::now()) < Duration::from_secs(5));
}

#[test]
fn a_call_a_deny_rule_matches_is_denied_shown_why_and_not_counted() {
    let f = Fixture::new();
    let mut desk = f.desk(None);
    let bash = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "echo x > Cargo.lock" },
        "tool_use_id": "toolu_1",
    });
    let out = f.supervise(&mut desk, f.gate(&bash, 20));
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("rule 2"), "{}", stderr(&out));
    assert!(stderr(&out).contains("question-000001"));
    assert!(!f.log().contains("admitted"), "{}", f.log());
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Denied);
    assert!(matches!(
        q.answer.unwrap().answerer,
        Some(Answerer::Rule { rule_index: 2, .. })
    ));
    assert_eq!(question::denied_calls(&f.open(), RUN, 1).len(), 1);
}

#[test]
fn a_call_on_an_authority_set_path_stays_open_and_expires_as_spec_080_says() {
    for path in [
        ".statecraft/environment.json",
        "specs/100-x/spec.md",
        "Makefile",
    ] {
        let f = Fixture::new();
        let stub = Stub::saying(&block("allow", "fine"));
        let mut desk = f.desk(Some(stub.clone()));
        let mut child = f.gate(&write(path, "toolu_1"), 20);
        wait_for("the question", || {
            f.tick(&mut desk, NOW);
            question::fold(&f.open()).open_for(RUN, 1).is_some()
        });
        for _ in 0..5 {
            f.tick(&mut desk, NOW);
        }
        assert_eq!(f.answers(), 0, "{path}: an answer file was written");
        assert_eq!(stub.runs.load(Ordering::SeqCst), 0, "{path}: a judge ran");
        let late = f.tick(&mut desk, NOW + i64::try_from(EXPIRY).unwrap());
        assert!(late.expired.is_some(), "{path}");
        let q = f.question("question-000001");
        assert_eq!(q.state, State::Expired);
        assert!(q.answer.is_none() && q.judged.is_none());
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

/// I-2: a judge's allow admits only the call it was asked about. The same
/// input again, under another tool call identity, is a new question.
#[test]
fn a_stub_judge_that_answers_allow_admits_only_that_call() {
    let f = Fixture::new();
    let stub = Stub::saying(&block("allow", "the spec names this manifest"));
    let mut desk = f.desk(Some(stub.clone()));
    let out = f.supervise(
        &mut desk,
        f.gate(&write("crates/a/Cargo.toml", "toolu_1"), 20),
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    f.tick(&mut desk, NOW);
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Allowed);
    assert_eq!(
        q.answer.as_ref().unwrap().answerer,
        Some(Answerer::Judge {
            policy_digest: policy().digest,
            rule_index: 1,
            session: Some("judge-session-1".into()),
            adapter: "codex".into(),
            model: Some("judge-model".into()),
            reason: "the spec names this manifest".into(),
        })
    );
    assert_eq!(q.judged.as_ref().unwrap().answer, JudgeWord::Allow);
    let asked = stub.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].question_id, "question-000001");
    assert_eq!(asked[0].call, q.call);
    assert_eq!(asked[0].budget_seconds, 120);

    // The same input under another identity, judged no-answer this time,
    // is not admitted by the first allow.
    let f2 = Fixture::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let stub = Stub::new(move |_, _| {
        let n = counted.fetch_add(1, Ordering::SeqCst);
        JudgeEnded {
            completed: true,
            final_message: Some(if n == 0 {
                block("allow", "this one")
            } else {
                block("no-answer", "not sure")
            }),
            ..JudgeEnded::default()
        }
    });
    let mut desk = f2.desk(Some(stub));
    let first = f2.supervise(
        &mut desk,
        f2.gate(&write("crates/a/Cargo.toml", "toolu_1"), 20),
    );
    assert_eq!(first.status.code(), Some(0));
    let mut second = f2.gate(&write("crates/a/Cargo.toml", "toolu_2"), 20);
    wait_for("the second judge", || {
        f2.tick(&mut desk, NOW);
        question::fold(&f2.open())
            .get("question-000002")
            .is_some_and(|q| q.judged.is_some())
    });
    for _ in 0..5 {
        f2.tick(&mut desk, NOW);
    }
    let q2 = f2.question("question-000002");
    assert_eq!(q2.state, State::Open);
    assert_eq!(
        q2.call.input_digest,
        f2.question("question-000001").call.input_digest
    );
    assert!(second.try_wait().unwrap().is_none(), "the second call ran");
    assert_eq!(f2.log().matches("admitted\n").count(), 1, "{}", f2.log());
    second.kill().unwrap();
    second.wait().unwrap();
}

/// I-1: a judge that times out, returns a malformed block, says no-answer,
/// is refused or cannot be launched answers nothing. The question stays open
/// for an operator, its reading says why, and it expires as spec 080 says.
#[test]
fn a_judge_that_fails_leaves_the_question_open_and_it_expires() {
    let ended = |f: fn(&mut JudgeEnded)| {
        let mut e = JudgeEnded {
            session: Some("judge-session-1".into()),
            completed: true,
            final_message: Some(block("allow", "fine")),
            ..JudgeEnded::default()
        };
        f(&mut e);
        e
    };
    let cases: Vec<(&str, JudgeEnded, Option<NoAnswer>)> = vec![
        (
            "deadline",
            ended(|e| {
                e.timed_out = true;
                e.completed = false;
            }),
            Some(NoAnswer::Deadline),
        ),
        (
            "malformed",
            ended(|e| e.final_message = Some("allow, I think".into())),
            Some(NoAnswer::Malformed),
        ),
        (
            "unknown word",
            ended(|e| e.final_message = Some(block("yes", "fine"))),
            Some(NoAnswer::Malformed),
        ),
        (
            "no-answer",
            ended(|e| e.final_message = Some(block("no-answer", "cannot tell"))),
            None,
        ),
        (
            "refused",
            ended(|e| e.refused = true),
            Some(NoAnswer::JudgeRefused),
        ),
        (
            "not launched",
            ended(|e| {
                e.completed = false;
                e.final_message = None;
                e.failure = Some("boundary-unavailable".into());
            }),
            Some(NoAnswer::SessionFailed),
        ),
    ];
    for (case, end, why) in cases {
        let f = Fixture::new();
        let stub = Stub::new(move |_, _| end.clone());
        let mut desk = f.desk(Some(stub));
        let mut child = f.gate(&write("Cargo.toml", "toolu_1"), 20);
        wait_for(case, || {
            f.tick(&mut desk, NOW);
            question::fold(&f.open())
                .get("question-000001")
                .is_some_and(|q| q.judged.is_some())
        });
        for _ in 0..5 {
            f.tick(&mut desk, NOW);
        }
        let q = f.question("question-000001");
        assert_eq!(q.state, State::Open, "{case}");
        let reading = q.judged.unwrap();
        assert_eq!(reading.answer, JudgeWord::NoAnswer, "{case}");
        assert_eq!(reading.why, why, "{case}");
        assert_eq!(reading.adapter, "codex");
        assert_eq!(f.answers(), 0, "{case}: an answer file was written");
        let late = f.tick(&mut desk, NOW + i64::try_from(EXPIRY).unwrap());
        assert!(late.expired.is_some(), "{case}");
        assert_eq!(f.question("question-000001").state, State::Expired);
        assert!(child.try_wait().unwrap().is_none(), "{case}");
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

/// A judge still running when its question expires is stopped with it, and
/// one still running when the attempt ends cannot outlive it: neither
/// answers.
#[test]
fn a_judge_still_running_is_stopped_with_its_question_and_its_attempt() {
    let waits = || {
        Stub::new(|_, cancel| {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !cancel.load(Ordering::SeqCst) {
                assert!(Instant::now() < deadline, "the judge was never stopped");
                std::thread::sleep(Duration::from_millis(5));
            }
            JudgeEnded {
                completed: true,
                final_message: Some(block("allow", "too late")),
                ..JudgeEnded::default()
            }
        })
    };
    // Expiry.
    let f = Fixture::new();
    let mut desk = f.desk(Some(waits()));
    let mut child = f.gate(&write("Cargo.toml", "toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    assert!(desk.has_work(f.home.path(), f.target.path()));
    let late = f.tick(&mut desk, NOW + i64::try_from(EXPIRY).unwrap());
    assert!(late.expired.is_some());
    desk.close(&mut f.open(), Instant::now(), "t").unwrap();
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Expired);
    assert!(q.answer.is_none());
    assert_eq!(f.answers(), 0);
    child.kill().unwrap();
    child.wait().unwrap();

    // The attempt ends first.
    let f = Fixture::new();
    let mut desk = f.desk(Some(waits()));
    let mut child = f.gate(&write("Cargo.toml", "toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    child.kill().unwrap();
    child.wait().unwrap();
    desk.close(&mut f.open(), Instant::now(), "t").unwrap();
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Expired);
    assert_eq!(q.expired.unwrap().why, question::ATTEMPT_ENDED);
    assert!(q.answer.is_none());
    assert!(
        q.judged.is_some(),
        "what the stopped judge came to is recorded"
    );
    assert_eq!(f.answers(), 0);
}

/// With no judge runner, a question a rule sends to the judge is an
/// operator's, and an operator's answer is recorded as spec 080 says.
#[test]
fn without_a_judge_a_judge_rule_leaves_the_question_to_an_operator() {
    let f = Fixture::new();
    let mut desk = f.desk(None);
    let mut child = f.gate(&write("Cargo.toml", "toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    question::queue(
        f.home.path(),
        f.target.path(),
        &question::Answer {
            run_id: RUN.into(),
            question_id: "question-000001".into(),
            decision: question::Decision::Allow,
            operator: "bart".into(),
            reason: "read it".into(),
            note: None,
            origin: Some(statecraft_run::input::Origin::Cli),
            at: "t".into(),
            answerer: None,
        },
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        f.tick(&mut desk, NOW);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Allowed);
    assert_eq!(q.answer.unwrap().answerer_kind(), "operator");
    assert!(q.judged.is_none());
}

/// Spec 100 section 3.3: a judge stops when its question stops waiting for
/// any reason. An operator who answers first stops it at the desk's next
/// pass, and what the judge then says answers nothing; a second judged
/// question starts a judge of its own, and no judge is left running
/// unwatched.
#[test]
fn an_operators_answer_stops_a_running_judge_and_its_late_answer_counts_for_nothing() {
    let stopped = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&stopped);
    let judge = Stub::new(move |_, cancel| {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !cancel.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "the judge was never stopped");
            std::thread::sleep(Duration::from_millis(5));
        }
        seen.fetch_add(1, Ordering::SeqCst);
        JudgeEnded {
            completed: true,
            final_message: Some(block("allow", "too late")),
            ..JudgeEnded::default()
        }
    });
    let f = Fixture::new();
    let mut desk = f.desk(Some(judge.clone()));
    let child = f.gate(&write("Cargo.toml", "toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    question::queue(
        f.home.path(),
        f.target.path(),
        &question::Answer {
            run_id: RUN.into(),
            question_id: "question-000001".into(),
            decision: question::Decision::Deny,
            operator: "bart".into(),
            reason: "not this one".into(),
            note: None,
            origin: Some(statecraft_run::input::Origin::Cli),
            at: "t".into(),
            answerer: None,
        },
    )
    .unwrap();
    let out = f.supervise(&mut desk, child);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    wait_for("the judge to be stopped", || {
        f.tick(&mut desk, NOW);
        stopped.load(Ordering::SeqCst) == 1
    });
    wait_for("the stopped judge's reading", || {
        f.tick(&mut desk, NOW);
        f.question("question-000001").judged.is_some()
    });
    let q = f.question("question-000001");
    assert_eq!(q.state, State::Denied);
    assert_eq!(q.answer.unwrap().answerer_kind(), "operator");

    // A second question the judge is asked about gets a judge of its own.
    let mut child = f.gate(&write("crates/a/Cargo.toml", "toolu_2"), 20);
    wait_for("the second judge", || {
        f.tick(&mut desk, NOW);
        judge.runs.load(Ordering::SeqCst) == 2
    });
    child.kill().unwrap();
    child.wait().unwrap();
    desk.close(&mut f.open(), Instant::now(), "t").unwrap();
    assert_eq!(stopped.load(Ordering::SeqCst), 2);
    let second = f.question("question-000002");
    assert!(second.answer.is_none());
    assert!(second.judged.is_some());
}
