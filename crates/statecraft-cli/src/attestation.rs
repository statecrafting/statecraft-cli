//! One attempt's recorded evidence as deterministic in-toto Statements (spec 165).

use crate::application::{Context, Response, Usage, failed, registered};
use crate::exit::Exit;
use crate::render::Answer;
use serde_json::{Value, json};
use statecraft_environment::digest::digest_bytes;
use statecraft_run::record::{Chain, Entry, Kind, RecordError};
use statecraft_run::review::{self, Acceptance, Recorded};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The owner names this domain (spec 165 section 3.3).
pub const PREDICATE_DOMAIN: Option<&str> = None;
/// The verb's operands.
pub const USAGE: &str = "usage: run export --attestation <path> <run-id> --attempt <n> --out <file> [--include-unaccepted] [--name-repository]";

/// Projection choices; no environmental inputs are read by the projector.
pub struct Options<'a> {
    /// Domain chosen by the caller.
    pub domain: &'a str,
    /// Permit an acceptance word other than accepted.
    pub include_unaccepted: bool,
    /// Include the recorded repository owner/name in the decision.
    pub name_repository: bool,
}

/// A refusal with a closed reason and an explanation containing no secret value.
#[derive(Debug)]
pub struct Refusal {
    /// Machine-readable reason.
    pub reason: &'static str,
    /// Explanation.
    pub detail: String,
}

fn refuse(reason: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        reason,
        detail: detail.into(),
    }
}

/// Parsed command operands.
pub struct Operands {
    /// Registered target.
    pub path: PathBuf,
    /// Run identity.
    pub run_id: String,
    /// Attempt number.
    pub attempt: u32,
    /// Destination.
    pub out: PathBuf,
    /// Export despite an acceptance word other than accepted.
    pub include_unaccepted: bool,
    /// Include recorded repository identity.
    pub name_repository: bool,
}

/// Read flags in any order, refusing incompatible export formats.
pub fn parse(rest: &[String], absolute: impl Fn(&str) -> PathBuf) -> Result<Operands, Usage> {
    let usage = || Usage(USAGE.into());
    let (mut attestation, mut include, mut name) = (false, false, false);
    let (mut attempt, mut out) = (None, None);
    let mut positional = Vec::new();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--attestation" => attestation = true,
            "--include-unaccepted" => include = true,
            "--name-repository" => name = true,
            "--attempt" => {
                attempt = Some(
                    words
                        .next()
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| *n > 0)
                        .ok_or_else(usage)?,
                )
            }
            "--out" => out = Some(words.next().ok_or_else(usage)?),
            flag if flag.starts_with("--") => return Err(usage()),
            _ => positional.push(word),
        }
    }
    match (attestation, positional.as_slice(), attempt, out) {
        (true, [path, run_id], Some(attempt), Some(out)) => Ok(Operands {
            path: absolute(path),
            run_id: (*run_id).clone(),
            attempt,
            out: absolute(out),
            include_unaccepted: include,
            name_repository: name,
        }),
        _ => Err(usage()),
    }
}

fn eligible(fold: &review::Fold, n: u32, include: bool) -> Result<&Recorded<Acceptance>, Refusal> {
    let acceptance = fold.acceptance(n);
    if !include && !acceptance.is_some_and(|a| a.detail.word == "accepted") {
        return Err(refuse(
            "not-accepted",
            "the attempt's acceptance does not read accepted",
        ));
    }
    acceptance
        .filter(|a| a.detail.candidate.is_some() && a.detail.tree.is_some())
        .ok_or_else(|| {
            refuse(
                "no-candidate",
                "the acceptance records no candidate commit and tree",
            )
        })
}

