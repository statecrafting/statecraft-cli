//! Relayed decisions (spec 121 section 3.6): the closed table from a relayed
//! act to the one verb it invokes, and every refusal that comes before it.
//!
//! The worker answers each delivery of [`KIND`] here. Nothing in a body is
//! a program, a path or a command line: the argument vector is built from
//! the table, the project's path from the host's own registry, and the act
//! and record a ratification needs are written to a file of the host's own.

use crate::dir::HostDir;
use crate::owed::{self, Entry, Owed};
use crate::state::{self, Project, Reader};
use crate::update::{Applying, Approval, Busy, Hosts, Updater};
use base64::Engine;
use serde_json::Value;
use statecraft_envelope::admission::Assurance;
use statecraft_envelope::hash::{Cid, Hash};
use statecraft_envelope::human_act::{self, Act, Record};
use statecraft_envelope::value::Value as Cbor;
use statecraft_hosted::Clock;
use statecraft_hosted::hub::{Acked, Delivery, Outcome};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

/// The delivery kind platform draft 010 registers.
pub const KIND: &str = "statecraft/relayed-act/v1";

/// The file of every act id answered (section 3.6 rule 4).
pub const ANSWERED: &str = "acts-answered";

/// The directory the act files a ratification names are written to.
pub const ACTS: &str = "acts";

/// What a verb answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    /// The family exit code.
    pub exit: i32,
    /// The refusal's reason word, if it gave one.
    pub reason: Option<String>,
    /// Whether the record has yet to say what became of the change: the verb
    /// exited 0 having queued it, or ended without an answer that reads.
    pub undecided: bool,
}

/// What a delivery is answered with now (spec 189).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Its answer.
    Known(Acked),
    /// None yet: its verb has just queued the change.
    Queued,
    /// None yet, for an act delivered again.
    Owed,
}

impl From<Acked> for Reply {
    fn from(answer: Acked) -> Reply {
        Reply::Known(answer)
    }
}

/// How a verb is invoked: this binary, as a child, with this argument
/// vector and no shell.
pub trait Invoke {
    /// Run `statecraft-cli <argv> --json`.
    fn invoke(&self, argv: &[String]) -> Answered;
}

/// What the answerer reads beside the delivery.
pub struct Context<'a> {
    /// The host directory.
    pub dir: &'a HostDir,
    /// The enrolled origin.
    pub origin: &'a str,
    /// The registered projects, with their repository ids.
    pub projects: &'a [Project],
    /// How a verb is invoked.
    pub invoke: &'a dyn Invoke,
    /// How the host's own record is read: before an allow (spec 188 section
    /// 3.3), and for the head an act is looked for from (spec 189).
    pub reader: &'a dyn Reader,
    /// What an update approval is applied with; `None` for a development
    /// build, which never updates itself (section 3.8 rule 6).
    pub update: Option<HostUpdate<'a>>,
}

/// What a relayed `host.update` is applied with (section 3.8 rule 4).
#[derive(Clone, Copy)]
pub struct HostUpdate<'a> {
    /// The updater that staged and verified the update.
    pub updater: &'a Updater<'a>,
    /// This host's id.
    pub host_id: &'a str,
    /// How open questions and live attempts are read, at the time of the
    /// apply and not from an earlier heartbeat.
    pub reader: &'a dyn Reader,
    /// The clock.
    pub clock: &'a dyn Clock,
    /// Set once the bundle is swapped: the worker answers and exits.
    pub replaced: &'a Cell<bool>,
}

/// The class of an act kind (platform draft 009 B-2), for the kinds the
/// table names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Grants,
    Withdraws,
}

fn refused(d: &Delivery, reason: &str) -> Acked {
    Acked::new(&d.delivery_id, Outcome::Refused, reason)
}

/// The relayed body, read.
struct Body {
    act: Act,
    record: Record,
}

fn b64(v: Option<&Value>) -> Option<Vec<u8>> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(v?.as_str()?)
        .ok()
}

