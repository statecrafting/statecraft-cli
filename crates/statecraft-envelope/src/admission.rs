//! Admission is policy (spec 004 B-10 to B-12): a pure function over verdicts
//! and decisions, returning the CLI's `Admission` with the reasons named, and
//! the claim of the `statecraft/policy-eval/v1` attestation that records it.
//!
//! The combinator is action-gate's closed evaluation mode (spec 037): one gate
//! per evaluation, every check required, every deny reported in order. What
//! a policy requires, what a refusal is called and how it serializes stay here.
//!
//! The AI pre-screen (spec 054) is an input here and never a decision: a
//! [`Prescreen`] is counted as neither an approval nor a change request, a
//! `no-findings` verdict admits nothing, and the one check it can add is
//! registered only under `refuse_on_prescreen_findings`, where it refuses on
//! `findings` and equally on a pre-screen that is missing, unreadable or about
//! another revision (section 3.3).
//!
//! Version 2 of the policy (spec 161, platform spec 017 B-4) changes which
//! decisions count, never the checks: under it a decision counts only as a
//! `passkey` or `idp` human act bound to the registration being evaluated
//! and made under no delegation, and the submitter's own approval of a
//! delegated submission follows `delegator_may_approve`. A version 1 policy
//! is evaluated on the same path with `delegator_may_approve: false`, every
//! decision counted as before.
//!
//! Version 3 (spec 170, platform spec 021 section 3.8) is version 2 plus one
//! switch. Off, it evaluates as version 2. On, a decision made under a
//! delegation counts when [`DelegatedEvidence`] establishes every condition
//! of spec 170 sections 3.3 and 3.4: the chain's root, the grant and its
//! passkey act, and independent acceptance and judge records for the
//! candidate. The reader verifies the signatures against the pinned root set
//! and hands the evaluator their verdicts, so the evaluator still verifies
//! nothing and reads nothing but its arguments. The chain's root is checked
//! here against the owner key set its caller read from the governance profile
//! (spec 179), never against the offline root set. Until the platform's
//! record of the root is pinned, no delegated decision counts.
//!
//! A delegated decision's record names the delegate (spec 184). The
//! self-approval rule and the count of distinct approvers read the person who
//! made the grant instead, taken from the grant's own act.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use action_gate_core::{ActionContext, Check, Decision as GateDecision, Gate, Outcome};
use serde::Serialize;

use crate::attestation::PrincipalKind;
use crate::attestation::{AttestationId, Principal};
use crate::dimensions::{
    Admission, AdmissionPolicy, DecisionKind, Integrity, IssuerTrust, PolicyVersion, RefusalCode,
    Signature, SignatureRequirement, SubjectBinding,
};
use crate::hash::{Hash, KeyId};
use crate::hlc::Hlc;
use crate::passkey::Credential;
use crate::value::Value;
use crate::verdict::{Evidence, EvidenceVerdict};
use crate::via::{Submitter, Via};

/// How a spec 009 human act was confirmed (platform spec 009 section 3.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assurance {
    /// A WebAuthn assertion over the act's challenge.
    Passkey,
    /// A step-up re-authentication at the identity provider.
    Idp,
    /// The session alone; never counted under version 2.
    Session,
}

impl Assurance {
    /// The wire word.
    pub fn as_str(self) -> &'static str {
        match self {
            Assurance::Passkey => "passkey",
            Assurance::Idp => "idp",
            Assurance::Session => "session",
        }
    }
    /// The word, exactly; nothing else is an assurance.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "passkey" => Some(Assurance::Passkey),
            "idp" => Some(Assurance::Idp),
            "session" => Some(Assurance::Session),
            _ => None,
        }
    }
    /// Whether a version 2 policy may count a decision of this assurance.
    pub fn is_strong(self) -> bool {
        matches!(self, Assurance::Passkey | Assurance::Idp)
    }
}

/// A decision the policy counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// The attestation.
    pub id: AttestationId,
    /// Approval or change request.
    pub approves: bool,
    /// Who the record names: for a delegated decision the delegate (spec 184
    /// section 3.1), never the person who made the grant.
    pub reviewer: Principal,
    /// The assurance of the spec 009 human act the decision records, when
    /// one is recorded (spec 161 section 3.4 rule 1). Read under version 2
    /// only.
    pub assurance: Option<Assurance>,
    /// The `submission` of that act's `review.decide` subject: the digest of
    /// the `revision.registered` record decided (rule 2). Read under version
    /// 2 only.
    pub submission: Option<Hash>,
    /// The delegation the decision was made under, when it was (rule 3).
    /// Such a decision is never counted under versions 1 and 2.
    pub delegation: Option<Via>,
    /// Whether the claim is erased, and the reviewer with it (spec 198
    /// section 3.3). Such an approval never counts, and such a change request
    /// may have been anyone's.
    pub erased: bool,
    /// Whether an approval's basis names a record that was erased before the
    /// admission (spec 199 section 3.4). It counts for nothing and ends no
    /// change request.
    pub basis_erased: bool,
}

impl Decision {
    /// A decision with no recorded human act: counted under version 1, and
    /// never under version 2.
    pub fn new(id: AttestationId, approves: bool, reviewer: Principal) -> Self {
        Decision {
            id,
            approves,
            reviewer,
            assurance: None,
            submission: None,
            delegation: None,
            erased: false,
            basis_erased: false,
        }
    }

    /// A change request whose claim is erased: it names no reviewer.
    pub fn erased_change_request(id: AttestationId) -> Self {
        Decision {
            erased: true,
            ..Decision::new(id, false, Principal::new(PrincipalKind::Human, ""))
        }
    }

    /// Whether this is a change request `who` made or, its claim erased, may
    /// have made.
    fn asks_changes_of(&self, who: &Principal) -> bool {
        !self.approves && (self.erased || self.reviewer == *who)
    }

    /// Whether a version 2 policy counts this decision on `registration`
    /// (spec 161 section 3.4): a `passkey` or `idp` act, bound to exactly
    /// that registration's digest, made under no delegation.
    pub fn counts_under_v2(&self, registration: Hash) -> bool {
        self.assurance.is_some_and(Assurance::is_strong)
            && self.submission == Some(registration)
            && self.delegation.is_none()
    }
}

// ---------------------------------------------------------------------------
// Version 3: the evidence a delegated decision counts on (spec 170)
// ---------------------------------------------------------------------------

/// A git tree id with its format, as platform spec 005's
/// `revision.registered` `tree` names the candidate (spec 170 section 3.4
/// rule 2). Two trees are equal only when both members are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateTree {
    /// The object format, such as `sha1` or `sha256`.
    pub format: String,
    /// The tree's object id.
    pub oid: String,
}

/// Who signed a record, as the reader verified it against the operator's
/// pinned root set (spec 170 section 3.4 rule 4). The evaluator verifies no
/// signature; it reads this verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordSigner {
    /// Spec 127's verifier answered `signature` `pass` and `issuerTrust`
    /// `pass` against a version 3 root set, for this host id, at the
    /// record's time.
    Host(String),
    /// The issuer: the entry's hash and signature verify under spec 038
    /// section 3.6 rule 3 against the pinned root set.
    Issuer,
    /// Neither: unsigned, self-anchored, no root set, a `fail` row, a
    /// commit-signing key or an owner root. The reason, as the reader read it.
    Unqualified(String),
}

/// The session a record names as its producer (spec 082 section 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSession {
    /// The host id, when the record names one.
    pub host: Option<String>,
    /// The run.
    pub run: String,
    /// The attempt.
    pub attempt: String,
    /// The provider's session identity, when recorded. An unrecorded identity
    /// establishes no independence.
    pub session: Option<String>,
}

/// A signed record and who produced it: the common part of the authoring
/// attempt's record and of every evidence record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordOrigin {
    /// The session that produced it.
    pub session: RecordSession,
    /// Whether the cell itself produced it.
    pub cell: bool,
    /// Who signed it, as verified.
    pub signer: RecordSigner,
}

impl RecordOrigin {
    /// Whether its signature qualifies (spec 170 section 3.4 rule 4): a
    /// record naming a host is signed by that host's enrolled key; only a
    /// record the cell produced, naming no host, may be signed by the issuer
    /// alone.
    pub fn signed(&self) -> bool {
        match (&self.session.host, &self.signer) {
            (Some(host), RecordSigner::Host(signed)) => host == signed,
            (None, RecordSigner::Issuer) => self.cell,
            _ => false,
        }
    }
}

/// A judge verdict word (spec 082 section 3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JudgeVerdict {
    /// `no-findings`: counts.
    NoFindings,
    /// `findings`: bars.
    Findings,
    /// `no-verdict`: neither counts nor bars.
    NoVerdict,
}

/// The acceptance in force for the candidate tree (specs 082 and 107).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceRecord {
    /// The acceptance record's digest, which judge records name.
    pub digest: Hash,
    /// Its word; only `accepted` counts.
    pub word: String,
    /// The candidate tree it names.
    pub tree: Option<CandidateTree>,
    /// Who produced and signed it.
    pub origin: RecordOrigin,
}

/// A judge record (spec 082).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeRecord {
    /// The acceptance digest it names; `None` when it names none.
    pub acceptance: Option<Hash>,
    /// Its verdict.
    pub verdict: JudgeVerdict,
    /// Whether its verdict is in force under spec 082, as the reader read it.
    /// Findings are not asked for it (spec 219 section 3.2).
    pub in_force: bool,
    /// The candidate tree it is about.
    pub tree: Option<CandidateTree>,
    /// Who produced and signed it.
    pub origin: RecordOrigin,
}

/// The root of a delegation chain, as the reader read it from the platform's
/// record (spec 179 section 3.1). How that record names it is the platform's
/// form, which is not pinned yet, so a reader has only [`ChainRoot::Unread`]
/// to supply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainRoot {
    /// The passkey credential whose assertion confirmed the grant. Its key is
    /// only what the record says; the owner key set alone says whether it is
    /// an owner's.
    Passkey(Credential),
    /// A key of another role: an issuer, host or commit-signing key, or an
    /// owner root of the offline root set. Never a root.
    Other(KeyId),
    /// The record's root cannot be read.
    Unread,
}