/// Validate the target and destination, then export without appending any records.
#[must_use]
pub fn export(ctx: &Context<'_>, operands: &Operands) -> Response {
    let root = match registered(ctx.registry, &operands.path) {
        Ok(root) => root,
        Err(answer) => return answer,
    };
    let chain = match Chain::read(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e @ RecordError::BrokenChain { .. }) => {
            return crate::decision::refused("chain-does-not-verify", e.to_string());
        }
        Err(e) => return failed(&e.to_string()),
    };
    let run_id = &operands.run_id;
    let n = operands.attempt;
    let Some(run) = statecraft_run::session::runs(&chain)
        .into_iter()
        .find(|r| r.id == *run_id)
    else {
        return crate::slice::no_such_run_answer(run_id).erase();
    };
    if !run.attempts.iter().any(|a| a.number == n) {
        return crate::decision::refused(
            "no-such-attempt",
            format!("run {run_id} has no attempt {n}"),
        );
    }
    if let Err(e) = eligible(
        &review::fold(&chain, run_id),
        n,
        operands.include_unaccepted,
    ) {
        return crate::decision::refused(e.reason, e.detail);
    }
    let workspace = statecraft_run::workspace::workspace_path(&root, run_id);
    let canonical = workspace.canonicalize().ok();
    if let Err(answer) =
        crate::trajectory::validate_out(&operands.out, &[&workspace], canonical.as_deref())
    {
        return answer;
    }
    let Some(domain) = PREDICATE_DOMAIN else {
        return crate::decision::refused(
            "predicate-domain-unnamed",
            "the owner has not named the predicate domain",
        );
    };
    let options = Options {
        domain,
        include_unaccepted: operands.include_unaccepted,
        name_repository: operands.name_repository,
    };
    let bytes = match crate::trajectory::with_known_secrets(ctx.home, |known, _| {
        project(&chain, run_id, n, &options, known)
    }) {
        Ok(bytes) => bytes,
        Err(e) => return crate::decision::refused(e.reason, e.detail),
    };
    let statements: Vec<Value> = bytes.split(|b| *b == b'\n').filter(|line| !line.is_empty()).filter_map(|line| {
        let statement: Value = serde_json::from_slice(line).ok()?;
        Some(json!({"predicateType": statement["predicateType"], "digest": format!("sha256:{}", digest_bytes(line))}))
    }).collect();
    if let Err(answer) =
        crate::trajectory::write_new(&operands.out, &[&workspace], canonical.as_deref(), &bytes)
    {
        return answer;
    }
    Answer::new(
        json!({"exported": {
            "runId": run_id, "attempt": n, "out": operands.out.display().to_string(),
            "bytes": bytes.len(), "sha256": digest_bytes(&bytes), "statements": statements,
        }}),
        Exit::Ok,
        format!(
            "exported attempt {n} of {run_id} to {}\n",
            operands.out.display()
        ),
    )
}

struct Sources<'a> {
    chain: &'a Chain,
    entries: Vec<(usize, Entry)>,
}

impl Sources<'_> {
    fn position(&self, subject: &str, id: &str) -> Result<usize, Refusal> {
        self.entries
            .iter()
            .find(|(_, e)| e.kind == Kind::Evidence && e.subject == subject && e.detail["id"] == id)
            .map(|(p, _)| *p)
            .ok_or_else(|| {
                refuse(
                    "record-not-found",
                    "a projected record has no ledger source",
                )
            })
    }

    fn hashes(&self, positions: &BTreeSet<usize>) -> Value {
        json!(
            positions
                .iter()
                .map(|p| &self.chain.records()[*p].record_hash)
                .collect::<Vec<_>>()
        )
    }
}

fn copy_string(out: &mut Value, key: &str, value: &Value) {
    if let Some(value) = value.as_str() {
        out[key] = json!(value);
    }
}

fn statement(subject: &Value, predicate_type: &str, predicate: Value) -> Value {
    json!({"_type": "https://in-toto.io/Statement/v1", "subject": subject,
        "predicateType": predicate_type, "predicate": predicate})
}

fn encode(statements: Vec<Value>, known: &[(&str, &str)]) -> Result<Vec<u8>, Refusal> {
    let mut bytes = Vec::new();
    for mut statement in statements {
        // Explicit recursion also handles serde_json builds using preserve_order.
        statement.sort_all_objects();
        serde_json::to_writer(&mut bytes, &statement).map_err(|_| {
            refuse(
                "projection-unreadable",
                "the statement could not be encoded",
            )
        })?;
        bytes.push(b'\n');
    }
    for (name, secret) in known {
        if !secret.is_empty() && bytes.windows(secret.len()).any(|w| w == secret.as_bytes()) {
            return Err(refuse(
                "secret-in-export",
                format!("known secret {name} appears in the projection"),
            ));
        }
    }
    Ok(bytes)
}