fn b64_text(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The act and its id, as a relayed body and an act file both carry them.
fn act_of(obj: &serde_json::Map<String, Value>) -> Option<Act> {
    let act = Act::parse(&b64(obj.get("act"))?).ok()?;
    (obj.get("actId")?.as_str()? == act.id.to_hex()).then_some(act)
}

/// The human-act record beside `act`: the attestation id, the entry and
/// the objects by CID, with the act bytes added under their raw CID.
fn record_of(v: &Value, act: &Act) -> Option<Record> {
    let record = v.as_object()?;
    let mut keys: Vec<&str> = record.keys().map(String::as_str).collect();
    keys.sort_unstable();
    if keys != ["attestation", "entry", "objects"] {
        return None;
    }
    let attestation = Hash::from_hex(record.get("attestation")?.as_str()?).ok()?;
    let entry = b64(record.get("entry"))?;
    let mut objects = BTreeMap::new();
    for (k, v) in record.get("objects")?.as_object()? {
        objects.insert(k.clone(), b64(Some(v))?);
    }
    objects.insert(Cid::raw(&act.bytes).to_string_key(), act.bytes.clone());
    Some(Record {
        attestation,
        entry,
        objects,
    })
}

fn body(v: &Value) -> Option<Body> {
    let obj = v.as_object()?;
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    if keys != ["act", "actId", "expect", "record"] {
        return None;
    }
    let act = act_of(obj)?;
    let record = record_of(obj.get("record")?, &act)?;
    // Unsigned, so no operand is read from it; its form is still the body's.
    if !obj
        .get("expect")?
        .as_object()?
        .values()
        .all(Value::is_string)
    {
        return None;
    }
    Some(Body { act, record })
}

/// The largest act file read.
pub const MAX_ACT_FILE: u64 = 4 << 20;

/// The bytes of the file `spec ratify --act` names (spec 130 section 3.4):
/// one JSON object `{ act, actId, record }`, the act bytes and the
/// human-act record exactly as a relayed body carries them, base64url
/// without padding, the act's own object left out of `record.objects`.
#[must_use]
pub fn act_file_bytes(act: &Act, record: &Record) -> Vec<u8> {
    let own = Cid::raw(&act.bytes).to_string_key();
    let objects: serde_json::Map<String, Value> = record
        .objects
        .iter()
        .filter(|(k, _)| **k != own)
        .map(|(k, v)| (k.clone(), Value::String(b64_text(v))))
        .collect();
    let file = serde_json::json!({
        "act": b64_text(&act.bytes),
        "actId": act.id.to_hex(),
        "record": {
            "attestation": record.attestation.to_hex(),
            "entry": b64_text(&record.entry),
            "objects": objects,
        },
    });
    serde_json::to_vec(&file).unwrap_or_default()
}

/// Why an act file does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActFileError {
    /// The file carries the act and no record (`signature-unavailable`).
    NoRecord,
    /// The file is not [`act_file_bytes`]'s form, or its act or record
    /// does not read (`signature-invalid`).
    Invalid,
}

/// Read an act file's bytes, by the one parser a relayed body is read
/// with. The record is not checked here.
///
/// # Errors
///
/// [`ActFileError`].
pub fn read_act_file(bytes: &[u8]) -> Result<(Act, Record), ActFileError> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| ActFileError::Invalid)?;
    let obj = v.as_object().ok_or(ActFileError::Invalid)?;
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    match keys.as_slice() {
        ["act", "actId", "record"] => {}
        ["act", "actId"] => return Err(ActFileError::NoRecord),
        _ => return Err(ActFileError::Invalid),
    }
    let act = act_of(obj).ok_or(ActFileError::Invalid)?;
    let record = match obj.get("record") {
        Some(Value::Null) => return Err(ActFileError::NoRecord),
        Some(r) => record_of(r, &act).ok_or(ActFileError::Invalid)?,
        None => return Err(ActFileError::NoRecord),
    };
    Ok((act, record))
}

