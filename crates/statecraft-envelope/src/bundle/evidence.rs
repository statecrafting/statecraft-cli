//! What the reader supplies the evaluator for a delegated decision (spec 170
//! sections 3.3, 3.5 and 3.6; spec 184 section 3): from the registration its
//! `tree` and whether it names a `base`, and for each decision the cell's
//! record of its chain, its grant with the grant's own act, and a revocation;
//! and, from the host records, every author of the content, the acceptance and
//! the judges (section 3.4, spec 219 section 3).
//!
//! [`super::carriage`] has already failed a bundle whose signed parts do not
//! agree, so what is missing here is only absent. The owner key set is not read
//! yet: without it every delegated decision counts as none, whatever this
//! module supplies.

use std::collections::BTreeMap;

use super::carriage::{ChainClaim, chain_records};
use super::host_keys::RunRecord;
use super::late::Until;
use super::{PlatformRun, Reader, Resolved};
use crate::admission::{
    AcceptanceRecord, AdmissionInput, Author, CandidateTree, ChainRecord, ChainRoot, Count,
    DelegatedCount, DelegatedDecision, DelegatedEvidence, GrantAct, GrantRecord, JudgeRecord,
    JudgeVerdict, Prescreen, RecordOrigin, RecordSession, RecordSigner,
};
use crate::attestation::{AttestationId, Principal, PrincipalKind};
use crate::delegation::DelegationGranted;
use crate::dimensions::{AdmissionPolicy, DecisionKind};
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Codec, Hash};
use crate::host::evidence_time;
use crate::human_act::{self, Act, Record};
use crate::issuer::VerifiedRootSet;
use crate::passkey::Credential;
use crate::value::Value;
use crate::via::{Execution, Submitter, Via};

/// The kind of the act that makes a grant.
const DELEGATION_GRANT: &str = "delegation.grant";
/// The subjects of an acceptance and of a judge's verdict (spec 082 section
/// 3.5).
pub(crate) const ACCEPTANCE: &str = "acceptance";
pub(crate) const VERDICT: &str = "review-verdict";
/// The authoring attempt's own record of its session (spec 216 section 3.3).
pub(crate) const SESSION: &str = "attempt-session";

/// A `{ format, oid }` member of a registration; `None` for `null`, one absent
/// and one that does not read.
pub(super) fn git_object(v: Option<&Value>) -> Option<CandidateTree> {
    let m = v?.as_map()?;
    let text = |k: &str| super::text(m, k).filter(|t| !t.is_empty());
    Some(CandidateTree {
        format: text("format")?.to_string(),
        oid: text("oid")?.to_string(),
    })
}

/// The evidence of a bundle that [`super::carriage::check`] found whole. `run`
/// is its verified `platform` run, of which only what `until` holds is read.
pub(super) fn read(
    r: &mut Reader<'_>,
    pinned: &VerifiedRootSet,
    resolved: &Resolved,
    run: Option<&PlatformRun>,
    until: Option<Until>,
) -> Result<DelegatedEvidence, String> {
    let mut out = DelegatedEvidence {
        tree: resolved.tree.clone(),
        names_base: resolved.names_base,
        ..DelegatedEvidence::default()
    };
    let Some(run) = run else {
        return Ok(out);
    };
    let mut chains = chain_records(r, resolved)?;
    let mut acts = BTreeMap::new();
    for d in &resolved.decisions {
        let Some(via) = &d.delegation else {
            continue;
        };
        let grant = run.grants.get(&via.delegation);
        let act = match grant {
            Some(g) => acts
                .entry(g.id.clone())
                .or_insert_with(|| grant_act(r, pinned, g))
                .clone(),
            None => None,
        };
        let chain = chains.remove(&d.id).flatten().map(|c| ChainRecord {
            digest: c.chain.clone(),
            depth: u32::try_from(c.depth).unwrap_or(u32::MAX),
            root: root(&c, act.as_ref().and_then(|(_, key)| key.as_ref())),
        });
        out.decisions.insert(
            AttestationId(d.id),
            DelegatedDecision {
                // The only act a decision's claim is read with.
                kind: DecisionKind::ReviewDecide,
                at: resolved.attestations.get(&d.id).map(|a| a.body.at),
                chain,
                grant: grant.map(|g| GrantRecord {
                    id: g.id.clone(),
                    sub: g.sub.clone(),
                    not_after: g.not_after,
                    act: act.map(|(act, _)| act),
                }),
                revoked: run
                    .revoked
                    .get(&via.delegation)
                    .is_some_and(|d| until.is_none_or(|u| u.holds(d.at))),
            },
        );
    }
    Ok(out)
}

