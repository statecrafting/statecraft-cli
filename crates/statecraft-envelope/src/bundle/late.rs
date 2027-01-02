//! An admission that only a later record speaks against (spec 219 section
//! 3.4): the bundle is evaluated once more with the records that stand before
//! the admission's own entry, and where that gives what the cell recorded, the
//! record that changed it is named. The order of the records is the cell's
//! word: the scope's entries give it, and for the `platform` scope's facts the
//! times of theirs.

use super::erasure::reference;
use super::evidence;
use super::host_keys::{self, HostKeys};
use super::{
    DelegatedEvidence, Given, HostReading, PlatformRun, Reader, Resolved, parse_object_key, text,
};
use crate::attestation::{ARTIFACT, Attestation};
use crate::hash::Hash;
use crate::hlc::Hlc;

/// The records up to a time, with those of that time or without.
#[derive(Clone, Copy)]
pub(super) struct Until {
    time: Hlc,
    with: bool,
}

impl Until {
    pub(super) fn holds(self, at: Hlc) -> bool {
        at < self.time || (self.with && at == self.time)
    }
}

/// A record by its entry's time: its digest and what it is.
pub(super) struct Dated {
    pub at: Hlc,
    pub digest: Hash,
    pub kind: String,
}

/// Whether the decisions, the evidence and the verdicts of some of a bundle's
/// records give what its admission recorded.
pub(super) type Gives<'a> =
    &'a dyn Fn(&mut Reader<'_>, &Resolved, &Given, &DelegatedEvidence) -> Result<bool, String>;

/// What the evidence of a delegated decision is read from, beside the
/// repository's own records.
pub(super) struct Sources<'a> {
    pub run: Option<PlatformRun>,
    pub keys: Option<HostKeys>,
    pub reading: HostReading<'a>,
}

