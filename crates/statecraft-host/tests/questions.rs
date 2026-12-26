//! Spec 194 section 3.5: a pane's question is answered once, by a decision
//! for that very question, and every fault leaves the terminal in charge.

#![cfg(unix)]

use statecraft_host::dir::HostDir;
use statecraft_host::questions::{
    self, Ask, Decision, LIMIT, MAX_MESSAGE, MAX_OPEN, Message, Questions,
};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PANE: &str = "01234567-89ab-4def-8123-456789abcdef";
const OTHER: &str = "11234567-89ab-4def-8123-456789abcdef";
/// Longer than any test needs, so that a wait which ends has a cause.
const LONG: Duration = Duration::from_secs(60);

struct Host {
    questions: Option<Questions>,
    dir: HostDir,
    _tmp: tempfile::TempDir,
}

impl Host {
    fn new(limit: Duration) -> Host {
        // A socket's path is short, and the default temporary directory's
        // is not.
        let tmp = tempfile::tempdir_in("/tmp").unwrap();
        let dir = HostDir::new(tmp.path().join("h"));
        dir.ensure().unwrap();
        let mut host = Host {
            questions: None,
            dir,
            _tmp: tmp,
        };
        host.start(limit);
        host
    }

    fn start(&mut self, limit: Duration) {
        let next = AtomicU32::new(1);
        let id = move || Some(format!("q-{}", next.fetch_add(1, Ordering::SeqCst)));
        self.questions = Some(Questions::serve(&self.dir, limit, Box::new(id)).unwrap());
    }

    fn questions(&self) -> &Questions {
        self.questions.as_ref().unwrap()
    }

    /// A hook that asks and waits, as a process of its own would.
    fn hook(&self, ask: Ask) -> JoinHandle<Option<Decision>> {
        let dir = self.dir.clone();
        std::thread::spawn(move || questions::ask(&dir, ask, LONG))
    }

    fn connect(&self) -> UnixStream {
        let hook = UnixStream::connect(self.dir.file(questions::SOCKET)).unwrap();
        hook.set_read_timeout(Some(LONG)).unwrap();
        hook
    }

    fn wait_for(&self, open: usize) {
        until(|| self.questions().open().len() == open);
    }
}