/// How each delegated approval counts on `evidence` by `count`, asked as the
/// admission asks it. Without a readable submitter nothing is evaluated.
pub(super) fn counts(
    policy: &AdmissionPolicy,
    resolved: &Resolved,
    registration: Hash,
    evidence: &DelegatedEvidence,
    count: Count<'_>,
) -> BTreeMap<Hash, DelegatedCount> {
    let Some(Ok(submitter)) = resolved.submitter.as_deref().map(|sub| {
        Submitter::new(
            Principal::new(resolved.submitter_kind, sub),
            resolved.via.clone(),
        )
    }) else {
        return BTreeMap::new();
    };
    let input = AdmissionInput {
        verdicts: &[],
        decisions: &resolved.evaluated,
        submitter: &submitter,
        registration,
        prescreen: Prescreen::Missing,
        erased_evidence: &[],
    };
    resolved
        .evaluated
        .iter()
        .filter(|d| d.approves && d.delegation.is_some())
        .map(|d| (d.id.0, count(policy, &input, evidence, d)))
        .collect()
}

/// The root a chain record names: the credential whose assertion over the
/// grant's act verified, when it is the one the record names.
fn root(claim: &ChainClaim, confirmed: Option<&Credential>) -> ChainRoot {
    match confirmed {
        Some(c) if c.id == claim.credential => ChainRoot::Passkey(c.clone()),
        _ => ChainRoot::Unread,
    }
}

/// The grant's own act, when its record checks under the pinned root set by
/// platform spec 009 section 3.10, its assertion included, and the credential
/// that confirmed it at `passkey` assurance.
fn grant_act(
    r: &Reader<'_>,
    pinned: &VerifiedRootSet,
    grant: &DelegationGranted,
) -> Option<(GrantAct, Option<Credential>)> {
    let carried = r.bundle.delegations.as_ref()?;
    let held = carried.acts.as_ref()?;
    let id = Hash::from_hex(&grant.act_ref.0).ok()?;
    let attestation = Hash::from_hex(&grant.act_ref.1).ok()?;
    let object = |codec, hash| held.get(&crate::hash::Cid { codec, hash }.to_string_key());
    let act = Act::parse(object(Codec::Raw, id)?).ok()?;
    let entry = carried
        .entries
        .iter()
        .find(|bytes| issues(bytes, held, attestation))?;
    let record = Record {
        attestation,
        entry: entry.clone(),
        objects: held.clone(),
    };
    let checked = human_act::check(&act, &record, pinned).ok()?;
    if act.kind != DELEGATION_GRANT || act.tenant != grant.tenant_id {
        return None;
    }
    let credential = checked.credential.and_then(|_| {
        let claim = human_act::unsigned_claim(&act, &record).ok()?;
        human_act::passkey_members(&claim).map(|(_, credential)| credential)
    });
    let delegate = act
        .subject
        .as_map()?
        .get("delegate")
        .and_then(Value::as_map);
    let named = |k: &str| delegate.and_then(|m| super::text(m, k)).map(str::to_string);
    Some((
        GrantAct {
            // Only a person confirms at `passkey` or `idp` assurance.
            actor: Principal::new(PrincipalKind::Human, &act.sub),
            assurance: checked.assurance,
            delegate: named("sub"),
            delegate_key: named("key"),
        },
        credential,
    ))
}

/// Whether the entry records the `attestation.issued` fact of `attestation`.
fn issues(entry: &[u8], held: &BTreeMap<String, Vec<u8>>, attestation: Hash) -> bool {
    let Ok(entry) = Entry::decode(entry) else {
        return false;
    };
    held.get(&entry.body.payload.to_string_key())
        .and_then(|b| FactEnvelope::decode(b).ok())
        .is_some_and(|f| {
            f.kind == "attestation.issued"
                && matches!(f.body.get("attestation"),
                    Some(Value::Link(c)) if c.codec == Codec::DagCbor && c.hash == attestation)
        })
}

/// One line of evidence of a run's record, as its host wrote and signed it.
pub(crate) struct Line {
    pub(crate) run: String,
    pub(crate) attempt: String,
    pub(crate) subject: String,
    /// The SHA-256 of its payload, which a verdict names an acceptance by.
    pub(crate) digest: Hash,
    detail: serde_json::Value,
    pub(crate) signer: RecordSigner,
    /// Every host whose signature on it counts. One that two hosts signed is
    /// nobody's (spec 222 section 3.2).
    hosts: Vec<String>,
    /// The tree of the revision it was submitted for, by the cell's word.
    submitted: Option<CandidateTree>,
}

impl Line {
    /// The record, when it is evidence; `Ok(None)` for one of another kind, and
    /// `Err` for one that does not read.
    fn read(record: &RunRecord) -> Result<Option<Line>, ()> {
        let bytes = record.bytes.as_deref().ok_or(())?;
        let line = Line::of_bytes(bytes, record.signer.clone(), record.submitted.clone())?;
        Ok(line.map(|line| Line {
            hosts: record.hosts.clone(),
            ..line
        }))
    }

