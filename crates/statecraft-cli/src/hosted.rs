//! The hosted verbs (spec 038): `hosted login`, `hosted logout`, `hosted
//! submit` and `hosted decision`, against the one cell a project's committed
//! `.statecraft/hosted.json` names; and spec 123's `hosted submit-records`,
//! which sends a repository's run-record records to that same cell.
//!
//! The HTTP, the grant and the credential custody are `statecraft-hosted`'s;
//! the offline bundle reader is the envelope crate's. What lives here is the
//! binding: options, the project's declaration, the receipt an `accept`
//! answered, the runtime record of a submission, and the answer. No token
//! reaches an answer, a message or a file this module writes, and no verb here
//! approves, merges or dispatches anything.

use serde_json::{Value, json};
use statecraft_envelope::bundle::{
    AdmissionCheck, DecisionBundle, DelegatedEntry, HostAnchor, HostReading, HostRecord,
    POLICY_SUPERSEDED, verify_with,
};
use statecraft_envelope::dimensions::AdmissionPolicy;
use statecraft_envelope::issuer::{
    RootSetDocument, RootSetPin, RootSetV2, admit_pinned, strict_hash,
};
use statecraft_envelope::reference::Reference;
use statecraft_envelope::value::PORTABLE_MAX;
use statecraft_environment::registry::Registry;
use statecraft_hosted::api::{self, Retrieved};
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::declaration::Declaration;
use statecraft_hosted::discovery::discover;
use statecraft_hosted::grant::{self, Revocation};
use statecraft_hosted::http::Http;
use statecraft_hosted::registration::Unregistered;
use statecraft_hosted::{Clock, Error as HostedError, Origin, SystemClock};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::attempt_chain::{AttemptChain, RunChains, Stop};
use crate::delegated::no_block_answer;
use crate::exit::Exit;
use crate::record_submission;
use crate::render::{Answer, ErrorKind};
use crate::trust::{Opts, envelope_refusal, number, parse_opts, read_input, refused, require};

/// What a hosted verb returns: an answer, or a usage message.
pub type Outcome = Result<Answer<Value>, String>;

/// `hosted login`'s usage line.
pub const LOGIN_USAGE: &str = "usage: hosted login <path> [--cell <origin>]";
/// `hosted logout`'s usage line.
pub const LOGOUT_USAGE: &str = "usage: hosted logout <path> [--cell <origin>]";
/// `hosted submit`'s usage line.
pub const SUBMIT_USAGE: &str =
    "usage: hosted submit <path> --receipt <accept-answer.json> [--plan]";
/// `hosted decision`'s usage line.
pub const DECISION_USAGE: &str = "usage: hosted decision <path> --revision <revision-id> \
     --root-set <pinned.json> --pin-version <n> --pin-digest <hex> \
     [--policy <admission-policy.json>] [--scope <scope>] [--tenant <tenant>]";

/// The evidence type a receipt is submitted under.
pub const RECEIPT_TYPE: &str = "statecraft-cli/receipt";
/// Where a project's submissions are recorded: runtime state, not committed.
pub const SUBMISSIONS: &str = ".statecraft/state/hosted/submissions.jsonl";

fn options(
    rest: &[String],
    valued: &[&str],
    flags: &[&str],
    usage: &str,
) -> Result<(PathBuf, Opts), String> {
    let args: Vec<String> = rest
        .iter()
        .filter(|a| a.as_str() != "--json")
        .cloned()
        .collect();
    let Some(first) = args.first().filter(|a| !a.starts_with("--")) else {
        return Err(format!("a project path is required\n{usage}"));
    };
    let o = parse_opts(&args[1..], valued, flags, usage)?;
    Ok((PathBuf::from(first), o))
}

/// A hosted refusal or failure, as an answer.
fn hosted(e: &HostedError) -> Answer<Value> {
    let details = match e {
        HostedError::Unregistered(answer) => unregistered(answer),
        _ => json!({}),
    };
    match e.exit_code() {
        4 => Answer::new(details, Exit::Failed, e.to_string()).with_kind(ErrorKind::Io),
        _ => Answer::new(details, Exit::Refused, e.to_string()).with_kind(ErrorKind::Refused),
    }
}

/// The details of a refused or failed registration (spec 155 section 3.2):
/// its status, and the cell's word and class where the word is a listed one.
fn unregistered(answer: &Unregistered) -> Value {
    let mut details = json!({ "status": answer.status });
    if let Some(reason) = &answer.reason {
        details["reason"] = json!(reason.word);
        details["class"] = json!(reason.class.as_str());
        if let Some(detail) = &reason.detail {
            details["detail"] = json!(detail);
        }
    }
    details
}

/// The project's declaration, with `--cell` replacing the origin only.
fn declaration(root: &Path, o: &Opts) -> Result<Declaration, Answer<Value>> {
    let mut d = Declaration::read(root).map_err(|e| hosted(&e))?;
    if let Some(cell) = o.get("cell") {
        d.cell = Origin::parse(cell).map_err(|e| hosted(&e))?;
    }
    Ok(d)
}

/// The held credential, renewed late if it has expired (section 3.3).
pub(crate) fn credential(
    home: &Path,
    http: &Http,
    d: &Declaration,
    clock: &dyn Clock,
) -> Result<Credential, HostedError> {
    let store = Store::new(home);
    let held = store
        .load(&d.cell)?
        .ok_or_else(|| HostedError::LoginRequired(d.cell.to_string()))?;
    if clock.now() < held.expires_at() {
        return Ok(held);
    }
    let endpoints = discover(http, &d.cell)?;
    let renewed = grant::refresh(http, &endpoints, &d.cell, &d.client_id, &held, clock)?;
    store.save(&d.cell, &renewed)?;
    Ok(renewed)
}

