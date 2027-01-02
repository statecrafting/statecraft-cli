//! Who wrote a change a delegate decides on, and whether the judges the act
//! cites are others (spec 218 sections 3.1 and 3.3). Everything is read from
//! records a host signed: the caller gives the tree of the change in front of
//! it, and nothing the cell or the act says of an author is taken.
//!
//! What a bundle leaves out is not seen here: an acceptance, and with it an
//! author, or a judge's findings.

use std::collections::BTreeSet;

use serde::Deserialize;

use super::{Answer, IS_AUTHOR, JUDGE_FINDINGS, cid};
use crate::admission::{CandidateTree, JudgeVerdict, RecordSigner};
use crate::attestation::{ARTIFACT, Attestation};
use crate::authority_chain::Hex;
use crate::bundle::evidence::{ACCEPTANCE, Line, SESSION, VERDICT, in_force, judge, tree_of};
use crate::bundle::states;
use crate::dimensions::{IssuerTrust, Signature};
use crate::hash::{Codec, Hash};
use crate::host::{HostDomain, HostSignatureLine, evidence_time, verify_host_signature};
use crate::issuer::VerifiedRootSet;

/// An item of the bundle's `evidence`. An act cites a record by its
/// attestation, so the item of a cited record also carries that and its claim,
/// and no other item does.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawItem {
    record: Hex,
    host: Hex,
    #[serde(default)]
    attestation: Option<Hex>,
    #[serde(default)]
    claim: Option<Hex>,
}

/// A record a host wrote, its signature line, and the id it is cited by.
pub(super) struct Item {
    cited: Option<Hash>,
    record: Vec<u8>,
    line: Vec<u8>,
}

/// The id of the attestation, when it names the claim and the claim names
/// exactly these bytes. Nothing else is read of the two: the delegate signed
/// the id, so nobody's word is taken for it.
fn names(attestation: &Hex, claim: &Hex, record: &[u8]) -> Option<Hash> {
    let read = Attestation::decode(&attestation.0).ok()?;
    let object = crate::cbor::decode(&claim.0).ok()?;
    let reference = object.as_map()?.get("reference")?.as_map()?;
    let one = read.body.predicate.0 == ARTIFACT
        && read.body.claim == cid(Codec::DagCbor, &claim.0)
        && states(reference, record);
    one.then(|| Hash::of(&attestation.0))
}

impl Item {
    /// The bundle's items, when each is one record and every attestation is one
    /// that `cites` names, in one item alone.
    pub(super) fn read_all(raw: &[RawItem], cites: &BTreeSet<Hash>) -> Option<Vec<Item>> {
        let mut seen = BTreeSet::new();
        raw.iter()
            .map(|raw| {
                let cited = match (&raw.attestation, &raw.claim) {
                    (None, None) => None,
                    (Some(a), Some(c)) => Some(names(a, c, &raw.record.0)?),
                    _ => return None,
                };
                let named = cited.is_none_or(|id| cites.contains(&id) && seen.insert(id));
                named.then(|| Item {
                    cited,
                    record: raw.record.0.clone(),
                    line: raw.host.0.clone(),
                })
            })
            .collect()
    }

    /// The host whose key the pinned root set enrols and that signed the record,
    /// at the record's own time.
    fn signer(&self, roots: &VerifiedRootSet) -> RecordSigner {
        let why = |w: &str| RecordSigner::Unqualified(w.into());
        let line = self.line.strip_suffix(b"\n").unwrap_or(&self.line);
        let Ok(read) = HostSignatureLine::parse(line) else {
            return why("malformed-signature");
        };
        if read.domain != HostDomain::RunRecord {
            return why("another-domain");
        }
        let at = serde_json::from_slice::<serde_json::Value>(&self.record)
            .ok()
            .and_then(|v| evidence_time(v.get("timestamp")?.as_str()?));
        let v = verify_host_signature(&self.record, Some(line), Some(roots), at);
        if (v.signature, v.issuer_trust) == (Signature::Pass, IssuerTrust::Pass) {
            RecordSigner::Host(read.host_id)
        } else {
            why(v.reason.unwrap_or("unsigned"))
        }
    }
}