    /// The same from a record's bytes, and who alone signed it.
    pub(crate) fn of_bytes(
        bytes: &[u8],
        signer: RecordSigner,
        submitted: Option<CandidateTree>,
    ) -> Result<Option<Line>, ()> {
        let line: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| ())?;
        let payload = line.get("payload").ok_or(())?;
        let text = |k: &str| payload.get(k).and_then(|v| v.as_str()).ok_or(());
        let attempt = payload.get("attempt").and_then(|v| v.as_u64()).ok_or(())?;
        let run = text("run_id")?.to_string();
        if text("kind")? != "evidence" {
            return Ok(None);
        }
        let at = line.get("timestamp").and_then(|v| v.as_str());
        // A record without a time does not read.
        at.and_then(evidence_time).ok_or(())?;
        let digest = crate::hash::sha256_hex(&serde_json::to_vec(payload).map_err(|_| ())?);
        Ok(Some(Line {
            run,
            attempt: attempt.to_string(),
            subject: text("subject")?.to_string(),
            digest: Hash::from_hex(&digest).map_err(|_| ())?,
            detail: payload.get("detail").cloned().unwrap_or_default(),
            hosts: match &signer {
                RecordSigner::Host(host) => vec![host.clone()],
                _ => Vec::new(),
            },
            signer,
            submitted,
        }))
    }

    pub(crate) fn text(&self, k: &str) -> Option<&str> {
        self.detail.get(k)?.as_str()
    }

    /// The host whose signature on it counts.
    pub(crate) fn host(&self) -> Option<&str> {
        match &self.signer {
            RecordSigner::Host(host) => Some(host),
            _ => None,
        }
    }

    /// Whether keys of two hosts signed it, so that it is nobody's.
    fn by_two_hosts(&self) -> bool {
        self.hosts.len() > 1
    }

    /// The attempt whose record it is.
    pub(crate) fn attempt(&self) -> Attempt<'_> {
        (&self.run, &self.attempt, self.host())
    }

    fn of(&self, run: &str, attempt: &str) -> bool {
        self.run == run && self.attempt == attempt
    }

    /// Whether it is an acceptance that `attempt`'s host signed, alone or with
    /// another.
    fn accepts_for(&self, (run, attempt, host): Attempt<'_>) -> bool {
        self.subject == ACCEPTANCE
            && self.of(run, attempt)
            && host.is_some_and(|host| self.hosts.iter().any(|h| h == host))
    }

    /// The number a run gave its acceptance, in the order of its record.
    fn number(&self) -> Option<(usize, &str)> {
        self.text("id").map(|id| (id.len(), id))
    }

    /// Who produced it. The host is the one whose key signed it; `session` is
    /// the provider's identity, when the record states one.
    fn origin(&self, session: Option<&str>) -> RecordOrigin {
        RecordOrigin {
            session: RecordSession {
                host: match &self.signer {
                    RecordSigner::Host(host) => Some(host.clone()),
                    _ => None,
                },
                run: self.run.clone(),
                attempt: self.attempt.clone(),
                session: session.filter(|s| !s.is_empty()).map(str::to_string),
            },
            cell: false,
            signer: self.signer.clone(),
        }
    }
}

/// A tree id as a run's record writes it, without its object format, which its
/// length gives: 40 hex digits are SHA-1, 64 are SHA-256.
pub(crate) fn tree_of(oid: &str) -> Option<CandidateTree> {
    let format = match oid.len() {
        40 => "sha1",
        64 => "sha256",
        _ => return None,
    };
    Some(CandidateTree {
        format: format.into(),
        oid: oid.into(),
    })
}

/// An attempt is one host's (spec 222 section 3.2): its run, its number, and the
/// host that signed its records, or `None` where no signature shows one.
pub(crate) type Attempt<'a> = (&'a str, &'a str, Option<&'a str>);

/// The attempts that wrote `tree`'s content, `named` first: each with an
/// acceptance of it, whatever its word and whether or not a later one replaced
/// it (spec 222 section 3.1).
pub(crate) fn authors(
    lines: &[Line],
    named: Option<&Execution>,
    tree: Option<&CandidateTree>,
) -> Vec<Author> {
    let of = |subject: &'static str| lines.iter().filter(move |l| l.subject == subject);
    let (signed, unsigned): (Vec<&Line>, Vec<&Line>) = of(ACCEPTANCE)
        .filter(|a| match a.text("tree").and_then(tree_of) {
            Some(named) => Some(&named) == tree,
            // One that says of no tree what it is about may be about this one,
            // while no later acceptance of its attempt says more.
            None => {
                a.submitted.as_ref().is_none_or(|t| Some(t) == tree)
                    && (a.host().is_none() || !replaced(a, lines))
            }
        })
        .partition(|a| a.host().is_some());
    let mut attempts: Vec<Attempt<'_>> = named
        .map(|e| (e.run.as_str(), e.attempt.as_str(), Some(e.host.as_str())))
        .into_iter()
        .collect();
    let mut add = |attempt| {
        if !attempts.contains(&attempt) {
            attempts.push(attempt);
        }
    };
    for a in &signed {
        add(a.attempt());
    }
    // An unsigned one shows no host. It adds nothing beside a signed one of the
    // same run and attempt that makes an author. One that two hosts signed may be
    // either's, and is never passed over.
    for a in unsigned {
        if a.by_two_hosts() || !signed.iter().any(|b| b.of(&a.run, &a.attempt)) {
            add(a.attempt());
        }
    }
    attempts
        .into_iter()
        .map(|(run, attempt, host)| Author {
            run: run.into(),
            attempt: attempt.into(),
            host: host.map(str::to_string),
            sessions: of(SESSION)
                .filter(|l| l.of(run, attempt))
                // An unsigned one may be this host's, and serves nobody.
                .filter(|l| l.host().is_none() || l.host() == host)
                .map(|l| l.origin(l.text("session")))
                .collect(),
        })
        .collect()
}