/// The owner key set the repository's governance profile pins (platform spec
/// 021 O-8, spec 179 section 3.2): the public key of each owner's passkey
/// credential, as its COSE_Key bytes. The caller reads it from the profile at
/// the base the candidate is judged against, never from the candidate, the
/// bundle or the cell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnerKeySet(BTreeSet<Vec<u8>>);

impl OwnerKeySet {
    /// The set of these COSE_Key bytes.
    pub fn new(cose_keys: impl IntoIterator<Item = Vec<u8>>) -> Self {
        OwnerKeySet(cose_keys.into_iter().collect())
    }
}

/// Whether `root` is a passkey credential whose public key `keys` pins (spec
/// 179 sections 3.1 and 3.2), and if not, the reason. A credential id alone
/// never matches; another encoding of a pinned key is no member.
pub fn check_chain_root(keys: Option<&OwnerKeySet>, root: &ChainRoot) -> Result<(), &'static str> {
    let keys = keys.ok_or("no-owner-key-set")?;
    if keys.0.is_empty() {
        return Err("owner-key-set-empty");
    }
    match root {
        ChainRoot::Unread => Err("root-unread"),
        ChainRoot::Other(_) => Err("root-not-passkey"),
        ChainRoot::Passkey(c) if keys.0.contains(&c.cose_key) => Ok(()),
        ChainRoot::Passkey(_) => Err("root-not-owner-key"),
    }
}

/// The chain verification the platform recorded with the decision, signed
/// by the issuer (spec 170 section 3.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainRecord {
    /// The chain's digest; it must be the decision's `via.chain`.
    pub digest: String,
    /// The chain's depth; only 1 counts.
    pub depth: u32,
    /// The chain's root, as recorded, checked by [`check_chain_root`].
    pub root: ChainRoot,
}

/// The delegation's `delegation.granted` fact, verified in the bundle (spec
/// 153 section 3.5), and the grant's own act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantRecord {
    /// The delegation id.
    pub id: String,
    /// Who the fact says granted it; it must be the act's own actor.
    pub sub: String,
    /// Milliseconds after which it no longer authorizes.
    pub not_after: i64,
    /// The grant's own act named by its `actRef`, when that act is in the
    /// bundle and verified; `None` otherwise.
    pub act: Option<GrantAct>,
}

/// What a grant's own act says (spec 184 sections 3.1, 3.6 and 3.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantAct {
    /// Its actor: the grantor.
    pub actor: Principal,
    /// How it was confirmed.
    pub assurance: Assurance,
    /// The `sub` of its subject's `delegate` member; `None` when absent or
    /// unread.
    pub delegate: Option<String>,
    /// The `key` of that member, the delegate's Ed25519 public key as 64
    /// lowercase hex digits; `None` when absent or unread.
    pub delegate_key: Option<String>,
}

/// What the reader established for one delegated decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegatedDecision {
    /// The act's kind.
    pub kind: DecisionKind,
    /// The decision's time.
    pub at: Option<Hlc>,
    /// Section 3.5's record, when the decision carries one.
    pub chain: Option<ChainRecord>,
    /// The grant, when the bundle carries it verified.
    pub grant: Option<GrantRecord>,
    /// Whether the bundle carries a verified `delegation.revoked` fact for
    /// the delegation, whatever its time.
    pub revoked: bool,
}

/// An attempt that wrote the candidate's content (spec 219 section 3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    /// The run.
    pub run: String,
    /// The attempt within it.
    pub attempt: String,
    /// The host whose attempt it is (spec 222 section 3.2); `None` where no
    /// signature on its acceptance shows one.
    pub host: Option<String>,
    /// Its own records of its session (spec 216 section 3.3): each session in
    /// them is the author's.
    pub sessions: Vec<RecordOrigin>,
}

/// The evidence a version 3 policy with `count_delegated_decisions` reads
/// (spec 170 sections 3.3 and 3.4), as the reader supplies it: per revision,
/// the candidate and its records; per delegated decision, its own. Absent
/// inputs count the decision as none; the default supplies nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DelegatedEvidence {
    /// The registration's `tree`; `None` for `tree: null` or unread.
    pub tree: Option<CandidateTree>,
    /// Whether the registration names a `base`; `false` for `base: null`, one
    /// absent and one unread (spec 184 section 3.5).
    pub names_base: bool,
    /// Every attempt that wrote the candidate's content, the one that the
    /// registration's `via.execution` names among them.
    pub authors: Vec<Author>,
    /// The acceptance in force for the candidate tree.
    pub acceptance: Option<AcceptanceRecord>,
    /// The judge records naming the candidate.
    pub judges: Vec<JudgeRecord>,
    /// Each delegated decision's own inputs, by its attestation.
    pub decisions: BTreeMap<AttestationId, DelegatedDecision>,
    /// The owner key set, from the governance profile at the base and never
    /// from the bundle (spec 179 R-2); `None` when the caller has none.
    pub owner_keys: Option<OwnerKeySet>,
}

/// Why a delegated decision counts as none: the condition of spec 170
/// section 3.3 that failed, and the reason within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Uncounted {
    /// `policy`, `inputs`, `act`, `authoring-attempt`, `not-self-made`,
    /// `chain`, `human-root`, `unexpired-unrevoked`, `evidence`, `basis` or
    /// `latest-decision`.
    pub condition: &'static str,
    /// The reason within it, one kebab-case word.
    pub reason: &'static str,
}

/// How a delegated decision was counted (spec 170 section 5, item 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DelegatedCount {
    /// Whether it counts.
    pub counted: bool,
    /// The first condition that failed, when it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<Uncounted>,
    /// Whether any record of its evidence came from an author's host (section
    /// 3.4 rule 3, the residual), when it counts.
    pub shared_host: bool,
    /// What the bundle does not show of it, [`EARLIER_RECORDS`], when it
    /// counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unseen: Option<&'static str>,
}

/// What is said of each delegated decision that counts (spec 219 section 3.3):
/// the records from before the decided revision are not in its bundle.
pub const EARLIER_RECORDS: &str = "That no earlier attempt wrote this content and no earlier \
    finding speaks against it, or that the cell compared them, is the cell's word.";

fn uncounted(condition: &'static str, reason: &'static str) -> DelegatedCount {
    DelegatedCount {
        counted: false,
        failed: Some(Uncounted { condition, reason }),
        shared_host: false,
        unseen: None,
    }
}

/// Whether `decision`, made under a delegation, counts under `policy` on
/// `evidence` (spec 170 section 3.3 as spec 184 amends it), and if not, the
/// first condition that failed. A decision with no delegation is not assessed
/// here.
pub fn assess(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    decision: &Decision,
) -> DelegatedCount {
    let count = conditions(policy, input, evidence, decision);
    // Spec 179 section 3.2: until the platform's record of the root is on its
    // main branch and pinned here, no delegated decision counts, whatever a
    // caller supplies.
    if count.counted {
        return uncounted("chain", "root-record-not-pinned");
    }
    count
}

/// How one delegated decision is counted: [`assess`], or in this crate's own
/// tests `conditions`.
pub(crate) type Count<'a> = &'a dyn Fn(
    &AdmissionPolicy,
    &AdmissionInput<'_>,
    &DelegatedEvidence,
    &Decision,
) -> DelegatedCount;

/// Every condition [`assess`] requires but its hold, for the tests of what an
/// admission is once a delegated decision counts.
#[cfg(test)]
pub(crate) fn unheld(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    decision: &Decision,
) -> DelegatedCount {
    conditions(policy, input, evidence, decision)
}

