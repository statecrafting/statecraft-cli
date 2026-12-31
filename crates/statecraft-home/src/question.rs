//! The admission gate's third answer: a held call, judged, asked and
//! answered (spec 080 sections 3.2 to 3.6).
//!
//! # Two halves of one gate
//!
//! The gate script of [`crate::launch`] runs inside the confinement and is a
//! POSIX shell program: it can hold a call, but it cannot read the call's
//! JSON faithfully, and a judgement made by pattern over unparsed JSON is one
//! an escape sequence walks around. So the script only **holds**: it
//! publishes the call's bytes under [`QUESTIONS`] in the attempt's exchange
//! directory, named by their digest, and waits. The supervisor, outside the
//! confinement, **judges** ([`judge`]): a call the work order covers is
//! answered `admit` at the next poll and recorded nowhere, a call it does not
//! cover is recorded as a question (spec 080 section 3.4) before anything
//! else is done with it, and a call that cannot be read or bound is recorded
//! as a defect and denied.
//!
//! # The answer file
//!
//! The supervisor writes one file per held call under [`ANSWERS`], where the
//! child reads and creates nothing, and only after the record the answer
//! rests on is durable (I-1). Its first line is `<word> <digest> <identity>`:
//! the word is `admit`, `allow` or `deny`, and the gate lets its call run
//! only when the digest is the one it computed over its own call and the
//! identity occurs in it, so an answer admits exactly the held call (R-3).
//! Every line after the first is the reason a denied session is shown.
//!
//! # What this module does not claim
//!
//! What a question file says is the child's testimony. That a question was
//! raised, and when, is the supervisor's own observation. The gate holds a
//! call the provider routes through it and cannot hold one it does not.

use crate::launch::{GATE_LOG_LIMIT, files, read_child_file, write_once};
use crate::question_policy::{
    AuthorityPaths, Decided, JudgeEnded, JudgeRequest, QuestionJudge, QuestionPolicy,
};
use statecraft_adapter::capabilities::{AdapterCapabilities, ToolClass, Undeclared};
use statecraft_environment::digest::digest_bytes;
use statecraft_run::question::{
    self as record, Answerer, BudgetClock, Decision, HeldCall, JudgeEnd, JudgeReading, Raise, State,
};
use statecraft_run::record::{Chain, RecordError};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The exchange directory's subdirectory the gate publishes held calls in:
/// the one directory of the exchange a child may create entries in.
pub const QUESTIONS: &str = "questions";

/// The exchange directory's subdirectory the supervisor writes answers in.
pub const ANSWERS: &str = "answers";

/// The suffix of a published held call.
pub const CALL_SUFFIX: &str = ".call";

/// The suffix of an answer file.
pub const ANSWER_SUFFIX: &str = ".answer";

/// The gate log line that says an answer reached the gate, before the call's
/// name and the answer's word.
pub const ANSWERED: &str = "answer ";

/// The longest held call the supervisor reads. A longer one cannot be judged
/// and is denied as a defect.
pub const CALL_LIMIT: u64 = 4 * 1024 * 1024;

/// How much longer than the question expiry the gate waits for an answer, in
/// seconds, so that the supervisor's expiry, and not the gate's own wait, is
/// what ends an unanswered question (section 3.6).
pub const HOLD_MARGIN_SECONDS: u64 = 30;

/// The answer word for a call the work order covers: not a question.
pub const ADMIT: &str = "admit";

// ---------------------------------------------------------------------------
// Ask paths (section 3.3).
// ---------------------------------------------------------------------------

/// The ask paths a project declares, validated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskPaths {
    globs: Vec<Vec<String>>,
    entries: Vec<String>,
}

impl AskPaths {
    /// Validate a declaration. Each entry is a workspace-relative glob of
    /// `/`-separated segments, where `*` and `?` match within a segment and a
    /// segment that is exactly `**` matches any number of segments.
    ///
    /// # Errors
    ///
    /// The malformed entry, named, and why: the run is refused (section 3.3).
    pub fn parse(entries: &[String]) -> Result<Self, String> {
        let mut globs = Vec::new();
        for entry in entries {
            let malformed = |why: &str| format!("the ask path {entry:?} is malformed: {why}");
            if entry.is_empty() {
                return Err(malformed("it is empty"));
            }
            if entry.starts_with('/') {
                return Err(malformed("it is not workspace-relative"));
            }
            if entry.contains('\\') || entry.contains('\0') {
                return Err(malformed("it holds a backslash or a NUL"));
            }
            let segments: Vec<String> = entry.split('/').map(str::to_string).collect();
            for segment in &segments {
                if segment.is_empty() {
                    return Err(malformed("it holds an empty segment"));
                }
                if segment == "." || segment == ".." {
                    return Err(malformed("it holds a `.` or `..` segment"));
                }
                if segment.contains("**") && segment != "**" {
                    return Err(malformed("`**` must be a whole segment"));
                }
            }
            globs.push(segments);
        }
        Ok(Self {
            globs,
            entries: entries.to_vec(),
        })
    }

    /// Whether nothing is declared: a `worktree` run then asks nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.globs.is_empty()
    }

    /// The entries as declared.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Whether a workspace-relative path matches an entry. Letters compare
    /// without regard to ASCII case, so a path a case-insensitive filesystem
    /// would resolve to an ask path is asked about on every filesystem.
    #[must_use]
    pub fn matches_relative(&self, relative: &[String]) -> bool {
        self.globs.iter().any(|glob| segments_match(glob, relative))
    }

    /// Whether a file tool's target, resolved against the workspace, matches
    /// an entry. The target is read as written and as its real location, so
    /// a link inside the workspace does not hide an ask path.
    #[must_use]
    pub fn matches(&self, workspace: &Path, target: &str) -> bool {
        workspace_relative(workspace, target)
            .iter()
            .any(|relative| self.matches_relative(relative))
    }
}

/// A file tool's target as workspace-relative segments, read as written and
/// as its real location: one entry for each reading that lies inside the
/// workspace, and none when neither does.
#[must_use]
pub fn workspace_relative(workspace: &Path, target: &str) -> Vec<Vec<String>> {
    let target = Path::new(target);
    let joined = if target.is_absolute() {
        target.to_path_buf()
    } else {
        workspace.join(target)
    };
    let lexical = normalize(&joined);
    let real = real_location(&lexical);
    let roots = [
        normalize(workspace),
        std::fs::canonicalize(workspace).unwrap_or_else(|_| normalize(workspace)),
    ];
    let mut out: Vec<Vec<String>> = Vec::new();
    for candidate in [lexical, real] {
        for root in &roots {
            if let Ok(relative) = candidate.strip_prefix(root) {
                let segments: Vec<String> = relative
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                if !out.contains(&segments) {
                    out.push(segments);
                }
            }
        }
    }
    out
}

fn segments_match(glob: &[String], path: &[String]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first == "**" => {
            (0..=path.len()).any(|skip| segments_match(rest, &path[skip..]))
        }
        Some((first, rest)) => path.split_first().is_some_and(|(segment, remaining)| {
            segment_matches(first.as_bytes(), segment.as_bytes()) && segments_match(rest, remaining)
        }),
    }
}

fn segment_matches(glob: &[u8], text: &[u8]) -> bool {
    match glob.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| segment_matches(rest, &text[skip..])),
        Some((b'?', rest)) => text
            .split_first()
            .is_some_and(|(_, remaining)| segment_matches(rest, remaining)),
        Some((c, rest)) => text.split_first().is_some_and(|(t, remaining)| {
            c.eq_ignore_ascii_case(t) && segment_matches(rest, remaining)
        }),
    }
}

