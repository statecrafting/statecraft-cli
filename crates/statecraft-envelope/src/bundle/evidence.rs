//! What the reader supplies the evaluator for a delegated decision (spec 170
//! sections 3.3, 3.5 and 3.6; spec 184 section 3): from the registration its
//! `tree` and whether it names a `base`, and for each decision the cell's
//! record of its chain, its grant with the grant's own act, and a revocation;
//! and, from the host records, the authoring attempt's session (spec 216
//! section 3.3), the acceptance and the judges (section 3.4).
//!
//! [`super::carriage`] has already failed a bundle whose signed parts do not
//! agree, so what is missing here is only absent. The owner key set is not read
//! yet: without it every delegated decision counts as none, whatever this
//! module supplies.

use std::collections::BTreeMap;

use super::carriage::{ChainClaim, chain_records};
use super::host_keys::RunRecord;
use super::{PlatformRun, Reader, Resolved};
use crate::admission::{
    AcceptanceRecord, AdmissionInput, CandidateTree, ChainRecord, ChainRoot, DelegatedCount,
    DelegatedDecision, DelegatedEvidence, GrantAct, GrantRecord, JudgeRecord, JudgeVerdict,
    Prescreen, RecordOrigin, RecordSession, RecordSigner, assess,
};
use crate::attestation::{AttestationId, Principal, PrincipalKind};
use crate::delegation::DelegationGranted;
use crate::dimensions::{AdmissionPolicy, DecisionKind};
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Codec, Hash};
use crate::hlc::Hlc;
use crate::host::evidence_time;
use crate::human_act::{self, Act, Record};
use crate::issuer::VerifiedRootSet;
use crate::passkey::Credential;
use crate::value::Value;
use crate::via::{Submitter, Via};

/// The kind of the act that makes a grant.
const DELEGATION_GRANT: &str = "delegation.grant";
/// The subjects of an acceptance and of a judge's verdict (spec 082 section
/// 3.5).
const ACCEPTANCE: &str = "acceptance";
const VERDICT: &str = "review-verdict";
/// The authoring attempt's own record of its session (spec 216 section 3.3).
const SESSION: &str = "attempt-session";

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
/// is its verified `platform` run.
pub(super) fn read(
    r: &mut Reader<'_>,
    pinned: &VerifiedRootSet,
    resolved: &Resolved,
    run: Option<&PlatformRun>,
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
                revoked: run.revoked.contains(&via.delegation),
            },
        );
    }
    Ok(out)
}

/// How each delegated approval counts on `evidence`, asked as the admission
/// asks it. Without a readable submitter nothing is evaluated.
pub(super) fn counts(
    policy: &AdmissionPolicy,
    resolved: &Resolved,
    registration: Hash,
    evidence: &DelegatedEvidence,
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
        .map(|d| (d.id.0, assess(policy, &input, evidence, d)))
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

/// One line of a run's record, as its host wrote and signed it.
struct Line {
    subject: String,
    /// The record's own time.
    at: Hlc,
    /// The SHA-256 of its payload, which a verdict names an acceptance by.
    digest: Hash,
    detail: serde_json::Value,
    signer: RecordSigner,
}

impl Line {
    /// The record, when it is evidence of `attempt` of `run`; `Ok(None)` for
    /// any other record, and `Err` for one that does not read.
    fn read(record: &RunRecord, run: &str, attempt: &str) -> Result<Option<Line>, ()> {
        let bytes = record.bytes.as_deref().ok_or(())?;
        let line: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| ())?;
        let payload = line.get("payload").ok_or(())?;
        let text = |k: &str| payload.get(k).and_then(|v| v.as_str()).ok_or(());
        let number = payload.get("attempt").and_then(|v| v.as_u64()).ok_or(())?;
        if text("kind")? != "evidence" || text("run_id")? != run || number.to_string() != attempt {
            return Ok(None);
        }
        let at = line.get("timestamp").and_then(|v| v.as_str());
        let digest = crate::hash::sha256_hex(&serde_json::to_vec(payload).map_err(|_| ())?);
        Ok(Some(Line {
            subject: text("subject")?.to_string(),
            at: at.and_then(evidence_time).ok_or(())?,
            digest: Hash::from_hex(&digest).map_err(|_| ())?,
            detail: payload.get("detail").cloned().unwrap_or_default(),
            signer: record.signer.clone(),
        }))
    }

    fn text(&self, k: &str) -> Option<&str> {
        self.detail.get(k)?.as_str()
    }

    /// Who produced it. The host is the one whose key signed it; `session` is
    /// the provider's identity, when the record states one.
    fn origin(&self, run: &str, attempt: &str, session: Option<&str>) -> RecordOrigin {
        RecordOrigin {
            session: RecordSession {
                host: match &self.signer {
                    RecordSigner::Host(host) => Some(host.clone()),
                    _ => None,
                },
                run: run.into(),
                attempt: attempt.into(),
                session: session.filter(|s| !s.is_empty()).map(str::to_string),
            },
            cell: false,
            signer: self.signer.clone(),
        }
    }
}