/// Every condition [`assess`] requires but its hold on the record of the root.
/// Private, so nothing outside this module counts a decision by it.
fn conditions(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    decision: &Decision,
) -> DelegatedCount {
    let Some(via) = &decision.delegation else {
        return uncounted("inputs", "not-delegated");
    };
    if !policy.counts_delegated() {
        return uncounted("policy", "delegated-decisions-not-counted");
    }
    let Some(own) = evidence.decisions.get(&decision.id) else {
        return uncounted("inputs", "no-delegated-record");
    };
    // 1. Its act: bound by submission to the registration evaluated.
    if decision.submission != Some(input.registration) {
        return uncounted("act", "not-bound-to-registration");
    }
    // 2. The authoring attempt is named.
    let Some(authoring_via) = input.submitter.via() else {
        return uncounted("authoring-attempt", "direct-submission");
    };
    let authoring_exec = &authoring_via.execution;
    if authoring_exec.run.is_empty() || authoring_exec.attempt.is_empty() {
        return uncounted("authoring-attempt", "attempt-not-named");
    }
    if !evidence.names_base {
        return uncounted("authoring-attempt", "base-not-named");
    }
    // 3. Not self-made.
    if (via.execution.run.as_str(), via.execution.attempt.as_str())
        == (authoring_exec.run.as_str(), authoring_exec.attempt.as_str())
    {
        return uncounted("not-self-made", "authoring-attempt");
    }
    // Spec 219 section 3.1: asked for every author.
    // By run and attempt alone, whatever host either names (spec 222 section
    // 3.2): a record copied to another host is still its author's.
    let deciding = (&via.execution.run, &via.execution.attempt);
    if evidence
        .authors
        .iter()
        .any(|a| (&a.run, &a.attempt) == deciding)
    {
        return uncounted("not-self-made", "authoring-attempt");
    }
    if via.delegation == authoring_via.delegation {
        return uncounted("not-self-made", "submission-delegation");
    }
    // The delegate did not register the revision. Identifiers alone are
    // compared, whatever kind either record gives: the stricter of the two
    // (spec 184 section 3.7).
    let registrant = &input.submitter.principal().id;
    if registrant.is_empty() || decision.reviewer.id.is_empty() {
        return uncounted("not-self-made", "registrant-or-delegate-unread");
    }
    if *registrant == decision.reviewer.id {
        return uncounted("not-self-made", "delegate-registered-revision");
    }
    // 4. The chain is rooted in the owner's pinned key set, at depth 1.
    let Some(chain) = &own.chain else {
        return uncounted("chain", "no-chain-record");
    };
    if chain.digest != via.chain {
        return uncounted("chain", "chain-digest-mismatch");
    }
    if chain.depth != 1 {
        return uncounted("chain", "chain-depth");
    }
    // 5. The record names the delegate, and a human made the grant by a
    // passkey act that names that delegate.
    let Some(grant) = &own.grant else {
        return uncounted("human-root", "no-grant");
    };
    if grant.id != via.delegation {
        return uncounted("human-root", "grant-mismatch");
    }
    let Some(act) = &grant.act else {
        return uncounted("human-root", "grant-act-absent");
    };
    if act.assurance != Assurance::Passkey {
        return uncounted("human-root", "grant-act-not-passkey");
    }
    if !matches!(
        decision.reviewer.kind,
        PrincipalKind::Service | PrincipalKind::Runner
    ) {
        return uncounted("human-root", "principal-not-a-delegate");
    }
    if act.actor.kind != PrincipalKind::Human {
        return uncounted("human-root", "grantor-not-human");
    }
    if act.actor.id.is_empty() || grant.sub != act.actor.id {
        return uncounted("human-root", "grant-subject-mismatch");
    }
    // Neither side is empty: the reviewer's identifier is not, above.
    if act.delegate.as_deref() != Some(decision.reviewer.id.as_str()) {
        return uncounted("human-root", "grant-names-another-delegate");
    }
    // 3, its last part, here because the key is the grant act's: the deciding
    // key is not the host key the revision was registered under. The grant
    // carries the key and the registration a key's id, so the id is computed;
    // comparing the two as text would pass every decision (spec 184 section
    // 3.6).
    let deciding = act.delegate_key.as_deref().map(Hash::from_hex);
    let registering = Hash::from_hex(&authoring_exec.host_key);
    let (Some(Ok(deciding)), Ok(registering)) = (deciding, registering) else {
        return uncounted("not-self-made", "deciding-or-host-key-unread");
    };
    if KeyId::of(&deciding.0) == KeyId(registering) {
        return uncounted("not-self-made", "registering-host-key");
    }
    // 6. Unexpired and unrevoked.
    let Some(at) = own.at else {
        return uncounted("unexpired-unrevoked", "decision-time-unknown");
    };
    if grant.not_after < 0 || at.physical > grant.not_after as u64 {
        return uncounted("unexpired-unrevoked", "expired");
    }
    if own.revoked {
        return uncounted("unexpired-unrevoked", "revoked");
    }
    // 7. Independent evidence.
    let critical = policy.critical_decision_kinds.contains(&own.kind);
    let shared_host = match independence(evidence, authoring_exec, critical) {
        Ok(shared) => shared,
        Err(reason) => return uncounted("evidence", reason),
    };
    // 4, the root half, last so every other condition reports its own
    // failure: the root is a passkey credential the owner key set pins.
    if let Err(reason) = check_chain_root(evidence.owner_keys.as_ref(), &chain.root) {
        return uncounted("chain", reason);
    }
    // Spec 199: what it rested on is not erased.
    if decision.basis_erased {
        return uncounted("basis", "erased");
    }
    // Spec 198: nor has a change request taken it away.
    if !stands(input, evidence, decision) {
        return uncounted("latest-decision", "changes-requested");
    }
    DelegatedCount {
        counted: true,
        failed: None,
        shared_host,
        unseen: Some(EARLIER_RECORDS),
    }
}

/// The person who made the grant `decision` was made under, from the grant's
/// own act: never from the decision (spec 184 section 3.1).
fn grantor<'a>(evidence: &'a DelegatedEvidence, decision: &Decision) -> Option<&'a Principal> {
    let grant = evidence.decisions.get(&decision.id)?.grant.as_ref()?;
    Some(&grant.act.as_ref()?.actor)
}

/// Whether no change request stops `decision`, an approval, from counting
/// (spec 198): none by its reviewer follows it and, under a delegation, none by
/// the person who made the grant follows it or stood when it was given. Nor
/// does one on an erased basis stand (spec 199): `checks` asks this alone of a
/// person's own approval, and `conditions` names that reason for a delegated
/// one before it asks. It says nothing of what else an approval needs.
fn stands(input: &AdmissionInput<'_>, evidence: &DelegatedEvidence, decision: &Decision) -> bool {
    let Some(at) = input.decisions.iter().position(|d| d.id == decision.id) else {
        return false;
    };
    let (before, after) = (&input.decisions[..at], &input.decisions[at + 1..]);
    if decision.erased
        || decision.basis_erased
        || after.iter().any(|d| d.asks_changes_of(&decision.reviewer))
    {
        return false;
    }
    if decision.delegation.is_none() {
        return true;
    }
    // A delegated approval whose grant cannot be read counts as none already.
    let Some(person) = grantor(evidence, decision) else {
        return false;
    };
    // The person's last word before it: a change request stands until an
    // approval of their own that counts.
    let stood = before
        .iter()
        .rev()
        .find(|d| {
            d.asks_changes_of(person)
                || (d.approves
                    && !d.basis_erased
                    && d.reviewer == *person
                    && d.counts_under_v2(input.registration))
        })
        .is_some_and(|d| !d.approves);
    !stood && !after.iter().any(|d| d.asks_changes_of(person))
}

/// Each record of an author's session, with the session it names.
fn written<'a>(
    evidence: &'a DelegatedEvidence,
    authoring_exec: &crate::via::Execution,
) -> Result<Vec<(&'a RecordOrigin, &'a str)>, &'static str> {
    const UNRECORDED: &str = "authoring-session-unrecorded";
    let registered =
        |a: &Author| (&a.run, &a.attempt) == (&authoring_exec.run, &authoring_exec.attempt);
    if !evidence.authors.iter().any(registered) {
        return Err(UNRECORDED);
    }
    let mut out = Vec::new();
    for author in &evidence.authors {
        if author.host.is_none() {
            return Err("authoring-record-unsigned");
        }
        if author.sessions.is_empty() {
            return Err(UNRECORDED);
        }
        for origin in &author.sessions {
            if (&origin.session.run, &origin.session.attempt) != (&author.run, &author.attempt) {
                return Err("authoring-record-mismatch");
            }
            if !origin.signed() {
                return Err("authoring-record-unsigned");
            }
            out.push((origin, origin.session.session.as_deref().ok_or(UNRECORDED)?));
        }
    }
    Ok(out)
}

/// Spec 170 section 3.4 as spec 219 amends it: whether the evidence for the
/// candidate is independent of every author, and if so whether any of it came
/// from an author's host.
fn independence(
    evidence: &DelegatedEvidence,
    authoring_exec: &crate::via::Execution,
    critical: bool,
) -> Result<bool, &'static str> {
    let tree = evidence.tree.as_ref().ok_or("no-candidate")?;
    let authors = written(evidence, authoring_exec)?;
    let independent = |origin: &RecordOrigin| -> Result<(), &'static str> {
        let session = origin
            .session
            .session
            .as_deref()
            .ok_or("evidence-session-unrecorded")?;
        if authors.iter().any(|(_, own)| session == *own) {
            return Err("same-session");
        }
        if !origin.signed() {
            return Err("evidence-unsigned");
        }
        Ok(())
    };
    let same_host = |origin: &RecordOrigin| -> bool {
        !origin.cell
            && (origin.session.host.is_none()
                || authors.iter().any(|(own, _)| {
                    own.session.host.is_none() || own.session.host == origin.session.host
                }))
    };

    let acceptance = evidence.acceptance.as_ref().ok_or("no-acceptance")?;
    if acceptance.word != "accepted" {
        return Err("not-accepted");
    }
    if acceptance.tree.as_ref() != Some(tree) {
        return Err("acceptance-tree-mismatch");
    }
    // Spec 216 section 3.1: an acceptance names no session, and none is asked
    // of it. Its host's enrolled signature is what shows who wrote it.
    if !acceptance.origin.signed() {
        return Err("evidence-unsigned");
    }
    let mut shared = same_host(&acceptance.origin);

    // Spec 219 section 3.2: findings about the tree bar whatever acceptance
    // they name and whoever signed them.
    if evidence
        .judges
        .iter()
        .any(|j| j.verdict == JudgeVerdict::Findings && j.tree.as_ref() == Some(tree))
    {
        return Err("judge-findings");
    }
    let counting: Vec<&JudgeRecord> = evidence
        .judges
        .iter()
        .filter(|j| j.in_force && j.acceptance == Some(acceptance.digest))
        .filter(|j| j.verdict == JudgeVerdict::NoFindings)
        .collect();
    if counting.is_empty() {
        return Err("no-judge");
    }
    for judge in counting {
        if judge.tree.as_ref() != Some(tree) {
            return Err("judge-tree-mismatch");
        }
        independent(&judge.origin)?;
        let from_authoring_host = same_host(&judge.origin);
        if critical && from_authoring_host {
            return Err("judge-from-authoring-host");
        }
        shared |= from_authoring_host;
    }
    Ok(shared)
}

/// The two words a pre-screen verdict may be (spec 054 section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrescreenVerdict {
    /// The review reported findings.
    Findings,
    /// It reported none. This admits nothing.
    NoFindings,
}

impl PrescreenVerdict {
    /// The wire word.
    pub fn as_str(self) -> &'static str {
        match self {
            PrescreenVerdict::Findings => "findings",
            PrescreenVerdict::NoFindings => "no-findings",
        }
    }
    /// The word, exactly; nothing else is a verdict (section 3.4).
    fn parse(s: &str) -> Option<Self> {
        match s {
            "findings" => Some(PrescreenVerdict::Findings),
            "no-findings" => Some(PrescreenVerdict::NoFindings),
            _ => None,
        }
    }
}

