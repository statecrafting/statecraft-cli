//! The open permission questions of the panes (spec 194 section 3.5): a unix
//! socket in the host directory, where a pane's hook asks and waits, and where
//! its other hooks say that a question is over (spec 200 section 3.1).
//!
//! A hook sends one line, [`Message`]. One that asks reads one word back, and
//! one that signals reads nothing. `pane list` asks what is open. A question is
//! answered
//! only through [`Questions::decide`], once. Everything else ends in a closed
//! connection, on which the hook prints nothing and the tool's own prompt
//! decides: a message that does not parse, one over its bound, a hook that
//! left, a question past its limit and a worker that stops. The host directory
//! is the owner's alone, so no other user reaches the socket.

use crate::dir::HostDir;
use crate::{pane, state};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The socket's name in the host directory.
pub const SOCKET: &str = "panes.sock";

/// How long a question may stay open (section 3.5 rule 4).
pub const LIMIT: Duration = Duration::from_secs(30 * 60);

/// The longest message, its newline included.
pub const MAX_MESSAGE: usize = 1024;

/// The most questions open at once, and the most lines read at once. One more
/// is closed at once, and its terminal decides.
pub const MAX_OPEN: usize = 64;

/// How long a hook may take to send its line.
const SENDING: Duration = Duration::from_secs(5);

/// How long the list of open questions may take to be read.
const TELLING: Duration = Duration::from_secs(1);

/// Between one look at the connections and the next.
const AGAIN: Duration = Duration::from_millis(50);

/// A tool call, as a hook states it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// The pane's id.
    pub pane: String,
    /// The name of the tool the call is of.
    pub tool: String,
    /// The SHA-256 of the call's input, as 64 lowercase hex digits.
    pub input: String,
}

impl Ask {
    fn is_whole(&self) -> bool {
        pane::is_id(&self.pane) && state::is_hex64(&self.input) && !self.tool.is_empty()
    }
}

/// What a hook sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Message {
    /// The tool asks permission for a call, and the hook waits.
    Ask(Ask),
    /// A call ended, whether it succeeded or failed.
    Finished(Ask),
    /// The turn of the pane named ended, or the person typed the next prompt.
    Over(String),
    /// What is open, for the person at the desk.
    List,
}

impl Message {
    fn read(line: &[u8]) -> Option<Message> {
        serde_json::from_slice(line).ok().filter(|m| match m {
            Message::Ask(call) | Message::Finished(call) => call.is_whole(),
            Message::Over(pane) => pane::is_id(pane),
            Message::List => true,
        })
    }

    fn line(&self) -> Option<Vec<u8>> {
        let mut line = serde_json::to_vec(self).ok()?;
        line.push(b'\n');
        Some(line)
    }
}

/// What a person decided. Each is for this one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Allow it.
    Allow,
    /// Deny it.
    Deny,
}

impl Decision {
    fn line(self) -> &'static [u8] {
        match self {
            Decision::Allow => b"allow\n",
            Decision::Deny => b"deny\n",
        }
    }
}

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// Its id, which no other question has.
    pub id: String,
    /// What was asked.
    pub ask: Ask,
    /// When it ends unanswered, Unix seconds.
    pub expires: u64,
}

impl Question {
    /// The tool's name, or `None` for one that is withheld from the phone, by
    /// the rule spec 188 section 3.3 has for a run's question.
    pub fn tool_shown(&self) -> Option<&str> {
        Some(self.ask.tool.as_str()).filter(|name| statecraft_hosted::items::is_word(name))
    }
}

/// An open question and the hook that waits for it.
struct Held {
    question: Question,
    hook: UnixStream,
    until: Instant,
}

/// A hook whose line has not ended yet.
struct Sending {
    hook: UnixStream,
    line: Vec<u8>,
    until: Instant,
}

type Open = Arc<Mutex<Vec<Held>>>;

/// How the worker makes a question's id; `None` when it cannot.
pub type NewId = Box<dyn Fn() -> Option<String> + Send>;