fn until(mut holds: impl FnMut() -> bool) {
    let began = Instant::now();
    while !holds() {
        assert!(began.elapsed() < LONG, "it did not come");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn asking(pane: &str, tool: &str) -> Ask {
    Ask {
        pane: pane.into(),
        tool: tool.into(),
        input: "ab".repeat(32),
    }
}

fn line(ask: &Ask) -> Vec<u8> {
    let mut line = serde_json::to_vec(&Message::Ask(ask.clone())).unwrap();
    line.push(b'\n');
    line
}

/// What the hook reads when its connection is closed on it.
fn nothing(mut hook: UnixStream) {
    let mut said = Vec::new();
    // A close with bytes unread is a reset, which says as little.
    let _ = hook.read_to_end(&mut said);
    assert_eq!(said, b"");
}

#[test]
fn an_allow_needs_what_the_person_saw_and_reaches_one_hook_once() {
    let host = Host::new(LIMIT);
    let (first, second) = (asking(PANE, "Bash"), asking(OTHER, "Write"));
    let one = host.hook(first.clone());
    host.wait_for(1);
    let two = host.hook(second.clone());
    host.wait_for(2);
    let open = host.questions().open();
    assert_eq!((&open[0].ask, &open[1].ask), (&first, &second));
    let id = open[0].id.as_str();
    let allow = |pane: &str, seen| host.questions().decide(pane, id, Decision::Allow, seen);

    let other = "cd".repeat(32);
    for seen in [
        None,
        Some(("Write", first.input.as_str())),
        Some(("Bash", other.as_str())),
    ] {
        assert_eq!(allow(PANE, seen), Err("stale-question"));
    }
    let seen = Some(("Bash", first.input.as_str()));
    assert_eq!(allow(OTHER, seen), Err("question-not-open"));
    assert_eq!(host.questions().open(), open, "each refusal left it open");

    assert_eq!(allow(PANE, seen), Ok(()));
    assert_eq!(one.join().unwrap(), Some(Decision::Allow));
    assert_eq!(allow(PANE, seen), Err("question-not-open"));

    let deny = |id: &str| host.questions().decide(OTHER, id, Decision::Deny, None);
    assert_eq!(deny(&open[1].id), Ok(()));
    assert_eq!(two.join().unwrap(), Some(Decision::Deny));
    host.wait_for(0);
}

#[test]
fn a_withheld_name_is_denied_and_never_allowed() {
    let host = Host::new(LIMIT);
    let ask = asking(PANE, "/Users/someone/tool");
    let hook = host.hook(ask.clone());
    host.wait_for(1);
    let question = host.questions().open().remove(0);
    assert_eq!(question.tool_shown(), None);
    let seen = Some((ask.tool.as_str(), ask.input.as_str()));
    let decide = |d| host.questions().decide(PANE, &question.id, d, seen);
    assert_eq!(decide(Decision::Allow), Err("tool-withheld"));
    assert_eq!(decide(Decision::Deny), Ok(()));
    assert_eq!(hook.join().unwrap(), Some(Decision::Deny));
}

#[test]
fn a_hook_that_left_has_no_question() {
    let host = Host::new(LIMIT);
    let ask = asking(PANE, "Bash");
    let mut hook = host.connect();
    hook.write_all(&line(&ask)).unwrap();
    host.wait_for(1);
    let id = host.questions().open()[0].id.clone();
    drop(hook);
    let seen = Some((ask.tool.as_str(), ask.input.as_str()));
    let late = host.questions().decide(PANE, &id, Decision::Allow, seen);
    assert_eq!(late, Err("question-not-open"));
    host.wait_for(0);
}

#[test]
fn a_message_of_another_form_opens_nothing() {
    let host = Host::new(LIMIT);
    let good = asking(PANE, "Bash");
    let with = |edit: fn(&mut Ask)| {
        let mut ask = good.clone();
        edit(&mut ask);
        line(&ask)
    };
    let extra = serde_json::json!({
        "ask": { "pane": PANE, "tool": "Bash", "input": good.input, "allow": true },
    });
    let cases = [
        b"\n".to_vec(),
        b"allow\n".to_vec(),
        format!("{extra}\n").into_bytes(),
        with(|a| a.pane = "sc-w-1".into()),
        with(|a| a.input = "AB".repeat(32)),
        with(|a| a.tool = String::new()),
        with(|a| a.tool = "x".repeat(MAX_MESSAGE)),
        [line(&good), b"x".to_vec()].concat(),
        vec![b'x'; MAX_MESSAGE + 1],
    ];
    for sent in cases {
        let mut hook = host.connect();
        // The far end may close before all of it is written.
        let _ = hook.write_all(&sent);
        nothing(hook);
        assert_eq!(host.questions().open(), []);
    }

    // A line that never ends holds nobody else up.
    let mut slow = host.connect();
    slow.write_all(b"{").unwrap();
    let hook = host.hook(good);
    host.wait_for(1);
    drop(host);
    assert_eq!(hook.join().unwrap(), None);
    nothing(slow);
}

#[test]
fn a_byte_after_the_line_ends_the_question() {
    let host = Host::new(LIMIT);
    let mut hook = host.connect();
    hook.write_all(&line(&asking(PANE, "Bash"))).unwrap();
    host.wait_for(1);
    hook.write_all(b"x").unwrap();
    host.wait_for(0);
    nothing(hook);
}

#[test]
fn a_question_ends_with_its_limit_and_with_the_worker() {
    let host = Host::new(Duration::from_millis(300));
    let hook = host.hook(asking(PANE, "Bash"));
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(host.questions().open(), []);

    let mut host = Host::new(LIMIT);
    let hook = host.hook(asking(PANE, "Bash"));
    host.wait_for(1);
    host.questions = None;
    assert_eq!(hook.join().unwrap(), None);
    let gone = host.hook(asking(PANE, "Bash"));
    assert_eq!(gone.join().unwrap(), None, "no worker");
    host.start(LIMIT);
    assert_eq!(host.questions().open(), [], "nothing is kept");
}

#[test]
fn one_hook_too_many_is_closed_at_once() {
    let host = Host::new(LIMIT);
    let sent = line(&asking(PANE, "Bash"));
    let mut hooks = Vec::new();
    for _ in 0..MAX_OPEN {
        let mut hook = host.connect();
        hook.write_all(&sent).unwrap();
        hooks.push(hook);
    }
    host.wait_for(MAX_OPEN);
    let mut more = host.connect();
    more.write_all(&sent).unwrap();
    nothing(more);
    hooks.pop();
    host.wait_for(MAX_OPEN - 1);
}

#[test]
fn only_a_socket_left_behind_is_replaced() {
    let mut host = Host::new(LIMIT);
    host.questions = None;
    let path = host.dir.file(questions::SOCKET);
    assert!(!path.exists());
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    host.start(LIMIT);
    host.questions = None;

    std::fs::write(&path, "a person's").unwrap();
    assert!(Questions::serve(&host.dir, LIMIT, Box::new(|| None)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a person's");
}

// Spec 200 section 3.2: the signals.

#[test]
fn signal_of_a_finished_call_withdraws_its_oldest_question_alone() {
    let host = Host::new(LIMIT);
    let call = asking(PANE, "Bash");
    let mut hooks = Vec::new();
    for (open, ask) in [&call, &call, &asking(PANE, "Write"), &asking(OTHER, "Bash")]
        .into_iter()
        .enumerate()
    {
        hooks.push(host.hook(ask.clone()));
        host.wait_for(open + 1);
    }
    let before = host.questions().open();
    let finished = |ask: Ask| questions::signal(&host.dir, &Message::Finished(ask));
    // A call that asked nothing.
    finished(asking(PANE, "Read"));
    finished(call);
    host.wait_for(3);
    assert_eq!(host.questions().open(), before[1..]);
    let late = host
        .questions()
        .decide(PANE, &before[0].id, Decision::Deny, None);
    assert_eq!(late, Err("question-not-open"));
    assert_eq!(hooks.remove(0).join().unwrap(), None);
}

#[test]
fn signal_of_a_turns_end_withdraws_every_question_of_its_pane() {
    let host = Host::new(LIMIT);
    let other = asking(OTHER, "Bash");
    let hooks = [asking(PANE, "Bash"), asking(PANE, "Write"), other.clone()];
    let mut hooks = hooks.map(|ask| host.hook(ask)).into_iter();
    host.wait_for(3);
    questions::signal(&host.dir, &Message::Over(PANE.into()));
    host.wait_for(1);
    assert_eq!(host.questions().open()[0].ask, other);
    for _ in 0..2 {
        assert_eq!(hooks.next().unwrap().join().unwrap(), None);
    }
}

#[test]
fn signal_that_is_malformed_or_has_no_worker_changes_nothing() {
    let mut host = Host::new(LIMIT);
    let _hook = host.hook(asking(PANE, "Bash"));
    host.wait_for(1);
    for sent in [
        r#"{"over":"sc-w-1"}"#,
        r#"{"over":null}"#,
        r#"{"finished":{}}"#,
        r#""over""#,
    ] {
        let mut hook = host.connect();
        writeln!(hook, "{sent}").unwrap();
        nothing(hook);
    }
    assert_eq!(host.questions().open().len(), 1);
    host.questions = None;
    questions::signal(&host.dir, &Message::Over(PANE.into()));
}

#[test]
fn the_list_is_what_the_worker_holds() {
    let mut host = Host::new(LIMIT);
    assert_eq!(questions::list(&host.dir), Some(Vec::new()));
    // More than a socket's buffer holds.
    let long = asking(PANE, &"x".repeat(800));
    let _hooks: Vec<_> = (0..40).map(|_| host.hook(long.clone())).collect();
    host.wait_for(40);
    assert_eq!(questions::list(&host.dir), Some(host.questions().open()));
    host.questions = None;
    assert_eq!(questions::list(&host.dir), None, "no worker");
}