/// A tree id as a run's record writes it, without its object format, which its
/// length gives: 40 hex digits are SHA-1, 64 are SHA-256.
fn tree_of(oid: &str) -> Option<CandidateTree> {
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

/// The authoring attempt's own record of its session. Two that name different
/// sessions, or that different hosts signed, leave it open which is meant.
fn authoring<'a>(
    mut own: impl Iterator<Item = &'a Line>,
    run: &str,
    attempt: &str,
) -> Option<RecordOrigin> {
    let origin = |l: &Line| l.origin(run, attempt, l.text("session"));
    let first = origin(own.next()?);
    own.all(|l| origin(l) == first).then_some(first)
}

/// The authoring attempt's session, its acceptance and its judge records
/// (section 3.4), from the host records the bundle carries. A record that does not
/// read, or whose bytes are erased, may be a judge's with findings, so with
/// one of them nothing is supplied.
pub(super) fn independence(
    evidence: &mut DelegatedEvidence,
    registered: Option<&Via>,
    records: &[RunRecord],
) {
    let Some(Via { execution, .. }) = registered else {
        return;
    };
    let (run, attempt) = (execution.run.as_str(), execution.attempt.as_str());
    let Ok(lines) = records
        .iter()
        .filter_map(|r| Line::read(r, run, attempt).transpose())
        .collect::<Result<Vec<Line>, ()>>()
    else {
        return;
    };
    let of = |subject: &'static str| lines.iter().filter(move |l| l.subject == subject);
    evidence.authoring = authoring(of(SESSION), run, attempt);
    // The one in force is the attempt's last (spec 082 section 3.5), which its
    // id numbers in the order of the run's record. Its time has to agree: a
    // clock set back, or two at one time, leaves it open which is meant.
    let number = |l: &Line| l.text("id").map(|id| (id.len(), id.to_string()));
    let Some(acceptance) = of(ACCEPTANCE).max_by_key(|l| l.at) else {
        return;
    };
    let last = number(acceptance);
    let settled = last.is_some()
        && of(ACCEPTANCE)
            .filter(|l| l.digest != acceptance.digest)
            .all(|l| l.at < acceptance.at && number(l).is_some_and(|n| Some(n) < last));
    if !settled {
        return;
    }
    let candidate = acceptance.text("candidate");
    let tree = acceptance.text("tree").and_then(tree_of);
    let judges = of(VERDICT)
        .map(|l| {
            let named = l.text("acceptance").and_then(|d| Hash::from_hex(d).ok())?;
            // A verdict names the commit it read. Its tree is that of the
            // acceptance it names, when both name one commit.
            let same = candidate.is_some() && l.text("candidate") == candidate;
            let session = l.detail.get("reviewJudge").and_then(|j| j.get("session"));
            let verdict = match l.text("verdict") {
                Some("no-findings") => JudgeVerdict::NoFindings,
                Some("no-verdict") => JudgeVerdict::NoVerdict,
                // `findings`, and a word this reader does not know.
                _ => JudgeVerdict::Findings,
            };
            Some(JudgeRecord {
                acceptance: named,
                verdict,
                // Findings hold for the commit under every later acceptance
                // of it; any other verdict only under the one it names.
                in_force: same && (verdict == JudgeVerdict::Findings || named == acceptance.digest),
                tree: tree.clone().filter(|_| same),
                origin: l.origin(run, attempt, session.and_then(|s| s.as_str())),
            })
        })
        .collect::<Option<Vec<_>>>();
    // One that names no acceptance may be a judge's findings on this one.
    let Some(judges) = judges else { return };
    evidence.judges = judges;
    evidence.acceptance = Some(AcceptanceRecord {
        digest: acceptance.digest,
        word: acceptance.text("word").unwrap_or_default().into(),
        tree,
        origin: acceptance.origin(run, attempt, None),
    });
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
            bytes: Some(line.to_string().into_bytes()),
            signer: RecordSigner::Host(host.into()),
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
        let mut out = DelegatedEvidence::default();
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
            (a.digest, JudgeVerdict::NoFindings)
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
                bytes: Some(line.as_bytes().to_vec()),
                signer: RecordSigner::Host("author".into()),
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
        assert_eq!(stands, [(false, false), (false, false), (true, true)]);
    }

    fn session(second: u32, host: &str, session: Json) -> RunRecord {
        let detail = json!({"adapter": "claude-code", "model": "m", "session": session});
        record(second, host, "attempt-session", detail)
    }

    #[test]
    fn the_authoring_session_is_the_attempts_own_record() {
        let out = read(&[session(1, "author", json!("s-1"))]);
        let own = out.authoring.unwrap();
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
        assert!(out.authoring.is_none() && out.acceptance.is_some());
    }

    #[test]
    fn an_authoring_session_that_is_not_clear_is_none() {
        let first = || session(1, "author", json!("s-1"));
        for (name, second, known) in [
            ("the same again", session(2, "author", json!("s-1")), true),
            ("another session", session(2, "author", json!("s-2")), false),
            ("another host", session(2, "other", json!("s-1")), false),
            ("no session", session(2, "author", Json::Null), false),
        ] {
            let out = read(&[first(), second]);
            assert_eq!(out.authoring.is_some(), known, "{name}");
        }
        for none in [Json::Null, json!(""), json!(7)] {
            let own = read(&[session(1, "author", none)]).authoring.unwrap();
            assert_eq!(own.session.session, None);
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
    fn findings_hold_for_the_commit_under_a_later_acceptance_of_it() {
        let (first, again) = (accepted(10, "c1"), accepted(20, "c1"));
        let old = named(&first);
        let out = read(&[
            first,
            again,
            verdict("findings", "c1", &old),
            verdict("no-findings", "c1", &old),
            verdict("findings", "c2", &old),
        ]);
        let stands: Vec<_> = out.judges.iter().map(|j| j.in_force).collect();
        assert_eq!(stands, [true, false, false]);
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

    #[test]
    fn what_cannot_be_read_leaves_nothing_supplied() {
        let digest = named(&accepted(10, "c1"));
        let unread = |bytes: Option<&[u8]>| RunRecord {
            bytes: bytes.map(<[u8]>::to_vec),
            signer: RecordSigner::Unqualified("unsigned".into()),
        };
        for (name, extra) in [
            ("erased bytes", unread(None)),
            ("no record", unread(Some(b"{}"))),
            ("no JSON", unread(Some(b"-"))),
            ("another acceptance at the same time", accepted(10, "c2")),
            // The run wrote it later, and its clock had been set back.
            ("a later one with an earlier time", numbered(11, 5, "c1")),
            ("a verdict that names no acceptance", {
                let detail = json!({"verdict": "findings", "candidate": "c1"});
                record(20, "other", "review-verdict", detail)
            }),
        ] {
            let out = read(&[
                accepted(10, "c1"),
                verdict("no-findings", "c1", &digest),
                extra,
            ]);
            assert_eq!(out, DelegatedEvidence::default(), "{name}");
        }
    }

    #[test]
    fn another_attempts_records_are_no_evidence_of_this_one() {
        let detail = json!({
            "id": "acceptance-000001", "word": "accepted", "candidate": "c1", "tree": TREE,
        });
        let other = of_attempt(1, 10, "author", "acceptance", detail);
        assert_eq!(read(&[other]), DelegatedEvidence::default());
        // A direct submission names no attempt.
        let mut out = DelegatedEvidence::default();
        independence(&mut out, None, &[accepted(10, "c1")]);
        assert_eq!(out, DelegatedEvidence::default());
    }

    #[test]
    fn a_signature_that_does_not_qualify_is_not_a_hosts() {
        let mut acceptance = accepted(10, "c1");
        acceptance.signer = RecordSigner::Unqualified("key-revoked".into());
        let a = read(&[acceptance]).acceptance.unwrap();
        assert_eq!(a.origin.session.host, None);
        assert!(!a.origin.signed());
    }
}