/// The socket and its open questions. Dropping it ends every question and
/// removes the socket.
pub struct Questions {
    open: Open,
    stop: Arc<AtomicBool>,
    serving: Option<JoinHandle<()>>,
    path: PathBuf,
}

impl Questions {
    /// Listen in `dir`. The caller holds the worker lock, so a socket already
    /// there is one that a worker left behind.
    pub fn serve(dir: &HostDir, limit: Duration, new_id: NewId) -> Result<Questions, String> {
        dir.check_owner_only()?;
        let path = dir.file(SOCKET);
        let failed = |e: std::io::Error| format!("{SOCKET}: {e}");
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_socket() => {
                std::fs::remove_file(&path).map_err(failed)?;
            }
            Ok(_) => return Err(format!("{SOCKET} is there and is not a socket")),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(failed(e)),
        }
        let listener = UnixListener::bind(&path).map_err(failed)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let open = Open::default();
        let stop = Arc::new(AtomicBool::new(false));
        let mut server = Server {
            listener,
            limit,
            new_id,
            sending: Vec::new(),
            open: open.clone(),
        };
        let stopped = stop.clone();
        let serving = std::thread::Builder::new()
            .name("pane-questions".into())
            .spawn(move || {
                while !stopped.load(Ordering::SeqCst) {
                    server.look();
                    std::thread::sleep(AGAIN);
                }
            })
            .map_err(failed)?;
        Ok(Questions {
            open,
            stop,
            serving: Some(serving),
            path,
        })
    }

    /// The open questions, oldest first.
    pub fn open(&self) -> Vec<Question> {
        let mut open = lock(&self.open);
        open.retain_mut(Held::waits);
        open.iter().map(|h| h.question.clone()).collect()
    }

    /// Give `decision` to the hook that waits for question `id` of `pane`, once.
    /// An allow also needs the tool's name and the input digest the person
    /// decided on. `Ok` says that the decision was written to a hook still
    /// connected, and nothing of what the tool did with it.
    ///
    /// # Errors
    /// The refusal's word. After `stale-question` and `tool-withheld` the
    /// question stays open.
    pub fn decide(
        &self,
        pane: &str,
        id: &str,
        decision: Decision,
        seen: Option<(&str, &str)>,
    ) -> Result<(), &'static str> {
        let mut open = lock(&self.open);
        let at = open
            .iter()
            .position(|h| h.question.id == id && h.question.ask.pane == pane)
            .ok_or("question-not-open")?;
        if decision == Decision::Allow {
            let question = &open[at].question;
            if seen != Some((&question.ask.tool, &question.ask.input)) {
                return Err("stale-question");
            }
            if question.tool_shown().is_none() {
                return Err("tool-withheld");
            }
        }
        let mut held = open.remove(at);
        if held.waits() && held.hook.write_all(decision.line()).is_ok() {
            return Ok(());
        }
        Err("question-not-open")
    }
}

impl Drop for Questions {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
        lock(&self.open).clear();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn lock(open: &Open) -> MutexGuard<'_, Vec<Held>> {
    open.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Held {
    /// Whether the question is still open. A hook says nothing after its line,
    /// so a byte from it is a fault, and an end means that it left.
    fn waits(&mut self) -> bool {
        Instant::now() < self.until && matches!(self.hook.read(&mut [0]), Err(e) if later(e.kind()))
    }
}

fn later(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::WouldBlock | ErrorKind::Interrupted)
}

struct Server {
    listener: UnixListener,
    limit: Duration,
    new_id: NewId,
    sending: Vec<Sending>,
    open: Open,
}

impl Server {
    fn look(&mut self) {
        lock(&self.open).retain_mut(Held::waits);
        while let Ok((hook, _)) = self.listener.accept() {
            if self.sending.len() < MAX_OPEN && hook.set_nonblocking(true).is_ok() {
                self.sending.push(Sending {
                    hook,
                    line: Vec::new(),
                    until: Instant::now() + SENDING,
                });
            }
        }
        for mut sending in std::mem::take(&mut self.sending) {
            match sending.read() {
                Some(true) => self.take(sending),
                Some(false) => self.sending.push(sending),
                None => {}
            }
        }
    }