/// Project only allowlisted record members. This function reads no files or clock.
pub fn project(
    chain: &Chain,
    run_id: &str,
    attempt: u32,
    options: &Options<'_>,
    known: &[(&str, &str)],
) -> Result<Vec<u8>, Refusal> {
    let fold = review::fold(chain, run_id);
    let acceptance = eligible(&fold, attempt, options.include_unaccepted)?;
    let a = &acceptance.detail;
    let sources = Sources {
        chain,
        entries: chain
            .positioned_entries()
            .into_iter()
            .filter(|(_, e)| e.run_id == run_id)
            .collect(),
    };
    let ap = sources.position(review::ACCEPTANCE_SUBJECT, &acceptance.id)?;
    let subject = json!([
        {"name": "candidate", "digest": {"gitCommit": a.candidate}},
        {"name": "candidate-tree", "digest": {"gitTree": a.tree}},
    ]);
    let uri = |kind: &str| format!("https://{}/attestation/{kind}/v1", options.domain);
    let mut refs = BTreeSet::from([ap]);
    let mut params = json!({"specId": statecraft_run::spec_return::spec_of_run(chain, run_id)});
    // spec_of_run reads the first run intent, including a revision's spec binding.
    if let Some((p, _)) = sources.entries.iter().find(|(_, e)| {
        e.kind == Kind::Intent && e.subject == statecraft_run::session::INTENT_SUBJECT
    }) {
        refs.insert(*p);
    }
    let mut metadata = json!({"invocationId": format!("{run_id}/{attempt}")});
    let mut dependencies = vec![json!({"name": "base", "digest": {"gitCommit": a.base}})];
    if let Some((p, intent)) = sources.entries.iter().find(|(_, e)| {
        e.attempt == attempt
            && e.kind == Kind::Intent
            && e.subject == statecraft_run::session::INTENT_SUBJECT
    }) {
        refs.insert(*p);
        metadata["startedOn"] = json!(chain.records()[*p].timestamp);
        copy_string(
            &mut params,
            "contractDigest",
            &intent.detail["contract"]["digest"],
        );
        copy_string(
            &mut params,
            "workOrderDigest",
            &intent.detail[statecraft_run::work_order::INTENT_KEY]["digest"],
        );
        if let Some(base) = intent.detail["baseCommit"].as_str() {
            dependencies[0]["digest"]["gitCommit"] = json!(base);
        }
    }
    // No current intent or work-order member records a harness identity.
    if let Some((p, _)) = sources.entries.iter().rfind(|(_, e)| {
        e.attempt == attempt
            && e.kind == Kind::Outcome
            && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    }) {
        refs.insert(*p);
        metadata["finishedOn"] = json!(chain.records()[*p].timestamp);
    }
    let provenance = json!({
        "buildDefinition": {"buildType": uri("build"), "externalParameters": params, "resolvedDependencies": dependencies},
        "runDetails": {"builder": {"id": format!("https://{}/attestation/builder/statecraft-cli/{}", options.domain, env!("CARGO_PKG_VERSION"))}, "metadata": metadata},
        "records": sources.hashes(&refs),
    });
    let mut contract = json!({});
    for key in ["boundDigest", "nowDigest"] {
        copy_string(&mut contract, key, &a.contract[key]);
    }
    if let Some(
        word @ ("current" | "changed" | "withdrawn" | "missing" | "stale" | "not-recorded"),
    ) = a.contract["word"].as_str()
    {
        contract["word"] = json!(word);
    }
    let mut accepted = json!({"word": a.word, "base": a.base, "contract": contract, "records": sources.hashes(&BTreeSet::from([ap]))});
    if let Some(d) = &a.policy_digest {
        accepted["policyDigest"] = json!(d);
    }
    if let Some(d) = &a.receipt_digest {
        accepted["receiptDigest"] = json!(d);
    }
    let mut statements = vec![
        statement(&subject, "https://slsa.dev/provenance/v1", provenance),
        statement(&subject, &uri("acceptance"), accepted),
    ];
    for (verdict, standing) in fold
        .verdicts
        .iter()
        .filter(|v| v.attempt == attempt)
        .zip(fold.standings(attempt))
    {
        let v = &verdict.detail;
        let p = sources.position(review::VERDICT_SUBJECT, &verdict.id)?;
        let mut predicate = json!({"check": v.check, "slot": v.slot, "verdict": v.verdict.verdict,
            "standing": if standing.counts { "counted" } else { "superseded" },
            "findings": v.verdict.findings.iter().map(|f| json!({"id": f.id, "severity": f.severity})).collect::<Vec<_>>(),
            "records": sources.hashes(&BTreeSet::from([ap, p])),
        });
        if let Some(reason) = v.verdict.reason {
            predicate["noVerdictReason"] = json!(reason);
        }
        if let Some(independence) = v.independence {
            predicate["independence"] = json!(independence);
        }
        statements.push(statement(&subject, &uri("review-verdict"), predicate));
    }
    if let Some(decision) = fold.decision(attempt) {
        use statecraft_review::decision::{Decider, Disposition};
        let d = &decision.detail;
        let mut refs = BTreeSet::from([
            ap,
            sources.position(review::DECISION_SUBJECT, &decision.id)?,
        ]);
        let mut considered = Vec::new();
        for v in &d.considered {
            let p = sources.position(review::VERDICT_SUBJECT, &v.verdict)?;
            refs.insert(p);
            considered.push(chain.records()[p].record_hash.clone());
        }
        let mut predicate = json!({"value": d.value, "verdictsConsidered": considered,
            "findings": d.findings.iter().map(|f| {
                // The decision record's own closed word: a finding the
                // policy does not count as blocking is neither carried nor
                // waived, and dropping it would hide that it was found.
                let disposition = match f.disposition {
                    Disposition::Waived => "waived",
                    Disposition::Carried => "carried",
                    Disposition::NotBlocking => "not-blocking",
                };
                json!({"id": f.finding.id, "disposition": disposition})
            }).collect::<Vec<_>>()});
        match &d.by {
            Decider::Operator { .. } => predicate["by"] = json!("operator"),
            Decider::Policy { digest, .. } => {
                predicate["by"] = json!("policy");
                predicate["policyDigest"] = json!(digest);
            }
        }
        let mut merge = json!({});
        let repository = fold.deliveries.iter().rev().find_map(|delivery| {
            let name = delivery.detail.facts.get("repository")?.as_str()?;
            repository_name(name).then_some((&delivery.id, name))
        });
        for delivery in fold
            .deliveries
            .iter()
            .filter(|v| v.attempt == attempt && Some(&v.detail.candidate) == a.candidate.as_ref())
        {
            let facts = &delivery.detail.facts;
            let p = sources.position(review::DELIVERY_SUBJECT, &delivery.id)?;
            let mut used = false;
            if matches!(delivery.detail.state.as_str(), "done" | "merged") {
                if let Some(n) = facts.get("number").and_then(Value::as_u64) {
                    merge["pullRequest"] = json!(n);
                    used = true;
                }
                for key in ["head", "mergeCommit"] {
                    if let Some(value) = facts.get(key).and_then(Value::as_str) {
                        merge[key] = json!(value);
                        used = true;
                    }
                }
            }
            if used {
                refs.insert(p);
            }
        }
        if merge.as_object().is_some_and(|m| !m.is_empty()) {
            predicate["merge"] = merge;
        }
        // These optional facts must be recorded for this run, never read live.
        for (p, e) in &sources.entries {
            for key in ["admissionPolicyDigest", "rootSetDigest"] {
                if let Some(value) = e.detail.get(key).and_then(Value::as_str) {
                    predicate[key] = json!(value);
                    refs.insert(*p);
                }
            }
        }
        if options.name_repository {
            let (id, name) = repository.ok_or_else(|| {
                refuse(
                    "repository-not-recorded",
                    "the run records no repository owner/name",
                )
            })?;
            predicate["repository"] = json!(name);
            refs.insert(sources.position(review::DELIVERY_SUBJECT, id)?);
        }
        predicate["records"] = sources.hashes(&refs);
        statements.push(statement(&subject, &uri("decision"), predicate));
    } else if options.name_repository {
        return Err(refuse(
            "repository-not-recorded",
            "no decision in force can carry a recorded repository",
        ));
    }
    encode(statements, known)
}

fn repository_name(value: &str) -> bool {
    let parts: Vec<_> = value.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attestation_export_has_no_signature_material_and_rejects_both_formats() {
        let bytes = encode(
            vec![statement(
                &json!([]),
                "https://slsa.dev/provenance/v1",
                json!({"records": []}),
            )],
            &[],
        )
        .unwrap();
        let text = String::from_utf8(bytes).unwrap().to_lowercase();
        for forbidden in ["sigstore", "dsse", "signature"] {
            assert!(!text.contains(forbidden));
        }
        let words = [
            "--attestation",
            "--trajectory",
            "/t",
            "run",
            "--attempt",
            "1",
            "--out",
            "/o",
        ]
        .map(String::from);
        assert!(parse(&words, |p| PathBuf::from(p)).is_err());
    }
}
