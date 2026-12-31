//! Spec 080: the admission gate's third answer. The gate script is run as a
//! program, as a provider runs it for a `PreToolUse` hook, against the
//! supervisor's desk, over a real exchange directory and a real run record.
//!
//! What is asserted is what an operator and a session would observe: the
//! gate's exit code and what it prints, its log, the files of the exchange
//! directory, and the record re-opened from disk.

use serde_json::json;
use statecraft_home::launch::GATE_SCRIPT;
use statecraft_home::question::{
    ANSWERS, AskPaths, Asks, CALL_SUFFIX, Desk, Exchange, QUESTIONS, Tick, ToolClasses,
};
use statecraft_run::input::Origin;
use statecraft_run::question::{self, Answer, Decision, State};
use statecraft_run::record::{Chain, Entry, Identity, Kind};
use statecraft_run::session::INTENT_SUBJECT;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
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
    /// A live attempt 1 of `run-1`, its gate written and its startup decision
    /// admitted. `asking` makes the exchange's two question directories, as
    /// the launcher does for an attempt that can ask.
    fn new(asking: bool) -> Self {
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
        if asking {
            Exchange::create(f.exchange.path()).unwrap();
        }
        f
    }

    fn open(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn chain_file(&self) -> PathBuf {
        statecraft_run::record::chain_path(self.home.path(), self.target.path())
    }

    /// The gate log's consultations; spec 099 section 3.4's `call` lines,
    /// one per answer, are left out, as consultation readers leave them out.
    fn log(&self) -> String {
        std::fs::read_to_string(self.exchange.path().join("gate.log"))
            .unwrap()
            .lines()
            .filter(|l| !statecraft_home::hook_failure::is_call_line(l))
            .map(|l| format!("{l}\n"))
            .collect()
    }

    fn desk(&self, asks: Asks) -> Desk {
        Desk::new(
            RUN,
            1,
            asks,
            self.workspace.path(),
            self.exchange.path(),
            EXPIRY,
        )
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

    /// Start the gate on one call, waiting up to `hold` seconds for an answer.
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

    /// Tick the desk until the gate exits, calling `each` after every pass.
    fn supervise(
        &self,
        desk: &mut Desk,
        mut child: Child,
        mut each: impl FnMut(&Self, &Tick),
    ) -> Output {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let tick = self.tick(desk, NOW);
            each(self, &tick);
            if child.try_wait().unwrap().is_some() {
                return child.wait_with_output().unwrap();
            }
            assert!(Instant::now() < deadline, "the gate never exited");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Queue an answer to the open question, once, as `run answer` does.
    fn answer_open(&self, decision: Decision, note: Option<&str>) -> Option<String> {
        let folded = question::fold(&self.open());
        let open = folded.open_for(RUN, 1)?;
        let pending = question::pending(self.home.path(), self.target.path()).unwrap();
        if !pending.requests.is_empty() {
            return None;
        }
        question::queue(
            self.home.path(),
            self.target.path(),
            &Answer {
                run_id: RUN.to_string(),
                question_id: open.id.clone(),
                decision,
                operator: "bart".to_string(),
                reason: "decided at the desk".to_string(),
                note: note.map(str::to_string),
                origin: Some(Origin::Cli),
                answerer: None,
                at: "t".to_string(),
            },
        )
        .unwrap();
        Some(open.id.clone())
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
}

fn classes() -> ToolClasses {
    ToolClasses {
        writing: vec!["Write".into(), "Edit".into()],
        executing: vec!["Bash".into()],
        reading: vec!["Read".into()],
    }
}

fn ask_mode() -> Asks {
    Asks::Changing(classes())
}

fn bash(id: &str) -> serde_json::Value {
    json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "cargo add serde" },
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

#[test]
fn a_gate_with_no_questions_directory_asks_nothing_and_logs_what_it_always_did() {
    let f = Fixture::new(false);
    let out = f.gate(&bash("toolu_1"), 5).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(out.stdout.is_empty());
    assert_eq!(f.log(), "admitted\n");
    assert!(!f.exchange.path().join(QUESTIONS).exists());
    assert!(question::fold(&f.open()).questions.is_empty());
}

#[test]
fn a_call_the_mode_covers_is_admitted_and_is_not_a_question() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    let read = json!({ "tool_name": "Read", "tool_input": { "file_path": "src/lib.rs" } });
    let out = f.supervise(&mut desk, f.gate(&read, 5), |_, _| {});
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let name = &f.calls()[0];
    assert_eq!(f.log(), format!("answer {name} admit\nadmitted\n"));
    let folded = question::fold(&f.open());
    assert!(folded.questions.is_empty() && folded.defects.is_empty());
    assert_eq!(desk.waiting(Instant::now()), Duration::ZERO);
}

#[test]
fn a_call_beyond_the_mode_is_held_recorded_as_a_question_and_admitted_once_after_an_allow() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    // I-1, observed from outside the desk: the moment an answer file exists,
    // the answer's record is already on disk.
    let answers = f.exchange.path().join(ANSWERS);
    let chain_file = f.chain_file();
    let watcher = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let appeared = std::fs::read_dir(&answers)
                .map(|d| {
                    d.flatten()
                        .any(|e| !e.file_name().to_string_lossy().starts_with('.'))
                })
                .unwrap_or(false);
            if appeared {
                return String::from_utf8_lossy(&std::fs::read(&chain_file).unwrap()).into_owned();
            }
            assert!(Instant::now() < deadline, "no answer file appeared");
            std::thread::sleep(Duration::from_micros(200));
        }
    });

    let mut held_before_answer = false;
    let first = f.supervise(&mut desk, f.gate(&bash("toolu_1"), 20), |f, _| {
        if let Some(id) = f.answer_open(Decision::Allow, None) {
            // The question is recorded and the gate is still waiting.
            assert_eq!(id, "question-000001");
            assert!(!f.log().contains("admitted"), "{}", f.log());
            held_before_answer = true;
        }
    });
    assert!(held_before_answer, "the call was never held as a question");
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let at_answer = watcher.join().unwrap();
    assert!(
        at_answer.contains("question-answer"),
        "an answer file existed before its record was durable"
    );

    let name = f.calls()[0].clone();
    assert_eq!(f.log(), format!("answer {name} allow\nadmitted\n"));
    f.tick(&mut desk, NOW);
    let folded = question::fold(&f.open());
    let q = folded.get("question-000001").unwrap();
    assert_eq!(q.state, State::Allowed);
    assert_eq!(q.call.tool_name, "Bash");
    assert_eq!(q.call.tool_use_id, "toolu_1");
    assert_eq!(q.call.call, name);
    assert_eq!(q.call.input, r#"{"command":"cargo add serde"}"#);
    assert_eq!(q.answer.as_ref().unwrap().operator, "bart");
    assert!(q.answer_delivered_at.is_some(), "the delivery was not read");

    // The same input again is a new question: the allow covered one call.
    let mut asked_again = false;
    let second = f.supervise(&mut desk, f.gate(&bash("toolu_2"), 20), |f, _| {
        if let Some(id) = f.answer_open(Decision::Deny, Some("not this time")) {
            assert_eq!(id, "question-000002");
            asked_again = true;
        }
    });
    assert!(
        asked_again,
        "the repeated call was admitted without a question"
    );
    // A denial: the provider's blocking code, the note shown to the session,
    // and no release in the log.
    assert_eq!(second.status.code(), Some(2));
    assert!(
        stderr(&second).contains("not this time"),
        "{}",
        stderr(&second)
    );
    assert!(stderr(&second).contains("question-000002"));
    assert_eq!(f.log().matches("admitted\n").count(), 1, "{}", f.log());
    f.tick(&mut desk, NOW);
    let folded = question::fold(&f.open());
    let denied = folded.get("question-000002").unwrap();
    assert_eq!(denied.state, State::Denied);
    assert!(denied.answer_delivered_at.is_some());
    assert_eq!(
        denied.call.input_digest,
        folded.get("question-000001").unwrap().call.input_digest
    );
    assert!(folded.defects.is_empty(), "{:?}", folded.defects);
    // The session continues: the attempt is still live.
    assert!(statecraft_run::session::live_attempt(&f.open()).is_some());
}