/// `hosted login <path> [--cell <origin>]`.
pub fn login(home: &Path, rest: &[String]) -> Outcome {
    let (root, o) = options(rest, &["cell"], &[], LOGIN_USAGE)?;
    let d = match declaration(&root, &o) {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let http = Http::new();
    let clock = SystemClock;
    let run = || -> Result<Credential, HostedError> {
        let endpoints = discover(&http, &d.cell)?;
        let start = grant::start(&http, &endpoints, &d.client_id, &d.scopes)?;
        // The person acts now; the answer comes when the grant ends.
        eprintln!(
            "To log in to {}, visit {} and enter the code {}",
            d.cell,
            start
                .verification_uri_complete
                .as_deref()
                .unwrap_or(&start.verification_uri),
            start.user_code
        );
        let c = grant::poll(&http, &endpoints, &d.cell, &d.client_id, &start, &clock)?;
        Store::new(home).save(&d.cell, &c)?;
        Ok(c)
    };
    Ok(match run() {
        Ok(c) => Answer::new(
            json!({
                "cell": d.cell.as_str(),
                "scope": c.scope,
                "expiresAt": c.expires_at(),
                "refreshNotBefore": c.refresh_not_before(),
            }),
            Exit::Ok,
            format!("logged in to {}\n", d.cell),
        ),
        Err(e) => hosted(&e),
    })
}

/// `hosted logout <path> [--cell <origin>]`: revoke, then delete.
pub fn logout(home: &Path, rest: &[String]) -> Outcome {
    let (root, o) = options(rest, &["cell"], &[], LOGOUT_USAGE)?;
    let d = match declaration(&root, &o) {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let store = Store::new(home);
    let held = match store.load(&d.cell) {
        Ok(Some(c)) => c,
        Ok(None) => {
            return Ok(Answer::new(
                json!({"cell": d.cell.as_str(), "held": false}),
                Exit::Ok,
                format!("no credential is held for {}\n", d.cell),
            ));
        }
        Err(e) => return Ok(hosted(&e)),
    };
    let revocation = grant::revoke(&Http::new(), &d.cell, &held);
    if let Err(e) = store.delete(&d.cell) {
        return Ok(hosted(&e));
    }
    let valid_until = held.expires_at().saturating_add(60);
    let (word, summary) = match revocation {
        Revocation::Confirmed => (
            "confirmed".to_string(),
            "the cell confirmed the revocation".to_string(),
        ),
        Revocation::NotConfirmed(status) => (
            "not-confirmed".to_string(),
            format!(
                "the cell answered {status} and did not confirm the revocation; the token stays valid until {valid_until}"
            ),
        ),
        Revocation::Unreachable => (
            "unreachable".to_string(),
            format!(
                "the cell could not be reached; the token stays valid until {valid_until} (its exp plus 60 seconds)"
            ),
        ),
    };
    Ok(Answer::new(
        json!({"cell": d.cell.as_str(), "held": true, "revocation": word, "deleted": true, "validUntil": valid_until}),
        Exit::Ok,
        format!("{summary}; the local credential is deleted\n"),
    ))
}

/// The receipt in a saved `accept --json` answer.
fn receipt_of(bytes: &[u8]) -> Result<statecraft_acceptance::receipt::Receipt, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("not JSON: {e}"))?;
    if v["verb"] != "accept" {
        return Err("it is not an `accept --json` answer".into());
    }
    let report = &v["report"];
    if report["acceptance"] != "accepted" {
        return Err(format!(
            "its acceptance is `{}`, not accepted: there is no receipt",
            report["acceptance"].as_str().unwrap_or("absent")
        ));
    }
    serde_json::from_value(report["receipt"].clone())
        .map_err(|e| format!("its receipt is malformed: {e}"))
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = statecraft_run::trusted_git::command(root)
        .ok()?
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The chain of the attempt a receipt is of and the recorded parent of its
/// candidate, when that attempt was made under a delegation (spec 154 section
/// 3.7). `None` for every other receipt, which is a person's to submit.
fn under_delegation(
    home: &Path,
    root: &Path,
    d: &Declaration,
    receipt: &statecraft_acceptance::receipt::Receipt,
) -> Result<Option<(AttemptChain, String)>, Answer<Value>> {
    let Some((run, attempt)) = receipt
        .attempt
        .rsplit_once('/')
        .and_then(|(run, n)| Some((run, n.parse::<u32>().ok()?)))
    else {
        return Ok(None);
    };
    // Only a delegated run has an id of this form, and its work is never sent
    // as a person's because its delegation could not be read.
    let unknown = |reason: &str, why: String| {
        let why = format!("{why}; {run} was started under a delegation, and nothing was sent");
        has_own_id(run).then(|| crate::decision::refused(reason, why))
    };
    let chain = match statecraft_run::record::Chain::read(home, root) {
        Ok((chain, _)) => chain,
        Err(e) => return unknown("chain-unreadable", e.to_string()).map_or(Ok(None), Err),
    };
    let Some(delegation) = crate::attempt_chain::recorded(&chain, run, attempt) else {
        let why = format!("attempt {attempt} records no delegation here");
        return unknown("delegation-invalid", why).map_or(Ok(None), Err);
    };
    let parent = crate::attempt_chain::parent_of(&chain, run, attempt, &receipt.candidate)?;
    let under = AttemptChain::load(home, root, &chain, d, (run, attempt), &delegation)?;
    Ok(Some((under, parent)))
}

/// Whether a run's id is a spec's with 128 random bits (spec 154 section 3.11).
fn has_own_id(run: &str) -> bool {
    run.rsplit_once('.').is_some_and(|(_, bits)| {
        bits.len() == 32 && bits.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// `hosted submit <path> --receipt <accept-answer.json> [--plan]`.
pub fn submit(
    home: &Path,
    registry: &Registry,
    rest: &[String],
    absolute: impl Fn(&str) -> PathBuf,
) -> Outcome {
    let (root, o) = options(rest, &["receipt", "cell"], &["plan"], SUBMIT_USAGE)?;
    require(&o, &["receipt"], SUBMIT_USAGE)?;
    let d = match declaration(&root, &o) {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let bytes = match read_input(&o.path("receipt").expect("given"), "--receipt") {
        Ok(b) => b,
        Err(a) => return Ok(a),
    };
    let receipt = match receipt_of(&bytes) {
        Ok(r) => r,
        Err(why) => {
            return Ok(refused(
                ErrorKind::Refused,
                format!("no local receipt to submit: --receipt {why}"),
                Value::Null,
            ));
        }
    };
    // Section 3.5 rule 1: a revision this product accepted, in this project.
    let commit = receipt.candidate.clone();
    if git(&root, &["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_none() {
        return Ok(refused(
            ErrorKind::Refused,
            format!(
                "the receipt's candidate {commit} is not a commit in {}",
                root.display()
            ),
            Value::Null,
        ));
    }
    let format =
        git(&root, &["rev-parse", "--show-object-format"]).unwrap_or_else(|| "sha1".into());
    let tree = git(&root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    // The run's record is filed under the registered root. A directory that is
    // registered twice stops a delegated run only: no other needs its record.
    let own_id = |(run, _): (&str, &str)| has_own_id(run);
    let stored = crate::application::stored_or_typed(registry, &absolute(&root.to_string_lossy()));
    let under = match stored {
        Ok(stored) => under_delegation(home, &stored, &d, &receipt),
        Err(answer) if receipt.attempt.rsplit_once('/').is_some_and(own_id) => Err(answer),
        Err(_) => Ok(None),
    };
    let mut under = match under {
        Ok(under) => under,
        Err(answer) => return Ok(answer),
    };
    // The plan previews exactly what registration sends: no base when the
    // receipt names none, except that a delegated revision always names its
    // recorded parent (spec 154 section 3.7).
    let base = match &under {
        Some((_, parent)) => Some(parent.clone()),
        None => Some(receipt.base.clone()).filter(|b| !b.is_empty()),
    };
    let receipt_bytes = serde_json::to_vec(&receipt).expect("a receipt serializes");
    let reference = Reference::over_file_bytes(RECEIPT_TYPE, "1", &receipt_bytes);
    let manifest = json!({
        "submission_version": 1,
        "producer": {"name": "statecraft-cli", "version": env!("CARGO_PKG_VERSION")},
        "artifacts": [reference],
    });
    let mut plan = json!({
        "cell": d.cell.as_str(),
        "repository": d.repository,
        "register": {"format": format, "commit": commit, "tree": tree, "base": base},
        "artifacts": [{"reference": RECEIPT_TYPE, "digest": reference.digest, "length": reference.bytes}],
    });
    if let Some((chain, _)) = &under {
        plan["delegation"] = match chain.plan(&commit, base.as_deref()) {
            Ok(said) => said,
            Err((word, detail)) => return Ok(no_block_answer(&word, &detail)),
        };
    }
    if o.has("plan") {
        let before = match plan["delegation"]["registeredAs"].as_str() {
            Some(revision) => format!("{commit} is registered as {revision}; would"),
            None => format!("would register {commit} with {} and", d.cell),
        };
        let renewed = match plan["delegation"]["renewed"].as_bool() {
            Some(true) => "would renew the attempt's chain first; ",
            _ => "",
        };
        return Ok(Answer::new(
            json!({"plan": plan}),
            Exit::Ok,
            format!(
                "{renewed}{before} submit 1 artifact ({} bytes); nothing was sent\n",
                reference.bytes
            ),
        ));
    }
    let http = Http::new();
    let clock = SystemClock;
    let subject = api::Subject {
        format: &format,
        commit: &commit,
        tree: tree.as_deref(),
        base: base.as_deref(),
    };
    let register = |caller: api::Caller<'_>| {
        api::register_revision(&http, &d.cell, caller, &d.repository, &subject)
    };
    let submit = |caller: api::Caller<'_>, revision: &str| {
        let mut submission = json!({
            "repository": d.repository,
            "revision": revision,
            "manifest": manifest,
        });
        if let api::Caller::Attempt(under) = caller {
            submission["spec"] = under.spec.into();
        }
        let submission = serde_json::to_vec(&submission).expect("serializable");
        api::submit(
            &http,
            &d.cell,
            caller,
            &d.repository,
            revision,
            &submission,
            std::slice::from_ref(&receipt_bytes),
        )
    };
    let sent = match &mut under {
        None => credential(home, &http, &d, &clock)
            .and_then(|c| {
                let registered = register((&c).into())?;
                let submitted = submit((&c).into(), &registered.revision)?;
                Ok((registered, submitted))
            })
            .map_err(Stop::Request),
        Some((chain, _)) => {
            chain
                .register(&commit, base.as_deref(), register)
                .and_then(|registered| {
                    let submitted = chain.send(|caller| submit(caller, &registered.revision))?;
                    Ok((registered, submitted))
                })
        }
    };
    let (registered, submitted) = match sent {
        Ok(v) => v,
        Err(stop) => return Ok(stop.answer(hosted)),
    };
    let mut record = json!({
        "cell": d.cell.as_str(),
        "repository": d.repository,
        "commit": commit,
        "revision": registered.revision,
        "registered": if registered.existed { "existing" } else { "new" },
        "idempotencyKey": submitted.idempotency_key,
        "responseDigest": submitted.response_digest,
    });
    if let Some((chain, _)) = &under {
        record["delegation"] = chain.describe();
    }
    if let Err(e) = append_record(&root, &record) {
        return Ok(Answer::new(
            record,
            Exit::Failed,
            format!("the submission was accepted but could not be recorded: {e}"),
        )
        .with_kind(ErrorKind::Io));
    }
    Ok(Answer::new(
        json!({"submission": record, "answer": submitted.answer}),
        Exit::Ok,
        format!(
            "submitted {commit} to {} as revision {}; admission is not reported here (`hosted decision`)\n",
            d.cell, registered.revision
        ),
    ))
}

fn append_record(root: &Path, record: &Value) -> std::io::Result<()> {
    use std::io::Write;
    let path = root.join(SUBMISSIONS);
    std::fs::create_dir_all(path.parent().expect("a parent"))?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(f, "{record}")
}

/// What `hosted decision` does not establish about a delegated submission
/// (spec 153 section 3.4 rule 4).
const NOT_ESTABLISHED: [&str; 2] = [
    "that the delegation was unrevoked when the submission was made: its facts sit in the \
     platform scope and the submission in the repository's, and the reader orders no entry \
     across scopes; only the cell's online check decides a revocation's effect",
    "that the delegation chain the digest names was valid: the reader checked no chain",
];

/// What is not read of `host_keys` without `--tenant` (spec 204 section 3.6).
const NO_TENANT: &str = "that a tenant's owner enrolled any host key by an act: the bundle carries \
     such enrolments and does not say which tenant owns its repository, so none was read; \
     give --tenant <tenant>";
/// What a reading under such an enrolment cannot show.
const UNSEEN_REVOCATION: &str = "that a host key enrolled by an act is not revoked: a revocation \
     the cell left out of the bundle cannot be seen in it";

/// One host record, as judged (spec 204 section 3.6).
fn host_record_json(r: &HostRecord) -> Value {
    json!({
        "attestation": r.attestation.to_hex(),
        "evidenceType": r.evidence_type,
        "signature": r.signature,
        "issuerTrust": r.issuer_trust,
        "reason": r.reason,
        "anchor": r.anchor.as_ref().map(|a| match a {
            HostAnchor::RootSet(digest) => json!({"kind": "root-set", "digest": digest.to_hex()}),
            HostAnchor::TenantAct { fact, assurance } => json!({
                "kind": "tenant-act",
                "fact": fact.to_hex(),
                "assurance": assurance.as_str(),
            }),
        }),
        "forDelegate": r.for_delegate,
    })
}

fn host_record_text(r: &HostRecord) -> String {
    let word = |v: Value| v.as_str().unwrap_or_default().to_string();
    let mut out = format!(
        "host record {} ({}): signature {}, issuer trust {}",
        r.attestation.to_hex(),
        r.evidence_type,
        word(json!(r.signature)),
        word(json!(r.issuer_trust)),
    );
    if let Some(why) = r.reason {
        out.push_str(&format!(", {why}"));
    }
    match &r.anchor {
        Some(HostAnchor::RootSet(_)) => out.push_str("; key enrolled by the pinned root set"),
        Some(HostAnchor::TenantAct { fact, assurance }) => out.push_str(&format!(
            "; key enrolled by an act ({}), fact {}",
            assurance.as_str(),
            fact.to_hex()
        )),
        None => {}
    }
    match r.for_delegate {
        Some("counts") => out.push_str("; may be evidence for a delegated decision"),
        Some(why) => out.push_str(&format!("; no evidence for a delegated decision: {why}")),
        None => {}
    }
    out.push('\n');
    out
}

/// One record carrying `via`, as recorded; `provider`, `account`, `model`
/// and a registration's `branch` only under `claimed` (spec 153 section 3.4).
fn delegated_json(e: &DelegatedEntry) -> Value {
    let x = &e.via.execution;
    json!({
        "entry": e.entry,
        "actor": {"kind": e.actor.kind.as_str(), "id": e.actor.id},
        "delegation": e.via.delegation,
        "chain": e.via.chain,
        "execution": {
            "repository": x.repository,
            "spec": x.spec,
            "run": x.run,
            "attempt": x.attempt,
            "branchPrefix": x.branch_prefix,
            "host": x.host,
            "hostKey": x.host_key,
        },
        "claimed": {
            "provider": e.via.claimed.provider,
            "account": e.via.claimed.account,
            "model": e.via.claimed.model,
            "branch": e.via.branch,
        },
        "revoked": e.revoked.as_ref().map(|r| json!({
            "by": {"kind": r.by.kind.as_str(), "id": r.by.id},
            "reason": r.reason,
        })),
    })
}

/// The same record read aloud, in the design's form.
fn delegated_text(e: &DelegatedEntry) -> String {
    let (via, x) = (&e.via, &e.via.execution);
    let mut out = format!(
        "{}: {}, via delegation {}, on host {}, using account {} (claimed)\n",
        e.entry, e.actor.id, via.delegation, x.host, via.claimed.account
    );
    out.push_str(&format!("  chain {}\n", via.chain));
    out.push_str(&format!(
        "  execution: repository {}, spec {}, run {}, attempt {}, branch prefix {}, host {}, host key {}\n",
        x.repository, x.spec, x.run, x.attempt, x.branch_prefix, x.host, x.host_key
    ));
    let mut claimed = format!(
        "  claimed, not verified: provider {}, account {}",
        via.claimed.provider, via.claimed.account
    );
    if let Some(m) = &via.claimed.model {
        claimed.push_str(&format!(", model {m}"));
    }
    if let Some(b) = &via.branch {
        claimed.push_str(&format!(", branch {b}"));
    }
    out.push_str(&claimed);
    out.push('\n');
    if let Some(r) = &e.revoked {
        out.push_str(&format!(
            "  delegation {} was revoked by {}: {}\n",
            via.delegation, r.by.id, r.reason
        ));
    }
    out
}

/// `hosted decision <path> --revision <id> --root-set <pinned.json>
/// --pin-version <n> --pin-digest <hex> [--policy <file>] [--scope <scope>]
/// [--tenant <tenant>]`.
pub fn decision(home: &Path, rest: &[String]) -> Outcome {
    let (root, o) = options(
        rest,
        &[
            "revision",
            "root-set",
            "pin-version",
            "pin-digest",
            "policy",
            "scope",
            "cell",
            "tenant",
        ],
        &[],
        DECISION_USAGE,
    )?;
    require(
        &o,
        &["revision", "root-set", "pin-version", "pin-digest"],
        DECISION_USAGE,
    )?;
    let d = match declaration(&root, &o) {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    // The operator's pinned root set, admitted under its exact pin (spec 035).
    let pin = match (|| {
        Ok::<_, Answer<Value>>(RootSetPin {
            root_set_version: number(&o, "pin-version", PORTABLE_MAX as u64)?,
            digest: strict_hash(o.get("pin-digest").expect("given"), "--pin-digest")
                .map_err(|e| envelope_refusal("--pin-digest", &e))?,
        })
    })() {
        Ok(p) => p,
        Err(a) => return Ok(a),
    };
    let set = match read_input(&o.path("root-set").expect("given"), "--root-set").and_then(|b| {
        // Version 3 also enrols host keys, which judge the bundle's host records
        // (spec 204).
        let set = match RootSetDocument::parse(&b) {
            Ok(RootSetDocument::V3(s)) => s.verify(),
            Ok(_) => RootSetV2::parse(&b).and_then(|s| s.verify()),
            Err(e) => Err(e),
        }
        .map_err(|e| envelope_refusal("--root-set", &e))?;
        admit_pinned(None, &pin, &set).map_err(|e| envelope_refusal("--root-set", &e))?;
        Ok(set)
    }) {
        Ok(s) => s,
        Err(a) => return Ok(a),
    };
    let policy: Option<AdmissionPolicy> = match o.path("policy") {
        None => None,
        Some(p) => match read_input(&p, "--policy").and_then(|b| {
            serde_json::from_slice(&b).map_err(|e| {
                refused(
                    ErrorKind::Schema,
                    format!("--policy is not an admission policy: {e}"),
                    Value::Null,
                )
            })
        }) {
            Ok(p) => Some(p),
            Err(a) => return Ok(a),
        },
    };
    let revision = o.get("revision").expect("given").to_string();
    let http = Http::new();
    let fetched = credential(home, &http, &d, &SystemClock)
        .and_then(|c| api::decision(&http, &d.cell, &c, &d.repository, &revision));
    let bytes = match fetched {
        Ok(Retrieved::NotRegistered) => {
            return Ok(refused(
                ErrorKind::NotFound,
                format!("revision {revision} is not registered at {}", d.cell),
                Value::Null,
            ));
        }
        Ok(Retrieved::Bundle(b)) => b,
        Err(e) => return Ok(hosted(&e)),
    };
    let bundle = match DecisionBundle::parse(&bytes) {
        Ok(b) => b,
        Err(e) => {
            return Ok(Answer::new(
                json!({"divergence": e.to_string()}),
                Exit::Finding,
                format!("the bundle does not verify: {e}\n"),
            ));
        }
    };
    let scope = o.get("scope").unwrap_or("platform");
    // Only record bytes the bundle carries are read (spec 204 section 3.6).
    let reading = HostReading {
        tenant: o.get("tenant"),
        kept: None,
    };
    let v = verify_with(&bundle, &set, scope, policy.as_ref(), reading);
    let mut not_established: Vec<&str> = Vec::new();
    if !v.delegated.is_empty() {
        not_established.extend(NOT_ESTABLISHED);
    }
    if v.divergence.is_none() && bundle.host_keys.is_some() && reading.tenant.is_none() {
        not_established.push(NO_TENANT);
    }
    let by_act = |r: &HostRecord| matches!(r.anchor, Some(HostAnchor::TenantAct { .. }));
    if v.host_records.iter().any(by_act) {
        not_established.push(UNSEEN_REVOCATION);
    }
    let admission = match &v.admission {
        AdmissionCheck::None => json!({"state": "none"}),
        AdmissionCheck::Reproduced { decision } => {
            json!({"state": "reproduced", "decision": decision})
        }
        AdmissionCheck::Diverged {
            recorded,
            reproduced,
        } => {
            json!({"state": "diverged", "recorded": recorded, "reproduced": reproduced})
        }
        AdmissionCheck::NotReproduced(why) => json!({"state": "not-reproduced", "reason": why}),
    };
    let report = json!({
        "cell": d.cell.as_str(),
        "revision": revision,
        "rootSet": {
            "pinned": v.pinned_root_set.to_hex(),
            "bundle": v.bundle_root_set.to_hex(),
            "matches": v.root_set_matches(),
        },
        "entries": v.entries,
        "divergence": v.divergence,
        "tombstoned": v.tombstoned,
        "decisions": v.decisions.iter().map(|x| {
            let mut row = json!({
                "id": x.id.to_hex(),
                "approves": x.approves,
                "reviewer": x.reviewer.id,
            });
            // Spec 199 section 3.4: said only of an approval that rests on an
            // erased record, which counts for nothing.
            if x.basis_erased {
                row["basisErased"] = json!(true);
            }
            row
        }).collect::<Vec<_>>(),
        // Spec 054 section 3.3: beside the decisions, advisory, never one.
        "prescreen": v.prescreen.as_ref().map(|p| json!({
            "id": p.id.to_hex(),
            "state": p.state,
            "model": p.model,
            "findings": p.findings,
            "advisory": true,
        })),
        "admission": admission,
        // Platform spec 017 section 3.4: derived from the bundle's policy
        // changes, the admission's answer is `refuse` whatever the version 1
        // record reproduces.
        "superseded": v.superseded.as_ref().map(|x| json!({
            "reason": POLICY_SUPERSEDED,
            "registered": x.registered.to_hex(),
            "current": x.current.to_hex(),
            "entry": x.entry,
        })),
        // Spec 153 section 3.4: each record carrying `via`, as recorded, and
        // what the reader does not establish about it.
        "delegated": v.delegated.iter().map(delegated_json).collect::<Vec<_>>(),
        // Spec 204 section 3.6: no item changes the exit code.
        "hostRecords": v.host_records.iter().map(host_record_json).collect::<Vec<_>>(),
        "notEstablished": not_established,
    });
    let mut summary = String::new();
    if !v.root_set_matches() {
        summary.push_str(&format!(
            "the bundle was judged under root set {}, not the pinned {}\n",
            v.bundle_root_set.to_hex(),
            v.pinned_root_set.to_hex()
        ));
    }
    if let Some(why) = &v.divergence {
        summary.push_str(&format!("first divergence: {why}\n"));
    }
    match &v.admission {
        AdmissionCheck::None => summary.push_str("admission: none (no decision; not a pass)\n"),
        AdmissionCheck::Reproduced { decision } => summary.push_str(&format!("admission: {decision}, reproduced under the pinned policy\n")),
        AdmissionCheck::Diverged { recorded, reproduced } => summary.push_str(&format!(
            "admission diverges: the cell recorded {recorded}, the pinned policy gives {reproduced}\n"
        )),
        AdmissionCheck::NotReproduced(why) => summary.push_str(&format!("admission not reproduced: {why}\n")),
    }
    if let Some(x) = &v.superseded {
        summary.push_str(&format!(
            "admission: refuse, {POLICY_SUPERSEDED}: registered under version 1 policy {}, the repository's policy is now version 2 policy {} (entry {})\n",
            x.registered.to_hex(),
            x.current.to_hex(),
            x.entry
        ));
    }
    for x in &v.decisions {
        summary.push_str(&format!(
            "decision {} by {}: {}\n",
            x.id.to_hex(),
            x.reviewer.id,
            if x.basis_erased {
                "approve, on an erased basis; it counts for nothing"
            } else if x.approves {
                "approve"
            } else {
                "request changes"
            }
        ));
    }
    if let Some(p) = &v.prescreen {
        summary.push_str(&format!(
            "pre-screen {} (advisory, not an approval): {}\n",
            p.id.to_hex(),
            p.state
        ));
    }
    for e in &v.delegated {
        summary.push_str(&delegated_text(e));
    }
    for r in &v.host_records {
        summary.push_str(&host_record_text(r));
    }
    if !not_established.is_empty() {
        summary.push_str("not established:\n");
        for line in &not_established {
            summary.push_str(&format!("  {line}\n"));
        }
    }
    let exit = if v.passes() { Exit::Ok } else { Exit::Finding };
    Ok(Answer::new(report, exit, summary))
}

// ---------------------------------------------------------------------------
// Spec 123: `hosted submit-records`
// ---------------------------------------------------------------------------

/// `hosted submit-records`'s usage line.
pub const SUBMIT_RECORDS_USAGE: &str = "usage: hosted submit-records <path> \
     [--run <run-id> | --delegated] [--cell <origin>] [--plan] [--include-repository-paths] [--withhold-operator-text]";

/// The submission ledger of a repository's run records (spec 123 section
/// 3.7): in the product home, keyed as the chain is, and never in the
/// repository, where a supervised process could reach it.
pub fn run_record_ledger(home: &Path, root: &Path) -> PathBuf {
    home.join("hosted")
        .join("run-records")
        .join(format!("{}.jsonl", statecraft_run::repository::key(root)))
}

/// Whether a commit is an object in the repository, asked of Git. Only a
/// lowercase hexadecimal object id is ever passed here.
struct GitObjects<'a>(&'a Path);

impl record_submission::Objects for GitObjects<'_> {
    fn tree(&self, commit: &str) -> Option<String> {
        git(self.0, &["cat-file", "-e", &format!("{commit}^{{commit}}")])?;
        git(self.0, &["rev-parse", &format!("{commit}^{{tree}}")])
    }
}

fn read_or_empty(path: &Path) -> std::io::Result<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// One ledger line, durable before the verb goes on (section 3.7).
fn append_ledger(path: &Path, line: &record_submission::LedgerLine) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let mut bytes = serde_json::to_vec(line).expect("a ledger line serializes");
    bytes.push(b'\n');
    file.write_all(&bytes)?;
    file.sync_all()
}

/// The counts withheld by local reason, for the operator. Never sent.
fn withheld_counts(plan: &record_submission::Plan) -> Value {
    plan.withheld_counts()
        .into_iter()
        .map(|(reason, count)| json!({"reason": reason, "count": count}))
        .collect()
}

fn counts_text(plan: &record_submission::Plan) -> String {
    let counts = plan.withheld_counts();
    if counts.is_empty() {
        return "withheld 0".to_string();
    }
    let each: Vec<String> = counts.iter().map(|(r, n)| format!("{r} {n}")).collect();
    format!("withheld {} ({})", plan.withheld.len(), each.join(", "))
}

/// `hosted submit-records <path> [--run <run-id> | --delegated] [--cell
/// <origin>] [--plan] [--include-repository-paths] [--withhold-operator-text]`
/// (spec 123).
///
/// Sends a repository's allowlisted run-record records to the project's
/// cell, each as its exact line bytes against the revision it names, and one
/// segment last. Only this function sends them, and only `main` calls it: on
/// the operator's explicit invocation (section 3.1 item 4) or, with
/// `--delegated`, on that of a timer the person set up (spec 225 section 3.1).
/// It appends nothing to the chain (section 3.8).
pub fn submit_records(
    home: &Path,
    registry: &Registry,
    rest: &[String],
    absolute: impl Fn(&str) -> PathBuf,
) -> Outcome {
    use statecraft_run::lock::LockError;

    let (typed, o) = options(
        rest,
        &["run", "cell"],
        &[
            "delegated",
            "plan",
            "include-repository-paths",
            "withhold-operator-text",
        ],
        SUBMIT_RECORDS_USAGE,
    )?;
    if o.has("delegated") && o.get("run").is_some() {
        return Err(format!(
            "--run names one run and --delegated every delegated one\n{SUBMIT_RECORDS_USAGE}"
        ));
    }
    // Section 3.1 item 1: one registered repository, as every run verb.
    let root = match crate::application::registered(registry, &absolute(&typed.to_string_lossy())) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let d = match declaration(&root, &o) {
        Ok(d) => d,
        Err(a) => return Ok(a),
    };
    let ledger_path = run_record_ledger(home, &root);

    // Section 3.6 rule 7: one invocation at a time, decided before the chain
    // is read. A plan sends and writes nothing, so it takes no lock.
    let _held = if o.has("plan") {
        None
    } else {
        match statecraft_run::lock::try_acquire_file(&ledger_path) {
            Ok(held) => Some(held),
            Err(LockError::Busy { .. }) => {
                return Ok(crate::decision::refused(
                    "submission-in-progress",
                    "another `hosted submit-records` holds this repository's submission ledger; \
                     nothing was read or sent"
                        .to_string(),
                ));
            }
            Err(e) => return Ok(unwritten(e.to_string())),
        }
    };
    if o.has("delegated") {
        return submit_delegated(home, &root, &d, &o);
    }
    submit_chosen(home, &root, &d, &o, o.get("run"))
}

/// An answer for what this host could not read or write.
fn unwritten(summary: String) -> Answer<Value> {
    Answer::new(json!({}), Exit::Failed, summary).with_kind(ErrorKind::Io)
}

/// The repository's chain, by spec 003's reader, which refuses one filed under
/// another spelling and one whose links do not verify (spec 123 section 3.2).
/// A read: nothing is created and nothing is appended.
fn run_records(home: &Path, root: &Path) -> Result<statecraft_run::record::Chain, Answer<Value>> {
    use statecraft_run::record::{Chain, RecordError};
    match Chain::read(home, root) {
        Ok((chain, _)) => Ok(chain),
        Err(e @ RecordError::Io { .. }) => Err(unwritten(e.to_string())),
        Err(e) => {
            let reason = match e {
                RecordError::FiledElsewhere { .. } => "chain-filed-elsewhere",
                RecordError::BrokenChain { .. } => "chain-does-not-verify",
                _ => "chain-unreadable",
            };
            let detail = format!("{e}; nothing was sent");
            Err(crate::decision::refused(reason, detail))
        }
    }
}

/// Whether the run was started under a delegation. One whose delegation does
/// not read is still not a person's run (spec 154 section 3.7).
fn is_delegated(chain: &statecraft_run::record::Chain, run: &str) -> bool {
    has_own_id(run) || statecraft_run::spec_return::delegation_of_run(chain, run).is_some()
}

/// `--delegated` (spec 225): every delegated run of this cell, each as
/// `--run <run-id>` sends it, oldest first.
///
/// What is refused for one run is that run's, and the next is sent all the
/// same: a refusal stands until a person acts, and a timer starts again before
/// that. A request that failed ends the invocation (spec 123 section 3.6 rule
/// 5), and the next start goes on from there. The exit is the highest of the
/// runs' own.
fn submit_delegated(home: &Path, root: &Path, d: &Declaration, o: &Opts) -> Outcome {
    let chain = match run_records(home, root) {
        Ok(chain) => chain,
        Err(answer) => return Ok(answer),
    };
    // A run that was started at another cell has nothing that may be sent here.
    let of_another_cell = |run: &statecraft_run::attempt::Run| {
        run.attempts.iter().any(|a| {
            crate::delegated::declared_at(root, &a.base_commit)
                .is_ok_and(|at| at.cell != d.cell || at.repository != d.repository)
        })
    };
    let (mut runs, mut elsewhere) = (Vec::new(), Vec::new());
    for run in statecraft_run::session::runs(&chain) {
        if is_delegated(&chain, &run.id) {
            let found = of_another_cell(&run);
            if found { &mut elsewhere } else { &mut runs }.push(run.id);
        }
    }
    let mut each: Vec<Value> = Vec::new();
    let mut summary = String::new();
    let mut worst = Answer::new(json!({}), Exit::Ok, "");
    for run in &runs {
        let mut answer = submit_chosen(home, root, d, o, Some(run))?;
        summary.push_str(&format!("{run}: {}\n", answer.summary.trim_end()));
        answer.value["run"] = json!(run);
        answer.value["exit"] = json!(answer.exit.code());
        answer.value["summary"] = json!(answer.summary);
        each.push(answer.value.clone());
        let ends = answer.exit == Exit::Failed;
        if answer.exit.code() > worst.exit.code() {
            worst = answer;
        }
        if ends {
            break;
        }
    }
    let not_tried = &runs[each.len()..];
    if runs.is_empty() {
        summary.push_str("no delegated run of this cell; nothing to submit\n");
    }
    if !not_tried.is_empty() {
        summary.push_str(&format!(
            "{} later run(s) were not tried\n",
            not_tried.len()
        ));
    }
    let mut report = json!({
        "cell": d.cell.as_str(),
        "repository": d.repository,
        "runs": each,
        "notTried": not_tried,
        "otherCell": elsewhere,
    });
    if let Some(reason) = worst.value.get("reason") {
        report["reason"] = reason.clone();
    }
    Ok(Answer {
        value: report,
        summary,
        ..worst
    })
}

/// What one invocation sends: the records of `run`, or of every chainless run.
/// The caller holds the ledger's lock.
fn submit_chosen(
    home: &Path,
    root: &Path,
    d: &Declaration,
    o: &Opts,
    run: Option<&str>,
) -> Outcome {
    use record_submission::{Inputs, Known, LedgerLine, Options, Reason};

    let refusal = |reason: &str, detail: String| Ok(crate::decision::refused(reason, detail));
    let failure = |summary: String| Ok(unwritten(summary));
    let plan_only = o.has("plan");
    let ledger_path = run_record_ledger(home, root);
    let chain = match run_records(home, root) {
        Ok(chain) => chain,
        Err(answer) => return Ok(answer),
    };
    let records = record_submission::stored(&chain);
    let run = run.map(str::to_string);
    if let Some(run) = &run
        && !records
            .iter()
            .any(|r| r.entry.as_ref().is_some_and(|e| &e.run_id == run))
    {
        return refusal(
            "no-such-run",
            format!("the record carries no run `{run}`; nothing was sent"),
        );
    }
    let read = |path: PathBuf| read_or_empty(&path);
    let (file, ledger) = match (
        read(statecraft_run::record::chain_path(home, root)),
        read(ledger_path.clone()),
    ) {
        (Ok(file), Ok(ledger)) => (file, ledger),
        (Err(e), _) | (_, Err(e)) => {
            return failure(format!("the chain or its ledger cannot be read: {e}"));
        }
    };
    // Signatures are optional (section 3.5): an unreadable file is none.
    let signatures =
        read(statecraft_run::host_signature::signature_path(home, root)).unwrap_or_default();
    let accepted = record_submission::accepted(&ledger, d.cell.as_str(), &d.repository);
    // Spec 154 section 3.7: a delegated run is sent by name and by attempt.
    let mut chains = match &run {
        Some(run) if is_delegated(&chain, run) => match RunChains::read(home, root, &chain, d, run)
        {
            Ok(chains) => Some(chains),
            Err(answer) => return Ok(answer),
        },
        _ => None,
    };
    let unnamed = match &run {
        Some(_) => Default::default(),
        None => statecraft_run::session::runs(&chain)
            .into_iter()
            .map(|r| r.id)
            .filter(|run| is_delegated(&chain, run))
            .collect(),
    };
    let chosen = Options {
        unnamed,
        attempts: chains.as_ref().map(RunChains::waits),
        run,
        include_repository_paths: o.has("include-repository-paths"),
        withhold_operator_text: o.has("withhold-operator-text"),
    };

    // Section 3.4 rule 1: every secret this process can obtain, as spec 102's
    // export collects them, borrowed for the length of the selection.
    let (mut plan, secrets_known, unobtainable) = {
        let token = statecraft_home::provider_token::resolve(home);
        let credentials = Store::new(home).held();
        let events = statecraft_hosted::session_events::store(home).held();
        let mut secrets: Vec<&str> = Vec::new();
        let mut unobtainable: Vec<&str> = Vec::new();
        match &token {
            Ok((token, _)) => secrets.push(token.expose()),
            Err(statecraft_home::provider_token::TokenError::Absent) => {}
            Err(_) => unobtainable.push("provider-token"),
        }
        match &credentials {
            Ok(held) => {
                for c in held {
                    secrets.push(c.access_token.expose());
                    secrets.extend(c.refresh_token.as_ref().map(|t| t.expose()));
                }
            }
            Err(_) => unobtainable.push("hosted-credentials"),
        }
        // Spec 182 section 3.7: the sign-in for session events.
        match &events {
            Ok(held) => {
                for c in held {
                    secrets.push(c.access_token.expose());
                    secrets.extend(c.refresh_token.as_ref().map(|t| t.expose()));
                }
            }
            Err(_) => unobtainable.push("session-events-credential"),
        }
        // Section 3.4 rule 2: the product home, the user's home, the system
        // temporary directory and the repository's root.
        let user = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from);
        let temporary = std::env::temp_dir();
        let mut prefixes: Vec<&Path> = vec![home, &temporary];
        prefixes.extend(user.as_deref());
        let known = Known::new(secrets, &prefixes, root);
        let plan = record_submission::plan(
            &Inputs {
                records: &records,
                file: &file,
                signatures: &signatures,
                accepted: &accepted,
            },
            &chosen,
            &known,
            &GitObjects(root),
        );
        (plan, known.secrets(), unobtainable)
    };

    // Spec 154 R-13, for every revision an attempt's chain would register.
    for group in &plan.groups {
        let sends = chains
            .as_mut()
            .and_then(|c| c.sends(group.attempt))
            .is_some();
        if let (true, Some(run), Some(n), Some(base)) =
            (sends, &chosen.run, group.attempt, &group.target.base)
        {
            match crate::attempt_chain::parent_of(&chain, run, n, &group.target.commit) {
                Ok(parent) if parent == *base => {}
                Ok(parent) => {
                    return refusal(
                        "not-this-attempts-commit",
                        format!("the recorded parent is {parent}, not {base}; nothing was sent"),
                    );
                }
                Err(answer) => return Ok(answer),
            }
        }
    }

    // Section 3.5: the Git subject needs the `origin` remote. Asked only
    // when a record would be declared with it.
    let named = if plan.groups.is_empty() {
        None
    } else {
        match git(root, &["remote", "get-url", "origin"]).filter(|u| !u.is_empty()) {
            Some(origin) => Some((
                origin,
                git(root, &["rev-parse", "--show-object-format"]).unwrap_or_else(|| "sha1".into()),
            )),
            None => {
                return refusal(
                    "no-origin-remote",
                    format!(
                        "the Git subject cannot be named: {} has no `origin` remote; nothing was sent",
                        root.display()
                    ),
                );
            }
        }
    };
    // Spec 154 section 3.7: what the cell reads of one request under a chain.
    if let (Some(chains), Some((origin, format))) = (&mut chains, &named) {
        let attempts = chains.waits();
        let chained = attempts.keys().filter_map(|n| {
            let chain = chains.sends(Some(*n))?;
            Some((*n, chain.spec().to_string()))
        });
        let sizes = record_submission::Sizes {
            most: api::DELEGATED_BODY_MAX,
            chained: chained.collect(),
            repository: &d.repository,
            origin,
            format,
            sign: &crate::host_key::sign_segment,
        };
        if let Err(length) =
            record_submission::fit(&mut plan, &records, &accepted, &attempts, &sizes)
        {
            return refusal(
                Reason::BodyTooLarge.word(),
                format!(
                    "the segment of this run's records is {length} bytes, and no record fits \
                     beside it in the {} bytes the cell reads of a request under a chain; \
                     nothing was sent",
                    sizes.most
                ),
            );
        }
    }
    // Every record left may have been withheld just now.
    let named = named.filter(|_| !plan.groups.is_empty());
    // Section 3.5, host signatures, rule 2: signed when a current host key
    // is usable, and submitted unsigned otherwise.
    let segment_signature = plan
        .segment
        .as_deref()
        .and_then(crate::host_key::sign_segment);
    let withheld = withheld_counts(&plan);
    let kept_back = |w: &record_submission::Withheld| {
        matches!(w.reason, Reason::NoRevision | Reason::BodyTooLarge)
    };
    // Section 3.9: a record with no revision is a finding; the others proceed.
    // So is one that no request can carry.
    let exit = if plan.withheld.iter().any(kept_back) {
        Exit::Finding
    } else {
        Exit::Ok
    };

    if plan_only {
        // Section 3.1 item 3: every request it would make, and none made.
        let submitted: Vec<&record_submission::Submit> =
            plan.groups.iter().flat_map(|g| &g.records).collect();
        let mut hosts: Vec<&str> = submitted.iter().filter_map(|r| r.host.as_deref()).collect();
        hosts.sort_unstable();
        hosts.dedup();
        let typed = submitted.iter().filter(|r| r.operator_text).count();
        let paths = plan
            .withheld
            .iter()
            .filter(|w| w.reason == Reason::LocalPath)
            .count();
        let mut new_revisions: Vec<&record_submission::Group> = Vec::new();
        for g in &plan.groups {
            let (commit, base) = (&g.target.commit, g.target.base.as_deref());
            let known = match &chains {
                Some(chains) => match chains.registered(g.attempt, commit, base) {
                    Ok(known) => known.is_some(),
                    Err((word, detail)) => return Ok(no_block_answer(&word, &detail)),
                },
                None => false,
            };
            if !known && !new_revisions.iter().any(|n| n.target == g.target) {
                new_revisions.push(g);
            }
        }
        let mut report = json!({"plan": {
            "cell": d.cell.as_str(),
            "repository": d.repository,
            "origin": named.as_ref().map(|(origin, _)| record_submission::without_userinfo(origin)),
            "revisions": new_revisions.iter().map(|g| json!({
                "format": named.as_ref().map(|(_, format)| format),
                "commit": g.target.commit,
                "tree": g.tree,
                "base": g.target.base,
            })).collect::<Vec<_>>(),
            "records": plan.groups.iter().flat_map(|g| g.records.iter().map(|r| json!({
                "hash": r.hash,
                "subject": r.subject,
                "run": r.run,
                "attempt": r.attempt,
                "revision": g.target.commit,
                "digest": statecraft_hosted::sha256_hex(&r.line),
                "length": r.line.len(),
                "signatures": r.signatures.len(),
                "operatorText": r.operator_text,
            }))).collect::<Vec<_>>(),
            "withheld": plan.withheld.iter().map(|w| json!({
                "hash": w.hash,
                "reason": w.reason.word(),
            })).collect::<Vec<_>>(),
            "withheldCounts": withheld,
            "segment": plan.segment.as_ref().map(|s| json!({
                "digest": statecraft_hosted::sha256_hex(s),
                "length": s.len(),
                "signed": segment_signature.is_some(),
            })),
            "operatorText": typed,
            "hosts": hosts,
            "includeRepositoryPaths": chosen.include_repository_paths,
            "secretsKnown": secrets_known,
            "secretsUnobtainable": unobtainable,
            "residual": record_submission::RESIDUAL,
        }});
        if let Some(chains) = &mut chains {
            let groups = plan.groups.iter().map(|g| {
                let under = chains.sends(g.attempt).map(|c| c.describe());
                json!({"attempt": g.attempt, "commit": g.target.commit, "under": under})
            });
            report["plan"]["submissions"] = groups.collect();
        }
        let mut summary = format!(
            "would register {} revision(s) with {} and submit {} record(s) in {} submission(s); {}; \
             nothing was sent\n",
            new_revisions.len(),
            d.cell,
            plan.submitted(),
            plan.groups.len(),
            counts_text(&plan),
        );
        if paths > 0 && !chosen.include_repository_paths {
            summary.push_str(&format!(
                "{paths} record(s) hold a local path and are withheld; a path under the repository \
                 root is submitted only with --include-repository-paths\n"
            ));
        }
        if typed > 0 {
            summary.push_str(&format!(
                "{typed} record(s) carry operator-typed text (--withhold-operator-text withholds them)\n"
            ));
        }
        if !hosts.is_empty() {
            summary.push_str(&format!(
                "the work order names the host: {}\n",
                hosts.join(", ")
            ));
        }
        if !chosen.unnamed.is_empty() {
            summary.push_str(
                "a run started under a delegation is submitted only with --run <run-id>\n",
            );
        }
        summary.push_str(&format!("{}\n", record_submission::RESIDUAL));
        return Ok(Answer::new(report, exit, summary));
    }

    let report = |outcome: &str, reason: Option<&str>, groups: &[Value], pending: Option<Value>| {
        let mut report = json!({
            "cell": d.cell.as_str(),
            "repository": d.repository,
            "outcome": outcome,
            "groups": groups,
            "withheld": withheld,
            "secretsUnobtainable": unobtainable,
            "residual": record_submission::RESIDUAL,
        });
        if let Some(reason) = reason {
            report["reason"] = json!(reason);
        }
        if let Some(pending) = pending {
            report["notRecorded"] = pending;
        }
        report
    };
    let Some((origin, format)) = named else {
        // Section 3.9: nothing new, and no request.
        return Ok(Answer::new(
            report("nothing-to-submit", None, &[], None),
            exit,
            format!(
                "nothing to submit; {}\n{}\n",
                counts_text(&plan),
                record_submission::RESIDUAL
            ),
        ));
    };

    let http = Http::new();
    let clock = SystemClock;
    // The person's sign-in is asked for only where something goes by it.
    let delegated = chains.is_some();
    let mut by_chain = |n: Option<u32>| chains.as_mut().is_some_and(|c| c.sends(n).is_some());
    let person = if plan.groups.iter().all(|g| by_chain(g.attempt)) {
        None
    } else {
        match credential(home, &http, d, &clock) {
            Ok(c) => Some(c),
            Err(e) => return Ok(hosted(&e)),
        }
    };
    let signed_in = || {
        let none = || HostedError::LoginRequired(d.cell.to_string());
        person.as_ref().ok_or_else(none).map_err(Stop::Request)
    };
    // Section 3.6 rule 2 (R-6): every group's revision is registered before
    // any artifact is submitted. A refused or failed registration ends the
    // invocation with nothing submitted and nothing recorded. An attempt's own
    // revision goes before its base (spec 154 section 3.7).
    let mut order: Vec<usize> = (0..plan.groups.len()).collect();
    // What goes under a chain goes first, as a person's request reuses the id a
    // chain was given and not the other way round.
    if delegated {
        order.sort_by_key(|i| {
            let group = &plan.groups[*i];
            (!by_chain(group.attempt), group.target.base.is_none())
        });
    }
    let mut revisions: BTreeMap<usize, api::Registered> = BTreeMap::new();
    let mut registered_now: BTreeMap<(&str, Option<&str>), String> = BTreeMap::new();
    for i in order {
        let group = &plan.groups[i];
        let (commit, base) = (&group.target.commit, group.target.base.as_deref());
        let subject = api::Subject {
            format: &format,
            commit,
            tree: Some(&group.tree),
            base,
        };
        let register = |caller: api::Caller<'_>| {
            api::register_revision(&http, &d.cell, caller, &d.repository, &subject)
        };
        let now = registered_now.get(&(commit.as_str(), base));
        let before = match (now, &chains) {
            (Some(revision), _) => Ok(Some(api::Registered {
                revision: revision.clone(),
                existed: true,
            })),
            (None, Some(chains)) => chains
                .registered(group.attempt, commit, base)
                .map_err(Stop::Chain),
            (None, None) => Ok(None),
        };
        let registered = before.and_then(|before| match before {
            Some(before) => Ok(before),
            None => match chains.as_mut().and_then(|c| c.sends(group.attempt)) {
                Some(chain) => chain.register(commit, base, register),
                None => register(signed_in()?.into()).map_err(Stop::Request),
            },
        });
        match registered {
            Ok(registered) => {
                registered_now.insert((commit, base), registered.revision.clone());
                revisions.insert(i, registered)
            }
            Err(stop) => return Ok(stop.answer(hosted)),
        };
    }
    // Section 3.6 rule 3: one submission per group, in order. The segment
    // rides in the last one, which is sent only after every earlier group
    // was accepted: each arm below that is not an acceptance returns.
    let mut done: Vec<Value> = Vec::new();
    let last = plan.groups.len() - 1;
    for (i, (group, registered)) in plan.groups.iter().zip(revisions.values()).enumerate() {
        let mut under = chains.as_mut().and_then(|c| c.sends(group.attempt));
        let segment = plan
            .segment
            .as_deref()
            .filter(|_| i == last)
            .map(|bytes| (bytes, segment_signature.as_deref()));
        let (field, artifacts) = record_submission::submission(
            &d.repository,
            &registered.revision,
            &origin,
            &format,
            group,
            segment,
            under.as_ref().map(|c| c.spec()),
        );
        let hashes: Vec<String> = group.records.iter().map(|r| r.hash.clone()).collect();
        // A refusal that names the chain stops the chain; its digest is kept
        // here, as any other refusal's is recorded.
        let chain_refusal = std::cell::RefCell::new(None);
        let submit = |caller: api::Caller<'_>| {
            chain_refusal.take();
            let answer = api::submit_recorded(
                &http,
                &d.cell,
                caller,
                &d.repository,
                &registered.revision,
                &field,
                &artifacts,
            )?;
            match answer {
                api::SubmissionOutcome::Refused(r) => match r.error {
                    HostedError::Delegation(word) => {
                        chain_refusal.replace(Some((r.idempotency_key, r.response_digest)));
                        Err(HostedError::Delegation(word))
                    }
                    error => Ok(api::SubmissionOutcome::Refused(api::Refusal { error, ..r })),
                },
                accepted => Ok(accepted),
            }
        };
        let sent = match &mut under {
            Some(chain) => chain.send(submit),
            None => signed_in().and_then(|c| submit(c.into()).map_err(Stop::Request)),
        };
        // After the request, which may have renewed the chain.
        let chain_digest = under.as_ref().and_then(|c| c.digest());
        let entry =
            |outcome: &str, key: &str, digest: &str, attestations: Vec<String>| LedgerLine {
                cell: d.cell.as_str().to_string(),
                repository: d.repository.clone(),
                revision: registered.revision.clone(),
                registered: if registered.existed {
                    "existing"
                } else {
                    "new"
                }
                .to_string(),
                idempotency_key: key.to_string(),
                response_digest: digest.to_string(),
                outcome: outcome.to_string(),
                records: hashes.clone(),
                segment: segment.map(|(bytes, _)| statecraft_hosted::sha256_hex(bytes)),
                chain_digest: chain_digest.clone(),
                attestations,
            };
        let shown = |line: &LedgerLine| {
            let mut v = serde_json::to_value(line).expect("a ledger line serializes");
            v["commit"] = json!(group.target.commit);
            v["base"] = json!(group.target.base);
            v
        };
        let line = match sent {
            // Section 3.6 rule 5: a transport failure or a 5xx records
            // nothing for the group; the next invocation recomputes it and,
            // unchanged, sends the same key and body.
            Err(stop) => {
                // The cell's word on the chain, or this host's on its own.
                let (reason, code, e) = match stop {
                    Stop::Chain((word, detail)) => {
                        let code = if word == crate::delegated::NOT_KEPT {
                            4
                        } else {
                            2
                        };
                        let why = format!("{word}: {detail}");
                        (word, code, why)
                    }
                    Stop::Request(e) if e.exit_code() == 4 => {
                        ("submission-failed".to_string(), 4, e.to_string())
                    }
                    Stop::Request(e) => ("cell-refused".to_string(), 2, e.to_string()),
                };
                let refusal = chain_refusal.take();
                let recorded = refusal.is_some();
                if let Some((key, digest)) = refusal {
                    let line = entry(record_submission::REFUSED, &key, &digest, Vec::new());
                    done.push(shown(&line));
                    if let Err(e) = append_ledger(&ledger_path, &line) {
                        return failure(format!(
                            "the refusal of a submission ({reason}) could not be recorded: {e}"
                        ));
                    }
                }
                let pending = (!recorded).then(|| {
                    json!({
                        "group": i + 1,
                        "of": plan.groups.len(),
                        "commit": group.target.commit,
                        "records": hashes,
                    })
                });
                let kept = if recorded { "refused" } else { "not recorded" };
                let summary = format!(
                    "{e}; submission {} of {} (against {}) was {kept}, and no segment was \
                     sent; run the verb again to resume\n",
                    i + 1,
                    plan.groups.len(),
                    group.target.commit
                );
                return Ok(match code {
                    4 => Answer::new(
                        report("failed", Some(&reason), &done, pending),
                        Exit::Failed,
                        summary,
                    )
                    .with_kind(ErrorKind::Io),
                    _ => Answer::new(
                        report("refused", Some(&reason), &done, pending),
                        Exit::Refused,
                        summary,
                    )
                    .with_kind(ErrorKind::Refused),
                });
            }
            // Section 3.6 rule 6: a 4xx stops the invocation, sends no later
            // group and no segment, and is recorded as refused.
            Ok(api::SubmissionOutcome::Refused(refusal)) => {
                let line = entry(
                    record_submission::REFUSED,
                    &refusal.idempotency_key,
                    &refusal.response_digest,
                    Vec::new(),
                );
                let recorded = append_ledger(&ledger_path, &line);
                done.push(shown(&line));
                let reason = match refusal.error {
                    HostedError::LoginRequired(_) => "login-required",
                    HostedError::InsufficientScope(_) => "insufficient-scope",
                    _ => "cell-refused",
                };
                let mut summary = format!(
                    "{}; submission {} of {} (against {}) was refused ({}); no later submission \
                     and no segment was sent\n",
                    refusal.error,
                    i + 1,
                    plan.groups.len(),
                    group.target.commit,
                    refusal.status
                );
                if let Err(e) = recorded {
                    summary.push_str(&format!("the refusal could not be recorded: {e}\n"));
                }
                return Ok(Answer::new(
                    report("refused", Some(reason), &done, None),
                    Exit::Refused,
                    summary,
                )
                .with_kind(ErrorKind::Refused));
            }
            Ok(api::SubmissionOutcome::Accepted(submitted)) => entry(
                record_submission::ACCEPTED,
                &submitted.idempotency_key,
                &submitted.response_digest,
                record_submission::attestations(&submitted.answer),
            ),
        };
        done.push(shown(&line));
        if let Err(e) = append_ledger(&ledger_path, &line) {
            return Ok(Answer::new(
                report("failed", Some("ledger-unwritten"), &done, None),
                Exit::Failed,
                format!(
                    "submission {} of {} was accepted but could not be recorded: {e}; a rerun \
                     sends it again, which the cell answers with the first outcome\n",
                    i + 1,
                    plan.groups.len()
                ),
            )
            .with_kind(ErrorKind::Io));
        }
    }
    Ok(Answer::new(
        report("accepted", None, &done, None),
        exit,
        format!(
            "submitted {} record(s) in {} submission(s) to {}; {}; admission is not reported here \
             (`hosted decision`)\n{}\n",
            plan.submitted(),
            plan.groups.len(),
            d.cell,
            counts_text(&plan),
            record_submission::RESIDUAL
        ),
    ))
}
