//! `hostState.reviews` (spec 183 section 3.3): the reviews that wait for a
//! person, in closed words, counts, ids and digests; and the host's own look
//! at a review before it relays a land (section 3.4 rule 3).
//!
//! Every member is one `review show --json` answers. No finding's summary,
//! path or line, no judge's text, no operator's reason, no branch and no pull
//! request leaves the host.

use crate::state::{self, NOT_REPORTED, Reader, Reason, absent, is_absolute_path, is_hex64};
use serde_json::{Value, json};
use std::cmp::Reverse;

/// The most reviews read for one heartbeat.
pub const MAX_READ: usize = 20;

/// The most bytes `reviews` takes as sent.
pub const MAX_BYTES: usize = 64 * 1024;

/// The most findings one entry lists.
pub const MAX_FINDINGS: usize = 200;

/// Why a list is not sent: it would not fit, and is never cut.
const TOO_MANY: &str = "too-many";

/// What is sent for a name this host does not disclose.
const WITHHELD: &str = "withheld";

/// The check every review lists first; it is not a judge's.
const ACCEPTANCE: &str = "acceptance";

/// A run's latest attempt, as `run list` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Latest {
    /// The project's root. Kept on the host; never sent.
    pub root: String,
    /// Its directory name.
    pub project: String,
    /// The run's id.
    pub run: String,
    /// The attempt's number.
    pub attempt: u64,
    /// When it started, or `None` where the record does not say.
    pub started: Option<String>,
}

