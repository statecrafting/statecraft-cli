//! The decision bundle reader (statecraft-cli spec 038 section 3.6).
//!
//! Written from the platform's format description (its spec 005 B-4 to B-6),
//! never from its code: the bundle is `{ revision, entries, objects,
//! tombstones, root_set, admission, decisions }` with the entries and objects
//! as the stored canonical bytes, never re-encoded.
//!
//! Pure, like the rest of this crate: no file, clock, entropy or network
//! access. The caller supplies the bytes, the operator's independently pinned
//! [`VerifiedRootSet`] and, when it has one, the pinned admission policy. The
//! bundle's own root set, the cell's answer and anything a repository carries
//! are never trusted in its place.
//!
//! **What is checked, in order.** The root set the bundle was judged under
//! against the pinned one; every entry's decoding, parent link, clock and
//! signature, the signing key resolved from the pinned set and eligible at the
//! entry's time in the given scope; every object's identifier against its
//! bytes; every entry payload and every attestation and claim it links to,
//! resolved, with a tombstoned object told apart from a missing one; the
//! revision id against the hash of its `revision.registered` fact; each
//! attestation's signature; the decisions and the admission named; and the
//! admission re-evaluated under the pinned policy. The first divergence is
//! reported; nothing after it is trusted.
//!
//! **Delegated submissions** (spec 153). A `via` member on the registration,
//! on a `statecraft/artifact/v1` claim or in a `statecraft/policy-eval/v1`
//! claim's `submitter` is part of the record the issuer signed, so it is
//! trusted exactly when that record's hash and signature verify; the reader
//! never verifies the delegation chain, the chain digest, a block's
//! signature or a revocation's effect. A `via` anywhere a human acts, or
//! under an actor who is not human, is a divergence. The `delegation.*`
//! facts the bundle carries for the delegations its `via`s name are verified
//! by their `platform`-scope run of entries under the pinned set, and no
//! other fact of that scope may be carried.
//!
//! **Delegated decisions** (spec 190). Under a pinned version 3 policy with
//! `count_delegated_decisions`, a named decision may carry `via`; [`carriage`]
//! holds it to what the bundle carries for it, and under every policy refuses
//! a malformed chain record and members with nothing to serve. The decision
//! still counts as none until the evaluator is given its evidence.
//!
//! **The latest decision counts** (spec 198). The decisions are evaluated in
//! the order of the entries that issued them. An approval or a change request
//! those entries issue about the revision and `decisions` leaves out fails the
//! bundle whole. A change request whose claim is erased cancels every earlier
//! approval.
//!
//! **Supersession** (platform spec 017 section 3.4, its spec 005 B-4). The
//! bundle's `policies` carries the stored canonical bytes of every policy a
//! `repository.policy-changed` fact among its entries names, `from` and
//! `to`, keyed by the digest the fact writes. Each is checked against that
//! digest and its version read from its own bytes. With an admission, the
//! facts must chain from the policy the admission was evaluated under (its
//! claim's `policy`), each later `from` the previous `to`; the revision is
//! superseded when that policy is version 1 and the last `to` is version 2.
//! A missing or mismatched policy, a chain that does not connect, and, with
//! an admission, a carried tombstone whose target is an entry's payload (a
//! tombstone does not record what it erased) is a divergence and never reads as not
//! superseded. Without an admission there is nothing to supersede and
//! neither is checked.
//!
//! **Host keys enrolled by an act** (spec 204). `host_keys` proves that a
//! tenant's owner enrolled a host key; [`host_keys`] checks it whole and judges
//! the bundle's host records under it. No judgement is a divergence.
//!
//! One limit is the format's: the first entry's parent lies outside the
//! bundle, so its parent link cannot be checked from the bundle alone.

mod carriage;
mod erasure;
pub(crate) mod evidence;
mod host_keys;
mod late;

pub use carriage::DELEGATION_VERIFIED;
use erasure::{Erasure, Unreadable};
pub(crate) use host_keys::states;
pub use host_keys::{
    HOST_KEY_ENROLLED, HOST_KEY_REVOKED, HostAnchor, HostKeyFacts, HostReading, HostRecord,
};
use late::{Dated, Sources, Until};

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::Error;
use crate::admission::{
    AdmissionInput, Assurance, CandidateTree, Count, Decision, DelegatedCount, DelegatedEvidence,
    Prescreen, assess, evaluate_counting, policy_eval_claim,
};
use crate::attestation::{Attestation, AttestationId, Principal, PrincipalKind};
use crate::delegation::{DelegationFact, DelegationGranted, DelegationRevoked, PLATFORM_SCOPE};
use crate::dimensions::{Admission, AdmissionPolicy, PolicyVersion};

/// The fact recording a repository's policy change (platform spec 004 B-13).
pub const POLICY_CHANGED: &str = "repository.policy-changed";
use crate::entry::Entry;
use crate::fact::{FactEnvelope, Tombstone, TombstoneScope, TombstoneSet};
use crate::hash::{Cid, Codec, Hash};
use crate::hlc::Hlc;
use crate::issuer::{IssuerEligibility, VerifiedRootSet};
use crate::value::Value;
use crate::verdict::EvidenceVerdict;
use crate::via::{Submitter, Via, artifact_via, policy_eval_submitter};

/// The verdict predicate.
pub const EVIDENCE_VERDICT: &str = "statecraft/evidence-verdict/v1";
/// The admission predicate.
pub const POLICY_EVAL: &str = "statecraft/policy-eval/v1";
/// An approval.
pub const APPROVAL: &str = "statecraft/approval/v1";
/// A change request.
pub const CHANGE_REQUEST: &str = "statecraft/change-request/v1";
/// The AI pre-screen (spec 054): advisory, carried beside the decisions and
/// never one of them.
pub const AI_PRESCREEN: &str = "statecraft/ai-prescreen/v1";
/// A spec 009 human act (platform spec 009 section 3.7): the record a
/// decision's assurance and `submission` are read from (spec 161).
pub const HUMAN_ACT: &str = "statecraft/human-act/v1";

/// The evidence predicate, which may carry `via`.
const ARTIFACT: &str = crate::attestation::ARTIFACT;

/// The bundle as the cell sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DecisionBundle {
    /// The revision id.
    pub revision: Hash,
    /// Entry bytes, in scope order from `revision.registered`.
    pub entries: Vec<Vec<u8>>,
    /// Every non-tombstoned object, by `<codec>:<hex>`.
    pub objects: BTreeMap<String, Vec<u8>>,
    /// The tombstone facts' canonical bytes.
    pub tombstones: Vec<Vec<u8>>,
    /// The root-set digest the cell judged under.
    pub root_set: Hash,
    /// The current admission attestation, or none.
    pub admission: Option<Hash>,
    /// The decision attestations.
    pub decisions: Vec<Hash>,
    /// The `delegation.*` facts of the delegations the bundle's `via`s name,
    /// with their `platform`-scope inclusion proof (platform spec 019 B-6).
    /// Absent from every bundle whose records carry no `via`.
    #[serde(default)]
    pub delegations: Option<DelegationFacts>,
    /// The stored canonical bytes of every policy a `repository.policy-changed`
    /// fact among the entries names, `from` and `to`, by the digest the fact
    /// writes (platform spec 005 B-4). Absent from a bundle with no such fact.
    #[serde(default)]
    pub policies: BTreeMap<String, Vec<u8>>,
    /// The kept bytes of the host records and signature lines, by
    /// `<codec>:<hex>` (platform spec 005 B-4). Carried, even when empty, by a
    /// bundle with a delegated decision, and by no other.
    #[serde(default)]
    pub artifacts: Option<BTreeMap<String, Vec<u8>>>,
    /// The enrolments by act of the keys that signed the bundle's host records
    /// (platform spec 025 B-11). Absent when no such key signed one.
    #[serde(default)]
    pub host_keys: Option<HostKeyFacts>,
}

/// The delegation facts a bundle carries (platform spec 019 B-6, spec 153
/// section 3.5): one run of the `platform` scope's original entry bytes from
/// its first entry, which proves every carried fact's inclusion, and the
/// facts themselves by `<codec>:<hex>`. The run's other entries carry only
/// the identifiers of facts the bundle does not carry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DelegationFacts {
    /// The `platform` scope's entry bytes, in scope order, from its first.
    pub entries: Vec<Vec<u8>>,
    /// Each `delegation.granted` fact, and each `delegation.revoked` one, by
    /// identifier, as the stored canonical bytes.
    pub facts: BTreeMap<String, Vec<u8>>,
    /// Each grant's own act, by `<codec>:<hex>`: the `attestation.issued`
    /// fact, the attestation, its claim and the act object its `actRef` names
    /// (platform spec 005 B-4). Only a bundle with a delegated decision
    /// carries it.
    #[serde(default)]
    pub acts: Option<BTreeMap<String, Vec<u8>>>,
}

impl DecisionBundle {
    /// Parse the cell's JSON answer. Extra members (such as the cell's
    /// `admissionWord`) are ignored; a missing or mistyped one refuses.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        serde_json::from_slice(bytes)
            .map_err(|e| Error::Decode(format!("the decision bundle is malformed: {e}")))
    }
}

