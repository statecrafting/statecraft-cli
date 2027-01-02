//! What erased records do to an admission (spec 199; platform spec 005 R-28
//! and O-11, spec 004 B-15).
//!
//! An admission is judged by what was erased when it was recorded. Evidence
//! erased by then supplies no verdict and refuses until it is replaced, and an
//! approval that rested on it counts for nothing. What was erased later takes
//! nothing from the recorded answer: where it can no longer be read, the
//! admission is not reproduced, and nothing here guesses.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    ARTIFACT, DecisionBundle, EVIDENCE_VERDICT, POLICY_EVAL, Reader, Resolved, parse_object_key,
    text,
};
use crate::admission::Decision;
use crate::attestation::{Attestation, AttestationId, Principal, PrincipalKind};
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Cid, Codec, Hash};
use crate::value::Value;
use crate::verdict::EvidenceVerdict;

/// The member of an artifact attestation's signed `extra` map that names the
/// evidence type.
pub(super) const TYPE: &str = "statecraft_evidence_type";
/// The member that names the artifact's kept bytes.
pub(super) const KEPT: &str = "statecraft_retained_artifact";

/// How many choices of who made the erased change requests are tried.
const CHOICES: usize = 20_000;

/// Something the evaluation read that no longer can be, and what it was.
pub(super) struct Unreadable(pub String);

/// An artifact's evidence type, as far as the bundle still states it.
#[derive(PartialEq, Eq)]
enum Type {
    Named(String),
    /// No record stated it when the admission was recorded.
    Unknown,
    /// A record stated it then and is erased since.
    ErasedSince,
}

/// An artifact of the revision.
struct Artifact {
    id: Hash,
    /// The entry that issued it.
    at: usize,
    named: Type,
    /// The first erasure of its evidence that comes before the evaluation
    /// point.
    erased: Option<usize>,
    /// Whether only its claim named its kept bytes, and that claim was erased
    /// after the evaluation point.
    kept_since: bool,
}

/// What an admission is evaluated over, once erasure is accounted for: the
/// verdicts on evidence that is not erased, and what the refusal for erased
/// evidence names, each in scope order.
pub(super) type Counted = (Vec<(AttestationId, EvidenceVerdict)>, Vec<String>);

/// What is erased of the revision's evidence and evaluations at the
/// evaluation point.
pub(super) struct Erasure {
    point: usize,
    artifacts: Vec<Artifact>,
    /// The erased artifacts and evaluations, in scope order.
    pub records: Vec<Hash>,
    /// Every record that is an erased basis for an approval.
    basis: BTreeSet<Hash>,
}

/// The erased objects an entry after their last tombstone records again: as its
/// payload, as the attestation it issues, or as that attestation's claim or
/// kept bytes. The same content has the same identifier, so an evaluation that
/// gives the same answer again records the object that was erased.
///
/// Only what is not itself erased is followed, so erased bytes a bundle carries
/// add nothing here. What does not decode is left to the walk, which reports it.
pub(super) fn recorded_again(
    bundle: &DecisionBundle,
    entries: &[Entry],
    last: &BTreeMap<Cid, usize>,
) -> BTreeSet<Cid> {
    let mut again = BTreeSet::new();
    if last.is_empty() {
        return again;
    }
    // Each object an entry records, with the entry, one step at a time: what a
    // step names is known to be erased or not before its bytes are followed.
    let mut step: Vec<(usize, Cid)> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (i, e.body.payload))
        .collect();
    for follow in [attestation_of, claim_of, kept_of] {
        again.extend(step.iter().filter_map(|(i, cid)| {
            let at = last.get(cid)?;
            (i > at).then_some(*cid)
        }));
        step = step
            .iter()
            .filter(|(_, cid)| !last.contains_key(cid) || again.contains(cid))
            .filter_map(|(i, cid)| Some((*i, bundle.objects.get(&cid.to_string_key())?)))
            .flat_map(|(i, bytes)| follow(bytes).into_iter().map(move |cid| (i, cid)))
            .collect();
    }
    again.extend(step.iter().filter_map(|(i, cid)| {
        let at = last.get(cid)?;
        (i > at).then_some(*cid)
    }));
    again
}

