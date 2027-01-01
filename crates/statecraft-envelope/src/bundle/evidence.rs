//! What the reader supplies the evaluator for a delegated decision (spec 170
//! sections 3.3, 3.5 and 3.6; spec 184 section 3): from the registration its
//! `tree` and whether it names a `base`, and for each decision the cell's
//! record of its chain, its grant with the grant's own act, and a revocation.
//!
//! [`super::carriage`] has already failed a bundle whose signed parts do not
//! agree, so what is missing here is only absent. The evidence of independence
//! (section 3.4) and the owner key set are not read yet: without them every
//! delegated decision counts as none, whatever this module supplies.

use std::collections::BTreeMap;

use super::carriage::{ChainClaim, chain_records};
use super::{PlatformRun, Reader, Resolved};
use crate::admission::{
    AdmissionInput, CandidateTree, ChainRecord, ChainRoot, DelegatedCount, DelegatedDecision,
    DelegatedEvidence, GrantAct, GrantRecord, Prescreen, assess,
};
use crate::attestation::{AttestationId, Principal, PrincipalKind};
use crate::delegation::DelegationGranted;
use crate::dimensions::{AdmissionPolicy, DecisionKind};
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Codec, Hash};
use crate::human_act::{self, Act, Record};
use crate::issuer::VerifiedRootSet;
use crate::passkey::Credential;
use crate::value::Value;
use crate::via::Submitter;

/// The kind of the act that makes a grant.
const DELEGATION_GRANT: &str = "delegation.grant";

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