/// Whether `items` show that the judges the act cites are independent of every
/// author of `tree`'s content, on other hosts where the kind is `critical`.
pub(super) fn independent(
    items: &[Item],
    cites: &BTreeSet<Hash>,
    tree: Option<&CandidateTree>,
    critical: bool,
    roots: &VerifiedRootSet,
) -> Answer {
    let read: Vec<Option<(Option<Hash>, Line)>> = items
        .iter()
        .map(|i| {
            let line = Line::of_bytes(&i.record, i.signer(roots), None).ok()??;
            [ACCEPTANCE, VERDICT, SESSION]
                .contains(&line.subject.as_str())
                .then_some((i.cited, line))
        })
        .collect();
    let whole = read.iter().all(Option::is_some);
    let (ids, lines): (Vec<Option<Hash>>, Vec<Line>) = read.into_iter().flatten().unzip();
    // About the candidate as spec 219 section 3.2 has it: by the acceptance they
    // name, and where that shows no tree, about the candidate too.
    let found = |l: &Line| {
        let j = judge(l, &lines, None, tree);
        l.subject == VERDICT
            && j.verdict == JudgeVerdict::Findings
            && tree.is_none_or(|t| j.tree.as_ref() == Some(t))
    };
    if lines.iter().any(found) {
        return Err(JUDGE_FINDINGS);
    }
    // A record that does not read may be any author's.
    let shown =
        whole && tree.is_some_and(|tree| shows(&ids, &lines, cites, tree, critical).is_some());
    if shown { Ok(()) } else { Err(IS_AUTHOR) }
}

/// The host of a line whose signature counts.
fn host(line: &Line) -> Option<&str> {
    match &line.signer {
        RecordSigner::Host(host) => Some(host),
        _ => None,
    }
}

fn shows(
    ids: &[Option<Hash>],
    lines: &[Line],
    cites: &BTreeSet<Hash>,
    tree: &CandidateTree,
    critical: bool,
) -> Option<()> {
    // An id that no item has cites a record nobody can read here.
    if !cites.iter().all(|c| ids.contains(&Some(*c))) {
        return None;
    }
    let cited: Vec<&Line> = ids
        .iter()
        .zip(lines)
        .filter(|(id, _)| id.is_some())
        .map(|(_, l)| l)
        .collect();
    let (verdicts, rest): (Vec<&Line>, Vec<&Line>) =
        cited.into_iter().partition(|l| l.subject == VERDICT);
    let [acceptance] = rest[..] else {
        return None;
    };
    let last = in_force(lines, (&acceptance.run, &acceptance.attempt))?;
    let accepted = acceptance.subject == ACCEPTANCE
        && acceptance.text("word") == Some("accepted")
        && acceptance.text("tree").and_then(tree_of).as_ref() == Some(tree)
        && last.digest == acceptance.digest;
    if !accepted {
        return None;
    }

    // Every attempt whose acceptance names this tree, or none, is an author.
    let mut hosts = BTreeSet::new();
    let mut sessions = BTreeSet::new();
    for a in lines.iter().filter(|l| l.subject == ACCEPTANCE) {
        if a.text("tree").and_then(tree_of).is_some_and(|t| t != *tree) {
            continue;
        }
        let on = host(a)?;
        let mut own = lines
            .iter()
            .filter(|l| l.subject == SESSION && l.of(&a.run, &a.attempt))
            .peekable();
        own.peek()?;
        for s in own {
            let named = s.text("session").filter(|s| !s.is_empty())?;
            if host(s)? != on {
                return None;
            }
            sessions.insert(named);
        }
        hosts.insert(on);
    }

    let mut counted = false;
    for v in verdicts {
        let j = judge(v, lines, Some(acceptance), Some(tree));
        let session = j.origin.session.session.as_deref()?;
        let on = host(v)?;
        // One in force names the cited acceptance, and so its tree.
        if !j.in_force || sessions.contains(session) || (critical && hosts.contains(on)) {
            return None;
        }
        counted |= j.verdict == JudgeVerdict::NoFindings;
    }
    counted.then_some(())
}