/// The AI pre-screen as admission sees it (spec 054 section 3.3): advisory
/// in every state, and under the opt-in only [`Prescreen::Read`] with
/// [`PrescreenVerdict::NoFindings`] is satisfied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prescreen {
    /// No `statecraft/ai-prescreen/v1` attestation names the revision.
    Missing,
    /// One does, but its claim is not a pre-screen record.
    Unreadable {
        /// The attestation.
        id: AttestationId,
        /// Why.
        reason: String,
    },
    /// One exists, about another revision.
    OtherRevision {
        /// The attestation.
        id: AttestationId,
        /// What it is about.
        subject: Hash,
    },
    /// A record about the revision, read from the structured claim.
    Read {
        /// The attestation.
        id: AttestationId,
        /// The model identifier the review called.
        model: String,
        /// The verdict word.
        verdict: PrescreenVerdict,
        /// How many findings; the findings themselves stay in the review.
        findings: u64,
    },
}

impl Prescreen {
    /// Read an attestation's claim as a pre-screen of `revision`.
    ///
    /// The subject decides first: a record about another revision is
    /// [`Prescreen::OtherRevision`] whatever its claim says. Then the claim is
    /// read as section 3.1's map, the `verdict` being exactly `findings` or
    /// `no-findings` with a count that agrees with it (section 3.4: a text
    /// that contains a verdict word is not a verdict); anything else is
    /// [`Prescreen::Unreadable`], with the first reason found.
    pub fn read(revision: Hash, id: AttestationId, subject: Hash, claim: &Value) -> Prescreen {
        if subject != revision {
            return Prescreen::OtherRevision { id, subject };
        }
        match Self::parse(claim) {
            Ok((model, verdict, findings)) => Prescreen::Read {
                id,
                model,
                verdict,
                findings,
            },
            Err(reason) => Prescreen::Unreadable { id, reason },
        }
    }

    fn parse(claim: &Value) -> Result<(String, PrescreenVerdict, u64), String> {
        fn text<'m>(m: &'m BTreeMap<String, Value>, k: &str) -> Result<&'m str, String> {
            m.get(k)
                .ok_or_else(|| format!("the claim has no {k:?}"))?
                .as_text()
                .filter(|t| !t.is_empty())
                .ok_or_else(|| format!("the claim's {k:?} is not a non-empty text"))
        }
        let m = claim.as_map().ok_or("the claim is not a map")?;
        let model = text(m, "model")?.to_string();
        text(m, "prompt")?;
        text(m, "guidelines")?;
        let word = text(m, "verdict")?;
        let verdict = PrescreenVerdict::parse(word)
            .ok_or_else(|| format!("the verdict {word:?} is neither findings nor no-findings"))?;
        let findings = match m.get("findings") {
            Some(Value::Int(n)) if *n >= 0 => *n as u64,
            _ => return Err("the claim's \"findings\" is not a count".into()),
        };
        match (verdict, findings) {
            (PrescreenVerdict::Findings, 0) => Err("a findings verdict with no findings".into()),
            (PrescreenVerdict::NoFindings, n) if n > 0 => {
                Err("a no-findings verdict that counts findings".into())
            }
            _ => Ok((model, verdict, findings)),
        }
    }

    /// The one word for the state: `no-findings`, `findings`, `missing`,
    /// `unreadable` or `other-revision`.
    pub fn state(&self) -> &'static str {
        match self {
            Prescreen::Missing => "missing",
            Prescreen::Unreadable { .. } => "unreadable",
            Prescreen::OtherRevision { .. } => "other-revision",
            Prescreen::Read { verdict, .. } => verdict.as_str(),
        }
    }

    /// The attestation, when there is one.
    pub fn id(&self) -> Option<AttestationId> {
        match self {
            Prescreen::Missing => None,
            Prescreen::Unreadable { id, .. }
            | Prescreen::OtherRevision { id, .. }
            | Prescreen::Read { id, .. } => Some(*id),
        }
    }
}

/// The inputs.
#[derive(Debug, Clone)]
pub struct AdmissionInput<'a> {
    /// Every artifact verdict for the revision, with its attestation id.
    pub verdicts: &'a [(AttestationId, EvidenceVerdict)],
    /// Every decision recorded for the revision, in scope order: the order of
    /// the entries that issued them (spec 198 section 3.2). The caller puts
    /// them there, a change request whose claim is erased included.
    pub decisions: &'a [Decision],
    /// The submitting party, `{ sub, delegation? }` (spec 161 section 3.3):
    /// its principal, and the spec 151 `via` when a delegation was the means.
    pub submitter: &'a Submitter,
    /// The digest of the `revision.registered` record being evaluated: the
    /// record a version 2 decision must be bound to. Read under version 2 only.
    pub registration: Hash,
    /// The AI pre-screen (spec 054). Advisory: read by exactly one check, and
    /// that check only under `refuse_on_prescreen_findings`.
    pub prescreen: Prescreen,
    /// The erased evidence nothing replaced, one text for each artifact in
    /// scope order (spec 199 section 3.2). Under every policy any of it
    /// refuses, last. The caller leaves its verdicts out of `verdicts`.
    pub erased_evidence: &'a [String],
}

/// What a policy requires of a signature, from the CLI booleans plus the extension.
fn signature_requirement(p: &AdmissionPolicy) -> SignatureRequirement {
    if p.require_issuer_trust {
        SignatureRequirement::Trusted
    } else if p.require_signature {
        SignatureRequirement::UnsignedOk
    } else {
        SignatureRequirement::Any
    }
}

/// The action every admission check is evaluated against. The checks own their
/// inputs, so the context carries nothing else.
const ACTION: &str = "statecraft.admission";

/// The reason an admission check allows with.
const SATISFIED: &str = "statecraft:allow:admission:satisfied";

/// One requirement of a policy over one input, as an action-gate check.
///
/// Each check owns the part of the input it judges and answers with at most
/// one refusal. A requirement the policy does not set is satisfied, so a
/// permissive policy admits.
enum Requirement {
    /// `require_artifacts`: an artifact verdict of this type is present.
    Artifact {
        evidence_type: String,
        present: Arc<BTreeSet<String>>,
    },
    /// `require_integrity`, for one verdict.
    Integrity { required: bool, status: Integrity },
    /// The signature, for one verdict, under the policy's requirement.
    Signature {
        requirement: SignatureRequirement,
        status: Signature,
    },
    /// Issuer trust, for one verdict; required only under `Trusted`.
    IssuerTrust {
        requirement: SignatureRequirement,
        status: IssuerTrust,
    },
    /// `require_subject_binding`, for one verdict.
    SubjectBinding {
        required: bool,
        status: SubjectBinding,
    },
    /// `approver_may_not_be_submitter`.
    ApproverIsSubmitter {
        forbidden: bool,
        approvers: Arc<Vec<Principal>>,
        /// Under version 3 with the switch on, the grantors of the counted
        /// delegated approvals, and whether the submitter is forbidden among
        /// them (spec 184 section 3.2). Empty otherwise.
        delegated_forbidden: bool,
        delegated: Arc<Vec<Principal>>,
        submitter: Principal,
    },
    /// `min_approvals`, counting distinct principals when `approvers_distinct`,
    /// and never the submitter when `approver_may_not_be_submitter`.
    ApprovalCount {
        need: u32,
        distinct: bool,
        exclude_submitter: bool,
        approvers: Arc<Vec<Principal>>,
        delegated_exclude_submitter: bool,
        delegated: Arc<Vec<Principal>>,
        submitter: Principal,
    },
    /// `refuse_on_prescreen_findings` (spec 054 section 3.3): registered only
    /// when set, and satisfied only by a readable `no-findings` pre-screen
    /// about this revision. It never admits: a satisfied check is one deny
    /// fewer, and the approval checks still stand.
    Prescreen { state: &'static str },
    /// Evidence that was erased and not replaced (spec 199): registered only
    /// when there is any, and never satisfied.
    ErasedEvidence { missing: Vec<String> },
}

fn not_passed(dimension: &str, value: &str) -> Option<RefusalCode> {
    Some(RefusalCode::RequiredDimensionNotPassed {
        dimension: dimension.into(),
        value: value.into(),
    })
}

fn unknown(dimension: &str) -> Option<RefusalCode> {
    Some(RefusalCode::DimensionUnknown {
        dimension: dimension.into(),
    })
}

impl Requirement {
    /// The refusal this requirement makes of its input, if any.
    fn refusal(&self) -> Option<RefusalCode> {
        match self {
            Requirement::Artifact {
                evidence_type,
                present,
            } => (!present.contains(evidence_type)).then(|| RefusalCode::MissingRequiredArtifact {
                evidence_type: evidence_type.clone(),
            }),
            Requirement::Integrity { required, status } => match (required, status) {
                (false, _) | (true, Integrity::Pass) => None,
                (true, Integrity::Fail) => not_passed("integrity", "fail"),
                (true, Integrity::Unknown) => unknown("integrity"),
            },
            Requirement::Signature {
                requirement,
                status,
            } => match (requirement, status) {
                (SignatureRequirement::Any, _) => None,
                (SignatureRequirement::UnsignedOk, Signature::Pass | Signature::Unsigned) => None,
                (SignatureRequirement::UnsignedOk, Signature::Fail) => {
                    not_passed("signature", "fail")
                }
                (SignatureRequirement::UnsignedOk, Signature::Unknown) => unknown("signature"),
                (SignatureRequirement::Trusted, Signature::Pass) => None,
                (SignatureRequirement::Trusted, Signature::Unsigned) => {
                    not_passed("signature", "unsigned")
                }
                (SignatureRequirement::Trusted, Signature::Fail) => not_passed("signature", "fail"),
                (SignatureRequirement::Trusted, Signature::Unknown) => {
                    not_passed("signature", "unknown")
                }
            },
            Requirement::IssuerTrust {
                requirement,
                status,
            } => match (requirement, status) {
                (SignatureRequirement::Trusted, IssuerTrust::Fail) => {
                    not_passed("issuerTrust", "fail")
                }
                (SignatureRequirement::Trusted, IssuerTrust::Unknown) => {
                    Some(RefusalCode::IssuerTrustRequired)
                }
                _ => None,
            },
            Requirement::SubjectBinding { required, status } => match (required, status) {
                (false, _) | (true, SubjectBinding::Pass | SubjectBinding::NotApplicable) => None,
                (true, SubjectBinding::Fail) => Some(RefusalCode::SubjectMismatch),
                (true, SubjectBinding::Unknown) => unknown("subjectBinding"),
            },
            Requirement::ApproverIsSubmitter {
                forbidden,
                approvers,
                delegated_forbidden,
                delegated,
                submitter,
            } => ((*forbidden && approvers.contains(submitter))
                || (*delegated_forbidden && delegated.iter().any(|p| p.id == submitter.id)))
            .then_some(RefusalCode::ApproverIsSubmitter),
            Requirement::ApprovalCount {
                need,
                distinct,
                exclude_submitter,
                approvers,
                delegated_exclude_submitter,
                delegated,
                submitter,
            } => {
                let counted = approvers
                    .iter()
                    .filter(|p| !(*exclude_submitter && *p == submitter))
                    .chain(
                        delegated
                            .iter()
                            .filter(|p| !(*delegated_exclude_submitter && p.id == submitter.id)),
                    );
                let have = if *distinct {
                    counted.collect::<BTreeSet<_>>().len() as u32
                } else {
                    counted.count() as u32
                };
                (have < *need).then_some(RefusalCode::ApprovalsInsufficient { have, need: *need })
            }
            Requirement::Prescreen { state } => {
                (*state != "no-findings").then(|| RefusalCode::PrescreenRefused {
                    prescreen: (*state).into(),
                })
            }
            Requirement::ErasedEvidence { missing } => Some(RefusalCode::IncompleteEvidence {
                missing: missing.clone(),
            }),
        }
    }
}

/// A [`Requirement`] under its gate id.
struct AdmissionCheck {
    id: String,
    requirement: Requirement,
}

impl Check for AdmissionCheck {
    fn id(&self) -> &str {
        &self.id
    }