/// A decision named by the bundle, as resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedDecision {
    /// The attestation id.
    pub id: Hash,
    /// Whether it approves.
    pub approves: bool,
    /// The reviewer.
    pub reviewer: Principal,
    /// The assurance of the human act the decision's claim names under
    /// `extra.act`, when that act resolves in the bundle as this decision's
    /// `review.decide` act; none otherwise (spec 161 section 3.4).
    pub assurance: Option<Assurance>,
    /// That act's `subject.submission`, when it carries a readable one.
    pub submission: Option<Hash>,
    /// The decision's `via`, read only under a pinned version 3 policy with
    /// `count_delegated_decisions` (spec 190); under any other a decision
    /// claim carrying one is a divergence (spec 153 section 3.2).
    pub delegation: Option<Via>,
    /// Whether it is an approval on an erased basis, which counts for nothing
    /// (spec 199 section 3.4).
    pub basis_erased: bool,
}

impl NamedDecision {
    /// The decision as the evaluator counts it.
    pub fn decision(&self) -> Decision {
        Decision {
            id: AttestationId(self.id),
            approves: self.approves,
            reviewer: self.reviewer.clone(),
            assurance: self.assurance,
            submission: self.submission,
            delegation: self.delegation.clone(),
            erased: false,
            basis_erased: self.basis_erased,
        }
    }
}

/// The AI pre-screen the bundle carries for the revision, as read (spec 054
/// section 3.3): shown beside the decisions, labelled advisory, and counted
/// as none of them. `state` is `no-findings`, `findings`, `unreadable` or
/// `other-revision`; a bundle without one reports no record at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPrescreen {
    /// The attestation id.
    pub id: Hash,
    /// The state word.
    pub state: String,
    /// The model the review called, when the record was readable.
    pub model: Option<String>,
    /// The findings count, when the record was readable.
    pub findings: Option<u64>,
}

/// What became of the admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionCheck {
    /// The bundle names no admission: the word `none`, never success.
    None,
    /// Re-evaluated under the pinned policy and in agreement.
    Reproduced {
        /// `admit` or `refuse`.
        decision: String,
    },
    /// Re-evaluated and in disagreement with what the cell recorded.
    Diverged {
        /// What the cell recorded.
        recorded: String,
        /// What the pinned evaluation says.
        reproduced: String,
    },
    /// It could not be re-evaluated, and why.
    NotReproduced(String),
}

/// A superseded revision (platform spec 017 B-4, section 3.4): registered
/// under a version 1 policy, its repository's policy now version 2. Its
/// admission answers `refuse` with [`POLICY_SUPERSEDED`], whatever its
/// version 1 evaluation reproduces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Superseded {
    /// The policy the revision was registered under: the first fact's `from`.
    pub registered: Hash,
    /// The repository's current policy: the last fact's `to`.
    pub current: Hash,
    /// The entry of the last `repository.policy-changed` fact.
    pub entry: usize,
}

/// The refusal a superseded revision's admission answers (platform spec 017
/// B-4).
pub const POLICY_SUPERSEDED: &str = "policy-superseded";

/// A record carrying `via`, as the issuer signed it (spec 153 section 3.4).
/// Its `via.claimed` members are the host's statements, never verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegatedEntry {
    /// Which entry it is, as a divergence would name it.
    pub entry: String,
    /// The human the record names as acting.
    pub actor: Principal,
    /// The means, as recorded.
    pub via: Via,
    /// The verified `delegation.revoked` fact the bundle carries for the
    /// delegation, when it carries one. Its absence establishes nothing: the
    /// reader orders no entry across scopes.
    pub revoked: Option<DelegationRevoked>,
}

/// The verification's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    /// The pinned root set's digest.
    pub pinned_root_set: Hash,
    /// The digest the bundle names.
    pub bundle_root_set: Hash,
    /// How many entries were read.
    pub entries: usize,
    /// The first divergence, if any; nothing after it is trusted.
    pub divergence: Option<String>,
    /// Objects the tombstones account for.
    pub tombstoned: Vec<String>,
    /// The decisions named, in the order the scope recorded them.
    pub decisions: Vec<NamedDecision>,
    /// The decisions named whose claim is erased, absent from `decisions`. A
    /// delegated approval counts as none (spec 190 section 3.4); a change
    /// request cancels every earlier approval (spec 198 section 3.3).
    pub erased_decisions: Vec<Hash>,
    /// The AI pre-screen, advisory (spec 054); none when the bundle carries
    /// no `statecraft/ai-prescreen/v1` attestation.
    pub prescreen: Option<NamedPrescreen>,
    /// The admission.
    pub admission: AdmissionCheck,
    /// Every record carrying `via` (spec 153), in entry order; empty when
    /// the bundle carries none or did not verify.
    pub delegated: Vec<DelegatedEntry>,
    /// The supersession the bundle's policy changes derive; none when the
    /// revision is not superseded or the bundle did not verify.
    pub superseded: Option<Superseded>,
    /// Every host record of the bundle, as judged (spec 204), in scope order;
    /// empty when the bundle did not verify.
    pub host_records: Vec<HostRecord>,
    /// How each delegated approval counts, and why not when it does not (spec
    /// 170 section 3.3), by its attestation; empty unless the pinned policy
    /// counts delegated decisions.
    pub delegated_counts: BTreeMap<Hash, DelegatedCount>,
}

impl Verification {
    /// Whether the bundle was judged under the pinned root set.
    pub fn root_set_matches(&self) -> bool {
        self.pinned_root_set == self.bundle_root_set
    }

    /// Exit 0 only when the bundle verifies and the reproduced admission is a
    /// pass (section 3.6 rule 4). A superseded revision's admission is
    /// `refuse` (platform spec 017 B-4), so it never passes.
    pub fn passes(&self) -> bool {
        self.root_set_matches()
            && self.divergence.is_none()
            && self.superseded.is_none()
            && matches!(&self.admission, AdmissionCheck::Reproduced { decision } if decision == "admit")
    }
}

struct Reader<'a> {
    bundle: &'a DecisionBundle,
    /// The operator's pinned set. `None` reads the bundle without verifying
    /// any signature, which only the admission dry-run (spec 049) does.
    pinned: Option<&'a VerifiedRootSet>,
    scope: &'a str,
    tombstones: TombstoneSet,
    /// The tombstoned objects that were recorded again after their last
    /// tombstone. A bundle holds their bytes by right.
    again: BTreeSet<Cid>,
    tombstoned: BTreeSet<String>,
}

impl Reader<'_> {
    /// Whether the object is erased. The entries decide it and not what the
    /// bundle carries, so bytes a bundle carries anyway change nothing. An
    /// object recorded again after its last tombstone is erased only when its
    /// bytes are absent.
    fn erased(&self, cid: &Cid, carried: bool) -> bool {
        self.tombstones.covering(cid, None).is_some() && !(carried && self.again.contains(cid))
    }

    /// An object's bytes, checked against its identifier. `Ok(None)` is a
    /// tombstoned object, whether or not the bundle still carries its bytes; a
    /// missing one that no tombstone covers diverges.
    fn object(&mut self, cid: &Cid, what: &str) -> Result<Option<&[u8]>, String> {
        let key = cid.to_string_key();
        if self.erased(cid, self.bundle.objects.contains_key(&key)) {
            self.tombstoned.insert(key);
            return Ok(None);
        }
        match self.bundle.objects.get(&key) {
            Some(bytes) => {
                if Hash::of(bytes) != cid.hash {
                    return Err(format!(
                        "{what} {key}: the bytes do not hash to the identifier"
                    ));
                }
                Ok(Some(bytes.as_slice()))
            }
            None => Err(format!(
                "{what} {key} is missing and no tombstone covers it"
            )),
        }
    }

    /// The key a signature is checked with, or `None` when no set is pinned
    /// and nothing is checked.
    fn key_for(
        &self,
        key: &crate::hash::KeyId,
        at: crate::hlc::Hlc,
    ) -> Result<Option<crate::sign::PublicKey>, String> {
        let Some(pinned) = self.pinned else {
            return Ok(None);
        };
        match pinned.eligibility(key, at, self.scope) {
            IssuerEligibility::Eligible { .. } => {
                pinned.issuer_public_key(key).map(Some).ok_or_else(|| {
                    "the pinned root set holds no key for an eligible issuer".to_string()
                })
            }
            IssuerEligibility::Refused(why) => Err(format!(
                "the signing key is refused by the pinned root set: {why}"
            )),
            IssuerEligibility::Unknown => {
                Err("the signing key is unknown to the pinned root set".to_string())
            }
        }
    }

    /// An attestation's claim, decoded; `None` when it is tombstoned.
    fn claim_of(&mut self, a: &Attestation, what: &str) -> Result<Option<Value>, String> {
        match self.object(&a.body.claim, what)? {
            Some(bytes) => crate::cbor::decode(bytes)
                .map(Some)
                .map_err(|e| format!("{what}: the claim does not decode: {e}")),
            None => Ok(None),
        }
    }
}

fn text<'v>(m: &'v BTreeMap<String, Value>, k: &str) -> Option<&'v str> {
    m.get(k).and_then(Value::as_text)
}

/// Verify `bundle` against the operator's `pinned` root set, issuer keys
/// eligible in `scope`, and re-evaluate its admission under `policy` when one
/// is given.
pub fn verify(
    bundle: &DecisionBundle,
    pinned: &VerifiedRootSet,
    scope: &str,
    policy: Option<&AdmissionPolicy>,
) -> Verification {
    verify_with(bundle, pinned, scope, policy, HostReading::default())
}