/// Platform draft 009's `actor.operator` set: 1 to 254 bytes of 0x21 to
/// 0x7E.
pub fn operator_valid(s: &str) -> bool {
    (1..=254).contains(&s.len()) && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Whether `act_id` was answered before; if not, record it. The worker's
/// lock is the one lock both happen under.
fn replayed(dir: &HostDir, act_id: &str) -> std::io::Result<bool> {
    let path = dir.file(ANSWERED);
    match std::fs::File::open(&path) {
        Ok(f) => {
            for line in std::io::BufReader::new(f).lines() {
                if line? == act_id {
                    return Ok(true);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode_owner_only()
        .open(&path)?;
    writeln!(f, "{act_id}")?;
    f.sync_all()?;
    Ok(false)
}

trait OwnerOnly {
    fn mode_owner_only(&mut self) -> &mut Self;
}

impl OwnerOnly for std::fs::OpenOptions {
    fn mode_owner_only(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
    }
}

/// The answer to one delivery, or that none is known yet.
pub fn answer(cx: &Context<'_>, d: &Delivery) -> Reply {
    if d.kind != KIND {
        return refused(d, "unknown-act").into();
    }
    let Some(b) = body(&d.body) else {
        return refused(d, "body-invalid").into();
    };
    let unrecorded = || Acked::new(&d.delivery_id, Outcome::Failed, "answered-unrecorded");
    let act_id = b.act.id.to_hex();
    if !owed::can_queue(&b.act.kind) {
        return match replayed(cx.dir, &act_id) {
            Ok(true) => refused(d, "act-replayed"),
            Ok(false) => match decide(cx, d, &b) {
                Ok(invocation) => said(d, &cx.invoke.invoke(&invocation.argv)),
                Err(answer) => answer,
            },
            Err(_) => unrecorded(),
        }
        .into();
    }
    // Spec 189 section 3.4. A file that does not read could name this act.
    let Ok(mut acts) = Owed::read(cx.dir) else {
        return unrecorded().into();
    };
    if let Some(entry) = acts.find(&act_id, &d.delivery_id) {
        return entry.answer().map_or(Reply::Owed, Reply::Known);
    }
    match replayed(cx.dir, &act_id) {
        Ok(true) => return refused(d, "act-replayed").into(),
        Ok(false) => {}
        Err(_) => return unrecorded().into(),
    }
    let mut entry = Entry::new(&act_id, &b.act.kind, cx.origin, d);
    let invocation = match decide(cx, d, &b) {
        Ok(invocation) => invocation,
        Err(answer) => {
            // No verb runs, so an entry that cannot be kept loses only the
            // answer's second sending after a restart.
            entry.answered(&answer);
            let _ = acts.keep(cx.dir, entry);
            return answer.into();
        }
    };
    entry.assurance = invocation.assurance.map(|a| a.as_str().to_string());
    entry.head = owed::head(cx.reader, &invocation.path);
    entry.project = Some(invocation.path);
    if b.act.kind.starts_with("call.") {
        entry.run = b.act.subject_text("run").map(str::to_string);
        entry.question = b.act.subject_text("question").map(str::to_string);
    }
    if acts.keep(cx.dir, entry.clone()).is_err() {
        return unrecorded().into();
    }
    let a = cx.invoke.invoke(&invocation.argv);
    if a.undecided {
        return Reply::Queued;
    }
    let answer = said(d, &a);
    entry.answered(&answer);
    let _ = acts.keep(cx.dir, entry);
    answer.into()
}

/// What a verb that ran to its end answered.
fn said(d: &Delivery, a: &Answered) -> Acked {
    match a.exit {
        0 => Acked::new(&d.delivery_id, Outcome::Ok, ""),
        4 => Acked::new(
            &d.delivery_id,
            Outcome::Failed,
            a.reason.as_deref().unwrap_or("io"),
        ),
        1 => refused(d, a.reason.as_deref().unwrap_or("finding")),
        _ => refused(d, a.reason.as_deref().unwrap_or("verb-refused")),
    }
}

/// A verb to run for an act.
struct Invocation {
    argv: Vec<String>,
    /// The project's root.
    path: String,
    /// The assurance of a granting act, as its reason ends with it.
    assurance: Option<Assurance>,
}

/// Everything that comes before the verb: what to run, or the answer of an
/// act that runs none.
fn decide(cx: &Context<'_>, d: &Delivery, b: &Body) -> Result<Invocation, Acked> {
    let refused = |reason: &str| refused(d, reason);
    let same_cell =
        statecraft_hosted::Origin::parse(&b.act.cell).is_ok_and(|c| c.as_str() == cx.origin);
    if !same_cell {
        return Err(refused("cell-mismatch"));
    }
    if !operator_valid(&b.act.operator) {
        return Err(refused("operator-invalid"));
    }
    let class = match b.act.kind.as_str() {
        "run.dispatch" => return Err(refused("dispatch-not-admitted")),
        "call.allow" | "run.decide" | "repository.resume" | "spec.ratify" | "host.update" => {
            Class::Grants
        }
        "call.deny" | "review.hold" | "repository.halt" => Class::Withdraws,
        _ => return Err(refused("unknown-act")),
    };
    let assurance = match class {
        Class::Withdraws => None,
        Class::Grants => Some(grant(cx, b).map_err(refused)?),
    };
    if b.act.kind == "host.update" {
        return Err(host_update(cx, d, &b.act));
    }
    let path = project(cx, &b.act).map_err(refused)?;
    let argv = argv(cx, b, &path, assurance).map_err(refused)?;
    Ok(Invocation {
        argv,
        path,
        assurance,
    })
}

/// Section 3.8 rules 3 to 6 for a verified `host.update` act. The act names
/// a version, a release revision and hosts; what is installed is only what
/// this host fetched, verified and staged itself.
fn host_update(cx: &Context<'_>, d: &Delivery, act: &Act) -> Acked {
    let Some(u) = &cx.update else {
        return refused(d, "not-installed-from-bundle");
    };
    if act.decision_word() != Some("approve") {
        return refused(d, "unknown-act");
    }
    let Some(approval) = approval(act) else {
        return refused(d, "body-invalid");
    };
    let busy = Busy::read(u.reader, cx.origin);
    match u.updater.apply(&approval, u.host_id, busy, u.clock.now()) {
        Applying::Applied(_) => {
            u.replaced.set(true);
            Acked::new(&d.delivery_id, Outcome::Ok, "")
        }
        Applying::Refused(reason) => refused(d, &reason),
        Applying::Failed(reason) => Acked::new(&d.delivery_id, Outcome::Failed, &reason),
    }
}

/// A `host.update` subject, exactly `{ release, version, hosts }` (platform
/// draft 009 section 3.2), `hosts` being `"all"` or a non-empty list of ids.
fn approval(act: &Act) -> Option<Approval> {
    let subject = act.subject.as_map()?;
    if subject.len() != 3 {
        return None;
    }
    let hosts = match subject.get("hosts")? {
        Cbor::Text(t) if t == "all" => Hosts::All,
        Cbor::Array(ids) if !ids.is_empty() => Hosts::Listed(
            ids.iter()
                .map(|id| id.as_text().map(str::to_string))
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    };
    Some(Approval {
        release: act.subject_text("release")?.to_string(),
        version: act.subject_text("version")?.to_string(),
        hosts,
    })
}

/// Section 3.6 rule 4 for a granting act: the record checks under the pin.
fn grant(cx: &Context<'_>, b: &Body) -> Result<Assurance, &'static str> {
    let pin = match crate::pin::load(cx.dir) {
        Ok(Some(p)) => p,
        _ => return Err("signature-unavailable"),
    };
    match human_act::check(&b.act, &b.record, pin.set()) {
        Ok(c) if matches!(c.assurance, Assurance::Idp | Assurance::Passkey) => Ok(c.assurance),
        Ok(_) => Err("signature-unavailable"),
        Err(refusal) => Err(refusal.word()),
    }
}

/// Section 3.6 rule 7: the one registered project whose repository id is
/// the act's.
fn project(cx: &Context<'_>, act: &Act) -> Result<String, &'static str> {
    let id = act.subject_text("repository").ok_or("project-unknown")?;
    let mut matching = cx
        .projects
        .iter()
        .filter(|p| p.repository_id.as_deref() == Some(id));
    match (matching.next(), matching.next()) {
        (Some(p), None) => Ok(p.root.to_string_lossy().into_owned()),
        _ => Err("project-unknown"),
    }
}

/// The operands of a relayed allow (spec 188 section 3.2), from the signed
/// subject and from nowhere else. Each has one form: another is
/// `body-invalid`, and none is `expectation-missing`.
fn call_operands(act: &Act) -> Result<Vec<String>, &'static str> {
    let subject = act.subject.as_map().ok_or("body-invalid")?;
    for key in ["attempt", "call", "input"] {
        if subject.get(key).is_none() {
            return Err("expectation-missing");
        }
    }
    let attempt = act
        .subject_int("attempt")
        .filter(|n| *n >= 0)
        .ok_or("body-invalid")?;
    let call = act
        .subject_text("call")
        .filter(|c| {
            c.strip_prefix(state::HEAD_PREFIX)
                .is_some_and(state::is_hex64)
        })
        .ok_or("body-invalid")?;
    let input = act
        .subject_text("input")
        .filter(|i| state::is_hex64(i))
        .ok_or("body-invalid")?;
    Ok(vec![
        "--expect-attempt".into(),
        attempt.to_string(),
        "--expect-question".into(),
        call.into(),
        "--expect-input".into(),
        input.into(),
    ])
}

/// The operands of a relayed hold (spec 186 section 3.1), from the signed
/// subject and from nowhere else: the attempt always, and the acceptance and
/// the decision only where the subject carries them. A member in another form
/// is `body-invalid`: read as absent, it would drop a comparison the person
/// signed.
fn hold_operands(act: &Act) -> Result<Vec<String>, &'static str> {
    let subject = act.subject.as_map().ok_or("body-invalid")?;
    if subject.get("attempt").is_none() {
        return Err("expectation-missing");
    }
    let attempt = act
        .subject_int("attempt")
        .filter(|n| *n >= 0)
        .ok_or("body-invalid")?;
    let mut out = vec!["--expect-attempt".to_string(), attempt.to_string()];
    for (operand, key) in [
        ("--expect-acceptance", "acceptance_digest"),
        ("--expect-decision", "decision_in_force"),
    ] {
        if subject.get(key).is_some() {
            let digest = act
                .subject_text(key)
                .filter(|d| *d == "none" || state::is_hex64(d))
                .ok_or("body-invalid")?;
            out.extend([operand.to_string(), digest.to_string()]);
        }
    }
    Ok(out)
}

/// The operands of a relayed land (spec 183 section 3.4 rule 1), all five from
/// the signed subject and from nowhere else. A person who was shown no verdict
/// signed `none`, and nothing is landed on that.
fn land_operands(act: &Act) -> Result<Vec<String>, &'static str> {
    let subject = act.subject.as_map().ok_or("body-invalid")?;
    let digests = [
        ("--expect-acceptance", "acceptance_digest"),
        ("--expect-verdicts", "verdicts"),
        ("--expect-decision", "decision_in_force"),
    ];
    for key in ["attempt", "head"]
        .into_iter()
        .chain(digests.iter().map(|(_, key)| *key))
    {
        if subject.get(key).is_none() {
            return Err("expectation-missing");
        }
    }
    let attempt = act
        .subject_int("attempt")
        .filter(|n| *n >= 0)
        .ok_or("body-invalid")?;
    let head = act
        .subject_text("head")
        .filter(|h| is_object_id(h))
        .ok_or("body-invalid")?;
    let mut out = vec![
        "--expect-attempt".to_string(),
        attempt.to_string(),
        "--expect-head".to_string(),
        head.to_string(),
    ];
    for (operand, key) in digests {
        let digest = act
            .subject_text(key)
            .filter(|d| *d == "none" || state::is_hex64(d))
            .ok_or("body-invalid")?;
        if key == "verdicts" && digest == "none" {
            return Err("verdict-required");
        }
        out.extend([operand.to_string(), digest.to_string()]);
    }
    Ok(out)
}

/// A full Git object id, SHA-1's or SHA-256's, in lowercase hex.
fn is_object_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Spec 183 section 3.4 rule 3: the host looks at the review itself, just
/// before the verb. One it cannot read is not clear.
fn review_clear(cx: &Context<'_>, path: &str, run: &str) -> Result<(), &'static str> {
    match cx.reader.report(&["review", "show", path, run]) {
        Ok(show) if crate::reviews::is_clear(&show) => Ok(()),
        _ => Err("review-not-clear"),
    }
}

/// Whether the open question's tool name is one the publisher sends (spec
/// 188 section 3.3), read from this host's own record. One it withheld was
/// not shown, so its call is not allowed from away.
fn tool_shown(cx: &Context<'_>, path: &str, run: &str, id: &str) -> Result<(), &'static str> {
    let show = cx
        .reader
        .report(&["run", "show", path, run])
        .map_err(|_| "question-unreadable")?;
    let open = show
        .get("openQuestions")
        .and_then(Value::as_array)
        .ok_or("question-unreadable")?;
    let question = open
        .iter()
        .find(|q| q.get("id").and_then(Value::as_str) == Some(id))
        .ok_or("question-not-open")?;
    match question.get("toolName").and_then(Value::as_str) {
        Some(name) if statecraft_hosted::items::is_word(name) => Ok(()),
        Some(_) => Err("tool-withheld"),
        None => Err("question-unreadable"),
    }
}

/// The operand of a halt head the cell carries as `none` or bare hex
/// (section 3.5): the verb's own form, or nothing for any other.
fn halt_operand(head: &str) -> Option<String> {
    match head {
        "none" => Some(head.to_string()),
        h if state::is_hex64(h) => Some(format!("{}{h}", state::HEAD_PREFIX)),
        _ => None,
    }
}

/// The table of section 3.6.
fn argv(
    cx: &Context<'_>,
    b: &Body,
    path: &str,
    assurance: Option<Assurance>,
) -> Result<Vec<String>, &'static str> {
    let act = &b.act;
    let s = |k: &str| {
        act.subject_text(k)
            .map(str::to_string)
            .ok_or("body-invalid")
    };
    let mark = owed::mark(&act.id.to_hex(), cx.origin, assurance.map(|a| a.as_str()));
    let mut reason = match &act.note {
        Some(n) => format!("{n} {mark}"),
        None => mark,
    };
    // The verbs read `--scope=...` and the like as an option wherever it
    // stands and take no `--` terminator, so a note that begins as one is
    // passed behind a space.
    if reason.starts_with("--") {
        reason.insert(0, ' ');
    }
    let op = act.operator.clone();
    let w = |words: &[&str]| words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>();
    let v = match act.kind.as_str() {
        "call.allow" => {
            let (run, question) = (s("run")?, s("question")?);
            let operands = call_operands(act)?;
            tool_shown(cx, path, &run, &question)?;
            let mut v = w(&["run", "answer", path]);
            v.extend([run, question, "allow".into(), op, reason]);
            v.extend(operands);
            v
        }
        // Nothing else in its subject stops a deny (spec 188 section 3.4).
        "call.deny" => {
            let mut v = w(&["run", "answer", path]);
            v.extend([s("run")?, s("question")?, "deny".into(), op, reason]);
            v
        }
        "run.decide" => {
            if act.decision_word() != Some("land") {
                return Err("unknown-act");
            }
            // The `idp` step-up is no passkey (spec 183 section 3.4 rule 2).
            if assurance != Some(Assurance::Passkey) {
                return Err("assurance-insufficient");
            }
            let operands = land_operands(act)?;
            let run = s("run")?;
            review_clear(cx, path, &run)?;
            let mut v = w(&["review", "land", path]);
            v.extend([run, op, reason]);
            v.extend(operands);
            v
        }
        "review.hold" => {
            let operands = hold_operands(act)?;
            let mut v = w(&["review", "hold", path]);
            v.extend([s("run")?, op, reason]);
            v.extend(operands);
            v
        }
        "repository.halt" | "repository.resume" => {
            // From the signed subject alone (spec 188 section 3.5).
            let head = act
                .subject_text("halt_head")
                .and_then(halt_operand)
                .ok_or("expectation-missing")?;
            let verb = if act.kind == "repository.halt" {
                "halt"
            } else {
                "resume"
            };
            let mut v = w(&[verb, path]);
            match act.decision_scope() {
                Some("dispatch") => v.extend(w(&["--scope", "dispatch"])),
                Some("all") | None => {}
                Some(_) => return Err("unknown-act"),
            }
            v.extend([op, reason]);
            v.extend(["--expect-halt".into(), head]);
            v
        }
        "spec.ratify" => {
            let file = act_file(cx.dir, act, &b.record).map_err(|_| "act-unwritable")?;
            let mut v = w(&["spec", "ratify", path]);
            v.extend([
                s("spec")?,
                "--head".into(),
                s("head")?,
                "--act".into(),
                file,
                op,
                reason,
            ]);
            v
        }
        _ => return Err("unknown-act"),
    };
    Ok(v)
}

/// Write the act and its record to a file of the host's own, owner-only,
/// in [`act_file_bytes`]'s form, for `spec ratify --act` (cli draft 130
/// section 3.4), which checks the record again itself.
fn act_file(dir: &HostDir, act: &Act, record: &Record) -> std::io::Result<String> {
    let acts = dir.file(ACTS);
    match std::fs::create_dir(&acts) {
        Ok(()) => {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&acts, std::fs::Permissions::from_mode(0o700))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let path = acts.join(format!("{}.json", act.id.to_hex()));
    crate::write_owner_only(&path, &act_file_bytes(act, record))?;
    Ok(path.to_string_lossy().into_owned())
}