    /// Always decides: an allow when satisfied, otherwise a blocking deny whose
    /// reason is the refusal's canonical JSON, which [`refusal_of`] reads back.
    fn evaluate(&self, _ctx: &ActionContext) -> Option<GateDecision> {
        Some(match self.requirement.refusal() {
            None => GateDecision {
                outcome: Outcome::Allow,
                reason: SATISFIED.into(),
                check_ids: vec![self.id.clone()],
                blocking: false,
            },
            Some(refusal) => GateDecision::deny(
                serde_json::to_string(&refusal).expect("a refusal code serializes"),
                vec![self.id.clone()],
            )
            .blocking(),
        })
    }
}

/// The checks one evaluation registers (spec 037): one required check per
/// requirement, in the order the refusals are reported.
fn checks(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    count: Count<'_>,
) -> Vec<AdmissionCheck> {
    let mut checks = Vec::new();
    let mut add =
        |id: String, requirement: Requirement| checks.push(AdmissionCheck { id, requirement });

    let present: Arc<BTreeSet<String>> = Arc::new(
        input
            .verdicts
            .iter()
            .filter_map(|(_, v)| match &v.evidence {
                Evidence::Artifact { reference } => Some(reference.evidence_type.clone()),
                Evidence::Attestation { .. } => None,
            })
            .collect(),
    );
    for (i, evidence_type) in policy.require_artifacts.iter().enumerate() {
        add(
            format!("artifact/{i}"),
            Requirement::Artifact {
                evidence_type: evidence_type.clone(),
                present: present.clone(),
            },
        );
    }

    let requirement = signature_requirement(policy);
    for (i, (_, v)) in input.verdicts.iter().enumerate() {
        add(
            format!("verdict/{i}/integrity"),
            Requirement::Integrity {
                required: policy.require_integrity,
                status: v.integrity.status,
            },
        );
        add(
            format!("verdict/{i}/signature"),
            Requirement::Signature {
                requirement,
                status: v.signature.status,
            },
        );
        add(
            format!("verdict/{i}/issuer-trust"),
            Requirement::IssuerTrust {
                requirement,
                status: v.issuer_trust.status,
            },
        );
        add(
            format!("verdict/{i}/subject-binding"),
            Requirement::SubjectBinding {
                required: policy.require_subject_binding,
                status: v.subject_binding.status,
            },
        );
    }

    // Spec 161: the version decides which decisions count and nothing else.
    // Version 1 counts every decision made under no delegation (spec 184
    // section 3.9) and reads `delegator_may_approve` as false, which the
    // reading of the policy guarantees it is. Version 3 counts a person's own
    // decision exactly as version 2 does.
    let version = policy.version().expect("an evaluated policy is readable");
    let approvers: Arc<Vec<Principal>> = Arc::new(
        input
            .decisions
            .iter()
            .filter(|d| d.approves)
            .filter(|d| match version {
                PolicyVersion::V1 => d.delegation.is_none(),
                PolicyVersion::V2 | PolicyVersion::V3 => d.counts_under_v2(input.registration),
            })
            // Spec 198: under every version, unless a change request by the
            // same reviewer follows.
            .filter(|d| stands(input, evidence, d))
            .map(|d| d.reviewer.clone())
            .collect(),
    );
    // Spec 170 section 3.3: under version 3 with the switch on, a delegated
    // approval counts on its evidence; otherwise none does. It counts as its
    // grantor's (spec 184 section 3.2), so a person can neither approve their
    // own work through a delegate nor be counted once per delegate.
    let delegated_approvers: Arc<Vec<Principal>> = Arc::new(if policy.counts_delegated() {
        input
            .decisions
            .iter()
            .filter(|d| d.approves && d.delegation.is_some())
            .filter(|d| count(policy, input, evidence, d).counted)
            .filter_map(|d| grantor(evidence, d).cloned())
            .collect()
    } else {
        Vec::new()
    });
    // Section 3.5: the submitter's own approval is forbidden unless the
    // submission was delegated and the policy lets the delegator approve; a
    // direct submission is never relaxed, and when it is allowed it counts.
    // A delegated approval by the submitter is never relaxed (spec 170).
    let delegated = input.submitter.via().is_some();
    let self_forbidden = policy.approver_may_not_be_submitter
        && !(version >= PolicyVersion::V2 && delegated && policy.delegator_may_approve);
    let submitter = input.submitter.principal().clone();
    add(
        "approver-is-submitter".into(),
        Requirement::ApproverIsSubmitter {
            forbidden: self_forbidden,
            approvers: approvers.clone(),
            delegated_forbidden: policy.approver_may_not_be_submitter,
            delegated: delegated_approvers.clone(),
            submitter: submitter.clone(),
        },
    );
    add(
        "approval-count".into(),
        Requirement::ApprovalCount {
            need: policy.min_approvals,
            distinct: policy.approvers_distinct,
            exclude_submitter: self_forbidden,
            approvers,
            delegated_exclude_submitter: policy.approver_may_not_be_submitter,
            delegated: delegated_approvers,
            submitter,
        },
    );
    // Spec 054: a policy without the option registers nothing here, so its
    // checks, codes and claim bytes are exactly spec 037's.
    if policy.refuse_on_prescreen_findings {
        add(
            "prescreen".into(),
            Requirement::Prescreen {
                state: input.prescreen.state(),
            },
        );
    }
    if !input.erased_evidence.is_empty() {
        add(
            "erased-evidence".into(),
            Requirement::ErasedEvidence {
                missing: input.erased_evidence.to_vec(),
            },
        );
    }

    checks
}

/// The closed gate over `checks`, every one of them required.
fn gate_of(checks: Vec<AdmissionCheck>) -> Gate {
    let ids: Vec<String> = checks.iter().map(|c| c.id.clone()).collect();
    checks
        .into_iter()
        .fold(Gate::builder(), |b, c| b.check(c))
        .require_all(ids)
        .build()
}

/// The closed gate for one evaluation.
fn gate(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    count: Count<'_>,
) -> Gate {
    gate_of(checks(policy, input, evidence, count))
}

/// The refusal a deny names. Every check here always decides and writes its
/// refusal as the reason, so a deny the gate made itself cannot occur; if one
/// ever did, it is kept verbatim as an unknown code, and admission still refuses.
fn refusal_of(deny: &GateDecision) -> RefusalCode {
    serde_json::from_str(&deny.reason)
        .unwrap_or_else(|_| RefusalCode::Unknown(serde_json::Value::String(deny.reason.clone())))
}

/// Evaluate. Deterministic; reads nothing but its arguments.
///
/// One closed action-gate gate (action-gate spec 004, `action-gate-core`
/// 0.3.0) with every check required; every deny, in registration order, is one
/// refusal. Admits exactly when nothing denies.
///
/// # Panics
///
/// On a policy [`AdmissionPolicy::version`] refuses. Reading a policy refuses
/// one (spec 161 R-2), so only a value built in code can reach here, and such
/// a policy is never evaluated.
pub fn evaluate(policy: &AdmissionPolicy, input: &AdmissionInput<'_>) -> Admission {
    evaluate_with(policy, input, &DelegatedEvidence::default())
}

/// [`evaluate`], with the evidence a version 3 policy with
/// `count_delegated_decisions` reads for delegated decisions (spec 170).
/// Every other policy reads none of it, and [`evaluate`] supplies none, so
/// under it every delegated decision counts as none.
///
/// Panics as [`evaluate`] does.
pub fn evaluate_with(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
) -> Admission {
    evaluate_counting(policy, input, evidence, &assess)
}

/// [`evaluate_with`], each delegated decision counted by `count`.
pub(crate) fn evaluate_counting(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
    count: Count<'_>,
) -> Admission {
    let evaluation =
        gate(policy, input, evidence, count).evaluate_exhaustive(&ActionContext::new(ACTION));
    if evaluation.denials.is_empty() {
        Admission::Admit
    } else {
        Admission::refuse(evaluation.denials.iter().map(refusal_of).collect())
    }
}

/// One check's own result in a dry-run's trace (spec 049 section 3.4).
///
/// Serialized with the result word under `result` and, for a deny, the
/// refusal under `code` in exactly the form [`Admission`] writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum CheckOutcome {
    /// Satisfied, and the decision admits.
    Allow,
    /// Satisfied, but the decision is a refusal: another check denied.
    Overruled,
    /// Denied, with the refusal admission reports for it.
    Deny {
        /// The refusal code.
        code: RefusalCode,
    },
    /// The check made no decision. Every admission check decides, so this is
    /// the closed gate's vocabulary kept complete, never an expected answer.
    Undecided,
}