/// [`verify`], with what the caller supplies to judge host records (spec 204).
/// `reading` changes [`Verification::host_records`], and by them which records
/// are evidence for a delegated decision; no other answer depends on it.
pub fn verify_with(
    bundle: &DecisionBundle,
    pinned: &VerifiedRootSet,
    scope: &str,
    policy: Option<&AdmissionPolicy>,
    reading: HostReading<'_>,
) -> Verification {
    verify_counting(bundle, pinned, scope, policy, reading, &assess)
}

/// [`verify_with`], each delegated decision counted by `count`.
fn verify_counting(
    bundle: &DecisionBundle,
    pinned: &VerifiedRootSet,
    scope: &str,
    policy: Option<&AdmissionPolicy>,
    reading: HostReading<'_>,
    count: Count<'_>,
) -> Verification {
    let mut out = Verification {
        pinned_root_set: pinned.digest,
        bundle_root_set: bundle.root_set,
        entries: bundle.entries.len(),
        divergence: None,
        tombstoned: Vec::new(),
        decisions: Vec::new(),
        erased_decisions: Vec::new(),
        prescreen: None,
        admission: AdmissionCheck::NotReproduced("the bundle did not verify".into()),
        delegated: Vec::new(),
        superseded: None,
        host_records: Vec::new(),
        delegated_counts: BTreeMap::new(),
    };
    let mut reader = Reader {
        bundle,
        pinned: Some(pinned),
        scope,
        tombstones: TombstoneSet::default(),
        again: BTreeSet::new(),
        tombstoned: BTreeSet::new(),
    };
    match walk(&mut reader, policy, reading, count) {
        Ok((decisions, erased, prescreen, admission, delegated, superseded, records, counts)) => {
            out.decisions = decisions;
            out.erased_decisions = erased;
            out.prescreen = prescreen;
            out.admission = admission;
            out.delegated = delegated;
            out.superseded = superseded;
            out.host_records = records;
            out.delegated_counts = counts;
        }
        Err(why) => out.divergence = Some(why),
    }
    out.tombstoned = reader.tombstoned.into_iter().collect();
    out
}

/// What the admission is evaluated over, as the bundle records it (spec 049
/// section 3.1): the collection [`verify`] makes before it re-evaluates, made
/// without a pinned root set. No signature is verified here, so this is a
/// reading of what the bundle says and not a verification of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionInputs {
    /// `registeredBy` of the revision, when the fact names one.
    pub submitter: Option<String>,
    /// The kind its `registeredByKind` names, human when absent (spec 184
    /// section 3.10).
    pub submitter_kind: PrincipalKind,
    /// The registration's `via` (spec 151), when the submission was delegated.
    pub via: Option<Via>,
    /// The decisions the bundle names, resolved, in the scope's order.
    pub decisions: Vec<NamedDecision>,
    /// The same as the evaluator takes them, each change request whose claim
    /// is erased in its place (spec 198 section 3.3).
    pub evaluated: Vec<Decision>,
    /// Every evidence verdict about the revision or one of its artifacts, in
    /// the scope's order, with its attestation id; none on erased evidence.
    pub verdicts: Vec<(AttestationId, EvidenceVerdict)>,
    /// The erased evidence nothing replaced, as the evaluator takes it (spec
    /// 199 section 3.2).
    pub erased_evidence: Vec<String>,
    /// The admission the bundle names, when it names one.
    pub recorded: Option<RecordedAdmission>,
    /// The AI pre-screen the bundle carries (spec 054), read as [`verify`]
    /// reads it, so a dry-run under `refuse_on_prescreen_findings` evaluates
    /// what the verification would.
    pub prescreen: Prescreen,
}

/// What the bundle's recorded admission claim says, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedAdmission {
    /// The policy digest the claim names.
    pub policy: Option<String>,
    /// `admit` or `refuse`.
    pub decision: String,
}

/// Collect `bundle`'s admission inputs without a pinned root set. The first
/// thing that does not resolve is the error; a tombstoned verdict is one, but
/// on evidence erased before the admission (spec 199).
pub fn admission_inputs(bundle: &DecisionBundle) -> Result<AdmissionInputs, String> {
    let mut r = Reader {
        bundle,
        pinned: None,
        scope: "",
        tombstones: TombstoneSet::default(),
        again: BTreeSet::new(),
        tombstoned: BTreeSet::new(),
    };
    let mut resolved = resolve(&mut r, false)?;
    delegated(&mut r, &resolved)?;
    host_keys::read(bundle, None)?;
    let prescreen = prescreen_of(&mut r, &resolved.attestations)?;
    let recorded = admission_claim(&mut r, &resolved)?.map(|rm| RecordedAdmission {
        policy: text(&rm, "policy").map(str::to_string),
        decision: text(&rm, "decision").unwrap_or("").to_string(),
    });
    let erasure = Erasure::read(&mut r, &resolved);
    erasure.mark(&mut resolved);
    let (verdicts, erased_evidence) = erasure.counted(&mut r, &resolved)?.map_err(|why| why.0)?;
    Ok(AdmissionInputs {
        submitter: resolved.submitter,
        submitter_kind: resolved.submitter_kind,
        via: resolved.via,
        decisions: resolved.decisions,
        evaluated: resolved.evaluated,
        verdicts,
        erased_evidence,
        recorded,
        prescreen,
    })
}

type Walked = (
    Vec<NamedDecision>,
    Vec<Hash>,
    Option<NamedPrescreen>,
    AdmissionCheck,
    Vec<DelegatedEntry>,
    Option<Superseded>,
    Vec<HostRecord>,
    BTreeMap<Hash, DelegatedCount>,
);

/// A `repository.policy-changed` fact as recorded: the digests it names, in
/// the hexadecimal text the platform writes (`from` may be `none`).
#[derive(Clone)]
struct PolicyChange {
    entry: usize,
    from: String,
    to: String,
}

/// What the entries commit to, once every one of them is read.
#[derive(Clone)]
struct Resolved {
    /// Each entry's time, in the scope's order.
    times: Vec<Hlc>,
    attestations: BTreeMap<Hash, Attestation>,
    /// The entry each attestation was issued at, to name it.
    entry_of: BTreeMap<Hash, usize>,
    /// The entry that first issued each attestation: the scope's order of the
    /// decisions (spec 198 section 3.2).
    issued_at: BTreeMap<Hash, usize>,
    /// The entry of each erased object's first tombstone.
    erased_at: BTreeMap<Cid, usize>,
    /// The records each named decision's `basis` names.
    bases: BTreeMap<Hash, Vec<Hash>>,
    submitter: Option<String>,
    submitter_kind: PrincipalKind,
    via: Option<Via>,
    /// The registration's `tree`, and whether it names a `base` (spec 184
    /// section 3.5).
    tree: Option<CandidateTree>,
    names_base: bool,
    /// The entries whose artifact's attestation is erased, or whose fact is and
    /// may have issued one.
    erased_artifacts: Vec<usize>,
    /// The decisions named, in scope order.
    decisions: Vec<NamedDecision>,
    /// What the evaluator takes (spec 198): `decisions`, and each change
    /// request whose claim is erased in its place.
    evaluated: Vec<Decision>,
    /// The decisions named whose claim is erased (specs 190 and 198).
    erased_decisions: Vec<Hash>,
    /// Every `repository.policy-changed` fact, in entry order.
    policy_changes: Vec<PolicyChange>,
    /// The entries whose payload is a carried tombstone's target, in entry
    /// order.
    /// A tombstone does not record the erased payload's kind, so any of them
    /// may have been a policy change.
    erased: Vec<usize>,
}

impl Resolved {
    /// The time of the entry that first issued an attestation.
    fn time_of(&self, id: &Hash) -> Option<Hlc> {
        self.issued_at.get(id).map(|i| self.times[*i])
    }

    /// The same bundle with only the records `until` holds.
    fn until(&self, until: Until) -> Resolved {
        let mut out = self.clone();
        out.attestations
            .retain(|id, _| self.time_of(id).is_some_and(|at| until.holds(at)));
        out.erased_artifacts.retain(|i| until.holds(self.times[*i]));
        let held = |id: &Hash| out.attestations.contains_key(id);
        out.decisions.retain(|d| held(&d.id));
        out.evaluated.retain(|d| held(&d.id.0));
        out
    }
}