/// Whether a later acceptance that its host alone signed stands in place of `a`.
/// Two that share the highest number replace each other by nothing. While one
/// that its host signed, alone or with another, has no number, nothing says
/// which is last, and none is replaced (spec 222 section 3.2).
fn replaced(a: &Line, lines: &[Line]) -> bool {
    let attempt = a.attempt();
    let signed = || lines.iter().filter(|l| l.accepts_for(attempt));
    signed().all(|l| l.number().is_some())
        && signed().any(|l| !l.by_two_hosts() && l.number() > a.number())
}

/// The acceptance in force of `attempt`: the last one its host alone signed (spec
/// 082 section 3.5). The number in its id says which is last, and nothing else
/// does (spec 222 section 3.2). None is in force where two share that number and
/// differ, where one has no number, and where one that a second host signed too
/// has a number that is not lower.
pub(crate) fn in_force<'a>(lines: &'a [Line], attempt: Attempt<'_>) -> Option<&'a Line> {
    let signed: Vec<&Line> = lines.iter().filter(|l| l.accepts_for(attempt)).collect();
    let last = *signed
        .iter()
        .filter(|l| !l.by_two_hosts())
        .max_by_key(|l| l.number())?;
    let clear = signed
        .iter()
        .filter(|l| l.by_two_hosts() || l.digest != last.digest)
        .all(|l| l.number().is_some() && l.number() < last.number());
    (last.number().is_some() && clear).then_some(last)
}

/// A judge's record as the evaluator takes it. Its tree is that of the
/// acceptance it names, in whichever attempt. Findings whose acceptance is not
/// in the bundle or names no tree are about the tree they were submitted for
/// (spec 219 section 3.2), and about the candidate's when that is not stated
/// either.
pub(crate) fn judge(
    line: &Line,
    lines: &[Line],
    acceptance: Option<&Line>,
    tree: Option<&CandidateTree>,
) -> JudgeRecord {
    let verdict = match line.text("verdict") {
        Some("no-findings") => JudgeVerdict::NoFindings,
        Some("no-verdict") => JudgeVerdict::NoVerdict,
        // `findings`, and a word this reader does not know.
        _ => JudgeVerdict::Findings,
    };
    let named = line.text("acceptance").and_then(|d| Hash::from_hex(d).ok());
    let on = lines
        .iter()
        .find(|l| l.subject == ACCEPTANCE && Some(l.digest) == named);
    let about = on.and_then(|a| a.text("tree")).and_then(tree_of);
    // A verdict names the commit it read, which is the acceptance's.
    let same = on.is_some_and(|a| {
        a.text("candidate").is_some() && a.text("candidate") == line.text("candidate")
    });
    let session = line
        .detail
        .get("reviewJudge")
        .and_then(|j| j.get("session"));
    JudgeRecord {
        acceptance: named,
        verdict,
        in_force: same && named == acceptance.map(|a| a.digest),
        tree: match verdict {
            JudgeVerdict::Findings => about
                .or_else(|| line.submitted.clone())
                .or_else(|| tree.cloned()),
            _ => about.filter(|_| same),
        },
        origin: line.origin(session.and_then(|s| s.as_str())),
    }
}

/// The authors of the candidate's tree, the acceptance in force and the judge
/// records, from every host record the bundle carries, whichever attempt and
/// revision it is about (spec 170 section 3.4, spec 219 section 3). A record
/// that does not read, or whose bytes are erased, may be an author's or a
/// judge's with findings, so with one of them nothing is supplied. One that is
/// shown to be a session record is neither, and matters only to an author it is
/// shown to be of (spec 222 section 3.4).
pub(super) fn independence(
    evidence: &mut DelegatedEvidence,
    registered: Option<&Via>,
    records: &[RunRecord],
) {
    let Some(Via { execution, .. }) = registered else {
        return;
    };
    let (lost, kept): (Vec<_>, Vec<_>) = records.iter().partition(|r| r.lost_session.is_some());
    let Ok(lines) = kept
        .into_iter()
        .filter_map(|r| Line::read(r).transpose())
        .collect::<Result<Vec<Line>, ()>>()
    else {
        return;
    };
    let tree = evidence.tree.clone();
    let authors = authors(&lines, Some(execution), tree.as_ref());
    let of_an_author = |r: &&RunRecord| {
        let of = r.lost_session.as_ref().and_then(Option::as_ref);
        of.is_some_and(|(run, n)| authors.iter().any(|a| (&a.run, &a.attempt) == (run, n)))
    };
    if lost.iter().any(of_an_author) {
        return;
    }
    evidence.authors = authors;
    let named = (
        execution.run.as_str(),
        execution.attempt.as_str(),
        Some(execution.host.as_str()),
    );
    let acceptance = in_force(&lines, named);
    evidence.judges = lines
        .iter()
        .filter(|l| l.subject == VERDICT)
        .map(|l| judge(l, &lines, acceptance, tree.as_ref()))
        .collect();
    evidence.acceptance = acceptance.map(|a| AcceptanceRecord {
        digest: a.digest,
        word: a.text("word").unwrap_or_default().into(),
        tree: a.text("tree").and_then(tree_of),
        origin: a.origin(None),
    });
}