/// One registered check and what it decided on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    /// The check's gate id, such as `verdict/0/integrity`.
    pub id: String,
    /// Its own result.
    #[serde(flatten)]
    pub outcome: CheckOutcome,
}

/// What a dry-run answers (spec 049): [`evaluate`]'s decision, and beside it
/// every check's own result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TracedAdmission {
    /// Exactly [`evaluate`] on the same policy and input.
    pub admission: Admission,
    /// Every registered check, in registration order. An allowing check is
    /// `Overruled` exactly when the decision is a refusal.
    pub checks: Vec<CheckResult>,
}

/// Evaluate and trace (spec 049 sections 3.2 and 3.4).
///
/// Panics as [`evaluate`] does.
///
/// The decision is [`evaluate`]'s, called here rather than recomputed: the
/// refusal codes, their order and their serialized form are admission's. The
/// trace asks each registered check for its own answer on the same input; the
/// checks are pure, so the trace's denies are the decision's reasons.
pub fn evaluate_traced(policy: &AdmissionPolicy, input: &AdmissionInput<'_>) -> TracedAdmission {
    evaluate_traced_with(policy, input, &DelegatedEvidence::default())
}

/// [`evaluate_traced`] with spec 170's evidence, as [`evaluate_with`].
pub fn evaluate_traced_with(
    policy: &AdmissionPolicy,
    input: &AdmissionInput<'_>,
    evidence: &DelegatedEvidence,
) -> TracedAdmission {
    let admission = evaluate_with(policy, input, evidence);
    let ctx = ActionContext::new(ACTION);
    let refused = !admission.is_admit();
    let checks = checks(policy, input, evidence, &assess)
        .iter()
        .map(|check| CheckResult {
            id: check.id.clone(),
            outcome: match check.evaluate(&ctx) {
                None => CheckOutcome::Undecided,
                Some(d) if d.outcome == Outcome::Deny => CheckOutcome::Deny {
                    code: refusal_of(&d),
                },
                Some(_) if refused => CheckOutcome::Overruled,
                Some(_) => CheckOutcome::Allow,
            },
        })
        .collect();
    TracedAdmission { admission, checks }
}

/// The claim of the `statecraft/policy-eval/v1` attestation recording an evaluation.
///
/// `submitter` is written only when the caller supplies one (spec 151 R-4),
/// so a claim without it keeps its bytes and its digest.
pub fn policy_eval_claim(
    policy_digest: Hash,
    inputs: &[AttestationId],
    admission: &Admission,
    submitter: Option<&Submitter>,
) -> Value {
    let (decision, reasons): (&str, Vec<Value>) = match admission {
        Admission::Admit => ("admit", Vec::new()),
        Admission::Refuse { reasons, reason } => {
            let list: Vec<&RefusalCode> = if reasons.is_empty() {
                vec![reason]
            } else {
                reasons.iter().collect()
            };
            (
                "refuse",
                list.iter()
                    .map(|r| {
                        Value::from_json(&serde_json::to_value(r).expect("reason serializes"))
                            .expect("portable")
                    })
                    .collect(),
            )
        }
    };
    let claim = Value::map()
        .with("policy", Value::text(policy_digest.to_hex()))
        .unwrap()
        .with(
            "inputs",
            Value::Array(inputs.iter().map(|i| Value::text(i.0.to_hex())).collect()),
        )
        .unwrap()
        .with("decision", Value::text(decision))
        .unwrap()
        .with("reasons", Value::Array(reasons))
        .unwrap();
    match submitter {
        None => claim,
        Some(s) => claim.with(crate::via::SUBMITTER, s.to_value()).unwrap(),
    }
}