/// The objects, the entry chain, the tombstones, the attestations, the
/// submitter and the decisions named, in that order; the first divergence is
/// the error. `counts` is whether the pinned policy counts delegated decisions
/// (spec 190): only then may a named decision carry `via`, and only then may
/// an approval's claim be erased. A change request's may be under any policy
/// (spec 198).
fn resolve(r: &mut Reader<'_>, counts: bool) -> Result<Resolved, String> {
    for (key, bytes) in &r.bundle.objects {
        let cid = parse_object_key(key)
            .ok_or_else(|| format!("object {key}: not an object identifier"))?;
        if Hash::of(bytes) != cid.hash {
            return Err(format!(
                "object {key}: the bytes do not hash to the identifier"
            ));
        }
    }
    if r.bundle.entries.is_empty() {
        return Err("the bundle holds no entries; it must begin at revision.registered".into());
    }
    // First every entry's chain and signature, so the payloads they commit to
    // are known before anything is resolved.
    let mut entries: Vec<Entry> = Vec::new();
    let mut previous: Option<Entry> = None;
    for (i, bytes) in r.bundle.entries.iter().enumerate() {
        let entry = Entry::decode(bytes).map_err(|e| format!("entry {i} does not decode: {e}"))?;
        if let Some(p) = &previous {
            if entry.body.parents.len() != 1 || entry.body.parents[0] != p.hash() {
                return Err(format!("entry {i}: its parent is not the previous entry"));
            }
            if entry.body.hlc <= p.body.hlc {
                return Err(format!("entry {i}: its clock is not after its parent's"));
            }
        }
        if let Some(key) = r
            .key_for(&entry.body.issuer, entry.body.hlc)
            .map_err(|e| format!("entry {i}: {e}"))?
        {
            entry
                .verify_signature(&key)
                .map_err(|_| format!("entry {i}: the signature does not recompute"))?;
        }
        previous = Some(entry.clone());
        entries.push(entry);
    }
    // A tombstone is trusted only when a verified entry commits to it: one the
    // bundle merely carries could hide a missing object.
    let mut committed: BTreeMap<Cid, usize> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        committed.entry(e.body.payload).or_insert(i);
    }
    let mut erased_at: BTreeMap<Cid, usize> = BTreeMap::new();
    let mut last_erased: BTreeMap<Cid, usize> = BTreeMap::new();
    let mut targets: BTreeSet<Cid> = BTreeSet::new();
    for (i, bytes) in r.bundle.tombstones.iter().enumerate() {
        let fact = FactEnvelope::decode(bytes)
            .map_err(|e| format!("tombstone {i} does not decode: {e}"))?;
        let Some(at) = committed.get(&fact.cid()).copied() else {
            return Err(format!(
                "tombstone {i} is not recorded by any entry in the bundle"
            ));
        };
        let t = Tombstone::from_fact(&fact).map_err(|e| format!("tombstone {i}: {e}"))?;
        targets.insert(t.target);
        if t.scope == TombstoneScope::Object {
            let first = erased_at.entry(t.target).or_insert(at);
            *first = at.min(*first);
            // The same tombstone can be recorded more than once.
            let recorded = entries.iter().rposition(|e| e.body.payload == fact.cid());
            let last = last_erased.entry(t.target).or_insert(at);
            *last = recorded.unwrap_or(at).max(*last);
        }
        r.tombstones.add(t);
    }
    r.again = erasure::recorded_again(r.bundle, &entries, &last_erased);
    let mut attestations: BTreeMap<Hash, Attestation> = BTreeMap::new();
    let mut entry_of: BTreeMap<Hash, usize> = BTreeMap::new();
    let mut issued_at: BTreeMap<Hash, usize> = BTreeMap::new();
    let mut submitter: Option<String> = None;
    let mut submitter_kind = PrincipalKind::Human;
    let mut via: Option<Via> = None;
    let mut tree = None;
    let mut names_base = false;
    let mut erased_artifacts = Vec::new();
    let mut policy_changes: Vec<PolicyChange> = Vec::new();
    // Only a tombstone whose target is an entry's own payload; one naming a
    // claim or an attestation is skipped as before.
    let erased: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| targets.contains(&e.body.payload))
        .map(|(i, _)| i)
        .collect();
    for (i, entry) in entries.iter().enumerate() {
        // A tombstone for this entry's payload alone is refused, whether or not
        // the bytes are there: every erasure this reader follows is of an object.
        let payload = &entry.body.payload;
        if r.tombstones.covering(payload, None).is_none()
            && r.tombstones.covering(payload, Some(entry.hash())).is_some()
        {
            return Err(format!(
                "entry {i}: a tombstone erases the payload of this entry alone, which this reader does not follow"
            ));
        }
        let Some(payload) = r.object(&entry.body.payload, &format!("entry {i} payload"))? else {
            // The revision is identified by its first fact; erased, it cannot
            // be checked, and nothing after it can be bound to it.
            if i == 0 {
                return Err("entry 0's revision.registered fact is tombstoned; the revision id cannot be checked".into());
            }
            erased_artifacts.push(i);
            continue;
        };
        let fact = FactEnvelope::decode(payload)
            .map_err(|e| format!("entry {i}: the payload does not decode: {e}"))?;
        if i == 0 {
            if fact.kind != "revision.registered" {
                return Err("entry 0 is not revision.registered".into());
            }
            if Hash::of(payload) != r.bundle.revision {
                return Err(
                    "the revision id is not the hash of its revision.registered fact".into(),
                );
            }
            submitter = text(&fact.body, "registeredBy").map(str::to_string);
            via = crate::via::registration_via(&fact).map_err(|e| format!("entry 0: {e}"))?;
            submitter_kind = registrant_kind(&fact).map_err(|e| format!("entry 0: {e}"))?;
            tree = evidence::git_object(fact.body.get("tree"));
            names_base = evidence::git_object(fact.body.get("base")).is_some();
        }
        if fact.kind == POLICY_CHANGED {
            let digest = |k: &str| {
                text(&fact.body, k).map(str::to_string).ok_or_else(|| {
                    format!("entry {i}: {POLICY_CHANGED} names no {k} policy digest")
                })
            };
            policy_changes.push(PolicyChange {
                entry: i,
                from: digest("from")?,
                to: digest("to")?,
            });
        }
        if fact.kind == "attestation.issued" {
            let Some(Value::Link(cid)) = fact.body.get("attestation") else {
                return Err(format!(
                    "entry {i}: attestation.issued names no attestation"
                ));
            };
            let cid = *cid;
            if let Some(abytes) = r.object(&cid, &format!("entry {i} attestation"))? {
                let a = Attestation::decode(abytes)
                    .map_err(|e| format!("entry {i}: the attestation does not decode: {e}"))?;
                if let Some(akey) = r
                    .key_for(&a.issuer_key, a.body.at)
                    .map_err(|e| format!("entry {i} attestation: {e}"))?
                {
                    a.verify_signature(&akey).map_err(|_| {
                        format!("entry {i}: the attestation's signature does not recompute")
                    })?;
                }
                let id = a.id().0;
                if a.body.subject == r.bundle.revision
                    && is_decision(&a.body.predicate.0)
                    && !r.bundle.decisions.contains(&id)
                {
                    return Err(left_out(i, &a.body.predicate.0));
                }
                issued_at.entry(id).or_insert(i);
                entry_of.insert(id, i);
                attestations.insert(id, a);
            } else {
                // Its bytes are erased, so no name in `decisions` resolves to
                // it. What it was is what the fact that issued it says.
                let predicate = text(&fact.body, "predicate");
                let subject = match fact.body.get("subject") {
                    Some(Value::Bytes(b)) => Some(b.as_slice()),
                    _ => None,
                };
                let (Some(predicate), Some(subject)) = (predicate, subject) else {
                    return Err(format!(
                        "entry {i}: the attestation it issued is erased, and the fact names no predicate and subject to tell whether it was a decision"
                    ));
                };
                if subject == r.bundle.revision.0 && is_decision(predicate) {
                    return Err(left_out(i, predicate));
                }
                if predicate == ARTIFACT {
                    erased_artifacts.push(i);
                }
            }
        }
    }

    // The decisions named.
    let mut decisions = Vec::new();
    let mut evaluated = Vec::new();
    let mut erased_decisions = Vec::new();
    let mut bases = BTreeMap::new();
    let mut named = BTreeSet::new();
    for id in &r.bundle.decisions {
        // A decision is counted once: a repeated id would count it twice.
        if !named.insert(*id) {
            return Err(format!("decision {} is named twice", id.to_hex()));
        }
        let a = attestations
            .get(id)
            .ok_or_else(|| {
                format!(
                    "decision {} is not an attestation in the bundle",
                    id.to_hex()
                )
            })?
            .clone();
        if a.body.subject != r.bundle.revision {
            return Err(format!(
                "decision {} is about another revision",
                id.to_hex()
            ));
        }
        let approves = match a.body.predicate.0.as_str() {
            APPROVAL => true,
            CHANGE_REQUEST => false,
            other => {
                return Err(format!(
                    "decision {} has the predicate {other}",
                    id.to_hex()
                ));
            }
        };
        let what = format!("decision {}", id.to_hex());
        let Some(claim) = r.claim_of(&a, &what)? else {
            // Only a chain record about it shows an erased decision to be a
            // delegation's and not a person's own (spec 190 section 3.4).
            // Every attestation here was verified above, by `key_for`, under
            // a key the pinned root set makes eligible in this bundle's scope;
            // one signed by any other key has already failed the bundle.
            let delegated = attestations
                .values()
                .any(|x| x.body.predicate.0 == DELEGATION_VERIFIED && x.body.subject == *id);
            // An erased change request may have been anyone's, so it cancels
            // every earlier approval (spec 198 section 3.3).
            if !approves {
                evaluated.push(Decision::erased_change_request(AttestationId(*id)));
            }
            if !approves || (counts && delegated) {
                erased_decisions.push(*id);
                continue;
            }
            return Err(format!("{what}: its claim is tombstoned"));
        };
        let m = claim
            .as_map()
            .ok_or_else(|| format!("{what}: the claim is not a map"))?;
        if text(m, "revision") != Some(r.bundle.revision.to_hex().as_str()) {
            return Err(format!("{what} names another revision"));
        }
        let reviewer = m
            .get("reviewer")
            .ok_or_else(|| format!("{what} names no reviewer"))
            .and_then(|v| Principal::from_value(v).map_err(|e| format!("{what}: {e}")))?;
        // A decision is a person's act, never a delegation's (spec 153
        // section 3.2; platform spec 019 B-3), unless the pinned policy counts
        // delegated ones (spec 190). Its reviewer is then the delegate, of any
        // kind here (spec 184 section 3.3): the evaluator counts as none one
        // that is no `service` or `runner`.
        let at = entry_of[id];
        if !counts && carries_via(m) {
            return Err(format!(
                "entry {at}: {what} carries via; a decision never does"
            ));
        }
        let delegation =
            crate::via::decision_via(&claim).map_err(|e| format!("entry {at}: {what}: {e}"))?;
        let act = human_act(
            r,
            &attestations,
            m,
            &reviewer,
            approves,
            delegation.as_ref(),
        );
        let basis = m.get("basis").and_then(Value::as_array).unwrap_or_default();
        bases.insert(
            *id,
            basis
                .iter()
                .filter_map(|b| Hash::from_hex(b.as_text()?).ok())
                .collect(),
        );
        decisions.push(NamedDecision {
            id: *id,
            approves,
            reviewer,
            assurance: act.and_then(|(a, _)| a),
            submission: act.and_then(|(_, s)| s),
            delegation,
            basis_erased: false,
        });
    }
    evaluated.extend(decisions.iter().map(NamedDecision::decision));
    // The order of the bundle's `decisions` member decides nothing.
    decisions.sort_by_key(|d| issued_at[&d.id]);
    evaluated.sort_by_key(|d: &Decision| issued_at[&d.id.0]);
    erased_decisions.sort_by_key(|id| issued_at[id]);
    Ok(Resolved {
        times: entries.iter().map(|e| e.body.hlc).collect(),
        attestations,
        entry_of,
        issued_at,
        erased_at,
        bases,
        submitter,
        submitter_kind,
        via,
        tree,
        names_base,
        erased_artifacts,
        decisions,
        evaluated,
        erased_decisions,
        policy_changes,
        erased,
    })
}