impl Sources<'_> {
    /// The evidence the records of `resolved` give, and how each host record
    /// of it is judged.
    pub(super) fn evidence(
        &self,
        r: &mut Reader<'_>,
        resolved: &Resolved,
        until: Option<Until>,
    ) -> Result<(DelegatedEvidence, Vec<host_keys::HostRecord>), String> {
        let Some(pinned) = r.pinned else {
            return Ok(Default::default());
        };
        let mut evidence = evidence::read(r, pinned, resolved, self.run.as_ref(), until)?;
        // What judging reads adds nothing to the objects reported as tombstoned.
        let tombstoned = r.tombstoned.clone();
        let judged = host_keys::judge(r, pinned, resolved, self.keys.as_ref(), self.reading, until);
        if let Some(run) = host_keys::run_records(r, resolved, &judged, self.reading) {
            evidence::independence(&mut evidence, resolved.via.as_ref(), &run);
        }
        r.tombstoned = tombstoned;
        let judged = judged.into_iter().map(|j| j.record).collect();
        Ok((evidence, judged))
    }

    /// The same, where records of a run were erased after the admission: what
    /// it is with the content of theirs that makes a delegated decision count,
    /// and which they are. `None` where there is none or no content does.
    fn completed(
        &self,
        r: &mut Reader<'_>,
        resolved: &Resolved,
        until: Until,
    ) -> Result<Option<(DelegatedEvidence, Vec<Hash>)>, String> {
        let Some(pinned) = r.pinned else {
            return Ok(None);
        };
        let via = resolved.via.as_ref();
        let (run, until) = (self.run.as_ref(), Some(until));
        let mut evidence = evidence::read(r, pinned, resolved, run, until)?;
        let tombstoned = r.tombstoned.clone();
        let judged = host_keys::judge(r, pinned, resolved, self.keys.as_ref(), self.reading, until);
        let records = host_keys::run_records(r, resolved, &judged, self.reading);
        r.tombstoned = tombstoned;
        let (erased, left): (Vec<_>, Vec<_>) = records
            .unwrap_or_default()
            .into_iter()
            .partition(|x| x.erased_since.is_some());
        let erased: Vec<Hash> = erased.iter().filter_map(|x| x.erased_since).collect();
        if erased.is_empty() {
            return Ok(None);
        }
        evidence::independence(&mut evidence, via, &left);
        let whole = evidence::completed(evidence, via, erased.len());
        Ok(whole.map(|evidence| (evidence, erased)))
    }

    /// Why an admission the rules do not give is not a divergence, if it is
    /// not: `gives` is whether the decisions, evidence and verdicts of some of
    /// the records give what was recorded.
    pub(super) fn explain(
        &self,
        r: &mut Reader<'_>,
        resolved: &Resolved,
        now: &Given,
        gives: Gives<'_>,
    ) -> Result<Option<String>, String> {
        let admission = r.bundle.admission.and_then(|id| resolved.time_of(&id));
        let (Some(admission), true) = (
            admission,
            resolved.evaluated.iter().any(|d| d.delegation.is_some()),
        ) else {
            return Ok(None);
        };
        let standing = |until: Until| {
            let resolved = resolved.until(until);
            let held = |id: &Hash| resolved.attestations.contains_key(id);
            let verdicts = now.verdicts.iter().filter(|(id, _)| held(&id.0));
            let decisions = now.decisions.iter().filter(|d| held(&d.id.0));
            let given = Given {
                verdicts: verdicts.cloned().collect(),
                missing: now.missing.clone(),
                decisions: decisions.cloned().collect(),
                without: now.without,
            };
            (resolved, given)
        };
        let recorded = |r: &mut Reader<'_>, until: Until| {
            let (resolved, given) = standing(until);
            let (evidence, _) = self.evidence(r, &resolved, Some(until))?;
            gives(r, &resolved, &given, &evidence)
        };
        let before_it = Until {
            time: admission,
            with: false,
        };
        if !recorded(r, before_it)? {
            let (resolved, given) = standing(before_it);
            let Some((evidence, erased)) = self.completed(r, &resolved, before_it)? else {
                return Ok(None);
            };
            return Ok(gives(r, &resolved, &given, &evidence)?.then(|| {
                format!(
                    "the admission follows from the records before it only with what was erased \
                     after it, which can no longer be read: {}",
                    super::erasure::hex(erased.iter())
                )
            }));
        }
        let later = self.later(r, resolved, admission);
        if later.is_empty() {
            return Ok(None);
        }
        // `before` records give what was recorded and `all` do not. Between two
        // such counts that differ by one stands a record that changes it. Among
        // several that do, it need not be the first.
        let (mut before, mut all) = (0, later.len());
        while all - before > 1 {
            let middle = usize::midpoint(before, all);
            let until = Until {
                time: later[middle - 1].at,
                with: true,
            };
            if recorded(r, until)? {
                before = middle;
            } else {
                all = middle;
            }
        }
        let record = &later[all - 1];
        Ok(Some(format!(
            "the admission follows from the records before it; a later record speaks against it: \
             {} ({})",
            record.digest.to_hex(),
            record.kind
        )))
    }

    /// The records after `admission` that an evaluation may read, in the order
    /// of their times.
    fn later(&self, r: &mut Reader<'_>, resolved: &Resolved, admission: Hlc) -> Vec<Dated> {
        let own = r.bundle.admission;
        let mut out: Vec<Dated> = resolved
            .attestations
            .iter()
            .filter(|(id, _)| Some(**id) != own)
            .filter_map(|(id, a)| {
                let at = resolved.time_of(id).filter(|at| *at > admission)?;
                let (digest, kind) = named(r, *id, a);
                Some(Dated { at, digest, kind })
            })
            .collect();
        let dated = |d: &Dated| {
            (d.at >= admission).then(|| Dated {
                kind: d.kind.clone(),
                ..*d
            })
        };
        if let Some(run) = &self.run {
            out.extend(run.revoked.values().filter_map(dated));
        }
        if let Some(keys) = &self.keys {
            out.extend(keys.dated().filter_map(dated));
        }
        out.sort_by_key(|d| d.at);
        out
    }
}

/// How a reader finds the record again: an artifact by its kept bytes and their
/// type, any other attestation by its id and its predicate.
fn named(r: &mut Reader<'_>, id: Hash, a: &Attestation) -> (Hash, String) {
    let predicate = a.body.predicate.0.clone();
    if predicate != ARTIFACT {
        return (id, predicate);
    }
    let stated = r
        .claim_of(a, "artifact")
        .ok()
        .flatten()
        .and_then(|c| reference(ARTIFACT, &c));
    let kept = stated.as_ref().and_then(|m| {
        let cid = parse_object_key(text(m.get("native")?.as_map()?, "cid")?)?;
        Some((cid, text(m, "evidence_type")?.to_string()))
    });
    let Some((cid, mut kind)) = kept else {
        return (id, predicate);
    };
    // A run's record says itself what it is a record of.
    let subject = r
        .bundle
        .artifacts
        .as_ref()
        .and_then(|m| m.get(&cid.to_string_key()))
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
        .and_then(|v| Some(v.pointer("/payload/subject")?.as_str()?.to_string()));
    if let Some(subject) = subject {
        kind = format!("{kind}, {subject}");
    }
    (cid.hash, kind)
}

#[cfg(test)]
#[path = "late_tests.rs"]
mod tests;
