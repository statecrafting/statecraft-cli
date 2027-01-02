//! A delegated decision's carriage (spec 190; platform spec 005 B-4): the
//! `statecraft/delegation-verified/v1` record, the grant's own act in
//! `delegations.acts`, and the kept host records in `artifacts`.
//!
//! What a signed name in the bundle points at must be there and match, and two
//! signed statements about one decision must agree; otherwise the bundle fails
//! whole. What nothing signed names is only absent, and the evaluator then
//! counts the decision as none. Nothing here makes a decision count.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use super::{ARTIFACT, HUMAN_ACT, PlatformRun, Reader, Resolved, parse_object_key, text};
use crate::attestation::Attestation;
use crate::fact::FactEnvelope;
use crate::hash::{Cid, Codec, Hash};
use crate::issuer::{IssuerEligibility, VerifiedRootSet};
use crate::value::Value;

/// The record that the cell verified a delegated decision's chain.
pub const DELEGATION_VERIFIED: &str = "statecraft/delegation-verified/v1";

/// The evidence types whose kept bytes a bundle carries.
const KEPT: [&str; 2] = ["statecraft-cli/run-record", "statecraft-cli/host-signature"];
/// The one construction those types' digests are written under.
pub(super) const FILE_BYTES: &str = "file-bytes-sha256";

/// A chain record's claim.
pub(super) struct ChainClaim {
    pub(super) chain: String,
    pub(super) depth: i64,
    act: String,
    pub(super) credential: Vec<u8>,
}

/// Every check section 3.2 makes under any pinned policy and, when `counts`,
/// section 3.3's comparison. `run` is the verified `platform` run, absent when
/// the bundle carries no `delegations`.
pub(super) fn check(
    r: &mut Reader<'_>,
    pinned: &VerifiedRootSet,
    resolved: &Resolved,
    run: Option<&PlatformRun>,
    counts: bool,
) -> Result<(), String> {
    let records = chain_records(r, resolved)?;
    // A record's chain is compared before anything is asked of the other
    // members: one about a person's own decision has none to compare with.
    if counts {
        for (decision, record) in &records {
            let Some(d) = resolved.decisions.iter().find(|d| d.id == *decision) else {
                continue; // Its claim is erased: compared with nothing.
            };
            let Some(record) = record else { continue };
            if d.delegation.as_ref().map(|v| v.chain.as_str()) != Some(record.chain.as_str()) {
                return Err(format!(
                    "the {DELEGATION_VERIFIED} record of decision {}: its chain is not via.chain",
                    decision.to_hex()
                ));
            }
        }
    }
    let bundle = r.bundle;
    let acts = bundle.delegations.as_ref().and_then(|d| d.acts.as_ref());
    // Spec 190 section 3: a delegated decision is one "whose carried claim has
    // `via`; an erased claim shows none", so a bundle whose only one is erased
    // has none, and carries neither member (section 3.2).
    if resolved.decisions.iter().all(|d| d.delegation.is_none()) {
        for (present, member) in [
            (acts.is_some(), "delegations.acts"),
            (bundle.artifacts.is_some(), "artifacts"),
        ] {
            if present {
                return Err(format!(
                    "the bundle carries {member} without a delegated decision"
                ));
            }
        }
        return Ok(());
    }
    let run = run.ok_or("a delegated decision's bundle carries no delegations")?;
    let none = BTreeMap::new();
    let credentials = grant_acts(pinned, run, acts.unwrap_or(&none))?;
    artifacts(r, resolved)?;
    for (decision, record) in &records {
        let (Some(d), Some(record)) = (
            resolved.decisions.iter().find(|d| d.id == *decision),
            record,
        ) else {
            continue;
        };
        let what = format!(
            "the {DELEGATION_VERIFIED} record of decision {}",
            decision.to_hex()
        );
        // `delegation_facts` refused a named delegation with no carried grant.
        let grant = d
            .delegation
            .as_ref()
            .and_then(|v| run.grants.get(&v.delegation))
            .ok_or_else(|| format!("{what}: its grant is not carried"))?;
        if record.act != grant.act_ref.0 {
            return Err(format!("{what}: root.act is not its grant's act"));
        }
        // Spec 190 section 3.3: "A grant confirmed at `idp` assurance has no
        // assertion, so a chain record for it fails whole". Such a grant has
        // no credential here, which equals no record's: the refusal is meant,
        // and the platform's case `root-of-idp-grant` requires it.
        if credentials.get(&grant.id).and_then(Option::as_deref) != Some(&record.credential[..]) {
            return Err(format!(
                "{what}: root.credential did not confirm its grant's act"
            ));
        }
        if record.depth != 1 {
            return Err(format!("{what}: depth is not its one grant"));
        }
    }
    Ok(())
}