/// The kind of a `revision.registered` fact's registrant (spec 184 section
/// 3.10; platform spec 005 B-1): a person unless `registeredByKind` says
/// `service` or `runner`. Any other word is refused, `human` included, and so
/// is the member beside `via`, whose registrant is a person.
fn registrant_kind(fact: &FactEnvelope) -> Result<PrincipalKind, String> {
    const MEMBER: &str = "registeredByKind";
    let Some(kind) = fact.body.get(MEMBER) else {
        return Ok(PrincipalKind::Human);
    };
    if fact.body.contains_key(crate::via::VIA) {
        return Err(format!("{MEMBER} stands beside via"));
    }
    match kind.as_text() {
        Some("service") => Ok(PrincipalKind::Service),
        Some("runner") => Ok(PrincipalKind::Runner),
        _ => Err(format!("{MEMBER} is neither service nor runner")),
    }
}

/// Whether an attestation of `predicate` is an approval or a change request.
fn is_decision(predicate: &str) -> bool {
    matches!(predicate, APPROVAL | CHANGE_REQUEST)
}

/// Spec 198 section 3.4: leaving out a change request would turn a refusal into
/// an admission.
fn left_out(entry: usize, predicate: &str) -> String {
    format!(
        "entry {entry}: it issues a {predicate} about this revision that the bundle's decisions do not name"
    )
}

/// A policy the bundle carries, read from its bytes: they must hash to the
/// digest that names it and be its canonical encoding, and its version is
/// the one its own bytes state (platform spec 004 B-10).
fn carried_policy(r: &Reader<'_>, digest: &str, named_by: &str) -> Result<PolicyVersion, String> {
    let what = format!("{named_by} names policy {digest}");
    let bytes = r
        .bundle
        .policies
        .get(digest)
        .ok_or_else(|| format!("{what}, and the bundle carries no bytes for it"))?;
    let policy = crate::cbor::decode(bytes)
        .map_err(|e| format!("{what}: its bytes do not decode: {e}"))
        .and_then(|v| {
            serde_json::from_value::<AdmissionPolicy>(v.to_json())
                .map_err(|e| format!("{what}: its bytes are not an admission policy: {e}"))
        })?;
    if policy_digest(&policy).to_hex() != digest {
        return Err(format!("{what}: its bytes do not hash to that digest"));
    }
    policy
        .version()
        .map_err(|e| format!("{what}: its version is not readable: {e}"))
}

/// The supersession the bundle's policy changes derive (platform spec 005
/// B-4, spec 017 section 3.4), or the divergence that stops it.
///
/// Every carried policy must hash to its key, and every policy a fact names
/// must be carried, in every bundle. With an admission, the first fact's
/// `from` must be the policy the admission was evaluated under and each
/// later `from` the previous `to`; the revision is superseded when that
/// policy is version 1 and the last `to` is version 2. With an admission, a
/// carried tombstone whose target is an entry's payload also diverges: the
/// tombstone does not record the payload's kind, so an erased change to
/// version 2 would otherwise read as not superseded. With no admission
/// there is nothing to supersede, and neither is checked.
fn supersession(r: &mut Reader<'_>, resolved: &Resolved) -> Result<Option<Superseded>, String> {
    for (key, bytes) in &r.bundle.policies {
        let digest =
            Hash::from_hex(key).map_err(|_| format!("policy {key}: not a policy digest"))?;
        if Hash::of(bytes) != digest {
            return Err(format!("policy {key}: the bytes do not hash to the digest"));
        }
    }
    let mut versions: BTreeMap<&str, PolicyVersion> = BTreeMap::new();
    for c in &resolved.policy_changes {
        let named_by = format!("entry {}: {POLICY_CHANGED}", c.entry);
        for (role, digest) in [("from", c.from.as_str()), ("to", c.to.as_str())] {
            // A repository's first pin changes from no policy.
            if (role == "from" && digest == "none") || versions.contains_key(digest) {
                continue;
            }
            versions.insert(digest, carried_policy(r, digest, &named_by)?);
        }
    }
    if resolved.policy_changes.is_empty() && resolved.erased.is_empty() {
        return Ok(None);
    }
    let Some(claim) = admission_claim(r, resolved)? else {
        return Ok(None);
    };
    if let Some(i) = resolved.erased.first() {
        return Err(format!(
            "entry {i}: its payload is tombstoned, and a tombstone does not record what it erased, so whether the revision is superseded cannot be derived"
        ));
    }
    let (Some(first), Some(last)) = (
        resolved.policy_changes.first(),
        resolved.policy_changes.last(),
    ) else {
        return Ok(None);
    };
    let registered = text(&claim, "policy")
        .ok_or("the admission names no policy, so its policy changes cannot be chained")?;
    let mut expected = registered;
    for c in &resolved.policy_changes {
        if c.from != expected {
            return Err(format!(
                "entry {}: {POLICY_CHANGED} changes from policy {}, not {expected}; the policy changes do not chain from the policy the admission was evaluated under",
                c.entry, c.from
            ));
        }
        expected = &c.to;
    }
    let superseded = versions.get(first.from.as_str()) == Some(&PolicyVersion::V1)
        && versions.get(last.to.as_str()) == Some(&PolicyVersion::V2);
    if !superseded {
        return Ok(None);
    }
    let hash = |h: &str| Hash::from_hex(h).map_err(|_| format!("policy {h}: not a policy digest"));
    Ok(Some(Superseded {
        registered: hash(&first.from)?,
        current: hash(&last.to)?,
        entry: last.entry,
    }))
}