/// Resolve `.` and `..` without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Where a path really is: its longest existing ancestor resolved through
/// every link, with what does not exist yet appended as written.
fn real_location(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path.to_path_buf();
    loop {
        if let Ok(real) = std::fs::canonicalize(&existing) {
            let mut out = real;
            for name in missing.iter().rev() {
                out.push(name);
            }
            return out;
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

// ---------------------------------------------------------------------------
// The judgement (sections 3.2 and 3.3).
// ---------------------------------------------------------------------------

/// The tools an adapter declares, by what a call of each can do (section
/// 3.2): the declaration's own field, spec 089's `tool_classes`, so the
/// gate's classes are the adapter's and a tool it names in no class is
/// executing.
pub use statecraft_adapter::capabilities::ToolClasses;

/// What an attempt's gate asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asks {
    /// Nothing: `worktree` mode in a project that declares no ask path. The
    /// gate holds no call and the supervisor reads none.
    Nothing,
    /// `ask` mode: every call that can change something. A call of a tool
    /// the classes name as reading is admitted; any other call is a
    /// question, a tool the classes do not name included.
    Changing(ToolClasses),
    /// `worktree` mode with declared ask paths: a call of a file-writing
    /// tool whose target matches one.
    Paths {
        /// The adapter's file-writing tools.
        writing: Vec<String>,
        /// The declared paths.
        paths: AskPaths,
    },
}

impl Asks {
    /// `ask` mode's gate, with the classes the adapter declares (spec 089
    /// section 3.2).
    ///
    /// # Errors
    ///
    /// The `capability-undeclared` refusal naming `tool_classes`, before
    /// spawn, when the adapter declares none.
    pub fn changing(declared: &AdapterCapabilities, adapter: &str) -> Result<Self, Undeclared> {
        Ok(Asks::Changing(
            declared.require_tool_classes(adapter)?.clone(),
        ))
    }

    /// `worktree` mode's gate over declared ask paths, with the adapter's
    /// `writing` class as its file-writing tools (spec 089 section 3.2).
    ///
    /// # Errors
    ///
    /// As [`Asks::changing`].
    pub fn paths(
        declared: &AdapterCapabilities,
        adapter: &str,
        paths: AskPaths,
    ) -> Result<Self, Undeclared> {
        Ok(Asks::Paths {
            writing: declared.require_tool_classes(adapter)?.writing.clone(),
            paths,
        })
    }

    /// Whether the gate can hold anything under this.
    #[must_use]
    pub fn can_ask(&self) -> bool {
        !matches!(self, Asks::Nothing)
    }
}

/// What the supervisor made of one held call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    /// The work order covers it: admitted, and not a question.
    Covered,
    /// It is a question.
    Question(HeldCall),
    /// It cannot be read or bound to an answer: denied, and recorded as a
    /// defect.
    Defect(String),
}

/// The members of a tool's input that name the file it writes.
pub const TARGET_MEMBERS: [&str; 3] = ["file_path", "notebook_path", "path"];

fn identity_is_bindable(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Judge one held call: `name` and `digest` are the exchange's, `payload` the
/// bytes the gate received on its standard input.
#[must_use]
pub fn judge(asks: &Asks, workspace: &Path, name: &str, digest: &str, payload: &[u8]) -> Judged {
    let value: serde_json::Value = match serde_json::from_slice(payload) {
        Ok(value) => value,
        Err(e) => return Judged::Defect(format!("held call {name} is not JSON: {e}")),
    };
    let Some(tool_name) = value
        .get("tool_name")
        .and_then(|v| v.as_str())
        .filter(|t| !t.is_empty())
    else {
        return Judged::Defect(format!("held call {name} names no tool"));
    };
    let input = value
        .get("tool_input")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let question = match asks {
        Asks::Nothing => false,
        Asks::Changing(classes) => classes.class_of(tool_name) != ToolClass::Reading,
        Asks::Paths { writing, paths } => {
            writing.iter().any(|t| t == tool_name) && {
                let target = TARGET_MEMBERS
                    .iter()
                    .find_map(|member| input.get(member).and_then(|v| v.as_str()));
                // A file-writing call that names no target cannot be shown to
                // miss every ask path, so it is asked about.
                target.is_none_or(|target| paths.matches(workspace, target))
            }
        }
    };
    if !question {
        return Judged::Covered;
    }
    let tool_use_id = value
        .get("tool_use_id")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if !identity_is_bindable(tool_use_id) {
        return Judged::Defect(format!(
            "held call {name} of tool {tool_name} carries no tool call identity an answer can \
             be bound to"
        ));
    }
    let serialized = serde_json::to_string(&input).unwrap_or_default();
    let mut end = serialized.len().min(record::INPUT_LIMIT);
    while !serialized.is_char_boundary(end) {
        end -= 1;
    }
    Judged::Question(HeldCall {
        call: name.to_string(),
        call_digest: digest.to_string(),
        tool_name: tool_name.to_string(),
        tool_use_id: tool_use_id.to_string(),
        input_digest: digest_bytes(serialized.as_bytes()),
        input: serialized[..end].to_string(),
        input_truncated: end < serialized.len(),
    })
}

// ---------------------------------------------------------------------------
// The exchange (section 3.4).
// ---------------------------------------------------------------------------

/// One held call as the exchange directory holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The name the gate published it under, without [`CALL_SUFFIX`].
    pub name: String,
    /// The digest the name claims, verified against the bytes.
    pub digest: String,
    /// The call's bytes, or why they could not be read as that name's.
    pub payload: Result<Vec<u8>, String>,
}

/// The digest a call name claims: `<64 hex>.<pid>.<n>`.
fn digest_of_name(name: &str) -> Option<&str> {
    let mut parts = name.split('.');
    let digest = parts.next()?;
    let numeric = |part: Option<&str>| {
        part.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let ok = digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && numeric(parts.next())
        && numeric(parts.next())
        && parts.next().is_none();
    ok.then_some(digest)
}

/// The held calls and answers of one attempt's exchange directory.
#[derive(Debug)]
pub struct Exchange {
    dir: PathBuf,
    seen: BTreeSet<String>,
}

impl Exchange {
    /// The exchange for the attempt whose exchange directory this is.
    #[must_use]
    pub fn new(exchange: &Path) -> Self {
        Self {
            dir: exchange.to_path_buf(),
            seen: BTreeSet::new(),
        }
    }

    /// Create the two directories, before the attempt's confinement is
    /// admitted: the child is granted [`QUESTIONS`] and nothing else here.
    ///
    /// # Errors
    ///
    /// The directory that could not be made.
    pub fn create(exchange: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        for name in [QUESTIONS, ANSWERS] {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(exchange.join(name))?;
        }
        Ok(())
    }

    /// Whether a held call waits that [`Exchange::take`] has not returned.
    #[must_use]
    pub fn waiting(&self) -> bool {
        self.listed().iter().any(|name| !self.seen.contains(name))
    }

    fn listed(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.dir.join(QUESTIONS)) else {
            return Vec::new();
        };
        let mut names: Vec<(std::time::SystemTime, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let name = name.strip_suffix(CALL_SUFFIX)?.to_string();
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                Some((modified, name))
            })
            .collect();
        names.sort();
        names.into_iter().map(|(_, name)| name).collect()
    }

    /// Every held call not yet taken, oldest first; each is returned once.
    /// The bytes are the child's: read as data, through a held directory and
    /// never through a link, and no further than [`CALL_LIMIT`].
    pub fn take(&mut self) -> Vec<Held> {
        let mut out = Vec::new();
        for name in self.listed() {
            if !self.seen.insert(name.clone()) {
                continue;
            }
            let Some(digest) = digest_of_name(&name).map(str::to_string) else {
                out.push(Held {
                    digest: String::new(),
                    payload: Err(format!("held call {name:?} is not named by a digest")),
                    name,
                });
                continue;
            };
            let path = self
                .dir
                .join(QUESTIONS)
                .join(format!("{name}{CALL_SUFFIX}"));
            let payload = match read_child_file(&path, CALL_LIMIT) {
                Ok(Some((_, true))) => Err(format!(
                    "held call {name} is longer than {CALL_LIMIT} bytes and cannot be judged"
                )),
                Ok(Some((bytes, false))) if digest_bytes(&bytes) == digest => Ok(bytes),
                Ok(Some(_)) => Err(format!(
                    "held call {name} does not digest to the name it was published under"
                )),
                Ok(None) => Err(format!("held call {name} is gone")),
                Err(e) => Err(format!("held call {name} could not be read: {e}")),
            };
            out.push(Held {
                name,
                digest,
                payload,
            });
        }
        out
    }

    /// Write the answer the gate holding `name` waits for. The caller has
    /// made the record it rests on durable first (I-1). Published by a
    /// no-replace rename: the gate never reads half an answer, and a second
    /// answer to one call is refused, not merged.
    ///
    /// # Errors
    ///
    /// Why it could not be written; the gate keeps waiting.
    pub fn answer(
        &mut self,
        name: &str,
        word: &str,
        digest: &str,
        tool_use_id: &str,
        shown: &str,
    ) -> Result<(), String> {
        let identity = if identity_is_bindable(tool_use_id) {
            tool_use_id
        } else {
            "-"
        };
        // A name that is not a digest's cannot be a path component the gate
        // wrote; it is answered under nothing, and its gate times out.
        if digest_of_name(name).is_none() {
            return Err(format!("held call {name:?} has no name to answer under"));
        }
        let path = self
            .dir
            .join(ANSWERS)
            .join(format!("{name}{ANSWER_SUFFIX}"));
        let mut contents = format!("{word} {digest} {identity}\n");
        if !shown.is_empty() {
            contents.push_str(shown);
            contents.push('\n');
        }
        write_once(&path, contents).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The call names the gate log says an answer reached, with the answer's
    /// word, in the order it names them. Child-attested.
    #[must_use]
    pub fn delivered(&self) -> Vec<(String, String)> {
        statecraft_adapter::boundary::DataRoot::open(&self.dir)
            .and_then(|root| root.read_prefix(Path::new(files::GATE_LOG), GATE_LOG_LIMIT as usize))
            .map(|(bytes, _)| delivered_in(&bytes))
            .unwrap_or_default()
    }
}

/// The deliveries a gate log names.
#[must_use]
pub fn delivered_in(log: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(log)
        .lines()
        .filter_map(|line| line.strip_prefix(ANSWERED))
        .filter_map(|rest| {
            let (name, word) = rest.split_once(' ')?;
            Some((name.to_string(), word.to_string()))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The supervisor's desk (sections 3.4 to 3.7).
// ---------------------------------------------------------------------------

/// What one pass of the desk did.
#[derive(Debug, Default)]
pub struct Tick {
    /// How many records it appended.
    pub recorded: usize,
    /// The question that expired unanswered, and the sentence to stop the
    /// process group with: the attempt is `interrupted` under
    /// [`record::EXPIRED_GUARD`] (section 3.6).
    pub expired: Option<(String, String)>,
    /// Every queued answer taken, and what it came to.
    pub answers: Vec<record::Applied>,
    /// An answer request that does not read, an answer file that could not
    /// be written, and a held call recorded as a defect.
    pub failures: Vec<String>,
}

/// The supervisor's desk for one live attempt's questions.
pub struct Desk {
    run_id: String,
    attempt: u32,
    asks: Asks,
    workspace: PathBuf,
    expiry_seconds: u64,
    exchange: Exchange,
    clock: BudgetClock,
    placed: BTreeSet<String>,
    policy: Option<Policy>,
    judging: Option<Judging>,
}

impl std::fmt::Debug for Desk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Desk")
            .field("run_id", &self.run_id)
            .field("attempt", &self.attempt)
            .field("asks", &self.asks)
            .field("policy", &self.policy.as_ref().map(|p| &p.policy))
            .field(
                "judging",
                &self.judging.as_ref().map(|j| &j.request.question_id),
            )
            .finish_non_exhaustive()
    }
}

/// The question policy a desk consults (spec 100), what it reads as the
/// authority set, and what runs its judge.
struct Policy {
    policy: QuestionPolicy,
    authority: AuthorityPaths,
    judge: Option<Arc<dyn QuestionJudge>>,
}

/// A question judge session in progress, on a thread of its own.
struct Judging {
    request: JudgeRequest,
    rule_index: usize,
    cancel: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<JudgeEnded>,
}

fn denial_shown(question: &record::Question) -> String {
    let Some(answer) = question.answer.as_ref() else {
        return format!("statecraft: an operator denied this call ({})", question.id);
    };
    match &answer.answerer {
        Some(Answerer::Rule { rule_index, .. }) => format!(
            "statecraft: rule {rule_index} of the project's question policy denied this call \
             ({})",
            question.id
        ),
        Some(Answerer::Judge { reason, .. }) => format!(
            "statecraft: the project's question judge denied this call ({}): {reason}",
            question.id
        ),
        None => match answer.note.as_deref().filter(|n| !n.trim().is_empty()) {
            Some(note) => format!(
                "statecraft: an operator denied this call ({}): {note}",
                question.id
            ),
            None => format!("statecraft: an operator denied this call ({})", question.id),
        },
    }
}

impl Desk {
    /// A desk for one attempt: what its gate asks about, the workspace a file
    /// tool's target is resolved against, its exchange directory, and how
    /// long a question waits.
    #[must_use]
    pub fn new(
        run_id: &str,
        attempt: u32,
        asks: Asks,
        workspace: &Path,
        exchange: &Path,
        expiry_seconds: u64,
    ) -> Self {
        Self {
            run_id: run_id.to_string(),
            attempt,
            asks,
            workspace: workspace.to_path_buf(),
            expiry_seconds,
            exchange: Exchange::new(exchange),
            clock: BudgetClock::new(),
            placed: BTreeSet::new(),
            policy: None,
            judging: None,
        }
    }

    /// Consult a committed question policy before a question is left to an
    /// operator (spec 100 section 3.2): `authority` is the authority set as
    /// the desk reads it, and `judge` runs the policy's judge, where one is
    /// named. With no runner, a question a rule sends to the judge stays an
    /// operator's.
    #[must_use]
    pub fn with_policy(
        mut self,
        policy: QuestionPolicy,
        authority: AuthorityPaths,
        judge: Option<Arc<dyn QuestionJudge>>,
    ) -> Self {
        self.policy = Some(Policy {
            policy,
            authority,
            judge,
        });
        self
    }

    /// Whether a pass has anything to do: a held call waiting, an answer
    /// queued, or a question open. A question answered and not yet seen
    /// delivered is not work on its own: its answer file is written, and its
    /// delivery is recorded at the next pass that has other work, or at
    /// [`Desk::close`] (spec 080 section 3.5 sets no time; spec 109 section
    /// 3.6). Reads two directory listings and no record, so a poll may ask
    /// it on every turn it takes.
    #[must_use]
    pub fn has_work(&self, home: &Path, target: &Path) -> bool {
        self.asks.can_ask()
            && (self.clock.is_open()
                || self.judging.is_some()
                || self.exchange.waiting()
                || record::pending(home, target)
                    .is_ok_and(|p| !p.requests.is_empty() || !p.unreadable.is_empty()))
    }

    /// The time this attempt has spent with a question open, as of `now`:
    /// what its budget does not count (section 3.7).
    #[must_use]
    pub fn waiting(&self, now: Instant) -> Duration {
        self.clock.waiting(now)
    }

    /// One pass while the attempt is live, in this order: queued answers are
    /// recorded; each answered question's answer file is written, after its
    /// record; each delivery the gate log names is recorded; a question past
    /// its expiry is recorded `expired` and reported so the caller stops the
    /// process group; each newly held call is judged, and admitted, raised
    /// as a question or denied as a defect.
    ///
    /// # Errors
    ///
    /// [`RecordError`] when an append fails. What was appended stands; the
    /// caller stops the attempt, since a question it cannot record is one it
    /// may not ask.
    pub fn tick(
        &mut self,
        chain: &mut Chain,
        home: &Path,
        target: &Path,
        now: i64,
        instant: Instant,
        timestamp: &str,
    ) -> Result<Tick, RecordError> {
        let mut tick = Tick::default();
        match record::apply_pending(chain, home, target, now, timestamp) {
            Ok(drained) => {
                tick.recorded += drained.applied.iter().filter(|a| a.taken.recorded).count();
                tick.answers = drained.applied;
                tick.failures.extend(drained.unreadable);
            }
            Err(record::QueueError::Record(e)) => return Err(e),
            // A file left behind once taken: taking it again appends nothing.
            Err(e) => tick.failures.push(e.to_string()),
        }
        self.collect_judge(chain, timestamp, false, &mut tick)?;
        // Spec 100 section 3.3: the judge stops when its question stops
        // waiting, an operator's answer included, not only at its expiry.
        if let Some(judging) = &self.judging
            && record::fold(chain)
                .get(&judging.request.question_id)
                .is_none_or(|q| q.state != State::Open)
        {
            judging.cancel.store(true, Ordering::SeqCst);
        }
        self.place(chain, instant, &mut tick);
        self.deliveries(chain, timestamp, &mut tick)?;
        let folded = record::fold(chain);
        if let Some(open) = folded.open_for(&self.run_id, self.attempt)
            && now >= open.expires_at
        {
            if record::expire(chain, &open.id, record::EXPIRY_PASSED, timestamp)? {
                tick.recorded += 1;
            }
            // Spec 100 section 3.3: the judge is part of the wait it was
            // asked to shorten, and stops with it.
            if let Some(judging) = &self.judging {
                judging.cancel.store(true, Ordering::SeqCst);
            }
            self.clock.close(instant);
            tick.expired = Some((
                open.id.clone(),
                format!(
                    "{}: {} of tool {} went unanswered for {} seconds; the attempt is interrupted",
                    record::EXPIRED_GUARD,
                    open.id,
                    open.call.tool_name,
                    self.expiry_seconds
                ),
            ));
            return Ok(tick);
        }
        for held in self.exchange.take() {
            let judged = match &held.payload {
                Ok(payload) => judge(
                    &self.asks,
                    &self.workspace,
                    &held.name,
                    &held.digest,
                    payload,
                ),
                Err(why) => Judged::Defect(why.clone()),
            };
            match judged {
                Judged::Covered => self.answer(&held.name, ADMIT, &held.digest, "", "", &mut tick),
                Judged::Defect(why) => {
                    record::record_defect(
                        chain,
                        &self.run_id,
                        self.attempt,
                        &held.name,
                        &why,
                        timestamp,
                    )?;
                    tick.recorded += 1;
                    self.deny_defect(&held, "", &why, &mut tick);
                }
                Judged::Question(call) => {
                    match record::raise(
                        chain,
                        &self.run_id,
                        self.attempt,
                        &call,
                        now,
                        self.expiry_seconds,
                        timestamp,
                    )? {
                        Raise::Question(id) => {
                            self.clock.open(instant);
                            tick.recorded += 1;
                            self.consult(chain, &id, &call, timestamp, &mut tick)?;
                            self.place(chain, instant, &mut tick);
                        }
                        Raise::Defect(why) => {
                            tick.recorded += 1;
                            self.deny_defect(&held, &call.tool_use_id, &why, &mut tick);
                        }
                    }
                }
            }
        }
        Ok(tick)
    }

    /// The question policy's turn at a question just recorded (spec 100
    /// section 3.2), before it is reported open to anyone: a rule's allow or
    /// deny is recorded, a judge is started, and anything else leaves it to
    /// an operator. Nothing here answers without a durable record (R-4).
    fn consult(
        &mut self,
        chain: &mut Chain,
        id: &str,
        call: &HeldCall,
        timestamp: &str,
        tick: &mut Tick,
    ) -> Result<(), RecordError> {
        // A judge still running for an earlier question is stopped and
        // waited for before anything else: its question was answered, so it
        // answers nothing, and no judge is left running unwatched.
        if self.judging.is_some() {
            self.collect_judge(chain, timestamp, true, tick)?;
        }
        let Some(policy) = &self.policy else {
            return Ok(());
        };
        let class = match &self.asks {
            Asks::Changing(classes) => classes.class_of(&call.tool_name),
            Asks::Paths { .. } => ToolClass::Writing,
            Asks::Nothing => return Ok(()),
        };
        let decided = policy
            .policy
            .evaluate(call, class, &self.workspace, &policy.authority);
        let (decision, index) = match decided {
            Decided::Operator(_) => return Ok(()),
            Decided::Allow(index) => (Decision::Allow, index),
            Decided::Deny(index) => (Decision::Deny, index),
            Decided::Judge(index) => {
                let (Some(spec), Some(judge)) = (&policy.policy.judge, &policy.judge) else {
                    return Ok(());
                };
                let request = JudgeRequest {
                    question_id: id.to_string(),
                    call: call.clone(),
                    adapter: spec.adapter.clone(),
                    budget_seconds: spec.budget_seconds,
                };
                let cancel = Arc::new(AtomicBool::new(false));
                let (runner, asked, stop) =
                    (Arc::clone(judge), request.clone(), Arc::clone(&cancel));
                let spawned = std::thread::Builder::new()
                    .name("question-judge".to_string())
                    .spawn(move || runner.judge(&asked, &stop));
                match spawned {
                    Ok(handle) => {
                        self.judging = Some(Judging {
                            request,
                            rule_index: index,
                            cancel,
                            handle,
                        });
                    }
                    Err(e) => {
                        let ended = JudgeEnded {
                            failure: Some(format!("the judge's thread could not start: {e}")),
                            ..JudgeEnded::default()
                        };
                        self.judged(chain, &request, index, &ended, timestamp, false, tick)?;
                    }
                }
                return Ok(());
            }
        };
        let answer = record::Answer {
            run_id: self.run_id.clone(),
            question_id: id.to_string(),
            decision,
            operator: String::new(),
            reason: format!(
                "rule {index} of the project's question policy answers {}",
                decision.word()
            ),
            note: None,
            origin: None,
            at: timestamp.to_string(),
            answerer: Some(Answerer::Rule {
                policy_digest: policy.policy.digest.clone(),
                rule_index: index,
            }),
        };
        self.record_policy(chain, &answer, timestamp, tick)
    }

    fn record_policy(
        &self,
        chain: &mut Chain,
        answer: &record::Answer,
        timestamp: &str,
        tick: &mut Tick,
    ) -> Result<(), RecordError> {
        match record::record_policy_answer(chain, answer, timestamp) {
            Ok(()) => {
                tick.recorded += 1;
                Ok(())
            }
            Err(record::AnswerError::Record(e)) => Err(e),
            // The question is no longer open: an operator answered first, or
            // it expired. Nothing is answered.
            Err(record::AnswerError::NotOpen { .. } | record::AnswerError::AttemptEnded { .. }) => {
                Ok(())
            }
            Err(e) => {
                tick.failures.push(format!(
                    "the question policy's answer to {} was not recorded: {e}",
                    answer.question_id
                ));
                Ok(())
            }
        }
    }

    /// Take a judge session that has ended, or, when `wait`, stop it and
    /// wait for it: its reading is recorded, and, unless `wait`, an allow or
    /// deny it gave is recorded as the question's answer while the question
    /// is still open (spec 100 sections 3.3 to 3.5).
    fn collect_judge(
        &mut self,
        chain: &mut Chain,
        timestamp: &str,
        wait: bool,
        tick: &mut Tick,
    ) -> Result<(), RecordError> {
        let finished = self
            .judging
            .as_ref()
            .is_some_and(|j| j.handle.is_finished());
        if !(finished || wait && self.judging.is_some()) {
            return Ok(());
        }
        let Some(judging) = self.judging.take() else {
            return Ok(());
        };
        judging.cancel.store(true, Ordering::SeqCst);
        let ended = judging.handle.join().unwrap_or_else(|_| JudgeEnded {
            failure: Some("the judge's thread panicked".to_string()),
            ..JudgeEnded::default()
        });
        self.judged(
            chain,
            &judging.request,
            judging.rule_index,
            &ended,
            timestamp,
            !wait,
            tick,
        )
    }

    /// Record what a judge came to, and its answer where `answer` and it gave
    /// one. A failure, a malformed block and `no-answer` answer nothing
    /// (I-1): the question stays open for an operator.
    #[allow(clippy::too_many_arguments)]
    fn judged(
        &self,
        chain: &mut Chain,
        request: &JudgeRequest,
        rule_index: usize,
        ended: &JudgeEnded,
        timestamp: &str,
        answer: bool,
        tick: &mut Tick,
    ) -> Result<(), RecordError> {
        let (word, why, said) = if ended.failure.is_some() && !ended.timed_out {
            (
                record::JudgeWord::NoAnswer,
                Some(if ended.refused {
                    record::NoAnswer::JudgeRefused
                } else {
                    record::NoAnswer::SessionFailed
                }),
                None,
            )
        } else {
            record::read_judge(&JudgeEnd {
                refused: ended.refused,
                timed_out: ended.timed_out,
                completed: ended.completed,
                final_message: ended.final_message.as_deref(),
            })
        };
        let reading = JudgeReading {
            id: request.question_id.clone(),
            answer: word,
            why,
            said: said.clone(),
            session: ended.session.clone(),
            adapter: request.adapter.clone(),
            model: ended.model.clone(),
            failure: ended.failure.clone(),
        };
        if record::record_judge(chain, &reading, timestamp)? {
            tick.recorded += 1;
        }
        let (Some(decision), true, Some(reason), Some(policy)) =
            (word.decision(), answer, said, &self.policy)
        else {
            return Ok(());
        };
        let answer = record::Answer {
            run_id: self.run_id.clone(),
            question_id: request.question_id.clone(),
            decision,
            operator: String::new(),
            reason: reason.clone(),
            note: None,
            origin: None,
            at: timestamp.to_string(),
            answerer: Some(Answerer::Judge {
                policy_digest: policy.policy.digest.clone(),
                rule_index,
                session: ended.session.clone(),
                adapter: request.adapter.clone(),
                model: ended.model.clone(),
                reason,
            }),
        };
        self.record_policy(chain, &answer, timestamp, tick)
    }

    /// The last pass, once the attempt's process has ended: what the gate log
    /// says was delivered is recorded, and a question still open is recorded
    /// `expired` because its attempt ended. Nothing is answered.
    ///
    /// # Errors
    ///
    /// [`RecordError`] when an append fails.
    pub fn close(
        &mut self,
        chain: &mut Chain,
        instant: Instant,
        timestamp: &str,
    ) -> Result<Tick, RecordError> {
        let mut tick = Tick::default();
        // Spec 100 section 3.3: a judge cannot outlive its attempt. It is
        // stopped and waited for, and what it came to is recorded; it
        // answers nothing, since the attempt has ended.
        self.collect_judge(chain, timestamp, true, &mut tick)?;
        self.deliveries(chain, timestamp, &mut tick)?;
        let open: Vec<String> = record::fold(chain)
            .for_attempt(&self.run_id, self.attempt)
            .filter(|q| q.state == State::Open)
            .map(|q| q.id.clone())
            .collect();
        for id in open {
            if record::expire(chain, &id, record::ATTEMPT_ENDED, timestamp)? {
                tick.recorded += 1;
            }
        }
        self.clock.close(instant);
        Ok(tick)
    }

    fn answer(
        &mut self,
        name: &str,
        word: &str,
        digest: &str,
        tool_use_id: &str,
        shown: &str,
        tick: &mut Tick,
    ) {
        if let Err(why) = self.exchange.answer(name, word, digest, tool_use_id, shown) {
            tick.failures.push(format!(
                "the answer to held call {name} was not written: {why}"
            ));
        }
    }

    fn deny_defect(&mut self, held: &Held, tool_use_id: &str, why: &str, tick: &mut Tick) {
        tick.failures.push(why.to_string());
        let shown = format!("statecraft: this call could not be asked about and is denied: {why}");
        self.answer(
            &held.name,
            Decision::Deny.word(),
            &held.digest,
            tool_use_id,
            &shown,
            tick,
        );
    }

    /// Write the answer file of each answered question whose file this desk
    /// has not written. The answer is read back from the record, so nothing
    /// reaches the gate that is not durable there (I-1).
    fn place(&mut self, chain: &Chain, instant: Instant, tick: &mut Tick) {
        let answered: Vec<record::Question> = record::fold(chain)
            .for_attempt(&self.run_id, self.attempt)
            .filter(|q| matches!(q.state, State::Allowed | State::Denied))
            .filter(|q| !self.placed.contains(&q.id))
            .cloned()
            .collect();
        for question in answered {
            let Some(decision) = question.answer.as_ref().map(|a| a.decision) else {
                continue;
            };
            let shown = match decision {
                Decision::Allow => String::new(),
                Decision::Deny => denial_shown(&question),
            };
            self.answer(
                &question.call.call,
                decision.word(),
                &question.call.call_digest,
                &question.call.tool_use_id,
                &shown,
                tick,
            );
            // Written or refused, it is not tried again: a second answer to
            // one call is never written, and a failure is reported once.
            self.placed.insert(question.id.clone());
            self.clock.close(instant);
        }
    }

    fn deliveries(
        &mut self,
        chain: &mut Chain,
        timestamp: &str,
        tick: &mut Tick,
    ) -> Result<(), RecordError> {
        let waiting: Vec<(String, String, &'static str)> = record::fold(chain)
            .for_attempt(&self.run_id, self.attempt)
            .filter(|q| q.answer_delivered_at.is_none())
            .filter_map(|q| {
                let word = q.answer.as_ref()?.decision.word();
                Some((q.id.clone(), q.call.call.clone(), word))
            })
            .collect();
        if waiting.is_empty() {
            return Ok(());
        }
        let delivered = self.exchange.delivered();
        for (id, call, word) in waiting {
            if delivered
                .iter()
                .any(|(name, said)| *name == call && said == word)
                && record::delivered(chain, &id, timestamp)?
            {
                tick.recorded += 1;
            }
        }
        Ok(())
    }
}

impl Drop for Desk {
    /// A desk dropped without [`Desk::close`] still stops its judge and
    /// waits for it, so no judge session outlives the attempt.
    fn drop(&mut self) {
        if let Some(judging) = self.judging.take() {
            judging.cancel.store(true, Ordering::SeqCst);
            let _ = judging.handle.join();
        }
    }
}

// ---------------------------------------------------------------------------
// What the provider holds, and what the boundary cannot (sections 3.3, 3.6).
// ---------------------------------------------------------------------------

/// How long a provider version has been measured holding a `PreToolUse` hook,
/// in seconds, by the version its `--version` line leads with. Each entry is
/// a capture taken under spec 052's rules and committed with the change that
/// adds it. A version with no entry has been measured holding nothing.
pub const MEASURED_HOOK_HOLDS: &[(&str, u64)] = &[
    ("2.1.337", 1830),
    ("2.1.339", 1830),
    ("2.1.340", 1830),
    ("2.1.341", 1830),
    ("2.1.345", 1830),
    ("2.1.358", 1830),
];

/// The measured hold for a provider version, as its version line or its init
/// event reports it: the first word is compared.
#[must_use]
pub fn measured_hold(provider_version: &str) -> Option<u64> {
    measured_hold_in(MEASURED_HOOK_HOLDS, provider_version)
}

/// [`measured_hold`] over a given table.
#[must_use]
pub fn measured_hold_in(table: &[(&str, u64)], provider_version: &str) -> Option<u64> {
    let version = provider_version.split_whitespace().next()?;
    table
        .iter()
        .find(|(measured, _)| *measured == version)
        .map(|(_, seconds)| *seconds)
}

/// Why a run that can ask is refused at dispatch for its question expiry, if
/// it is (section 3.6): the expiry exceeds what the provider version was
/// measured holding. The sentence names both numbers.
#[must_use]
pub fn refuses_expiry(expiry_seconds: u64, provider_version: Option<&str>) -> Option<String> {
    refuses_expiry_in(MEASURED_HOOK_HOLDS, expiry_seconds, provider_version)
}

/// [`refuses_expiry`] over a given table.
#[must_use]
pub fn refuses_expiry_in(
    table: &[(&str, u64)],
    expiry_seconds: u64,
    provider_version: Option<&str>,
) -> Option<String> {
    let version = provider_version.unwrap_or("unknown");
    let held = provider_version.and_then(|v| measured_hold_in(table, v));
    match held {
        Some(held) if expiry_seconds <= held => None,
        Some(held) => Some(format!(
            "the question expiry is {expiry_seconds} seconds and provider version {version} was \
             measured holding a PreToolUse hook for {held} seconds"
        )),
        None => Some(format!(
            "the question expiry is {expiry_seconds} seconds and provider version {version} was \
             measured holding a PreToolUse hook for 0 seconds: no measurement of it is recorded"
        )),
    }
}

/// The expiry rule at dispatch, before the provider version is known
/// (section 3.6, section 5 of 2026-12-05): refused unless some measured
/// provider version holds a hook for the expiry, since whichever version the
/// launch then probes, the rule could only refuse it. The sentence names the
/// expiry and the longest hold measured, 0 seconds when none is.
#[must_use]
pub fn refuses_every_version(expiry_seconds: u64) -> Option<String> {
    refuses_every_version_in(MEASURED_HOOK_HOLDS, expiry_seconds)
}

/// [`refuses_every_version`] over a given table.
#[must_use]
pub fn refuses_every_version_in(table: &[(&str, u64)], expiry_seconds: u64) -> Option<String> {
    let longest = table.iter().map(|(_, held)| *held).max().unwrap_or(0);
    (expiry_seconds > longest).then(|| {
        format!(
            "the question expiry is {expiry_seconds} seconds and no provider version has been \
             measured holding a PreToolUse hook that long; the longest measurement recorded is a \
             hold for {longest} seconds"
        )
    })
}

/// What the expiry rule compared for one attempt once the launch probed the
/// provider version it is about to start (section 3.6, section 5 of
/// 2026-12-05). The launch records it: in the refusal when the rule refuses,
/// and in the attempt's outcome when it does not.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldComparison {
    /// The version the launch's confined `--version` probe reported, or
    /// `None` when it reported none.
    pub provider_version: Option<String>,
    /// What that version was measured holding a hook for, or `None` when no
    /// measurement of it is recorded.
    pub measured_hold_seconds: Option<u64>,
    /// The work order's question expiry.
    pub question_expiry_seconds: u64,
    /// The sentence the attempt is refused with, naming both numbers, or
    /// `None` when the measured hold covers the expiry.
    pub refusal: Option<String>,
}

/// The expiry rule for the version the launch probed.
#[must_use]
pub fn compare_hold(expiry_seconds: u64, provider_version: Option<&str>) -> HoldComparison {
    compare_hold_in(MEASURED_HOOK_HOLDS, expiry_seconds, provider_version)
}

/// [`compare_hold`] over a given table.
#[must_use]
pub fn compare_hold_in(
    table: &[(&str, u64)],
    expiry_seconds: u64,
    provider_version: Option<&str>,
) -> HoldComparison {
    HoldComparison {
        provider_version: provider_version.map(str::to_string),
        measured_hold_seconds: provider_version.and_then(|v| measured_hold_in(table, v)),
        question_expiry_seconds: expiry_seconds,
        refusal: refuses_expiry_in(table, expiry_seconds, provider_version),
    }
}

/// Whether this platform's boundary can hold an existing file read-only
/// inside the confinement for an attempt and lift that for one path for the
/// duration of one allowed call (section 3.3).
///
/// # Errors
///
/// Always, today, with the reason: a run whose project declares ask paths is
/// refused naming it.
pub fn hold_supported() -> Result<(), String> {
    Err(format!(
        "on {} the confinement policy is fixed when the child is spawned, so a path it holds \
         read-only cannot be lifted for the one call an operator allows; no boundary that can \
         hold a path read-only and lift it for one call exists yet",
        std::env::consts::OS
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(entries: &[&str]) -> AskPaths {
        AskPaths::parse(&entries.iter().map(|e| (*e).to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn relative(path: &str) -> Vec<String> {
        path.split('/').map(str::to_string).collect()
    }

    #[test]
    fn a_glob_matches_by_segment_and_a_double_star_spans_segments() {
        let p = paths(&[
            "Cargo.toml",
            "**/Cargo.toml",
            "Cargo.lock",
            ".github/**",
            "docs/*.md",
        ]);
        for hit in [
            "Cargo.toml",
            "crates/a/Cargo.toml",
            "Cargo.lock",
            ".github/workflows/ci.yml",
            ".github/x",
            "docs/a.md",
            "cargo.TOML",
        ] {
            assert!(p.matches_relative(&relative(hit)), "{hit}");
        }
        for miss in [
            "Cargo.toml.bak",
            "src/main.rs",
            "docs/a/b.md",
            "docs/a.txt",
            "github/x",
        ] {
            assert!(!p.matches_relative(&relative(miss)), "{miss}");
        }
        assert!(paths(&[]).is_empty());
    }

    #[test]
    fn a_malformed_entry_is_refused_and_named() {
        for bad in [
            "",
            "/etc/passwd",
            "a//b",
            "../x",
            "a/./b",
            "a**b/c",
            "a\\b",
            "dir/",
        ] {
            let e = AskPaths::parse(&[bad.to_string()]).unwrap_err();
            assert!(e.contains(&format!("{bad:?}")), "{e}");
        }
    }

    #[test]
    fn a_target_is_resolved_against_the_workspace_as_written_and_as_it_really_is() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(ws.join("crates/a")).unwrap();
        std::fs::write(ws.join("Cargo.toml"), b"").unwrap();
        std::os::unix::fs::symlink(ws.join("Cargo.toml"), ws.join("alias")).unwrap();
        std::os::unix::fs::symlink(ws.join("crates"), ws.join("link")).unwrap();
        let p = paths(&["Cargo.toml", "**/Cargo.toml"]);
        let absolute = ws.join("Cargo.toml").display().to_string();
        let dotted = ws.join("crates/../Cargo.toml").display().to_string();
        for hit in [
            "Cargo.toml",
            "./Cargo.toml",
            absolute.as_str(),
            dotted.as_str(),
            "crates/a/Cargo.toml",
            // A link to an ask path, and a new file reached through a link.
            "alias",
            "link/a/Cargo.toml",
        ] {
            assert!(p.matches(&ws, hit), "{hit}");
        }
        let outside = dir.path().join("Cargo.toml").display().to_string();
        for miss in ["src/lib.rs", "../Cargo.toml", outside.as_str()] {
            assert!(!p.matches(&ws, miss), "{miss}");
        }
    }

    fn classes() -> ToolClasses {
        ToolClasses {
            writing: vec!["Write".into(), "Edit".into()],
            executing: vec!["Bash".into()],
            reading: vec!["Read".into(), "Grep".into()],
        }
    }

    fn call(tool: &str, input: serde_json::Value, id: Option<&str>) -> Vec<u8> {
        let mut value = serde_json::json!({ "tool_name": tool, "tool_input": input });
        if let Some(id) = id {
            value["tool_use_id"] = serde_json::Value::from(id);
        }
        serde_json::to_vec(&value).unwrap()
    }

    /// Spec 089 section 3.2: the gate's classes are the declaration's, and
    /// a declaration with none is refused naming `tool_classes`.
    #[test]
    fn the_gates_classes_come_from_the_declaration_or_refuse() {
        let mut declared = statecraft_adapter_claude_code::declared();
        declared.tool_classes = Some(classes());
        assert_eq!(
            Asks::changing(&declared, "fixture").unwrap(),
            Asks::Changing(classes())
        );
        let Asks::Paths { writing, .. } =
            Asks::paths(&declared, "fixture", AskPaths::default()).unwrap()
        else {
            panic!("paths");
        };
        assert_eq!(writing, classes().writing);
        declared.tool_classes = None;
        let refusal = Asks::changing(&declared, "fixture").unwrap_err();
        assert!(refusal.to_string().contains("tool_classes"), "{refusal}");
        assert!(Asks::paths(&declared, "fixture", AskPaths::default()).is_err());
    }

    #[test]
    fn in_ask_mode_a_reading_call_is_covered_and_every_other_call_is_a_question() {
        let asks = Asks::Changing(classes());
        let ws = Path::new("/ws");
        let judged = |tool: &str| {
            judge(
                &asks,
                ws,
                "n",
                "d",
                &call(
                    tool,
                    serde_json::json!({ "command": "ls" }),
                    Some("toolu_1"),
                ),
            )
        };
        assert_eq!(judged("Read"), Judged::Covered);
        assert_eq!(judged("Grep"), Judged::Covered);
        for tool in ["Write", "Bash", "mcp__server__anything"] {
            let Judged::Question(held) = judged(tool) else {
                panic!("{tool} was not asked about")
            };
            assert_eq!(held.tool_name, tool);
            assert_eq!(held.tool_use_id, "toolu_1");
            assert_eq!(held.input, r#"{"command":"ls"}"#);
            assert_eq!(held.input_digest, digest_bytes(held.input.as_bytes()));
            assert!(!held.input_truncated);
        }
    }

    #[test]
    fn in_worktree_mode_only_a_file_writing_call_on_an_ask_path_is_a_question() {
        let asks = Asks::Paths {
            writing: classes().writing,
            paths: paths(&["Cargo.toml", ".github/**"]),
        };
        let ws = Path::new("/nonexistent-workspace");
        let judged = |tool: &str, input: serde_json::Value| {
            judge(&asks, ws, "n", "d", &call(tool, input, Some("toolu_1")))
        };
        let file = |path: &str| serde_json::json!({ "file_path": path, "content": "x" });
        assert!(matches!(
            judged("Write", file("Cargo.toml")),
            Judged::Question(_)
        ));
        assert!(matches!(
            judged(
                "Edit",
                file("/nonexistent-workspace/.github/workflows/new.yml")
            ),
            Judged::Question(_)
        ));
        assert_eq!(judged("Write", file("src/lib.rs")), Judged::Covered);
        // The gate judges file tools by their target and reads no command.
        assert_eq!(
            judged(
                "Bash",
                serde_json::json!({ "command": "echo x > Cargo.toml" })
            ),
            Judged::Covered
        );
        assert_eq!(judged("Read", file("Cargo.toml")), Judged::Covered);
        // A file-writing call that names no target is asked about.
        assert!(matches!(
            judged("Write", serde_json::json!({ "content": "x" })),
            Judged::Question(_)
        ));
        assert_eq!(
            judge(
                &Asks::Nothing,
                ws,
                "n",
                "d",
                &call("Write", file("Cargo.toml"), None)
            ),
            Judged::Covered
        );
    }

    #[test]
    fn a_call_that_cannot_be_read_or_bound_is_a_defect() {
        let asks = Asks::Changing(classes());
        let ws = Path::new("/ws");
        assert!(matches!(
            judge(&asks, ws, "n", "d", b"{ not json"),
            Judged::Defect(_)
        ));
        assert!(matches!(
            judge(&asks, ws, "n", "d", br#"{"tool_input":{}}"#),
            Judged::Defect(_)
        ));
        for id in [None, Some(""), Some("has space"), Some("a\nb")] {
            let judged = judge(
                &asks,
                ws,
                "n",
                "d",
                &call("Bash", serde_json::json!({}), id),
            );
            assert!(matches!(judged, Judged::Defect(_)), "{id:?}");
        }
        // A covered call needs no identity: nothing is bound to it.
        assert_eq!(
            judge(
                &asks,
                ws,
                "n",
                "d",
                &call("Read", serde_json::json!({}), None)
            ),
            Judged::Covered
        );
    }

    /// Spec 098 R-2: each hook payload the supervisor reads has its stated
    /// bound. A held call is read up to 4 MiB and a longer one is a defect;
    /// the recorded input is 64 KiB; the gate log is read up to 64 KiB.
    #[test]
    fn each_hook_payload_has_its_stated_bound_and_a_call_past_it_is_a_defect() {
        assert_eq!(CALL_LIMIT, 4 * 1024 * 1024);
        assert_eq!(record::INPUT_LIMIT, 64 * 1024);
        assert_eq!(GATE_LOG_LIMIT, 64 * 1024);

        let dir = tempfile::tempdir().unwrap();
        Exchange::create(dir.path()).unwrap();
        let mut exchange = Exchange::new(dir.path());
        let publish = |bytes: &[u8], counter: u32| {
            let name = format!("{}.1.{counter}", digest_bytes(bytes));
            std::fs::write(
                dir.path()
                    .join(QUESTIONS)
                    .join(format!("{name}{CALL_SUFFIX}")),
                bytes,
            )
            .unwrap();
            name
        };
        let at = vec![b' '; usize::try_from(CALL_LIMIT).unwrap()];
        let over = vec![b' '; usize::try_from(CALL_LIMIT).unwrap() + 1];
        let at_name = publish(&at, 1);
        let over_name = publish(&over, 2);
        let taken = exchange.take();
        let find = |name: &str| taken.iter().find(|h| h.name == name).unwrap();
        assert_eq!(find(&at_name).payload.as_deref(), Ok(at.as_slice()));
        let refused = find(&over_name).payload.as_ref().unwrap_err();
        assert!(refused.contains("cannot be judged"), "{refused}");
    }

    #[test]
    fn a_long_input_is_recorded_up_to_the_bound_and_digested_whole() {
        let asks = Asks::Changing(classes());
        let content = "é".repeat(record::INPUT_LIMIT);
        let payload = call(
            "Write",
            serde_json::json!({ "content": content }),
            Some("toolu_1"),
        );
        let Judged::Question(held) = judge(&asks, Path::new("/ws"), "n", "d", &payload) else {
            panic!("not a question")
        };
        assert!(held.input_truncated);
        assert!(held.input.len() <= record::INPUT_LIMIT);
        let whole = serde_json::to_string(&serde_json::json!({ "content": content })).unwrap();
        assert_eq!(held.input_digest, digest_bytes(whole.as_bytes()));
    }

    #[test]
    fn an_expiry_is_refused_unless_a_measurement_of_the_provider_version_covers_it() {
        let table = [("2.1.335", 1800)];
        assert_eq!(
            measured_hold_in(&table, "2.1.335 (Claude Code)"),
            Some(1800)
        );
        assert_eq!(measured_hold_in(&table, "2.1.336"), None);
        assert_eq!(
            refuses_expiry_in(&table, 1800, Some("2.1.335 (Claude Code)")),
            None
        );
        let over = refuses_expiry_in(&table, 1801, Some("2.1.335")).unwrap();
        assert!(over.contains("1801") && over.contains("1800"), "{over}");
        let unmeasured = refuses_expiry_in(&table, 60, Some("9.9.9")).unwrap();
        assert!(unmeasured.contains("60 seconds") && unmeasured.contains("0 seconds"));
        assert!(refuses_expiry_in(&table, 60, None).is_some());
        // The committed table holds what was measured, and nothing was.
        assert!(refuses_expiry(1, Some("2.1.335")).is_some());
    }

    #[test]
    fn hook_hold_dispatch_refuses_only_an_expiry_no_version_holds() {
        let table = [("2.1.335", 1830), ("2.1.336", 600)];
        assert_eq!(refuses_every_version_in(&table, 1800), None);
        assert_eq!(refuses_every_version_in(&table, 1830), None);
        let over = refuses_every_version_in(&table, 1831).unwrap();
        assert!(
            over.contains("1831 seconds") && over.contains("for 1830 seconds"),
            "{over}"
        );
        let none = refuses_every_version_in(&[], 1).unwrap();
        assert!(
            none.contains("for 0 seconds") && !none.contains("  "),
            "{none}"
        );
        // The committed table: 2.1.337, 2.1.339, 2.1.340, 2.1.341, 2.1.345
        // and 2.1.358 were each measured holding 1830 seconds, so the default
        // expiry of 1800 passes this first step and a longer one than any
        // measurement does not.
        assert_eq!(refuses_every_version(1800), None);
        assert!(refuses_every_version(1831).is_some());
        assert_eq!(measured_hold("2.1.337"), Some(1830));
        assert_eq!(measured_hold("2.1.339 (Claude Code)"), Some(1830));
        assert_eq!(measured_hold("2.1.340 (Claude Code)"), Some(1830));
        assert_eq!(measured_hold("2.1.341 (Claude Code)"), Some(1830));
        assert_eq!(measured_hold("2.1.345 (Claude Code)"), Some(1830));
        assert_eq!(measured_hold("2.1.358 (Claude Code)"), Some(1830));
        assert_eq!(measured_hold("2.1.356"), None);
        assert_eq!(measured_hold("2.1.344"), None);
        assert_eq!(measured_hold("2.1.336"), None);
        assert_eq!(measured_hold("2.1.338"), None);
    }

    /// Section 3.6: every entry of the committed table is backed by its
    /// committed capture, a `held` result for that version and that hold.
    #[test]
    fn every_measured_hold_is_its_committed_capture() {
        let captures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream/captures/hook-hold");
        for (version, hold) in MEASURED_HOOK_HOLDS {
            let path = captures.join(version).join("hook-hold.json");
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let r: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(r["kind"], "hook-hold", "{version}");
            assert_eq!(r["verdict"], "held", "{version}");
            assert_eq!(r["provider"]["version"], *version, "{version}");
            assert_eq!(r["provider"]["initVersion"], *version, "{version}");
            assert_eq!(r["measuredHoldSeconds"], *hold, "{version}");
            assert_eq!(
                r["measuredHookHoldsEntry"],
                format!("(\"{version}\", {hold})"),
                "{version}"
            );
        }
    }

    #[test]
    fn hook_hold_comparison_names_the_probed_version_and_both_numbers() {
        let table = [("2.1.335", 1830), ("2.1.336", 600)];
        let held = compare_hold_in(&table, 1800, Some("2.1.335"));
        assert_eq!(
            held,
            HoldComparison {
                provider_version: Some("2.1.335".into()),
                measured_hold_seconds: Some(1830),
                question_expiry_seconds: 1800,
                refusal: None,
            }
        );
        // A version the table holds, but for less than the expiry.
        let short = compare_hold_in(&table, 1800, Some("2.1.336"));
        assert_eq!(short.measured_hold_seconds, Some(600));
        let why = short.refusal.unwrap();
        assert!(why.contains("2.1.336") && why.contains("1800") && why.contains("600"));
        // An unmeasured version, and a probe that reported none.
        let unmeasured = compare_hold_in(&table, 60, Some("9.9.9"));
        assert_eq!(unmeasured.measured_hold_seconds, None);
        assert!(unmeasured.refusal.is_some());
        let unknown = compare_hold_in(&table, 60, None);
        assert_eq!(unknown.provider_version, None);
        assert!(unknown.refusal.unwrap().contains("unknown"));
        let v = serde_json::to_value(&held).unwrap();
        assert_eq!(v["measuredHoldSeconds"], 1830, "{v}");
        assert!(compare_hold(1, Some("2.1.335")).refusal.is_some());
    }

    #[test]
    fn no_platform_holds_and_lifts_a_path_today() {
        let why = hold_supported().unwrap_err();
        assert!(why.contains("fixed when the child is spawned"), "{why}");
    }

    #[test]
    fn a_call_name_is_a_digest_a_process_and_a_counter() {
        let digest = "a".repeat(64);
        assert_eq!(
            digest_of_name(&format!("{digest}.12.0")),
            Some(digest.as_str())
        );
        for bad in [
            format!("{digest}.12"),
            format!("{digest}.12.0.1"),
            format!("{}.12.0", "A".repeat(64)),
            format!("{digest}.x.0"),
            "../../x.1.2".to_string(),
        ] {
            assert_eq!(digest_of_name(&bad), None, "{bad}");
        }
    }

    #[test]
    fn deliveries_are_read_from_the_gate_log_by_name_and_word() {
        let log =
            b"admitted\nanswer abc.1.0 allow\nnote input-000001\nanswer def.2.0 deny\nanswer \n";
        assert_eq!(
            delivered_in(log),
            vec![
                ("abc.1.0".to_string(), "allow".to_string()),
                ("def.2.0".to_string(), "deny".to_string()),
            ]
        );
    }
}