#[test]
fn an_answer_that_names_another_call_admits_nothing() {
    let f = Fixture::new(true);
    let child = f.gate(&bash("toolu_1"), 20);
    wait_for("the call's publication", || !f.calls().is_empty());
    let name = f.calls()[0].clone();
    let digest = name.split('.').next().unwrap().to_string();
    let answer = |first_line: &str| {
        std::fs::write(
            f.exchange
                .path()
                .join(ANSWERS)
                .join(format!("{name}.answer")),
            format!("{first_line}\n"),
        )
        .unwrap();
    };
    // The right digest and another call's identity.
    answer(&format!("allow {digest} toolu_other"));
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(f.log(), format!("mismatched {name}\n"));

    // Another call's digest and the right identity.
    let f = Fixture::new(true);
    let child = f.gate(&bash("toolu_1"), 20);
    wait_for("the call's publication", || !f.calls().is_empty());
    let name = f.calls()[0].clone();
    std::fs::write(
        f.exchange
            .path()
            .join(ANSWERS)
            .join(format!("{name}.answer")),
        format!("allow {} toolu_1\n", "0".repeat(64)),
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(f.log(), format!("mismatched {name}\n"));
}

#[test]
fn an_unanswered_question_expires_and_the_desk_says_to_stop_the_attempt() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    let mut child = f.gate(&bash("toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    assert!(desk.has_work(f.home.path(), f.target.path()));
    // One second short of the expiry nothing happens.
    let early = f.tick(&mut desk, NOW + 1799);
    assert!(early.expired.is_none());
    let late = f.tick(&mut desk, NOW + 1800);
    let (id, why) = late.expired.expect("the expiry was not reported");
    assert_eq!(id, "question-000001");
    assert!(why.starts_with("question-expired"), "{why}");
    let folded = question::fold(&f.open());
    let q = folded.get(&id).unwrap();
    assert_eq!(q.state, State::Expired);
    assert_eq!(q.expired.as_ref().unwrap().why, "expiry-passed");
    assert!(q.answer.is_none(), "something answered for the operator");
    // Nothing told the gate anything: it is still waiting when the
    // supervisor stops the process group.
    assert!(
        std::fs::read_dir(f.exchange.path().join(ANSWERS))
            .unwrap()
            .next()
            .is_none()
    );
    assert!(child.try_wait().unwrap().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(f.log(), "");
}

#[test]
fn a_gate_nobody_answers_withholds_the_call_at_the_end_of_its_own_wait() {
    let f = Fixture::new(true);
    let out = f.gate(&bash("toolu_1"), 1).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let name = f.calls()[0].clone();
    assert_eq!(f.log(), format!("unanswered {name}\n"));
}

#[test]
fn a_second_held_call_while_a_question_is_open_is_a_defect_and_is_denied() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    let mut first = f.gate(&bash("toolu_1"), 20);
    wait_for("the first question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    let other = json!({
        "tool_name": "Write",
        "tool_input": { "file_path": "x", "content": "y" },
        "tool_use_id": "toolu_2",
    });
    let second = f.supervise(&mut desk, f.gate(&other, 20), |_, _| {});
    assert_eq!(second.status.code(), Some(2));
    assert!(
        stderr(&second).contains("question-000001"),
        "{}",
        stderr(&second)
    );
    let folded = question::fold(&f.open());
    assert_eq!(folded.questions.len(), 1);
    assert_eq!(folded.questions[0].state, State::Open);
    assert_eq!(folded.defects.len(), 1);
    assert!(
        first.try_wait().unwrap().is_none(),
        "the first call was released"
    );
    first.kill().unwrap();
    first.wait().unwrap();
    assert!(!f.log().contains("admitted"));
}

#[test]
fn a_call_with_no_identity_cannot_be_asked_about_and_is_denied_as_a_defect() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    let nameless = json!({ "tool_name": "Bash", "tool_input": { "command": "rm -rf x" } });
    let out = f.supervise(&mut desk, f.gate(&nameless, 20), |_, _| {});
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("could not be asked about"),
        "{}",
        stderr(&out)
    );
    let folded = question::fold(&f.open());
    assert!(folded.questions.is_empty());
    assert_eq!(folded.defects.len(), 1);
    assert!(!f.log().contains("admitted"));
}