/// The spec 009 human act a decision's claim names (platform spec 009
/// section 3.7: `extra.act`, `{ act, attestation }` in hex), read as this
/// decision's act: a `statecraft/human-act/v1` attestation about the
/// `ActId`, whose act bytes hash to it and are a `review.decide` act by the
/// reviewer with the decision's own word. Its assurance, and its subject's
/// `submission` when that is a readable digest.
///
/// Anything that does not resolve so is no human act, never a divergence: a
/// record written before spec 009 names none, and version 1 reads none, so
/// a version 1 reading is unchanged and a version 2 one counts the decision
/// as none (spec 161 section 3.4).
fn human_act(
    r: &mut Reader<'_>,
    attestations: &BTreeMap<Hash, Attestation>,
    claim: &BTreeMap<String, Value>,
    reviewer: &Principal,
    approves: bool,
    via: Option<&Via>,
) -> Option<(Option<Assurance>, Option<Hash>)> {
    let named = claim.get("extra")?.as_map()?.get("act")?.as_map()?;
    let act_id = Hash::from_hex(text(named, "act")?).ok()?;
    let a = attestations.get(&Hash::from_hex(text(named, "attestation")?).ok()?)?;
    if a.body.predicate.0 != HUMAN_ACT || a.body.subject != act_id {
        return None;
    }
    let record = crate::cbor::decode(r.object(&a.body.claim, "human act").ok()??).ok()?;
    let record = record.as_map()?;
    let word = text(record, "assurance")?;
    // A delegate confirms with the key its grant names, which is no person's
    // assurance, and its act names the delegation and the chain it was taken
    // under. Under a `via` no other act is the decision's, and without one
    // this act is none.
    let assurance = match via {
        None => Some(Assurance::parse(word)?),
        Some(_) if word == "delegate" => None,
        Some(_) => return None,
    };
    let Some(Value::Link(cid)) = record.get("act") else {
        return None;
    };
    if cid.codec != Codec::Raw {
        return None;
    }
    let bytes = r.object(cid, "human act bytes").ok()??;
    if Hash::of(bytes) != act_id {
        return None;
    }
    let act = crate::cbor::decode(bytes).ok()?;
    let act = act.as_map()?;
    let word = if approves {
        "approve"
    } else {
        "request-changes"
    };
    let sub = act.get("actor")?.as_map().and_then(|m| text(m, "sub"));
    if text(act, "kind") != Some("review.decide")
        || text(act, "decision") != Some(word)
        || sub != Some(reviewer.id.as_str())
    {
        return None;
    }
    if let Some(via) = via {
        let role = act.get("role")?.as_map()?;
        if text(role, "role") != Some("delegate")
            || text(role, "over") != Some("delegation")
            || text(role, "id") != Some(via.delegation.as_str())
            || text(role, "chain") != Some(via.chain.as_str())
        {
            return None;
        }
    }
    let submission = act
        .get("subject")?
        .as_map()?
        .get("submission")
        .and_then(Value::as_text)
        .and_then(|h| Hash::from_hex(h).ok());
    Some((assurance, submission))
}

/// Whether a claim map carries `via`, at its top level or in its spec 009
/// `extra` member.
fn carries_via(m: &BTreeMap<String, Value>) -> bool {
    m.contains_key(crate::via::VIA)
        || m.get("extra")
            .and_then(Value::as_map)
            .is_some_and(|x| x.contains_key(crate::via::VIA))
}

/// Every record carrying `via`, held to where it may appear (spec 153
/// sections 3.1 and 3.2): the registration, an artifact claim and a
/// policy-eval claim's `submitter`, each under a human actor. A `via` on a
/// human act, an approval or a change request, a malformed one, and one
/// under an actor who is not human are each a divergence naming the entry.
fn delegated(r: &mut Reader<'_>, resolved: &Resolved) -> Result<Vec<DelegatedEntry>, String> {
    let mut out = Vec::new();
    if let Some(via) = &resolved.via {
        let what = "entry 0 (revision.registered)";
        // A registration with `via` names no `registeredByKind`, so its
        // `registeredBy` is a person.
        let sub = resolved
            .submitter
            .as_deref()
            .ok_or_else(|| format!("{what} carries via and names no registeredBy"))?;
        out.push(DelegatedEntry {
            entry: what.into(),
            actor: Principal::new(resolved.submitter_kind, sub),
            via: via.clone(),
            revoked: None,
        });
    }
    let mut found: Vec<(usize, DelegatedEntry)> = Vec::new();
    for (id, a) in &resolved.attestations {
        let predicate = a.body.predicate.0.as_str();
        let i = resolved.entry_of[id];
        let what = format!("entry {i}: attestation {} ({predicate})", id.to_hex());
        match predicate {
            ARTIFACT | POLICY_EVAL => {
                let Some(claim) = r.claim_of(a, &what)? else {
                    continue;
                };
                let (actor, via) = if predicate == ARTIFACT {
                    let via = artifact_via(&claim).map_err(|e| format!("{what}: {e}"))?;
                    let actor = match (&via, claim.as_map().and_then(|m| m.get("submitted_by"))) {
                        (None, _) => None,
                        (Some(_), None) => {
                            return Err(format!("{what} carries via and names no submitted_by"));
                        }
                        (Some(_), Some(p)) => {
                            Some(Principal::from_value(p).map_err(|e| format!("{what}: {e}"))?)
                        }
                    };
                    (actor, via)
                } else {
                    match policy_eval_submitter(&claim).map_err(|e| format!("{what}: {e}"))? {
                        Some(s) => (Some(s.principal().clone()), s.via().cloned()),
                        None => (None, None),
                    }
                };
                let (Some(actor), Some(via)) = (actor, via) else {
                    continue;
                };
                if actor.kind != PrincipalKind::Human {
                    return Err(format!(
                        "{what} carries via under an actor of kind {}; only a human delegates",
                        actor.kind.as_str()
                    ));
                }
                found.push((
                    i,
                    DelegatedEntry {
                        entry: what,
                        actor,
                        via,
                        revoked: None,
                    },
                ));
            }
            // A named decision made under a delegation: `resolve` read its
            // `via`, which it admits only under a policy that counts one.
            APPROVAL | CHANGE_REQUEST
                if resolved
                    .decisions
                    .iter()
                    .any(|d| d.id == *id && d.delegation.is_some()) =>
            {
                let d = resolved.decisions.iter().find(|d| d.id == *id);
                let Some((actor, via)) =
                    d.and_then(|d| Some((&d.reviewer, d.delegation.as_ref()?)))
                else {
                    continue;
                };
                found.push((
                    i,
                    DelegatedEntry {
                        entry: what,
                        actor: actor.clone(),
                        via: via.clone(),
                        revoked: None,
                    },
                ));
            }
            HUMAN_ACT | APPROVAL | CHANGE_REQUEST => {
                // A claim that does not read is no act here, as `human_act`
                // reads it; one that reads and carries `via` diverges.
                let claim = r
                    .object(&a.body.claim, &what)
                    .ok()
                    .flatten()
                    .and_then(|b| crate::cbor::decode(b).ok());
                if claim
                    .as_ref()
                    .and_then(Value::as_map)
                    .is_some_and(carries_via)
                {
                    let never = if predicate == HUMAN_ACT {
                        "a human act never does"
                    } else {
                        "a decision never does"
                    };
                    return Err(format!("{what} carries via; {never}"));
                }
            }
            _ => {}
        }
    }
    found.sort_by_key(|(i, _)| *i);
    out.extend(found.into_iter().map(|(_, e)| e));
    Ok(out)
}

/// The verified `platform` run a bundle's `delegations` carries.
struct PlatformRun {
    /// Every entry's payload.
    payloads: BTreeMap<Cid, Hlc>,
    /// The carried grants, by delegation.
    grants: BTreeMap<String, DelegationGranted>,
    /// The delegations a carried fact revokes, whatever its time, each with the
    /// first fact that does.
    revoked: BTreeMap<String, Dated>,
}