/// `evidence`, read past `erased` records of a run, completed by what those
/// records could have said (spec 219 section 3.4): an author's session, the
/// acceptance in force or a judge's `no-findings`, each one record. `None` where
/// that takes more records than were erased, since then no content of theirs
/// makes a delegated decision count.
pub(super) fn completed(
    mut evidence: DelegatedEvidence,
    registered: Option<&Via>,
    erased: usize,
) -> Option<DelegatedEvidence> {
    let tree = evidence.tree.clone()?;
    let mut taken = 0;
    // An attempt's own records are signed by its host (spec 222 section 3.2).
    let mut said = |run: &str, attempt: &str, by: Option<&str>| {
        taken += 1;
        let session = format!("erased record {taken}");
        let host = by.map_or_else(|| session.clone(), str::to_string);
        RecordOrigin {
            session: RecordSession {
                host: Some(host.clone()),
                run: run.into(),
                attempt: attempt.into(),
                session: Some(session),
            },
            cell: false,
            signer: RecordSigner::Host(host),
        }
    };
    for a in &mut evidence.authors {
        if a.sessions.is_empty() {
            let session = said(&a.run, &a.attempt, a.host.as_deref());
            a.sessions.push(session);
        }
    }
    let named = &registered?.execution;
    let accepted = evidence.acceptance.as_ref().is_some_and(|a| {
        a.word == "accepted" && a.tree.as_ref() == Some(&tree) && a.origin.signed()
    });
    if !accepted {
        // The one a judge's record names that is not in the bundle.
        let on = evidence
            .judges
            .iter_mut()
            .rev()
            .filter(|j| j.verdict == JudgeVerdict::NoFindings && j.tree.is_none())
            .find(|j| j.acceptance.is_some());
        let digest = on.map_or(Hash::of(b"an erased acceptance"), |j| {
            j.in_force = true;
            j.tree = Some(tree.clone());
            j.acceptance.expect("found by it")
        });
        evidence.acceptance = Some(AcceptanceRecord {
            digest,
            word: "accepted".into(),
            tree: Some(tree.clone()),
            origin: said(&named.run, &named.attempt, Some(&named.host)),
        });
    }
    let on = evidence.acceptance.as_ref().map(|a| a.digest);
    let judged =
        |j: &JudgeRecord| j.in_force && j.verdict == JudgeVerdict::NoFindings && j.acceptance == on;
    if !evidence.judges.iter().any(judged) {
        evidence.judges.push(JudgeRecord {
            acceptance: on,
            verdict: JudgeVerdict::NoFindings,
            in_force: true,
            tree: Some(tree),
            origin: said(&named.run, &named.attempt, None),
        });
    }
    (taken <= erased).then_some(evidence)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::via::{Claimed, Execution};

    const TREE: &str = "7ee07ee07ee07ee07ee07ee07ee07ee07ee07ee0";

    fn via() -> Via {
        Via {
            delegation: "00".into(),
            chain: "00".into(),
            execution: Execution {
                repository: "r".into(),
                spec: "s".into(),
                run: "run-7".into(),
                attempt: "2".into(),
                branch_prefix: "p/".into(),
                host: "author".into(),
                host_key: "00".into(),
            },
            branch: None,
            claimed: Claimed {
                provider: "openai".into(),
                account: "a".into(),
                model: None,
            },
        }
    }

    /// A record of `run-7`'s second attempt, at `second`, signed by `host`.
    fn record(second: u32, host: &str, subject: &str, detail: Json) -> RunRecord {
        of_attempt(2, second, host, subject, detail)
    }

    fn of_attempt(n: u32, second: u32, host: &str, subject: &str, detail: Json) -> RunRecord {
        let line = json!({
            "id": "x", "timestamp": format!("2026-09-21T14:13:{second:02}Z"),
            "payload": {
                "kind": "evidence", "run_id": "run-7", "attempt": n,
                "subject": subject, "detail": detail,
            },
        });
        RunRecord {
            erased_since: None,
            lost_session: None,
            bytes: Some(line.to_string().into_bytes()),
            signer: RecordSigner::Host(host.into()),
            hosts: vec![host.into()],
            submitted: None,
        }
    }

    fn accepted(second: u32, candidate: &str) -> RunRecord {
        numbered(second, second, candidate)
    }

    fn numbered(id: u32, second: u32, candidate: &str) -> RunRecord {
        let detail = json!({
            "id": format!("acceptance-{id:06}"),
            "word": "accepted", "candidate": candidate, "tree": TREE,
        });
        record(second, "author", "acceptance", detail)
    }

    /// The digest a verdict names `record` by.
    fn named(record: &RunRecord) -> String {
        let line: Json = serde_json::from_slice(record.bytes.as_ref().unwrap()).unwrap();
        crate::hash::sha256_hex(&serde_json::to_vec(&line["payload"]).unwrap())
    }

    fn verdict(word: &str, candidate: &str, acceptance: &str) -> RunRecord {
        let detail = json!({
            "verdict": word, "candidate": candidate, "acceptance": acceptance,
            "reviewJudge": {"adapter": "x", "model": null, "session": "judge-1"},
        });
        record(30, "other", "review-verdict", detail)
    }

    fn read(records: &[RunRecord]) -> DelegatedEvidence {
        let mut out = DelegatedEvidence {
            tree: tree_of(TREE),
            ..DelegatedEvidence::default()
        };
        independence(&mut out, Some(&via()), records);
        out
    }

    #[test]
    fn the_acceptance_and_its_judge_are_read_with_their_hosts() {
        let acceptance = accepted(10, "c1");
        let digest = named(&acceptance);
        let out = read(&[verdict("no-findings", "c1", &digest), acceptance]);
        let tree = tree_of(TREE);
        assert_eq!(tree.as_ref().unwrap().format, "sha1");
        let a = out.acceptance.unwrap();
        assert_eq!((a.word.as_str(), &a.tree), ("accepted", &tree));
        assert_eq!(a.origin.session.host.as_deref(), Some("author"));
        // An acceptance states no session, and none is made up for it.
        assert_eq!(a.origin.session.session, None);
        assert!(a.origin.signed());
        let [j] = out.judges.as_slice() else {
            panic!("{:?}", out.judges);
        };
        assert_eq!(
            (j.acceptance, j.verdict),
            (Some(a.digest), JudgeVerdict::NoFindings)
        );
        assert!(j.in_force && j.tree == tree && j.origin.signed());
        assert_eq!(j.origin.session.host.as_deref(), Some("other"));
        assert_eq!(j.origin.session.session.as_deref(), Some("judge-1"));
    }

    /// The two lines are a run's record as `statecraft_run::review::append`
    /// wrote it (spec 082 section 3.5), so the digest in the verdict is the
    /// writer's and not one this test computes.
    #[test]
    fn a_verdict_the_product_wrote_names_the_acceptance_it_wrote() {
        let records: Vec<_> = include_str!("../../tests/vectors/judged-run-record-v1.jsonl")
            .lines()
            .map(|line| RunRecord {
                erased_since: None,
                lost_session: None,
                bytes: Some(line.as_bytes().to_vec()),
                signer: RecordSigner::Host("author".into()),
                hosts: vec!["author".into()],
                submitted: None,
            })
            .collect();
        let out = read(&records);
        assert_eq!(
            out.acceptance.unwrap().digest.to_hex(),
            "1777cf482e73924c2eb844acbde5d336a3ca0a3635aa5ccc97d32cb4b49b1289"
        );
        let [j] = out.judges.as_slice() else {
            panic!("{:?}", out.judges);
        };
        assert!(j.in_force && j.verdict == JudgeVerdict::NoFindings);
        assert_eq!(j.tree, tree_of(TREE));
        assert_eq!(j.origin.session.session.as_deref(), Some("judge-1"));
    }

    #[test]
    fn only_a_verdict_on_the_acceptance_in_force_is_in_force() {
        let (first, second) = (accepted(10, "c1"), accepted(20, "c2"));
        let (old, new) = (named(&first), named(&second));
        let out = read(&[
            second,
            first,
            verdict("no-findings", "c1", &old),
            // It names the acceptance in force and read another commit.
            verdict("no-findings", "c1", &new),
            verdict("no-findings", "c2", &new),
        ]);
        assert_eq!(out.acceptance.unwrap().digest.to_hex(), new);
        let stands: Vec<_> = out
            .judges
            .iter()
            .map(|j| (j.in_force, j.tree.is_some()))
            .collect();
        assert_eq!(stands, [(false, true), (false, false), (true, true)]);
    }

    fn session(second: u32, host: &str, session: Json) -> RunRecord {
        let detail = json!({"adapter": "claude-code", "model": "m", "session": session});
        record(second, host, "attempt-session", detail)
    }

    #[test]
    fn the_authoring_session_is_the_attempts_own_record() {
        let out = read(&[session(1, "author", json!("s-1"))]);
        let [author] = out.authors.as_slice() else {
            panic!("{:?}", out.authors);
        };
        let [own] = author.sessions.as_slice() else {
            panic!("{author:?}");
        };
        assert_eq!(own.session.session.as_deref(), Some("s-1"));
        assert_eq!(own.session.host.as_deref(), Some("author"));
        assert_eq!(
            (own.session.run.as_str(), own.session.attempt.as_str()),
            ("run-7", "2")
        );
        assert!(own.signed());
        // Without an acceptance there is no other evidence.
        assert!(out.acceptance.is_none() && out.judges.is_empty());
        // The builder a verdict names is not that record.
        let acceptance = accepted(10, "c1");
        let digest = named(&acceptance);
        let out = read(&[acceptance, verdict("no-findings", "c1", &digest)]);
        assert!(out.authors[0].sessions.is_empty() && out.acceptance.is_some());
    }

    /// Spec 219 section 3.1: each session in an author's records is its own.
    #[test]
    fn every_author_has_each_session_it_recorded() {
        let out = read(&[
            session(1, "author", json!("s-1")),
            session(2, "other", json!("s-2")),
        ]);
        let named: Vec<_> = out.authors[0]
            .sessions
            .iter()
            .map(|o| (o.session.host.as_deref(), o.session.session.as_deref()))
            .collect();
        assert_eq!(named, [(Some("author"), Some("s-1"))], "another host's");
        let twice = read(&[
            session(1, "author", json!("s-1")),
            session(2, "author", json!("s-2")),
        ]);
        assert_eq!(twice.authors[0].sessions.len(), 2);
        for none in [Json::Null, json!(""), json!(7)] {
            let out = read(&[session(1, "author", none)]);
            assert_eq!(out.authors[0].sessions[0].session.session, None);
        }
    }

    /// The attempts that are authors, as `attempt` numbers.
    fn wrote(records: &[RunRecord]) -> Vec<String> {
        let attempts = read(records).authors;
        attempts.into_iter().map(|a| a.attempt).collect()
    }

    /// Spec 222 section 3.1: each acceptance says what its attempt wrote,
    /// whatever its word and whether or not a later one replaced it.
    #[test]
    fn every_author_is_an_attempt_with_an_acceptance_of_the_tree() {
        let of = |n: u32, id: u32, second: u32, word: &str, tree: Json| {
            let detail = json!({
                "id": format!("acceptance-{id:06}"),
                "word": word, "candidate": "c9", "tree": tree,
            });
            of_attempt(n, second, "author", "acceptance", detail)
        };
        let (this, other) = (json!(TREE), json!("ab".repeat(20)));
        let submitted = |mut r: RunRecord, oid: &str| {
            r.submitted = tree_of(oid);
            r
        };
        let unsigned = |mut r: RunRecord| {
            r.signer = RecordSigner::Unqualified("unsigned".into());
            r.hosts.clear();
            r
        };
        let case = |records: &[RunRecord], authors: &[&str]| {
            assert_eq!(wrote(records), authors);
        };
        case(&[of(3, 1, 1, "accepted", this.clone())], &["2", "3"]);
        case(&[of(3, 1, 1, "failed", this.clone())], &["2", "3"]);
        case(&[of(3, 1, 1, "accepted", other.clone())], &["2"]);
        // SHA-256 is another tree, whatever its digits are.
        case(&[of(3, 1, 1, "accepted", json!("7e".repeat(32)))], &["2"]);
        let first = || of(3, 1, 1, "accepted", this.clone());
        let later = || of(3, 2, 2, "accepted", other.clone());
        case(&[first(), later()], &["2", "3"]);
        case(&[first(), unsigned(later())], &["2", "3"]);
        // One that names no tree is of the tree it was submitted for.
        let none = || of(3, 1, 1, "failed", Json::Null);
        case(&[submitted(none(), TREE)], &["2", "3"]);
        case(&[submitted(none(), &"ab".repeat(20))], &["2"]);
        case(&[none()], &["2", "3"]);
        // While no later one of its attempt says more.
        case(&[none(), later()], &["2"]);
        case(&[none(), unsigned(later())], &["2", "3"]);
    }

    /// Spec 219 section 3.2: whose tree a judge's findings are about.
    #[test]
    fn every_finding_is_about_the_tree_of_its_acceptance() {
        let about = |records: &[RunRecord]| {
            let judges = read(records).judges;
            assert_eq!(judges.len(), 1);
            judges[0].tree.clone()
        };
        let other = "ab".repeat(20);
        let of_tree = |tree: Json| {
            let detail = json!({
                "id": "acceptance-000001", "word": "accepted", "candidate": "c9", "tree": tree,
            });
            of_attempt(3, 1, "author", "acceptance", detail)
        };
        let on = |a: &RunRecord, submitted: Option<&str>| {
            let mut v = verdict("findings", "c9", &named(a));
            v.submitted = submitted.and_then(tree_of);
            v.signer = RecordSigner::Unqualified("unsigned".into());
            v.hosts.clear();
            v
        };
        let (this, that) = (of_tree(json!(TREE)), of_tree(json!(other)));
        // The acceptance's own tree, whatever they were submitted for.
        let v = on(&this, Some(&other));
        assert_eq!(about(&[this, v]), tree_of(TREE));
        let v = on(&that, Some(TREE));
        assert_eq!(about(&[that, v]), tree_of(&other));
        // Without one, what they were submitted for; unstated, the candidate.
        for (submitted, tree) in [
            (Some(TREE), TREE),
            (Some(other.as_str()), other.as_str()),
            (None, TREE),
        ] {
            let no_tree = of_tree(Json::Null);
            let v = on(&no_tree, submitted);
            assert_eq!(about(&[no_tree, v]), tree_of(tree));
            let v = on(&of_tree(json!(TREE)), submitted);
            assert_eq!(about(&[v]), tree_of(tree));
        }
    }

    #[test]
    fn a_word_no_reader_knows_bars_as_findings_does() {
        let acceptance = accepted(10, "c1");
        let digest = named(&acceptance);
        for (word, read_as) in [
            ("findings", JudgeVerdict::Findings),
            ("fine", JudgeVerdict::Findings),
            ("no-verdict", JudgeVerdict::NoVerdict),
        ] {
            let out = read(&[accepted(10, "c1"), verdict(word, "c1", &digest)]);
            assert_eq!(out.judges[0].verdict, read_as, "{word}");
        }
    }

    #[test]
    fn an_empty_session_is_none() {
        let acceptance = accepted(10, "c1");
        let digest = named(&acceptance);
        let detail = json!({
            "verdict": "no-findings", "candidate": "c1", "acceptance": digest,
            "reviewJudge": {"adapter": "x", "model": null, "session": ""},
        });
        let out = read(&[acceptance, record(30, "other", "review-verdict", detail)]);
        assert_eq!(out.judges[0].origin.session.session, None);
    }

    /// Spec 222 section 3.2: an acceptance that two hosts signed puts none in
    /// force, for the attempt that either of them has.
    #[test]
    fn every_author_s_last_acceptance_is_signed_by_its_host_alone() {
        let by = |hosts: &[&str], record: RunRecord| RunRecord {
            signer: RecordSigner::Unqualified("signed-by-two-hosts".into()),
            hosts: hosts.iter().map(|h| h.to_string()).collect(),
            ..record
        };
        let unnumbered = || {
            let detail = json!({"word": "accepted", "candidate": "c2", "tree": TREE});
            record(21, "author", "acceptance", detail)
        };
        let mine = ["author", "other"];
        for (name, other, stands) in [
            ("a later one", by(&mine, accepted(20, "c2")), false),
            (
                "one of its number",
                by(&mine, numbered(10, 11, "c2")),
                false,
            ),
            ("its own bytes", by(&mine, accepted(10, "c1")), false),
            ("one without a number", by(&mine, unnumbered()), false),
            ("an earlier one", by(&mine, accepted(5, "c2")), true),
            (
                "two others'",
                by(&["other", "third"], accepted(20, "c2")),
                true,
            ),
            ("its host's without a number", unnumbered(), false),
        ] {
            let acceptance = accepted(10, "c1");
            let digest = named(&acceptance);
            let out = read(&[acceptance, other]);
            let found = out.acceptance.map(|a| a.digest.to_hex());
            assert_eq!(found, stands.then_some(digest), "{name}");
        }
        assert!(read(&[unnumbered()]).acceptance.is_none());
    }

    #[test]
    fn what_cannot_be_read_leaves_nothing_supplied() {
        let digest = named(&accepted(10, "c1"));
        let unread = |bytes: Option<&[u8]>| RunRecord {
            erased_since: None,
            lost_session: None,
            bytes: bytes.map(<[u8]>::to_vec),
            signer: RecordSigner::Unqualified("unsigned".into()),
            hosts: vec![],
            submitted: None,
        };
        for (name, extra) in [
            ("erased bytes", unread(None)),
            ("no record", unread(Some(b"{}"))),
            ("no JSON", unread(Some(b"-"))),
        ] {
            let out = read(&[
                accepted(10, "c1"),
                verdict("no-findings", "c1", &digest),
                extra,
            ]);
            assert!(
                out.authors.is_empty() && out.acceptance.is_none() && out.judges.is_empty(),
                "{name}"
            );
        }
    }

    #[test]
    fn every_author_has_one_clear_last_acceptance() {
        // The number says it, whatever the clock said.
        let later = numbered(11, 5, "c1");
        let digest = named(&later);
        let out = read(&[accepted(10, "c1"), later]);
        assert_eq!(out.acceptance.unwrap().digest.to_hex(), digest);
        let out = read(&[accepted(10, "c1"), numbered(10, 12, "c2")]);
        assert_eq!(out.acceptance, None, "two with one number");
    }

    #[test]
    fn every_author_has_its_own_acceptance() {
        let detail = json!({
            "id": "acceptance-000001", "word": "accepted", "candidate": "c1", "tree": TREE,
        });
        let other = of_attempt(1, 10, "author", "acceptance", detail);
        assert_eq!(read(&[other]).acceptance, None);
        // A direct submission names no attempt.
        let mut out = DelegatedEvidence::default();
        independence(&mut out, None, &[accepted(10, "c1")]);
        assert_eq!(out, DelegatedEvidence::default());
    }

    #[test]
    fn a_signature_that_does_not_qualify_is_not_a_hosts() {
        let mut acceptance = accepted(10, "c1");
        acceptance.signer = RecordSigner::Unqualified("key-revoked".into());
        acceptance.hosts.clear();
        let out = read(&[acceptance]);
        assert_eq!(out.acceptance, None);
        let hosts: Vec<_> = out.authors.iter().map(|a| a.host.as_deref()).collect();
        assert_eq!(hosts, [Some("author"), None]);
    }
}