/// The attestation an `attestation.issued` fact names.
fn attestation_of(bytes: &[u8]) -> Vec<Cid> {
    match FactEnvelope::decode(bytes) {
        Ok(f) if f.kind == "attestation.issued" => match f.body.get("attestation") {
            Some(Value::Link(cid)) => vec![*cid],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// An attestation's claim, and the kept bytes its signed `extra` names.
fn claim_of(bytes: &[u8]) -> Vec<Cid> {
    let Ok(a) = Attestation::decode(bytes) else {
        return Vec::new();
    };
    let mut out = vec![a.body.claim];
    if let Some(Value::Link(cid)) = a.body.extra.get(KEPT) {
        out.push(*cid);
    }
    out
}

/// The kept bytes an artifact's claim names.
fn kept_of(bytes: &[u8]) -> Vec<Cid> {
    crate::cbor::decode(bytes)
        .ok()
        .and_then(|c| reference(ARTIFACT, &c))
        .as_ref()
        .and_then(|m| m.get("native")?.as_map())
        .and_then(|m| parse_object_key(text(m, "cid")?))
        .into_iter()
        .collect()
}

/// The entry that issued the admission the bundle names, or the end of the
/// entries (section 3.1).
pub(super) fn point(r: &Reader<'_>, resolved: &Resolved) -> usize {
    r.bundle
        .admission
        .and_then(|id| resolved.issued_at.get(&id).copied())
        .unwrap_or(r.bundle.entries.len())
}

/// The evidence reference an artifact's claim or a verdict's claim holds.
pub(super) fn reference(predicate: &str, claim: &Value) -> Option<BTreeMap<String, Value>> {
    let m = claim.as_map()?;
    let holder = if predicate == ARTIFACT {
        m
    } else {
        m.get("evidence")?.as_map()?
    };
    holder.get("reference")?.as_map().cloned()
}

/// The verdicts about the revision, in the order the scope recorded them,
/// leaving out those on an artifact in `without`. The order is that of the
/// admission's reasons. A verdict is about the revision when it names it, or
/// when it judges an artifact attestation in the bundle that does; one on
/// another revision's artifact, or on an attestation the bundle does not hold,
/// is not counted.
pub(super) fn verdicts(
    r: &mut Reader<'_>,
    resolved: &Resolved,
    without: &BTreeSet<Hash>,
) -> Result<Result<Vec<(AttestationId, EvidenceVerdict)>, Unreadable>, String> {
    let revision = r.bundle.revision;
    let about = |subject: &Hash| {
        *subject == revision
            || resolved
                .attestations
                .get(subject)
                .is_some_and(|a| a.body.predicate.0 == ARTIFACT && a.body.subject == revision)
    };
    let mut recorded: Vec<_> = resolved
        .attestations
        .iter()
        .filter(|(_, a)| a.body.predicate.0 == EVIDENCE_VERDICT && about(&a.body.subject))
        .filter(|(_, a)| !without.contains(&a.body.subject))
        .collect();
    recorded.sort_by_key(|(id, _)| resolved.entry_of.get(*id));
    let mut out = Vec::new();
    for (id, att) in recorded {
        let what = format!("verdict {}", id.to_hex());
        let Some(claim) = r.claim_of(att, &what)? else {
            return Ok(Err(Unreadable(format!("{what} is tombstoned"))));
        };
        let verdict: EvidenceVerdict = serde_json::from_value(claim.to_json())
            .map_err(|e| format!("{what}: the claim is not a verdict: {e}"))?;
        out.push((AttestationId(*id), verdict));
    }
    Ok(Ok(out))
}

/// The revision's artifacts in scope order (section 3.2). A claim that is
/// missing or does not read states nothing here; where the evaluation needs
/// it, [`verdicts`] fails on it.
fn artifacts(r: &mut Reader<'_>, resolved: &Resolved, point: usize) -> Vec<Artifact> {
    let before = |cid: &Cid| {
        resolved
            .erased_at
            .get(cid)
            .copied()
            .filter(|at| *at < point)
    };
    let mut on: BTreeMap<Hash, Vec<(usize, &Attestation)>> = BTreeMap::new();
    for (id, a) in &resolved.attestations {
        if a.body.predicate.0 == EVIDENCE_VERDICT {
            let at = resolved.issued_at[id];
            on.entry(a.body.subject).or_default().push((at, a));
        }
    }
    let mut out = Vec::new();
    for (id, a) in &resolved.attestations {
        if a.body.predicate.0 != ARTIFACT || a.body.subject != r.bundle.revision {
            continue;
        }
        let mut verdicts = on.remove(id).unwrap_or_default();
        verdicts.sort_by_key(|(at, _)| *at);
        let mut objects = vec![a.body.claim];
        if let Some(Value::Link(cid)) = a.body.extra.get(KEPT) {
            objects.push(*cid);
        }
        let mut stated = Vec::new();
        let (mut since, mut kept_since) = (false, false);
        for att in std::iter::once(a).chain(verdicts.iter().map(|(_, v)| *v)) {
            let predicate = att.body.predicate.0.as_str();
            objects.push(att.body.claim);
            // Erased before, a claim states nothing, whatever the bundle still
            // holds of it.
            let claim = match before(&att.body.claim) {
                Some(_) => None,
                None => {
                    let claim = r.claim_of(att, "attestation");
                    let gone = matches!(claim, Ok(None));
                    since |= gone;
                    kept_since |= gone
                        && predicate == ARTIFACT
                        && !matches!(a.body.extra.get(KEPT), Some(Value::Link(_)));
                    claim.ok().flatten()
                }
            };
            let reference = claim.and_then(|c| reference(predicate, &c));
            if predicate == ARTIFACT
                && let Some(kept) = reference
                    .as_ref()
                    .and_then(|m| m.get("native")?.as_map())
                    .and_then(|m| parse_object_key(text(m, "cid")?))
            {
                objects.push(kept);
            }
            stated.push(
                reference
                    .as_ref()
                    .and_then(|m| text(m, "evidence_type"))
                    .map(str::to_string),
            );
            if predicate == ARTIFACT {
                stated.push(text(&a.body.extra, TYPE).map(str::to_string));
            }
        }
        out.push(Artifact {
            id: *id,
            at: resolved.issued_at[id],
            named: match stated.into_iter().flatten().next() {
                Some(t) => Type::Named(t),
                None if since => Type::ErasedSince,
                None => Type::Unknown,
            },
            erased: objects.iter().filter_map(before).min(),
            kept_since,
        });
    }
    out.sort_by_key(|a| a.at);
    out
}

/// Whether kept bytes were erased before `point` that no record still in the
/// bundle says whose they are.
fn unowned(r: &mut Reader<'_>, resolved: &Resolved, point: usize) -> bool {
    let mut raw: BTreeSet<Cid> = resolved
        .erased_at
        .iter()
        .filter(|(cid, at)| cid.codec == Codec::Raw && **at < point)
        .map(|(cid, _)| *cid)
        .collect();
    for a in resolved.attestations.values() {
        if raw.is_empty() {
            break;
        }
        if a.body.predicate.0 != ARTIFACT {
            continue;
        }
        if let Some(Value::Link(cid)) = a.body.extra.get(KEPT) {
            raw.remove(cid);
        }
        let claim = r.claim_of(a, "attestation").ok().flatten();
        if let Some(cid) = claim
            .and_then(|c| reference(ARTIFACT, &c))
            .as_ref()
            .and_then(|m| m.get("native")?.as_map())
            .and_then(|m| parse_object_key(text(m, "cid")?))
        {
            raw.remove(&cid);
        }
    }
    !raw.is_empty()
}

/// Whether an artifact of the same type was received after the erasure at `at`
/// and before the evaluation point (section 3.3).
fn replaced(named: &str, at: usize, all: &[Artifact], point: usize) -> Result<bool, Unreadable> {
    let later = || all.iter().filter(|a| a.at > at && a.at < point);
    if later().any(|a| matches!(&a.named, Type::Named(t) if t == named)) {
        return Ok(true);
    }
    match later().find(|a| a.named == Type::ErasedSince) {
        Some(a) => Err(type_unreadable(a)),
        None => Ok(false),
    }
}

fn type_unreadable(a: &Artifact) -> Unreadable {
    Unreadable(format!(
        "what states the evidence type of artifact {} was erased after the admission",
        a.id.to_hex()
    ))
}

impl Erasure {
    /// Read what is erased at the evaluation point (section 3.1).
    pub fn read(r: &mut Reader<'_>, resolved: &Resolved) -> Erasure {
        let point = point(r, resolved);
        // With nothing erased by then, every rule here is as if it were not.
        let artifacts = if resolved.erased_at.values().any(|at| *at < point) {
            artifacts(r, resolved, point)
        } else {
            Vec::new()
        };
        let gone: BTreeSet<Hash> = artifacts
            .iter()
            .filter(|a| a.erased.is_some())
            .map(|a| a.id)
            .collect();
        let (mut basis, mut evaluations) = (gone.clone(), Vec::new());
        for (id, a) in &resolved.attestations {
            let erased = resolved.erased_at.get(&a.body.claim);
            match a.body.predicate.0.as_str() {
                EVIDENCE_VERDICT if gone.contains(&a.body.subject) => {
                    basis.insert(*id);
                }
                POLICY_EVAL
                    if a.body.subject == r.bundle.revision
                        && erased.is_some_and(|at| *at < point) =>
                {
                    basis.insert(*id);
                    evaluations.push(*id);
                }
                _ => {}
            }
        }
        let mut records: Vec<Hash> = gone.into_iter().chain(evaluations).collect();
        records.sort_by_key(|id| resolved.issued_at[id]);
        Erasure {
            point,
            artifacts,
            records,
            basis,
        }
    }

    /// Mark each approval that rests on an erased record (section 3.4). A
    /// change request on one is left as it is: it only takes away.
    pub fn mark(&self, resolved: &mut Resolved) {
        let rests = |id: &Hash| {
            resolved
                .bases
                .get(id)
                .is_some_and(|b| b.iter().any(|x| self.basis.contains(x)))
        };
        for d in &mut resolved.decisions {
            d.basis_erased = d.approves && rests(&d.id);
        }
        for d in &mut resolved.evaluated {
            d.basis_erased = d.approves && rests(&d.id.0);
        }
    }

    /// What the admission is evaluated over (sections 3.2 and 3.3).
    pub fn counted(
        &self,
        r: &mut Reader<'_>,
        resolved: &Resolved,
    ) -> Result<Result<Counted, Unreadable>, String> {
        // Its bytes may be the ones erased before: neither answer is known.
        if let Some(a) = self.artifacts.iter().find(|a| a.kept_since)
            && unowned(r, resolved, self.point)
        {
            return Ok(Err(Unreadable(format!(
                "what names the kept bytes of artifact {} was erased after the admission",
                a.id.to_hex()
            ))));
        }
        let gone = self.artifacts.iter().filter(|a| a.erased.is_some());
        let verdicts = match verdicts(r, resolved, &gone.map(|a| a.id).collect())? {
            Ok(v) => v,
            Err(why) => return Ok(Err(why)),
        };
        let mut missing = Vec::new();
        for a in &self.artifacts {
            let Some(at) = a.erased else { continue };
            let named = match &a.named {
                Type::ErasedSince => return Ok(Err(type_unreadable(a))),
                Type::Unknown => "evidence of unknown type",
                Type::Named(t) => match replaced(t, at, &self.artifacts, self.point) {
                    Ok(true) => continue,
                    Ok(false) => t,
                    Err(why) => return Ok(Err(why)),
                },
            };
            missing.push(format!("{named}: erased"));
        }
        Ok(Ok((verdicts, missing)))
    }
}

/// Several records' identifiers, for a finding.
pub(super) fn hex<'a>(ids: impl Iterator<Item = &'a Hash>) -> String {
    ids.map(Hash::to_hex).collect::<Vec<_>>().join(", ")
}

/// The change requests whose claim was first erased after the evaluation point,
/// by their place in what the evaluator takes (section 3.6).
pub(super) fn erased_afterwards(r: &Reader<'_>, resolved: &Resolved) -> Vec<usize> {
    let point = point(r, resolved);
    let after = |d: &Decision| {
        let claim = &resolved.attestations[&d.id.0].body.claim;
        resolved.erased_at.get(claim).is_some_and(|at| *at > point)
    };
    resolved
        .evaluated
        .iter()
        .enumerate()
        .filter(|(_, d)| d.erased && !d.approves && after(d))
        .map(|(i, _)| i)
        .collect()
}

/// Whether `accept` holds for some choice of who made each change request in
/// `late` (section 3.6): a reviewer of an approval before it, or someone who
/// had approved nothing. `None` when there are more choices than are tried.
///
/// Nobody is chosen twice, and no answer is lost by it. Of two change requests
/// by one person, the later cancels every approval the earlier does, and for
/// what follows it the later is that person's last word.
pub(super) fn some_maker(
    decisions: &[Decision],
    late: &[usize],
    accept: &mut dyn FnMut(&[Decision]) -> bool,
) -> Option<bool> {
    struct Search<'a> {
        late: &'a [usize],
        used: BTreeSet<Principal>,
        decisions: Vec<Decision>,
        left: usize,
    }
    fn go(
        s: &mut Search<'_>,
        i: usize,
        accept: &mut dyn FnMut(&[Decision]) -> bool,
    ) -> Option<bool> {
        let Some(&at) = s.late.get(i) else {
            s.left = s.left.checked_sub(1)?;
            return Some(accept(&s.decisions));
        };
        let people: BTreeSet<Principal> = s.decisions[..at]
            .iter()
            .filter(|d| d.approves && !s.used.contains(&d.reviewer))
            .map(|d| d.reviewer.clone())
            .collect();
        s.decisions[at].erased = false;
        s.decisions[at].reviewer = Principal::new(PrincipalKind::Human, "");
        if go(s, i + 1, accept)? {
            return Some(true);
        }
        for who in people {
            s.used.insert(who.clone());
            s.decisions[at].reviewer = who.clone();
            if go(s, i + 1, accept)? {
                return Some(true);
            }
            s.used.remove(&who);
        }
        Some(false)
    }
    let mut s = Search {
        late,
        used: BTreeSet::new(),
        decisions: decisions.to_vec(),
        left: CHOICES,
    };
    go(&mut s, 0, accept)
}