/// Each run of a `run list` report with its latest attempt; a run with none
/// has no review. `None` where the report does not say.
pub(crate) fn latest(root: &str, project: &str, list: &Value) -> Option<Vec<Latest>> {
    let mut out = Vec::new();
    for run in list.get("runs")?.as_array()? {
        let id = run.get("id")?.as_str()?;
        let mut last: Option<(u64, &Value)> = None;
        for a in run.get("attempts")?.as_array()? {
            let number = a.get("number")?.as_u64()?;
            if last.is_none_or(|(n, _)| number > n) {
                last = Some((number, a));
            }
        }
        if let Some((attempt, a)) = last {
            out.push(Latest {
                root: root.to_string(),
                project: project.to_string(),
                run: id.to_string(),
                attempt,
                started: a
                    .get("startedAt")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
    }
    Some(out)
}

/// The `reviews` member: the runs whose latest attempt started last, at most
/// [`MAX_READ`] of them read, and an entry for each that waits for a person or
/// whose review cannot be read.
pub(crate) fn reviews(reader: &dyn Reader, mut runs: Vec<Latest>) -> Value {
    // Every time is this binary's own UTC form, whose text orders as time
    // does. A run with no recorded start comes after every run with one.
    runs.sort_by(|a, b| {
        (Reverse(&a.started), &a.project, Reverse(&a.run)).cmp(&(
            Reverse(&b.started),
            &b.project,
            Reverse(&b.run),
        ))
    });
    let entries = runs
        .iter()
        .take(MAX_READ)
        .filter_map(|r| {
            let show = reader.report(&["review", "show", &r.root, &r.run]);
            entry(r, show)
        })
        .map(|mut e| {
            state::scrub(&mut e);
            e
        })
        .collect();
    Value::Array(fit(entries))
}

/// One run's entry, or none where its review waits for no person.
fn entry(r: &Latest, show: Result<Value, Reason>) -> Option<Value> {
    let unread = |reason: &str| {
        json!({
            "project": r.project, "run": r.run, "attempt": r.attempt, "next": absent(reason),
        })
    };
    let show = match show {
        Ok(show) => show,
        Err(reason) => return Some(unread(reason)),
    };
    let Some(next) = show.get("next").and_then(Value::as_str) else {
        return Some(unread(NOT_REPORTED));
    };
    if !matches!(next, "decide" | "operator") {
        return None;
    }
    let member = |key: &str| show.get(key).unwrap_or(&Value::Null);
    let mut e = json!({
        "project": r.project,
        "run": r.run,
        "attempt": number(member("attempt")),
        "next": next,
        "acceptance": acceptance(&show),
        "candidate": candidate(&show),
        "checks": checks(&show).map_or_else(|| absent(NOT_REPORTED), Value::Array),
        "findings": match findings(&show) {
            Some(f) if f.len() > MAX_FINDINGS => absent(TOO_MANY),
            Some(f) => Value::Array(f),
            None => absent(NOT_REPORTED),
        },
        "tamper": word(member("tamper")),
        "verdictsDigest": digest_or_none(member("verdictsDigest")),
        "authorityPaths": show
            .pointer("/acceptance/authorityPaths")
            .and_then(Value::as_array)
            .map_or_else(|| absent(NOT_REPORTED), |paths| json!(paths.len())),
        "decision": decision(&show),
        "delivery": word(show.pointer("/delivery/state").unwrap_or(&Value::Null)),
    });
    if let Some(reason) = show.get("nextReason") {
        e["nextReason"] = word(reason);
    }
    Some(e)
}

fn number(v: &Value) -> Value {
    v.as_u64()
        .map_or_else(|| absent(NOT_REPORTED), |n| json!(n))
}

/// Whether `s` is `[A-Za-z0-9_.:-]{1,64}`: a word, an id or a digest, and
/// never prose or a path.
fn is_plain(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}

/// A closed word, an id or an object id as answered; anything else is absent,
/// so no text can take its place.
fn word(v: &Value) -> Value {
    match v.as_str() {
        Some(s) if is_plain(s) => json!(s),
        _ => absent(NOT_REPORTED),
    }
}

fn digest(v: &Value) -> Value {
    match v.as_str() {
        Some(s) if is_hex64(s) => json!(s),
        _ => absent(NOT_REPORTED),
    }
}

fn digest_or_none(v: &Value) -> Value {
    if v == "none" {
        json!("none")
    } else {
        digest(v)
    }
}

fn acceptance(show: &Value) -> Value {
    match show.get("acceptance") {
        Some(Value::String(s)) if s == "not-recorded" => json!("none"),
        Some(a @ Value::Object(_)) => json!({
            "id": word(&a["id"]),
            "digest": digest(&a["digest"]),
            "word": word(&a["word"]),
            "stale": a["stale"].as_bool().map_or_else(|| absent(NOT_REPORTED), Value::Bool),
        }),
        _ => absent(NOT_REPORTED),
    }
}

/// `none` where there is no candidate or its reference is gone: a card is
/// matched by the candidate, and neither can be landed. That is what an answer
/// says with `null`. One with no `branchHead` at all has not said it, and
/// section 3.3 rule 1 decides: "A member the answer lacks is `{ "absent":
/// "<reason>" }`. It is never guessed."
fn candidate(show: &Value) -> Value {
    match show.get("candidate") {
        Some(Value::Null) => json!("none"),
        Some(c @ Value::Object(_)) => match c.get("branchHead") {
            Some(Value::Null) => json!("none"),
            head => json!({
                "identity": word(&c["identity"]),
                "tree": word(&c["tree"]),
                "head": word(head.unwrap_or(&Value::Null)),
            }),
        },
        _ => absent(NOT_REPORTED),
    }
}

/// A check's name, or `withheld` for one that is no plain name.
fn check_name(v: &Value) -> Option<&str> {
    v.as_str().map(|s| if is_plain(s) { s } else { WITHHELD })
}

/// Every check, or `None` where the answer does not list them whole.
fn checks(show: &Value) -> Option<Vec<Value>> {
    show.get("reviewList")?
        .as_array()?
        .iter()
        .map(|c| {
            let state = c.get("state")?.as_str().filter(|s| is_plain(s))?;
            Some(json!({ "name": check_name(c.get("name")?)?, "state": state }))
        })
        .collect()
}

/// Every finding of a verdict that counts or holds, or `None` where the
/// answer does not list them whole.
fn findings(show: &Value) -> Option<Vec<Value>> {
    let mut out = Vec::new();
    for verdict in show.get("verdicts")?.as_array()? {
        match verdict.get("standing")?.as_str()? {
            "counted" | "holds" => {}
            "superseded" => continue,
            _ => return None,
        }
        let check = check_name(verdict.get("check")?)?;
        for f in verdict.get("findings")?.as_array()? {
            let plain = |key: &str| f.get(key)?.as_str().filter(|s| is_plain(s));
            out.push(json!({ "id": plain("id")?, "severity": plain("severity")?, "check": check }));
        }
    }
    Some(out)
}

fn decision(show: &Value) -> Value {
    match show.get("decision") {
        Some(Value::Null) => json!("none"),
        Some(d @ Value::Object(_)) => json!({
            "digest": digest(&d["digest"]),
            "value": word(&d["value"]),
            "by": match d.pointer("/by/kind").and_then(Value::as_str) {
                Some("operator") => json!({
                    "kind": "operator",
                    "name": d
                        .pointer("/by/name")
                        .and_then(Value::as_str)
                        .filter(|n| is_disclosed(n))
                        .unwrap_or(WITHHELD),
                }),
                Some("policy") => json!({ "kind": "policy" }),
                _ => absent(NOT_REPORTED),
            },
        }),
        _ => absent(NOT_REPORTED),
    }
}

/// An operator's name that is sent: 1 to 254 bytes of printable ASCII that do
/// not read as a path.
fn is_disclosed(name: &str) -> bool {
    (1..=254).contains(&name.len())
        && name.bytes().all(|b| (0x20..=0x7e).contains(&b))
        && !is_absolute_path(name)
}

fn size(v: &Value) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

/// Keep the member within [`MAX_BYTES`]: findings, then checks, are absent as
/// `too-many`, from the largest entry down; then whole entries are left out,
/// the last first. No list is ever cut.
fn fit(mut entries: Vec<Value>) -> Vec<Value> {
    // The brackets, and a comma between two entries.
    let total = |entries: &[Value]| {
        2 + entries.iter().map(size).sum::<usize>() + entries.len().saturating_sub(1)
    };
    for list in ["findings", "checks"] {
        while total(&entries) > MAX_BYTES {
            let largest = entries
                .iter_mut()
                .filter(|e| e[list].as_array().is_some_and(|l| !l.is_empty()))
                .max_by_key(|e| size(e));
            let Some(entry) = largest else { break };
            entry[list] = absent(TOO_MANY);
        }
    }
    while total(&entries) > MAX_BYTES {
        entries.pop();
    }
    entries
}

/// Whether a relayed land may go on over this review (section 3.4 rule 3): no
/// finding is listed, every check is returned, one beside acceptance is
/// listed, and the tamper answer is clean. What the answer does not say is not
/// clear.
pub(crate) fn is_clear(show: &Value) -> bool {
    let (Some(findings), Some(checks)) = (findings(show), checks(show)) else {
        return false;
    };
    findings.is_empty()
        && checks.iter().all(|c| c["state"] == "returned")
        && checks.iter().any(|c| c["name"] != ACCEPTANCE)
        && show.get("tamper").is_some_and(|t| t == "clean")
}