    /// Do what a whole line says, or close the connection. Dropping a question
    /// closes its hook's.
    fn take(&self, sent: Sending) {
        let mut open = lock(&self.open);
        let ask = match Message::read(&sent.line) {
            Some(Message::Ask(ask)) if open.len() < MAX_OPEN => ask,
            Some(Message::Finished(call)) => {
                // The oldest: one report is one call.
                if let Some(at) = open.iter().position(|h| h.question.ask == call) {
                    open.remove(at);
                }
                return;
            }
            Some(Message::List) => {
                let told: Vec<_> = open.iter().map(|h| h.question.clone()).collect();
                drop(open);
                return tell(sent.hook, &told);
            }
            Some(Message::Over(pane)) => return open.retain(|h| h.question.ask.pane != pane),
            _ => return,
        };
        let Some(id) = (self.new_id)() else {
            return;
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        open.push(Held {
            question: Question {
                id,
                ask,
                expires: (now.unwrap_or_default() + self.limit).as_secs(),
            },
            hook: sent.hook,
            until: Instant::now() + self.limit,
        });
    }
}

impl Sending {
    /// `Some(true)` once the line has ended, `Some(false)` while it may, `None`
    /// when it cannot become one.
    fn read(&mut self) -> Option<bool> {
        let mut bytes = [0; MAX_MESSAGE];
        loop {
            match self.hook.read(&mut bytes) {
                Ok(0) => return None,
                Ok(n) => self.line.extend_from_slice(&bytes[..n]),
                Err(e) if later(e.kind()) => {
                    return (Instant::now() < self.until).then_some(false);
                }
                Err(_) => return None,
            }
            if self.line.len() > MAX_MESSAGE {
                return None;
            }
            if let Some(end) = self.line.iter().position(|b| *b == b'\n') {
                // Nothing may follow it.
                return (end + 1 == self.line.len()).then_some(true);
            }
        }
    }
}

/// Answer [`Message::List`]. It may be more than the socket's buffer
/// holds, so this writes and waits, for no longer than [`TELLING`].
fn tell(mut hook: UnixStream, open: &[Question]) {
    let began = Instant::now();
    let bytes = serde_json::to_vec(open).unwrap_or_default();
    let mut rest = &bytes[..];
    while !rest.is_empty() && began.elapsed() < TELLING {
        match hook.write(rest) {
            Ok(n) => rest = &rest[n..],
            Err(e) if later(e.kind()) => std::thread::sleep(Duration::from_millis(1)),
            Err(_) => return,
        }
    }
}

/// Ask from a hook, and wait for the decision for at most `wait`. `None`, on
/// which the hook prints nothing, is every other end: no worker, a closed
/// connection, or any answer but the two.
pub fn ask(dir: &HostDir, ask: Ask, wait: Duration) -> Option<Decision> {
    let hook = send(dir, &Message::Ask(ask))?;
    hook.set_read_timeout(Some(wait)).ok()?;
    let mut said = Vec::new();
    hook.take(16).read_to_end(&mut said).ok()?;
    [Decision::Allow, Decision::Deny]
        .into_iter()
        .find(|d| d.line() == said)
}

/// The open questions of every pane, oldest first, as the worker holds them.
/// `None` when no worker answers.
pub fn list(dir: &HostDir) -> Option<Vec<Question>> {
    let mut hook = send(dir, &Message::List)?;
    hook.set_read_timeout(Some(SENDING)).ok()?;
    let mut said = Vec::new();
    hook.read_to_end(&mut said).ok()?;
    serde_json::from_slice(&said).ok()
}

/// Send a signal, and wait for nothing. A worker that is not there needs none.
pub fn signal(dir: &HostDir, message: &Message) {
    let _ = send(dir, message);
}

fn send(dir: &HostDir, message: &Message) -> Option<UnixStream> {
    let mut hook = UnixStream::connect(dir.file(SOCKET)).ok()?;
    hook.set_write_timeout(Some(SENDING)).ok()?;
    hook.write_all(&message.line()?).ok()?;
    Some(hook)
}