#[test]
fn in_worktree_mode_a_file_write_on_an_ask_path_is_a_question_and_other_calls_are_not() {
    let f = Fixture::new(true);
    let asks = Asks::Paths {
        writing: classes().writing,
        paths: AskPaths::parse(&["Cargo.toml".to_string(), ".github/**".to_string()]).unwrap(),
    };
    let mut desk = f.desk(asks);
    let write = |path: &str, id: &str| {
        json!({
            "tool_name": "Write",
            "tool_input": { "file_path": path, "content": "x" },
            "tool_use_id": id,
        })
    };
    // A source file, and a command whatever its text: admitted, no question.
    for covered in [
        write("src/lib.rs", "toolu_1"),
        json!({ "tool_name": "Bash", "tool_input": { "command": "echo x > Cargo.toml" } }),
    ] {
        let out = f.supervise(&mut desk, f.gate(&covered, 20), |_, _| {});
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    }
    assert!(question::fold(&f.open()).questions.is_empty());
    // The manifest, named through the workspace's own path.
    let target = f.workspace.path().join("Cargo.toml").display().to_string();
    let mut asked = false;
    let out = f.supervise(&mut desk, f.gate(&write(&target, "toolu_2"), 20), |f, _| {
        asked |= f.answer_open(Decision::Allow, None).is_some();
    });
    assert!(asked);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(question::fold(&f.open()).questions.len(), 1);
}

