//! `act verify` (spec 172 section 3.7): whether the record of an act the cell
//! took admits a reason `ci-gate` needs the owner for.
//!
//! The rule is [`statecraft_envelope::cell_act`]'s. The verb reads the record
//! file and the policy file it is given and nothing else: no repository,
//! network, clock or product home. The subject values are operands, because
//! the gate computes them from the two trees and never takes them from the
//! record. A ratification's `head` is answered back, so the gate can check
//! that commit against the base branch it holds.

use serde_json::{Value, json};
use statecraft_envelope::cell_act::{self, Pins, Reason, Refused};
use statecraft_host::relay::{self, ActFileError};
use std::path::Path;

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use crate::trust::{Opts, parse_opts, read_input, refused, require};

/// `act verify`'s usage line.
pub const USAGE: &str = "usage: act verify <record> --policy <policy.json> --reason <reason> \
     with, for ratification or completion, --spec <spec-id> --digest <sha256>; \
     for authority-change, --tree <format>:<oid>; \
     for unanswered-findings, --tree <format>:<oid> --base <branch> --content <sha256> \
     --verdict <sha256> --findings <sha256>";

const OPERANDS: [&str; 7] = [
    "spec", "digest", "tree", "base", "content", "verdict", "findings",
];

/// The reason and the operands its row of section 3.5 names, and no other.
fn reason(o: &Opts) -> Result<Reason, String> {
    let word = o.get("reason").unwrap_or_default();
    let needs: &[&str] = match word {
        "ratification" | "completion" => &["spec", "digest"],
        "authority-change" => &["tree"],
        "unanswered-findings" => &["tree", "base", "content", "verdict", "findings"],
        _ => return Err(format!("--reason {word} is not a reason\n{USAGE}")),
    };
    require(o, needs, USAGE)?;
    if let Some(extra) = OPERANDS
        .iter()
        .find(|k| o.get(k).is_some() && !needs.contains(k))
    {
        return Err(format!("--reason {word} takes no --{extra}\n{USAGE}"));
    }
    let text = |k: &str| o.get(k).unwrap_or_default().to_string();
    let digest = |k: &str| {
        Some(text(k))
            .filter(|d| cell_act::is_digest(d))
            .ok_or_else(|| format!("--{k} is not 64 lowercase hex digits\n{USAGE}"))
    };
    let tree = || {
        cell_act::git_oid(&text("tree"))
            .ok_or_else(|| format!("--tree is not sha1: or sha256: and an object id\n{USAGE}"))
    };
    Ok(match word {
        "ratification" => Reason::Ratification {
            spec: text("spec"),
            digest: digest("digest")?,
        },
        "completion" => Reason::Completion {
            spec: text("spec"),
            digest: digest("digest")?,
        },
        "authority-change" => Reason::AuthorityChange { tree: tree()? },
        _ => Reason::UnansweredFindings {
            tree: tree()?,
            base: text("base"),
            content: digest("content")?,
            verdict: digest("verdict")?,
            findings: digest("findings")?,
        },
    })
}

/// The credentials the policy file pins, or the refusal to answer.
fn pins(path: &Path) -> Result<Pins, Answer<Value>> {
    let bytes = read_input(path, "--policy")?;
    let policy: Value = serde_json::from_slice(&bytes).map_err(|e| {
        refused(
            ErrorKind::Schema,
            format!("--policy is not JSON: {e}"),
            Value::Null,
        )
    })?;
    let declared = policy
        .get("parameters")
        .and_then(|p| p.get("cellActs"))
        .ok_or_else(|| {
            refused(
                ErrorKind::Refused,
                "the policy declares no cellActs (governance.cell_acts)",
                Value::Null,
            )
        })?;
    Pins::parse(declared).map_err(|why| {
        refused(
            ErrorKind::Schema,
            format!("the policy's cellActs does not read: {why}"),
            Value::Null,
        )
    })
}

fn not_admitted(word: &str, act: Value, why: &Refused) -> Answer<Value> {
    Answer::new(
        json!({
            "outcome": "not-admitted",
            "reason": word,
            "act": act,
            "check": why.word,
            "detail": why.detail,
        }),
        Exit::Finding,
        format!("not admitted for {word}: {}: {}\n", why.word, why.detail),
    )
}

/// `act verify <record> --policy <policy> --reason <reason> ...`: exit 0
/// admitted, 1 not admitted, 2 a policy that pins nothing readable or a file
/// that cannot be read.
///
/// # Errors
///
/// The usage message for operands that name no question.
pub fn execute(rest: &[String]) -> Result<Answer<Value>, String> {
    let (record, options) = match rest.split_first() {
        Some((r, options)) if !r.is_empty() && !r.starts_with("--") => (Path::new(r), options),
        _ => return Err(USAGE.to_string()),
    };
    let mut valued = vec!["policy", "reason"];
    valued.extend(OPERANDS);
    let o = parse_opts(options, &valued, &[], USAGE)?;
    require(&o, &["policy", "reason"], USAGE)?;
    let reason = reason(&o)?;
    let word = o.get("reason").unwrap_or_default();

    let pins = match pins(&o.path("policy").unwrap_or_default()) {
        Ok(p) => p,
        Err(answer) => return Ok(answer),
    };
    let bytes = match read_input(record, "the record") {
        Ok(b) => b,
        Err(answer) => return Ok(answer),
    };
    let (act, record) = match relay::read_act_file(&bytes) {
        Ok(read) => read,
        Err(e) => {
            let why = match e {
                ActFileError::NoRecord => Refused {
                    word: "signature-unavailable",
                    detail: "the file carries an act and no human-act record".into(),
                },
                ActFileError::Invalid => Refused {
                    word: "signature-invalid",
                    detail: "the file is not an act and its human-act record".into(),
                },
            };
            return Ok(not_admitted(word, Value::Null, &why));
        }
    };
    let id = act.id.to_hex();
    Ok(match cell_act::verify(&act, &record, &pins, &reason) {
        Ok(admitted) => Answer::new(
            json!({
                "outcome": "admitted",
                "reason": word,
                "act": id,
                "credential": hex::encode(&admitted.credential),
                "head": admitted.head,
                "carried": admitted.carried,
            }),
            Exit::Ok,
            format!("admitted for {word} by act {id}\n"),
        ),
        Err(why) => not_admitted(word, json!(id), &why),
    })
}