/// The claim of a `statecraft/ai-prescreen/v1` attestation (spec 054 section
/// 3.1): the model called, the digests of the prompt and the guidelines as
/// read at the base, the verdict word and the count. No confidence, no
/// decision: the record is advisory and carries nothing a reader could gate on.
pub fn ai_prescreen_claim(
    model: &str,
    prompt_digest: &str,
    guidelines_digest: &str,
    verdict: PrescreenVerdict,
    findings: u64,
) -> Value {
    Value::map()
        .with("model", Value::text(model))
        .unwrap()
        .with("prompt", Value::text(prompt_digest))
        .unwrap()
        .with("guidelines", Value::text(guidelines_digest))
        .unwrap()
        .with("verdict", Value::text(verdict.as_str()))
        .unwrap()
        .with(
            "findings",
            Value::int(i64::try_from(findings).expect("a count")).expect("portable"),
        )
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attestation::PrincipalKind;
    use action_gate_core::{Mode, closed};

    // Spec 184: what a delegated decision that counts adds. No public entry
    // counts one while spec 179's hold stands, so these run the same checks
    // with [`conditions`], which is `assess` without that hold.

    fn human(id: &str) -> Principal {
        Principal::new(PrincipalKind::Human, id)
    }

    fn via(name: &str) -> Via {
        Via {
            delegation: format!("{name}-delegation"),
            chain: Hash::of(name.as_bytes()).to_hex(),
            execution: crate::via::Execution {
                repository: "acme/widgets".into(),
                spec: "184".into(),
                run: format!("{name}-run"),
                attempt: "1".into(),
                branch_prefix: "agent/184/".into(),
                host: format!("{name}-host"),
                host_key: Hash::of(b"host key").to_hex(),
            },
            branch: None,
            claimed: crate::via::Claimed {
                provider: "anthropic".into(),
                account: "work".into(),
                model: None,
            },
        }
    }

    fn origin(name: &str) -> RecordOrigin {
        RecordOrigin {
            session: RecordSession {
                host: Some(format!("{name}-host")),
                run: format!("{name}-run"),
                attempt: "1".into(),
                session: Some(format!("{name}-session")),
            },
            cell: false,
            signer: RecordSigner::Host(format!("{name}-host")),
        }
    }

    /// Sam's delegated submission, and evidence every delegated decision here
    /// counts on.
    struct Counting {
        policy: AdmissionPolicy,
        submitter: Submitter,
        evidence: DelegatedEvidence,
        decisions: Vec<Decision>,
    }

    impl Counting {
        fn new() -> Self {
            let tree = Some(CandidateTree {
                format: "sha1".into(),
                oid: "ab".repeat(20),
            });
            let key = vec![7; 32];
            Counting {
                policy: AdmissionPolicy {
                    policy_version: Some(3),
                    count_delegated_decisions: true,
                    approver_may_not_be_submitter: true,
                    min_approvals: 1,
                    ..AdmissionPolicy::default()
                },
                submitter: Submitter::new(human("sam"), Some(via("authoring"))).unwrap(),
                evidence: DelegatedEvidence {
                    tree: tree.clone(),
                    names_base: true,
                    authors: vec![Author {
                        run: origin("authoring").session.run,
                        attempt: origin("authoring").session.attempt,
                        host: origin("authoring").session.host,
                        sessions: vec![origin("authoring")],
                    }],
                    acceptance: Some(AcceptanceRecord {
                        digest: Hash::of(b"acceptance"),
                        word: "accepted".into(),
                        tree: tree.clone(),
                        origin: origin("acceptance"),
                    }),
                    judges: vec![JudgeRecord {
                        acceptance: Some(Hash::of(b"acceptance")),
                        verdict: JudgeVerdict::NoFindings,
                        in_force: true,
                        tree,
                        origin: origin("judge"),
                    }],
                    decisions: BTreeMap::new(),
                    owner_keys: Some(OwnerKeySet::new([key])),
                },
                decisions: Vec::new(),
            }
        }

        /// An approval by the runner `delegate` under a grant by `grantor`.
        fn delegated(mut self, delegate: &str, grantor: &str) -> Self {
            let via = via(delegate);
            let id = AttestationId(Hash::of(delegate.as_bytes()));
            let own = DelegatedDecision {
                kind: DecisionKind::ReviewDecide,
                at: Some(Hlc::new(100, 0)),
                chain: Some(ChainRecord {
                    digest: via.chain.clone(),
                    depth: 1,
                    root: ChainRoot::Passkey(Credential {
                        id: vec![1],
                        cose_key: vec![7; 32],
                    }),
                }),
                grant: Some(GrantRecord {
                    id: via.delegation.clone(),
                    sub: grantor.into(),
                    not_after: 200,
                    act: Some(GrantAct {
                        actor: human(grantor),
                        assurance: Assurance::Passkey,
                        delegate: Some(delegate.into()),
                        delegate_key: Some(Hash::of(delegate.as_bytes()).to_hex()),
                    }),
                }),
                revoked: false,
            };
            self.evidence.decisions.insert(id, own);
            self.decisions.push(Decision {
                submission: Some(Hash::of(b"registration")),
                delegation: Some(via),
                ..Decision::new(id, true, Principal::new(PrincipalKind::Runner, delegate))
            });
            self
        }

        /// A person's own approval.
        fn own(mut self, reviewer: &str) -> Self {
            self.decisions.push(Decision {
                assurance: Some(Assurance::Passkey),
                submission: Some(Hash::of(b"registration")),
                ..Decision::new(
                    AttestationId(Hash::of(reviewer.as_bytes())),
                    true,
                    human(reviewer),
                )
            });
            self
        }

        /// The refusals under `count`.
        fn refusals(&self, count: Count<'_>) -> Vec<RefusalCode> {
            let input = AdmissionInput {
                erased_evidence: &[],
                verdicts: &[],
                decisions: &self.decisions,
                submitter: &self.submitter,
                registration: Hash::of(b"registration"),
                prescreen: Prescreen::Missing,
            };
            checks(&self.policy, &input, &self.evidence, count)
                .iter()
                .filter_map(|c| c.requirement.refusal())
                .collect()
        }

        /// How many approvals count, distinct ones where the policy says so.
        fn have(mut self) -> u32 {
            self.policy.min_approvals = 9;
            match self.refusals(&conditions).last() {
                Some(RefusalCode::ApprovalsInsufficient { have, .. }) => *have,
                other => panic!("{other:?}"),
            }
        }
    }

    /// The approvals that count after `steps`, in scope order: a name and `+`
    /// for an approval or `-` for a change request, `?-` for one whose claim
    /// is erased. `bot` and `bot-2` act under rae's grants, `kit` under lee's;
    /// every other name is a person. A trailing `!` leaves the act out.
    fn after(steps: &[&str], edit: impl Fn(&mut Counting)) -> u32 {
        let mut c = Counting::new();
        for (n, step) in steps.iter().enumerate() {
            let id = AttestationId(Hash::of(format!("step {n}").as_bytes()));
            let (step, bare) = match step.strip_suffix('!') {
                Some(s) => (s, true),
                None => (*step, false),
            };
            let (who, word) = step.split_at(step.len() - 1);
            if who == "?" {
                c.decisions.push(Decision::erased_change_request(id));
                continue;
            }
            c = match who {
                "bot" | "bot-2" => c.delegated(who, "rae"),
                "kit" => c.delegated(who, "lee"),
                _ => c.own(who),
            };
            let d = c.decisions.last_mut().unwrap();
            d.approves = word == "+";
            if bare {
                (d.assurance, d.submission) = (None, None);
            }
            if let Some(own) = c.evidence.decisions.remove(&d.id) {
                c.evidence.decisions.insert(id, own);
            }
            d.id = id;
        }
        edit(&mut c);
        c.have()
    }

    /// Spec 198 sections 3.1 and 3.3, for people's own decisions.
    #[test]
    fn latest_decision_of_a_person_counts() {
        for (steps, have) in [
            (&["rae+"][..], 1),
            (&["rae+", "rae-"], 0),
            (&["rae-", "rae+"], 1),
            // The earlier approval does not come back with the later one.
            (&["rae+", "rae-", "rae+"], 1),
            (&["rae+", "rae+"], 2),
            (&["rae+", "lee+", "rae-"], 1),
            // A change request that carries no act cancels; an approval that
            // carries none restores nothing.
            (&["rae+", "rae-!"], 0),
            (&["rae+", "rae-", "rae+!"], 0),
            // An erased change request may have been anyone's.
            (&["rae+", "lee+", "?-"], 0),
            (&["rae+", "?-", "lee+"], 1),
        ] {
            assert_eq!(after(steps, |_| {}), have, "{steps:?}");
        }
    }

    /// Spec 198 section 3.7, under grants by rae and by lee.
    #[test]
    fn latest_decision_of_the_grantor_outranks_their_delegates() {
        let cases = [
            (&["bot+"][..], 1),
            (&["bot+", "bot-"], 0),
            (&["bot+", "rae-"], 0),
            // While it stands, no approval under the grant counts.
            (&["rae-", "bot+"], 0),
            (&["rae-", "bot+", "bot-2+"], 0),
            (&["rae-", "rae+", "bot+"], 2),
            // One given before it, or while it stood, does not come back.
            (&["bot+", "rae-", "rae+"], 1),
            (&["rae-", "bot+", "rae+"], 1),
            // Only an approval that counts ends it.
            (&["rae-", "rae+!", "bot+"], 0),
            // Another person's grant, and the delegate's own change request.
            (&["kit+", "rae-", "kit+"], 2),
            (&["bot-", "rae+", "bot-2+"], 2),
            (&["rae+", "bot-2+", "bot-"], 2),
            // The erased one may have been the grantor's.
            (&["bot+", "?-"], 0),
            (&["?-", "bot+"], 0),
            (&["?-", "lee+", "bot+"], 1),
            (&["?-", "rae+", "bot+"], 2),
            (&["?-", "bot+", "rae+"], 1),
        ];
        for (steps, have) in cases {
            assert_eq!(after(steps, |_| {}), have, "{steps:?}");
        }
        // A delegate's change request cancels its approval though the
        // delegation was revoked since or the policy counts none.
        for (steps, have) in [(&["rae+", "bot+", "rae-"][..], 0), (&["rae+", "bot-"], 1)] {
            let revoke = |c: &mut Counting| {
                for own in c.evidence.decisions.values_mut() {
                    own.revoked = true;
                }
            };
            assert_eq!(after(steps, revoke), have, "revoked: {steps:?}");
            let off = |c: &mut Counting| c.policy.count_delegated_decisions = false;
            assert_eq!(after(steps, off), have, "not counted: {steps:?}");
        }
    }

    /// Spec 198 section 3.1 rule 5: the submitter who approves and then asks
    /// for changes is no approver at all.
    #[test]
    fn latest_decision_cancels_an_approval_for_every_check() {
        let mut c = Counting::new().own("sam").own("rae");
        assert_eq!(c.refusals(&conditions), [RefusalCode::ApproverIsSubmitter]);
        let mut change = Decision::new(AttestationId(Hash::of(b"change")), false, human("sam"));
        c.decisions.push(change.clone());
        assert_eq!(c.refusals(&conditions), []);
        // Under version 1 as well, for a decision with no act.
        c.policy = AdmissionPolicy {
            min_approvals: 1,
            ..AdmissionPolicy::default()
        };
        assert_eq!(c.refusals(&conditions), []);
        change.id = AttestationId(Hash::of(b"another"));
        change.reviewer = human("rae");
        c.decisions.push(change);
        assert_eq!(
            c.refusals(&conditions),
            [RefusalCode::ApprovalsInsufficient { have: 0, need: 1 }]
        );
    }

    /// The cancelled delegated approval says so, after every other condition.
    #[test]
    fn latest_decision_is_the_last_condition_of_a_delegated_approval() {
        let mut c = Counting::new().delegated("bot", "rae");
        let change = AttestationId(Hash::of(b"change"));
        c.decisions.push(Decision::new(change, false, human("rae")));
        let input = AdmissionInput {
            erased_evidence: &[],
            verdicts: &[],
            decisions: &c.decisions,
            submitter: &c.submitter,
            registration: Hash::of(b"registration"),
            prescreen: Prescreen::Missing,
        };
        assert_eq!(
            conditions(&c.policy, &input, &c.evidence, &c.decisions[0]),
            uncounted("latest-decision", "changes-requested")
        );
    }

    #[test]
    fn a_delegated_decision_a_third_person_granted_counts_only_without_the_hold() {
        let c = Counting::new().delegated("bot", "rae");
        assert_eq!(c.refusals(&conditions), []);
        assert_eq!(
            c.refusals(&assess),
            [RefusalCode::ApprovalsInsufficient { have: 0, need: 1 }]
        );
    }

    /// Spec 184 section 3.2, and section 3.10 item 3: the delegate is not the
    /// submitter, and its grantor is.
    #[test]
    fn a_grantor_never_approves_their_own_work_through_a_delegate() {
        for delegator_may_approve in [false, true] {
            let mut c = Counting::new().delegated("bot", "sam");
            c.policy.delegator_may_approve = delegator_may_approve;
            assert_eq!(
                c.refusals(&conditions),
                [
                    RefusalCode::ApproverIsSubmitter,
                    RefusalCode::ApprovalsInsufficient { have: 0, need: 1 }
                ]
            );
            // The kind the submitter is recorded with does not hide them.
            c.submitter = Submitter::new(
                Principal::new(PrincipalKind::Service, "sam"),
                Some(via("authoring")),
            )
            .unwrap();
            assert_eq!(c.refusals(&conditions).len(), 2);
        }
    }

    #[test]
    fn delegates_count_as_their_grantor_among_distinct_approvers() {
        let distinct = || {
            let mut c = Counting::new();
            c.policy.approvers_distinct = true;
            c
        };
        let two = |a, b| distinct().delegated("bot-1", a).delegated("bot-2", b);
        assert_eq!(two("rae", "rae").have(), 1);
        assert_eq!(two("rae", "lee").have(), 2);
        assert_eq!(distinct().delegated("bot", "rae").own("rae").have(), 1);
        assert_eq!(distinct().delegated("bot", "rae").own("lee").have(), 2);
        // Without the rule each decision counts, as each of a person's does.
        assert_eq!(
            Counting::new()
                .delegated("bot-1", "rae")
                .delegated("bot-2", "rae")
                .have(),
            2
        );
    }

    #[test]
    fn the_gate_is_closed_and_requires_every_check_it_registers() {
        let sam = Submitter::new(Principal::new(PrincipalKind::Human, "sam"), None).unwrap();
        let policy = AdmissionPolicy {
            require_artifacts: vec!["a".into(), "b".into()],
            ..AdmissionPolicy::strict()
        };
        let verdict = crate::verdict::verify_artifact(
            &crate::reference::Reference::over_file_bytes("a", "1", b"bytes"),
            Some(b"bytes"),
            None,
            &crate::roots::RootSet::empty(),
        );
        let verdicts = [
            (AttestationId(Hash::of(b"v0")), verdict.clone()),
            (AttestationId(Hash::of(b"v1")), verdict),
        ];
        let input = AdmissionInput {
            erased_evidence: &[],
            verdicts: &verdicts,
            decisions: &[],
            submitter: &sam,
            registration: Hash::of(b"registration"),
            prescreen: Prescreen::Missing,
        };
        let gate = gate(&policy, &input, &DelegatedEvidence::default(), &assess);
        assert_eq!(gate.mode(), Mode::Closed);
        let mut registered = gate.check_ids();
        assert_eq!(
            registered,
            [
                "artifact/0",
                "artifact/1",
                "verdict/0/integrity",
                "verdict/0/signature",
                "verdict/0/issuer-trust",
                "verdict/0/subject-binding",
                "verdict/1/integrity",
                "verdict/1/signature",
                "verdict/1/issuer-trust",
                "verdict/1/subject-binding",
                "approver-is-submitter",
                "approval-count"
            ]
        );
        registered.sort_unstable();
        assert_eq!(gate.required_ids(), registered);
        assert!(gate.unregistered_required().is_empty());
    }

    /// Spec 054 section 3.3: the pre-screen check exists only under the
    /// option, is registered last and is required like every other.
    #[test]
    fn the_prescreen_check_is_registered_only_under_the_option() {
        let sam = Submitter::new(Principal::new(PrincipalKind::Human, "sam"), None).unwrap();
        let input = AdmissionInput {
            erased_evidence: &[],
            verdicts: &[],
            decisions: &[],
            submitter: &sam,
            registration: Hash::of(b"registration"),
            prescreen: Prescreen::Missing,
        };
        let without = gate(
            &AdmissionPolicy::permissive(),
            &input,
            &DelegatedEvidence::default(),
            &assess,
        );
        assert_eq!(
            without.check_ids(),
            ["approver-is-submitter", "approval-count"]
        );
        let opting = AdmissionPolicy {
            refuse_on_prescreen_findings: true,
            ..AdmissionPolicy::permissive()
        };
        let with = gate(&opting, &input, &DelegatedEvidence::default(), &assess);
        assert_eq!(
            with.check_ids(),
            ["approver-is-submitter", "approval-count", "prescreen"]
        );
        assert_eq!(with.mode(), Mode::Closed);
        assert!(with.required_ids().contains(&"prescreen"));
    }

    #[test]
    fn a_deny_the_gate_made_itself_still_refuses() {
        let deny = GateDecision::deny(closed::NO_CHECK_DECIDED, vec![]).blocking();
        assert_eq!(
            refusal_of(&deny),
            RefusalCode::Unknown(serde_json::Value::String(closed::NO_CHECK_DECIDED.into()))
        );
    }

    /// Spec 037 section 3.4 (R-3), measured on the resolved graph rather than
    /// restated: the pin is exact with no default features, the three crates it
    /// brings are the only ones it adds to the envelope's normal closure, that
    /// closure carries no `regex`, and each of the three is Apache-2.0,
    /// forbids unsafe code, has no build script and names no clock,
    /// environment, file system, network, process or thread API.
    #[test]
    fn admission_dependency_is_exact_pure_and_apache() {
        use serde_json::Value as J;
        use std::collections::{BTreeMap, BTreeSet};
        use std::path::Path;

        // The host's graph only: an unfiltered resolve needs the sources of
        // every platform's dependencies, which an offline host never fetched.
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
        let version = std::process::Command::new(rustc)
            .arg("-vV")
            .output()
            .expect("rustc -vV runs");
        let version = String::from_utf8(version.stdout).expect("rustc -vV is UTF-8");
        let host = version
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .expect("rustc -vV names the host");
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let out = std::process::Command::new(cargo)
            .args(["metadata", "--format-version", "1", "--offline", "--locked"])
            .args(["--filter-platform", host])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("cargo metadata runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let meta: J = serde_json::from_slice(&out.stdout).expect("metadata is JSON");
        let packages: BTreeMap<&str, &J> = meta["packages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["id"].as_str().unwrap(), p))
            .collect();
        let normal: BTreeMap<&str, Vec<&str>> = meta["resolve"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                let deps = n["deps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|d| {
                        d["dep_kinds"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|k| k["kind"].is_null())
                    })
                    .map(|d| d["pkg"].as_str().unwrap())
                    .collect();
                (n["id"].as_str().unwrap(), deps)
            })
            .collect();
        fn closure<'a>(
            normal: &BTreeMap<&'a str, Vec<&'a str>>,
            roots: Vec<&'a str>,
        ) -> BTreeSet<&'a str> {
            let mut seen = BTreeSet::new();
            let mut todo = roots;
            while let Some(id) = todo.pop() {
                if seen.insert(id) {
                    todo.extend(normal[id].iter().copied());
                }
            }
            seen
        }
        let name_version = |id: &str| {
            let p = packages[id];
            format!(
                "{} {}",
                p["name"].as_str().unwrap(),
                p["version"].as_str().unwrap()
            )
        };

        let (envelope_id, envelope) = packages
            .iter()
            .find(|(_, p)| p["name"] == "statecraft-envelope")
            .unwrap();
        let pin: Vec<&J> = envelope["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["name"] == "action-gate-core")
            .collect();
        assert_eq!(pin.len(), 1, "one action-gate-core dependency");
        assert_eq!(pin[0]["req"], "=0.3.1", "the pin is exact");
        assert!(pin[0]["kind"].is_null(), "a normal dependency");
        assert_eq!(pin[0]["uses_default_features"], false);
        assert_eq!(pin[0]["features"], J::Array(vec![]));

        let direct = &normal[envelope_id];
        let core = *direct
            .iter()
            .find(|id| packages[**id]["name"] == "action-gate-core")
            .unwrap();
        let with = closure(&normal, direct.clone());
        let without = closure(
            &normal,
            direct.iter().copied().filter(|id| *id != core).collect(),
        );
        let added: BTreeSet<String> = with
            .difference(&without)
            .map(|id| name_version(id))
            .collect();
        assert_eq!(
            added,
            BTreeSet::from(
                [
                    "action-gate-core 0.3.1",
                    "action-gate-types 0.1.0",
                    "canonical-keysort-json 0.1.0"
                ]
                .map(String::from)
            ),
            "the crates action-gate-core adds to the envelope's normal closure"
        );
        assert!(
            with.iter().all(|id| packages[id]["name"] != "regex"),
            "no regex in the envelope's closure"
        );

        for id in with.difference(&without) {
            let p = packages[id];
            let what = name_version(id);
            assert_eq!(p["license"], "Apache-2.0", "{what} licence");
            assert!(
                p["targets"].as_array().unwrap().iter().all(|t| {
                    t["kind"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|k| k != "custom-build")
                }),
                "{what} has a build script"
            );
            let root = Path::new(p["manifest_path"].as_str().unwrap())
                .parent()
                .unwrap();
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
            let mut sources = Vec::new();
            let mut dirs = vec![root.join("src")];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(&dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        let text = std::fs::read_to_string(&path).unwrap();
                        sources.push((path, text));
                    }
                }
            }
            let code: Vec<(&std::path::PathBuf, String)> = sources
                .iter()
                .map(|(path, text)| (path, without_comments(text)))
                .collect();
            assert!(
                manifest
                    .lines()
                    .any(|l| l.trim() == "unsafe_code = \"forbid\"")
                    || code.iter().any(|(path, text)| {
                        path.ends_with("src/lib.rs")
                            && text.lines().any(|l| l.trim() == "#![forbid(unsafe_code)]")
                    }),
                "{what} does not forbid unsafe code"
            );
            // Identifiers, not substrings, outside comments: `use std::{fs,
            // env}` is caught and `lifetime::` is not. A match anywhere else,
            // a string literal included, fails closed, to be read and reviewed.
            for (path, text) in &code {
                for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
                    assert!(
                        ![
                            "env",
                            "fs",
                            "net",
                            "time",
                            "process",
                            "thread",
                            "SystemTime",
                            "Instant",
                        ]
                        .contains(&word),
                        "{what}: {} names `{word}`",
                        path.display()
                    );
                }
            }
        }
    }

    #[test]
    fn admission_purity_scan_reads_code_not_comments() {
        let src =
            "a // env\n/* fs\n /* net */ time\n*/ b \"// x\" c '\"' d '\\'' e\nuse std::{fs, env};";
        let code = without_comments(src);
        assert_eq!(
            code,
            "a \n\n\n b \"// x\" c '\"' d '\\'' e\nuse std::{fs, env};"
        );
        let raw = "x r#\"q\" // fs\"# y br\"/*\" z // t";
        assert_eq!(without_comments(raw), "x r#\"q\" // fs\"# y br\"/*\" z ");
    }

    /// The index just past a raw string literal (`r"..."`, `r#"..."#`, with
    /// an optional `b`) that starts at `i`, if one does.
    fn raw_string_end(c: &[char], i: usize) -> Option<usize> {
        let ident = |j: usize| c[j].is_alphanumeric() || c[j] == '_';
        let r = match c[i] {
            'r' => i,
            'b' if c.get(i + 1) == Some(&'r') => i + 1,
            _ => return None,
        };
        if i > 0 && ident(i - 1) {
            return None;
        }
        let hashes = c[r + 1..].iter().take_while(|&&h| h == '#').count();
        if c.get(r + 1 + hashes) != Some(&'"') {
            return None;
        }
        let close: Vec<char> = std::iter::once('"')
            .chain(std::iter::repeat_n('#', hashes))
            .collect();
        let body = r + 2 + hashes;
        let at = (body..c.len()).find(|&j| c[j..].starts_with(&close))?;
        Some(at + close.len())
    }

    /// Rust source with its line and (nested) block comments blanked. String
    /// literals are kept, so a comment marker inside one is not a comment; a
    /// char literal is stepped over so a quote inside it opens no string.
    fn without_comments(text: &str) -> String {
        let c: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let (mut i, mut depth, mut in_str) = (0, 0usize, false);
        while i < c.len() {
            let next = c.get(i + 1).copied();
            if depth > 0 {
                if c[i] == '*' && next == Some('/') {
                    depth -= 1;
                    i += 2;
                } else if c[i] == '/' && next == Some('*') {
                    depth += 1;
                    i += 2;
                } else {
                    if c[i] == '\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            } else if in_str {
                out.push(c[i]);
                if c[i] == '\\' {
                    if let Some(n) = next {
                        out.push(n);
                    }
                    i += 2;
                    continue;
                }
                in_str = c[i] != '"';
                i += 1;
            } else if let Some(end) = raw_string_end(&c, i) {
                out.extend(&c[i..end]);
                i = end;
            } else if c[i] == '/' && next == Some('/') {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            } else if c[i] == '/' && next == Some('*') {
                depth = 1;
                i += 2;
            } else if c[i] == '\'' && (c.get(i + 2) == Some(&'\'') || next == Some('\\')) {
                // A char literal: 'x' or an escape such as '\'' or '\u{..}'.
                let end = (i + 2..c.len())
                    .find(|&j| c[j] == '\'' && j > i + 1 + usize::from(next == Some('\\')));
                let end = end.unwrap_or(c.len() - 1);
                out.extend(&c[i..=end]);
                i = end + 1;
            } else {
                in_str = c[i] == '"';
                out.push(c[i]);
                i += 1;
            }
        }
        out
    }
}