/// The chain records by the decision each is about, `None` for one whose claim
/// is erased. Signatures were verified as every attestation's is.
pub(super) fn chain_records(
    r: &mut Reader<'_>,
    resolved: &Resolved,
) -> Result<BTreeMap<Hash, Option<ChainClaim>>, String> {
    let mut out = BTreeMap::new();
    for (id, a) in &resolved.attestations {
        if a.body.predicate.0 != DELEGATION_VERIFIED {
            continue;
        }
        let what = format!(
            "entry {}: attestation {} ({DELEGATION_VERIFIED})",
            resolved.entry_of[id],
            id.to_hex()
        );
        let unnamed = || format!("{what}: its decision is not named by the bundle's decisions");
        let claim = match r.claim_of(a, &what)? {
            None => None,
            Some(v) => {
                let (decision, claim) = chain_claim(&v).map_err(|e| format!("{what}: {e}"))?;
                if !r.bundle.decisions.iter().any(|d| d.to_hex() == decision) {
                    return Err(unnamed());
                }
                if decision != a.body.subject.to_hex() {
                    return Err(format!(
                        "{what}: it names one decision and its subject is another"
                    ));
                }
                Some(claim)
            }
        };
        if !r.bundle.decisions.contains(&a.body.subject) {
            return Err(unnamed());
        }
        if out.insert(a.body.subject, claim).is_some() {
            return Err(format!(
                "decision {} has two delegation-verified records",
                a.body.subject.to_hex()
            ));
        }
    }
    Ok(out)
}

/// Whether `t` is a hash in the lowercase hex the platform writes.
fn hex(m: &BTreeMap<String, Value>, k: &str) -> Result<String, String> {
    match text(m, k) {
        Some(t) if Hash::from_hex(t).is_ok_and(|h| h.to_hex() == t) => Ok(t.to_string()),
        _ => Err(format!("{k} is not a lowercase hex hash")),
    }
}

fn chain_claim(v: &Value) -> Result<(String, ChainClaim), String> {
    let exact = |v: Option<&Value>, what: &str, members: &[&str]| {
        v.and_then(Value::as_map)
            .filter(|m| m.keys().map(String::as_str).eq(members.iter().copied()))
            .cloned()
            .ok_or_else(|| format!("{what} is not exactly {}", members.join(", ")))
    };
    let m = exact(
        Some(v),
        "the claim",
        &["chain", "decision", "depth", "root"],
    )?;
    let root = exact(m.get("root"), "root", &["act", "credential"])?;
    let depth = match m.get("depth") {
        Some(Value::Int(n)) if *n >= 1 => *n,
        _ => return Err("depth is not a positive integer".into()),
    };
    let credential = match root.get("credential") {
        Some(Value::Bytes(b)) if !b.is_empty() => b.clone(),
        _ => return Err("root.credential is not a credential id".into()),
    };
    Ok((
        hex(&m, "decision")?,
        ChainClaim {
            chain: hex(&m, "chain")?,
            depth,
            act: hex(&root, "act")?,
            credential,
        },
    ))
}

/// A keyed member's objects, each checked against its key.
pub(super) fn keyed<'b>(
    objects: &'b BTreeMap<String, Vec<u8>>,
    member: &str,
) -> Result<BTreeMap<Cid, &'b [u8]>, String> {
    objects
        .iter()
        .map(|(key, bytes)| {
            let cid = parse_object_key(key)
                .ok_or_else(|| format!("{member} {key}: not an object identifier"))?;
            if Hash::of(bytes) != cid.hash {
                return Err(format!("{member} {key} does not hash to its identifier"));
            }
            Ok((cid, bytes.as_slice()))
        })
        .collect()
}