/// The entries of a carried run of the `platform` scope, once it verifies: it
/// starts at a parentless entry whose payload is the identity of an issuer the
/// pinned set enrols in that scope, each entry follows the one before it with a
/// later clock, and each is signed by a key eligible in that scope at its time.
/// With no pinned set the order alone is checked. `member` opens each error.
fn platform_run(
    member: &str,
    run: &[Vec<u8>],
    pinned: Option<&VerifiedRootSet>,
) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for (i, bytes) in run.iter().enumerate() {
        let previous = entries.last();
        let what = format!("{member}platform entry {i}");
        let entry = Entry::decode(bytes).map_err(|e| format!("{what} does not decode: {e}"))?;
        match previous {
            None if !entry.body.parents.is_empty() => {
                return Err(format!(
                    "{what} is not the first entry of the platform scope"
                ));
            }
            Some(p) if entry.body.parents.len() != 1 || entry.body.parents[0] != p.hash() => {
                return Err(format!("{what}: its parent is not the previous entry"));
            }
            Some(p) if entry.body.hlc <= p.body.hlc => {
                return Err(format!("{what}: its clock is not after its parent's"));
            }
            _ => {}
        }
        if let Some(pinned) = pinned {
            let identity =
                match pinned.eligibility(&entry.body.issuer, entry.body.hlc, PLATFORM_SCOPE) {
                    IssuerEligibility::Eligible { identity } => identity,
                    IssuerEligibility::Refused(why) => {
                        return Err(format!(
                            "{what}: the signing key is refused by the pinned root set: {why}"
                        ));
                    }
                    IssuerEligibility::Unknown => {
                        return Err(format!(
                            "{what}: the signing key is unknown to the pinned root set"
                        ));
                    }
                };
            let key = pinned
                .issuer_public_key(&entry.body.issuer)
                .ok_or_else(|| {
                    format!("{what}: the pinned root set holds no key for its issuer")
                })?;
            entry
                .verify_signature(&key)
                .map_err(|_| format!("{what}: the signature does not recompute"))?;
            // Entry one anchors the run to the scope: no entry names its scope,
            // and the first is the identity the pinned set enrols.
            if previous.is_none()
                && (entry.body.payload.codec != Codec::DagCbor
                    || entry.body.payload.hash != identity)
            {
                return Err(format!(
                    "{what} is not the identity of the issuer the pinned root set enrols in the platform scope"
                ));
            }
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// Verify the `delegation.*` facts the bundle carries against its `via`s
/// under the pinned set (spec 153 section 3.5), and set each delegated
/// entry's verified revocation.
///
/// The run must start at a parentless entry whose payload is the identity
/// of an issuer the pinned set enrols in the `platform` scope, link each
/// entry to the previous with a later clock, and verify every entry under a
/// key eligible in that scope at its time. Every carried fact must be its
/// bytes under its identifier, the payload of an entry in the run, and a
/// `delegation.*` fact of a delegation a `via` names; every named delegation
/// must have its grant. No member of a grant is checked against the
/// submission.
fn delegation_facts(
    r: &mut Reader<'_>,
    pinned: &VerifiedRootSet,
    delegated: &mut [DelegatedEntry],
) -> Result<Option<PlatformRun>, String> {
    // Each delegation is named by the first entry whose `via` names it.
    let mut named: BTreeMap<&str, &str> = BTreeMap::new();
    for d in delegated.iter() {
        named
            .entry(d.via.delegation.as_str())
            .or_insert(d.entry.as_str());
    }
    let Some(d) = &r.bundle.delegations else {
        return match named.iter().next() {
            None => Ok(None),
            Some((id, entry)) => Err(format!(
                "{entry}: its via names delegation {id}, and the bundle carries no delegation.granted fact for it"
            )),
        };
    };
    // Each payload, at the first entry that records it.
    let mut payloads: BTreeMap<Cid, Hlc> = BTreeMap::new();
    for e in platform_run("", &d.entries, Some(pinned))? {
        payloads.entry(e.body.payload).or_insert(e.body.hlc);
    }
    let mut grants: BTreeMap<String, DelegationGranted> = BTreeMap::new();
    let mut revoked: BTreeMap<String, DelegationRevoked> = BTreeMap::new();
    let mut first: BTreeMap<String, Dated> = BTreeMap::new();
    for (key, bytes) in &d.facts {
        let what = format!("platform fact {key}");
        let cid =
            parse_object_key(key).ok_or_else(|| format!("{what}: not an object identifier"))?;
        if cid.codec != Codec::DagCbor || Hash::of(bytes) != cid.hash {
            return Err(format!("{what}: the bytes do not hash to the identifier"));
        }
        let Some(at) = payloads.get(&cid).copied() else {
            return Err(format!(
                "{what} is not recorded by any entry of the platform run"
            ));
        };
        let fact =
            FactEnvelope::decode(bytes).map_err(|e| format!("{what} does not decode: {e}"))?;
        let read = DelegationFact::read(&fact).map_err(|e| format!("{what}: {e}"))?;
        let Some(read) = read else {
            return Err(format!(
                "{what} is a {} fact; a bundle carries no platform fact but a delegation's",
                fact.kind
            ));
        };
        if !named.contains_key(read.id()) {
            return Err(format!(
                "{what} is about delegation {}, which no via in the bundle names",
                read.id()
            ));
        }
        match read {
            DelegationFact::Granted(g) => {
                grants.insert(g.id.clone(), g);
            }
            DelegationFact::Revoked(x) => {
                let dated = Dated {
                    at,
                    digest: cid.hash,
                    kind: fact.kind.clone(),
                };
                if first.get(&x.id).is_none_or(|d| at < d.at) {
                    first.insert(x.id.clone(), dated);
                }
                revoked.insert(x.id.clone(), x);
            }
        }
    }
    if let Some((id, entry)) = named.iter().find(|(id, _)| !grants.contains_key(**id)) {
        return Err(format!(
            "{entry}: its via names delegation {id}, and the bundle carries no delegation.granted fact for it"
        ));
    }
    for e in delegated.iter_mut() {
        e.revoked = revoked.get(&e.via.delegation).cloned();
    }
    Ok(Some(PlatformRun {
        payloads,
        grants,
        revoked: first,
    }))
}

/// The recorded admission's claim, as a map; `None` when the bundle names no
/// admission. An admission that does not resolve is the error.
fn admission_claim(
    r: &mut Reader<'_>,
    resolved: &Resolved,
) -> Result<Option<BTreeMap<String, Value>>, String> {
    let Some(admission_id) = r.bundle.admission else {
        return Ok(None);
    };
    let a = resolved
        .attestations
        .get(&admission_id)
        .ok_or_else(|| "the admission is not an attestation in the bundle".to_string())?
        .clone();
    if a.body.subject != r.bundle.revision {
        return Err("the admission is about another revision".into());
    }
    if a.body.predicate.0 != POLICY_EVAL {
        return Err(format!(
            "the admission has the predicate {}",
            a.body.predicate.0
        ));
    }
    let recorded = r
        .claim_of(&a, "the admission")?
        .ok_or("the admission's claim is tombstoned")?;
    let rm = recorded
        .as_map()
        .ok_or("the admission's claim is not a map")?;
    Ok(Some(rm.clone()))
}

/// The pre-screen the scope carries (spec 054 section 3.3). One about the
/// revision wins over one about another; among several the latest by the
/// issuer's clock is the record. Its claim is read, never trusted: a
/// tombstoned or malformed one is `unreadable`, which the opt-in refuses and
/// a default policy ignores.
fn prescreen_of(
    r: &mut Reader<'_>,
    attestations: &BTreeMap<Hash, Attestation>,
) -> Result<Prescreen, String> {
    let revision = r.bundle.revision;
    let mut candidates: Vec<&Attestation> = attestations
        .values()
        .filter(|a| a.body.predicate.0 == AI_PRESCREEN)
        .collect();
    candidates.sort_by_key(|a| (a.body.subject == revision, a.body.at));
    let Some(a) = candidates.pop() else {
        return Ok(Prescreen::Missing);
    };
    let id = AttestationId(a.id().0);
    if a.body.subject != revision {
        return Ok(Prescreen::OtherRevision {
            id,
            subject: a.body.subject,
        });
    }
    let what = format!("pre-screen {}", id.0.to_hex());
    let claim = match r.object(&a.body.claim, &what)? {
        Some(bytes) => match crate::cbor::decode(bytes) {
            Ok(v) => v,
            Err(e) => {
                return Ok(Prescreen::Unreadable {
                    id,
                    reason: format!("the claim does not decode: {e}"),
                });
            }
        },
        None => {
            return Ok(Prescreen::Unreadable {
                id,
                reason: "the claim is tombstoned".into(),
            });
        }
    };
    Ok(Prescreen::read(revision, id, a.body.subject, &claim))
}

fn named_prescreen(p: &Prescreen) -> Option<NamedPrescreen> {
    let id = p.id()?.0;
    let (model, findings) = match p {
        Prescreen::Read {
            model, findings, ..
        } => (Some(model.clone()), Some(*findings)),
        _ => (None, None),
    };
    Some(NamedPrescreen {
        id,
        state: p.state().into(),
        model,
        findings,
    })
}

fn walk(
    r: &mut Reader<'_>,
    policy: Option<&AdmissionPolicy>,
    reading: HostReading<'_>,
    count: Count<'_>,
) -> Result<Walked, String> {
    let counts = policy.is_some_and(AdmissionPolicy::counts_delegated);
    let mut resolved = resolve(r, counts)?;
    let mut entries = delegated(r, &resolved)?;
    let mut run = None;
    if let Some(pinned) = r.pinned {
        run = delegation_facts(r, pinned, &mut entries)?;
        carriage::check(r, pinned, &resolved, run.as_ref(), counts)?;
    }
    let keys = host_keys::read(r.bundle, r.pinned)?;
    let sources = Sources { run, keys, reading };
    let (mut evidence, records) = sources.evidence(r, &resolved, None)?;
    if !counts {
        evidence = DelegatedEvidence::default();
    }
    let superseded = supersession(r, &resolved)?;
    let erased = std::mem::take(&mut resolved.erased_decisions);
    let erasure = Erasure::read(r, &resolved);
    erasure.mark(&mut resolved);
    let counted = match policy {
        Some(policy) if counts => {
            evidence::counts(policy, &resolved, r.bundle.revision, &evidence, count)
        }
        _ => BTreeMap::new(),
    };
    let (decisions, shown, admission) = {
        let delegated = Delegated {
            sources: &sources,
            evidence: &evidence,
            count,
        };
        admit(r, resolved, policy, &erasure, &delegated)?
    };
    Ok((
        decisions, erased, shown, admission, entries, superseded, records, counted,
    ))
}

/// What delegated decisions are counted on, and by.
struct Delegated<'a> {
    sources: &'a Sources<'a>,
    /// What `sources` gives for the whole bundle.
    evidence: &'a DelegatedEvidence,
    count: Count<'a>,
}

/// The pre-screen and the admission, re-evaluated under `policy`.
fn admit(
    r: &mut Reader<'_>,
    resolved: Resolved,
    policy: Option<&AdmissionPolicy>,
    erasure: &Erasure,
    delegated: &Delegated<'_>,
) -> Result<(Vec<NamedDecision>, Option<NamedPrescreen>, AdmissionCheck), String> {
    // The pre-screen (spec 054): read before the admission so it is listed
    // beside the decisions whether or not an admission was recorded.
    let prescreen = prescreen_of(r, &resolved.attestations)?;
    let shown = named_prescreen(&prescreen);
    let Some(rm) = admission_claim(r, &resolved)? else {
        return Ok((resolved.decisions, shown, AdmissionCheck::None));
    };
    let recorded_decision = text(&rm, "decision").unwrap_or("").to_string();
    let Some(policy) = policy else {
        return Ok((
            resolved.decisions,
            shown,
            AdmissionCheck::NotReproduced("no pinned admission policy was given".into()),
        ));
    };
    let policy_digest = policy_digest(policy);
    if text(&rm, "policy") != Some(policy_digest.to_hex().as_str()) {
        return Ok((
            resolved.decisions,
            shown,
            AdmissionCheck::NotReproduced(format!(
                "the admission was evaluated under policy {}, not the pinned {}",
                text(&rm, "policy").unwrap_or("(none)"),
                policy_digest.to_hex()
            )),
        ));
    }
    let version = match policy.version() {
        Ok(v) => v,
        Err(e) => {
            return Ok((
                resolved.decisions,
                shown,
                AdmissionCheck::NotReproduced(format!("the pinned policy is not readable: {e}")),
            ));
        }
    };
    // Spec 153 section 3.3: a delegated submission keeps its delegation in
    // the submitting party, and is never re-evaluated as a direct one.
    if let Some(why) = undelegable(&resolved, &rm, version) {
        return Ok((
            resolved.decisions,
            shown,
            AdmissionCheck::NotReproduced(why),
        ));
    }
    let Some(submitter) = resolved.submitter.clone() else {
        return Ok((
            resolved.decisions,
            shown,
            AdmissionCheck::NotReproduced("the revision names no submitter".into()),
        ));
    };
    let submitter = match Submitter::new(
        Principal::new(resolved.submitter_kind, &submitter),
        resolved.via.clone(),
    ) {
        Ok(s) => s,
        Err(e) => {
            return Ok((
                resolved.decisions,
                shown,
                AdmissionCheck::NotReproduced(format!("the submitter is not readable: {e}")),
            ));
        }
    };
    let (verdicts, missing) = match erasure.counted(r, &resolved)? {
        Ok(counted) => counted,
        Err(Unreadable(why)) => {
            return Ok((
                resolved.decisions,
                shown,
                AdmissionCheck::NotReproduced(why),
            ));
        }
    };
    // The revision id is the hash of its `revision.registered` fact, checked
    // in `resolve`: it is the registration digest a decision binds to.
    let revision = r.bundle.revision;
    let evaluate = |given: &Given,
                    decisions: &[Decision],
                    prescreen: &Prescreen,
                    evidence: &DelegatedEvidence| {
        evaluate_counting(
            policy,
            &AdmissionInput {
                verdicts: &given.verdicts,
                decisions,
                submitter: &submitter,
                registration: revision,
                prescreen: prescreen.clone(),
                erased_evidence: &given.missing,
            },
            evidence,
            delegated.count,
        )
    };
    let evaluated = |given: &Given, decisions: &[Decision]| {
        evaluate(given, decisions, &prescreen, delegated.evidence)
    };
    let recorded = |a: &Admission| {
        let expected = policy_eval_claim(policy_digest, &[], a, None);
        let em = expected.as_map().expect("the claim is a map");
        rm.get("decision") == em.get("decision") && rm.get("reasons") == em.get("reasons")
    };
    let mut rules = vec![Given {
        verdicts,
        missing,
        decisions: resolved.evaluated.clone(),
        without: "",
    }];
    let reproduced = evaluated(&rules[0], &rules[0].decisions);
    let word = match reproduced {
        Admission::Admit => "admit",
        Admission::Refuse { .. } => "refuse",
    };
    let check = if recorded(&reproduced) {
        AdmissionCheck::Reproduced {
            decision: word.into(),
        }
    } else {
        rules.extend(earlier_rules(r, &resolved, erasure, &rules[0])?);
        let late = erasure::erased_afterwards(r, &resolved);
        let mut why = explained(&rules, &late, erasure, |g, d| recorded(&evaluated(g, d)));
        if why.is_none() && policy.counts_delegated() {
            why = delegated.sources.explain(
                r,
                &resolved,
                &rules[0],
                &|r, resolved, given, evidence| {
                    let prescreen = prescreen_of(r, &resolved.attestations)?;
                    Ok(recorded(&evaluate(
                        given,
                        &given.decisions,
                        &prescreen,
                        evidence,
                    )))
                },
            )?;
        }
        match why {
            Some(why) => AdmissionCheck::NotReproduced(why),
            None => AdmissionCheck::Diverged {
                recorded: recorded_decision,
                reproduced: word.into(),
            },
        }
    };
    Ok((resolved.decisions, shown, check))
}

/// The evaluator's inputs under one set of rules.
struct Given {
    verdicts: Vec<(AttestationId, EvidenceVerdict)>,
    missing: Vec<String>,
    decisions: Vec<Decision>,
    /// What an admission that only these inputs give was recorded without.
    without: &'static str,
}

/// The inputs of a cell that had no rule for an approval on an erased basis,
/// and of one that had none for erased evidence either (spec 199 section 3.5).
/// With nothing erased before the admission there are none.
fn earlier_rules(
    r: &mut Reader<'_>,
    resolved: &Resolved,
    erasure: &Erasure,
    now: &Given,
) -> Result<Vec<Given>, String> {
    if erasure.records.is_empty() {
        return Ok(Vec::new());
    }
    let mut decisions = now.decisions.clone();
    for d in &mut decisions {
        d.basis_erased = false;
    }
    let mut out = vec![Given {
        verdicts: now.verdicts.clone(),
        missing: now.missing.clone(),
        decisions: decisions.clone(),
        without: "the rule for an approval on an erased basis",
    }];
    // A cell without the rule for erased evidence read every verdict, so where
    // one is erased it recorded no such admission.
    if let Ok(verdicts) = erasure::verdicts(r, resolved, &BTreeSet::new())? {
        out.push(Given {
            verdicts,
            missing: Vec::new(),
            decisions,
            without: "the rules for erased evidence and for an approval on an erased basis",
        });
    }
    Ok(out)
}

/// Why a recorded answer the rules do not give is not a divergence (spec 199
/// sections 3.5 and 3.6), if it is not. `gives` is whether the inputs give the
/// recorded decision and reasons.
fn explained(
    rules: &[Given],
    late: &[usize],
    erasure: &Erasure,
    gives: impl Fn(&Given, &[Decision]) -> bool,
) -> Option<String> {
    let without = |g: &Given| match g.without {
        "" => String::new(),
        rule => format!(
            "it was recorded without {rule}; erased before it: {}",
            erasure::hex(erasure.records.iter())
        ),
    };
    if let Some(g) = rules[1..].iter().find(|g| gives(g, &g.decisions)) {
        return Some(without(g));
    }
    if late.is_empty() {
        return None;
    }
    let ids = erasure::hex(late.iter().map(|i| &rules[0].decisions[*i].id.0));
    for g in rules {
        let what = match erasure::some_maker(&g.decisions, late, &mut |d| gives(g, d)) {
            Some(false) => continue,
            Some(true) => "who made it can no longer be read",
            None => "who made it can no longer be read, and there are too many who may have",
        };
        let mut why = format!("a change request was erased after the admission, and {what}: {ids}");
        if !g.without.is_empty() {
            why = format!("{why}; {}", without(g));
        }
        return Some(why);
    }
    None
}

/// Why a delegated submission cannot be re-evaluated under the pinned
/// policy, or `None` when it can (or the submission is direct). The
/// submitting party is the registration's human and its `via`; a recorded
/// evaluation naming another delegation, or none, is not that party, and a
/// version 1 policy judges no delegation, so evaluating under it would read
/// the submission as direct.
fn undelegable(
    resolved: &Resolved,
    recorded: &BTreeMap<String, Value>,
    version: PolicyVersion,
) -> Option<String> {
    let registered = resolved.via.as_ref().map(|v| v.delegation.as_str());
    let claim = Value::Map(recorded.clone());
    // A claim written before platform spec 019 names no submitter, and was
    // a direct evaluation; one evaluating a delegated submission always
    // carries `submitter.via` (019 B-2).
    let submitter = policy_eval_submitter(&claim).ok().flatten();
    let evaluated = submitter
        .as_ref()
        .and_then(|s| s.via())
        .map(|v| v.delegation.as_str());
    if evaluated != registered {
        return Some(format!(
            "the admission was evaluated for delegation {}, and the registration names {}",
            evaluated.unwrap_or("(none)"),
            registered.unwrap_or("(none)")
        ));
    }
    if registered.is_some() && version == PolicyVersion::V1 {
        return Some(
            "the submission was made under a delegation, and the pinned policy is version 1, \
             which judges no delegation; it is not re-evaluated as a direct submission"
                .into(),
        );
    }
    None
}

/// A policy's digest: the canonical encoding of its portable value, the
/// construction the root set's digest uses (platform spec 004, section 5).
pub fn policy_digest(policy: &AdmissionPolicy) -> Hash {
    let j = serde_json::to_value(policy).expect("a policy serializes");
    let v = Value::from_json(&j).expect("policy values are portable");
    Hash::of(&crate::cbor::encode(&v))
}

/// Whether `key` names a `DagCbor` or `Raw` object identifier.
pub fn parse_object_key(key: &str) -> Option<Cid> {
    let (codec, hex) = key.split_once(':')?;
    let codec = match codec {
        c if c == Codec::Raw.as_str() => Codec::Raw,
        c if c == Codec::DagCbor.as_str() => Codec::DagCbor,
        _ => return None,
    };
    Some(Cid {
        codec,
        hash: Hash::from_hex(hex).ok()?,
    })
}