#[test]
fn a_question_still_open_when_its_attempt_ends_is_expired_and_never_answered() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    let mut child = f.gate(&bash("toolu_1"), 20);
    wait_for("the question", || {
        f.tick(&mut desk, NOW);
        question::fold(&f.open()).open_for(RUN, 1).is_some()
    });
    child.kill().unwrap();
    child.wait().unwrap();
    let opened = Instant::now();
    let tick = desk.close(&mut f.open(), opened, "t9").unwrap();
    assert_eq!(tick.recorded, 1);
    let folded = question::fold(&f.open());
    let q = &folded.questions[0];
    assert_eq!(q.state, State::Expired);
    assert_eq!(q.expired.as_ref().unwrap().why, "attempt-ended");
    // The wait stops growing once the question is closed.
    let waited = desk.waiting(opened);
    assert_eq!(desk.waiting(opened + Duration::from_secs(60)), waited);
}

#[test]
fn a_held_call_the_child_tampers_with_is_not_judged_as_what_its_name_claims() {
    let f = Fixture::new(true);
    let mut desk = f.desk(ask_mode());
    // A call file whose bytes are not the ones its name digests, as a child
    // able to write the questions directory could plant.
    let planted = format!("{}.7.0", "a".repeat(64));
    std::fs::write(
        f.exchange
            .path()
            .join(QUESTIONS)
            .join(format!("{planted}{CALL_SUFFIX}")),
        br#"{"tool_name":"Read","tool_input":{}}"#,
    )
    .unwrap();
    let tick = f.tick(&mut desk, NOW);
    assert_eq!(tick.failures.len(), 1, "{:?}", tick.failures);
    let answer = std::fs::read_to_string(
        f.exchange
            .path()
            .join(ANSWERS)
            .join(format!("{planted}.answer")),
    )
    .unwrap();
    assert!(answer.starts_with("deny "), "{answer}");
    assert_eq!(question::fold(&f.open()).defects.len(), 1);
    // A name that is not a call's is never used as a path.
    std::fs::write(
        f.exchange
            .path()
            .join(QUESTIONS)
            .join(format!("oops{CALL_SUFFIX}")),
        b"{}",
    )
    .unwrap();
    let tick = f.tick(&mut desk, NOW);
    assert!(!tick.failures.is_empty());
    assert!(!Path::new(&f.exchange.path().join(ANSWERS).join("oops.answer")).exists());
}