/// Every carried grant's own act (section 3.2's table): its `attestation.issued`
/// fact, an entry of the run, its attestation, claim and act object, and no
/// other. The answer is, per delegation, the credential id of the assertion in
/// its act's claim, or `None` when it has none.
fn grant_acts(
    pinned: &VerifiedRootSet,
    run: &PlatformRun,
    acts: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Option<Vec<u8>>>, String> {
    let acts = keyed(acts, "delegations.acts")?;
    let mut issued: BTreeMap<Cid, Cid> = BTreeMap::new();
    for (cid, bytes) in acts.iter().filter(|(c, _)| c.codec == Codec::DagCbor) {
        if let Ok(fact) = FactEnvelope::decode(bytes)
            && fact.kind == "attestation.issued"
            && let Some(Value::Link(attestation)) = fact.body.get("attestation")
            && run.payloads.contains_key(cid)
        {
            issued.insert(*attestation, *cid);
        }
    }
    let mut used: BTreeSet<Cid> = BTreeSet::new();
    let mut out = BTreeMap::new();
    for grant in run.grants.values() {
        let what = format!("the grant of delegation {}", grant.id);
        let link = |codec, hex: &str| {
            Hash::from_hex(hex)
                .map(|hash| Cid { codec, hash })
                .map_err(|_| format!("{what}: its actRef is not a pair of hashes"))
        };
        let act = link(Codec::Raw, &grant.act_ref.0)?;
        let id = link(Codec::DagCbor, &grant.act_ref.1)?;
        let bytes = acts
            .get(&id)
            .ok_or_else(|| format!("{what}: its act attestation is not carried"))?;
        let a = Attestation::decode(bytes)
            .map_err(|e| format!("{what}: its act attestation does not decode: {e}"))?;
        match pinned.eligibility(&a.issuer_key, a.body.at, super::PLATFORM_SCOPE) {
            IssuerEligibility::Eligible { .. } => {}
            IssuerEligibility::Refused(why) => {
                return Err(format!(
                    "{what}: its act attestation's key is refused by the pinned root set: {why}"
                ));
            }
            IssuerEligibility::Unknown => {
                return Err(format!(
                    "{what}: its act attestation's key is unknown to the pinned root set"
                ));
            }
        }
        pinned
            .issuer_public_key(&a.issuer_key)
            .and_then(|k| a.verify_signature(&k).ok())
            .ok_or_else(|| format!("{what}: its act attestation's signature does not recompute"))?;
        if a.body.predicate.0 != HUMAN_ACT {
            return Err(format!(
                "{what}: its act attestation has the predicate {}",
                a.body.predicate.0
            ));
        }
        if a.body.subject != act.hash {
            return Err(format!("{what}: its act attestation is about another act"));
        }
        let claim = acts
            .get(&a.body.claim)
            .ok_or_else(|| format!("{what}: its act claim is not carried"))?;
        let claim = crate::cbor::decode(claim)
            .map_err(|e| format!("{what}: its act claim does not decode: {e}"))?;
        let claim = claim
            .as_map()
            .ok_or_else(|| format!("{what}: its act claim is not a map"))?;
        if claim.get("act") != Some(&Value::Link(act)) {
            return Err(format!("{what}: its act claim is about another act"));
        }
        if !acts.contains_key(&act) {
            return Err(format!("{what}: its act object is not carried"));
        }
        let fact = issued.get(&id).ok_or_else(|| {
            format!("{what}: its act attestation is recorded by no carried fact of the run")
        })?;
        used.extend([id, a.body.claim, act, *fact]);
        let credential = claim
            .get("assertion")
            .and_then(Value::as_map)
            .and_then(|m| m.get("credential_id"));
        out.insert(
            grant.id.clone(),
            match credential {
                Some(Value::Bytes(b)) => Some(b.clone()),
                _ => None,
            },
        );
    }
    if let Some(cid) = acts.keys().find(|c| !used.contains(c)) {
        return Err(format!(
            "delegations.acts {}, which no carried grant names",
            cid.to_string_key()
        ));
    }
    Ok(out)
}

/// The kept bytes of every carried host record and signature line, each its
/// claim's `reference.native.cid`, unless a recorded tombstone names it. Spec
/// 190 section 3.2: "An artifact no claim names is checked against its key and
/// otherwise ignored", unlike an act no carried grant names.
fn artifacts(r: &mut Reader<'_>, resolved: &Resolved) -> Result<(), String> {
    let bundle = r.bundle;
    let carried = bundle
        .artifacts
        .as_ref()
        .ok_or("the bundle has a delegated decision and carries no artifacts member")?;
    let carried = keyed(carried, "artifacts")?;
    for (id, a) in &resolved.attestations {
        if a.body.predicate.0 != ARTIFACT {
            continue;
        }
        let what = format!("artifact {}", id.to_hex());
        let Some(claim) = r.claim_of(a, &what)? else {
            continue;
        };
        let Some(reference) = claim
            .as_map()
            .and_then(|m| m.get("reference"))
            .and_then(Value::as_map)
        else {
            continue;
        };
        if !text(reference, "evidence_type").is_some_and(|t| KEPT.contains(&t)) {
            continue;
        }
        let cid = reference
            .get("native")
            .and_then(Value::as_map)
            .and_then(|m| text(m, "cid"))
            .and_then(parse_object_key)
            .ok_or_else(|| format!("{what}: its reference names no kept bytes"))?;
        // Erased, whether or not the bundle still carries the bytes.
        if r.erased(&cid, carried.contains_key(&cid)) {
            r.tombstoned.insert(cid.to_string_key());
            continue;
        }
        let Some(bytes) = carried.get(&cid) else {
            return Err(format!(
                "{what}: its kept bytes are absent and no tombstone names them"
            ));
        };
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let length = i64::try_from(bytes.len()).ok();
        let stated = match reference.get("bytes") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        if text(reference, "construction") != Some(FILE_BYTES)
            || text(reference, "digest") != Some(digest.as_str())
            || stated.is_none()
            || stated != length
        {
            return Err(format!(
                "{what}: its kept bytes are not the reference's digest and length"
            ));
        }
    }
    Ok(())
}
