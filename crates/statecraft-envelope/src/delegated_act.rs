//! A delegated act on a pull request, judged from what the caller pins
//! (statecraft-cli spec 172 section 3.6; platform spec 021 B-7 and its section 5
//! entries of 2026-12-25 and 2026-12-29 on `statecraft/delegated-act/v1`).
//!
//! [`DelegatedAct::read`] takes the bundle whole or not at all: its parts are one
//! record, each naming the next by hash, and its root set is the one the pins
//! name. [`DelegatedAct::judge`] then answers each of section 3.6's conditions by
//! itself, from the pinned owner credentials; the issuer's signatures are
//! checked and prove nothing by themselves.
//!
//! Who wrote the change a `review.exception` decides on is read from the records
//! its host signed (spec 218; `evidence`). A `spec.complete` never passes: the
//! tree its records are about is the delivered commit's, and the recomputation of
//! spec 187 that gives it is not built. No verb and no gate calls this module: a
//! delegated act admits nothing until section 3.6 is built whole.
//!
//! What it cannot show is a revocation, a policy link or a record the bundle
//! leaves out.
//!
//! Pure, like the rest of this crate: no file, clock, entropy or network.

mod evidence;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use self::evidence::{Item, RawItem};
use crate::admission::CandidateTree;
use crate::attestation::Attestation;
use crate::authority_chain::{Chain, ChainRefusal, Hex, InForce, RawAssertion, RawBundle};
use crate::bundle::HUMAN_ACT;
use crate::cell_act::{NOT_ADMITTED, NOT_BINDING, Pins};
use crate::delegation::{DelegationRevoked, PLATFORM_SCOPE};
use crate::entry::Entry;
use crate::fact::FactEnvelope;
use crate::hash::{Cid, Codec, Hash, KeyId, sha256_hex};
use crate::hlc::Hlc;
use crate::host::RootSetV3;
use crate::human_act::Act;
use crate::issuer::{IssuerEligibility, VerifiedRootSet};
use crate::policy_link::{Delegate as LinkDelegate, Mode};
use crate::sign::{PublicKey, SignDomain, Signature};
use crate::value::Value;

/// The bundle's form.
pub const DELEGATED_ACT_FORM: &str = "statecraft/delegated-act/v1";
/// The domain a delegate signs an act's bytes under.
pub const DELEGATE_ACT_DOMAIN: SignDomain = SignDomain("statecraft.delegate-act");
/// How much newer than the checkpoint an act may be, in milliseconds.
pub const FRESHNESS_MS: u64 = 24 * 60 * 60 * 1000;

/// The word for a bundle that is not one record in the form.
pub const MALFORMED: &str = "bundle-malformed";
/// The word for a root set other than the pinned one.
pub const ROOT_SET_NOT_PINNED: &str = "root-set-not-pinned";
/// The word for records that do not show that others judged the change.
pub const IS_AUTHOR: &str = "delegate-is-author";
/// The word for a judge's findings about it.
pub const JUDGE_FINDINGS: &str = "judge-findings";
/// The word for a policy that does not name the delegate for the kind.
const NOT_HELD: &str = "role-not-held";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecord {
    entry: Hex,
    fact: Hex,
    attestation: Hex,
    claim: Hex,
    act: Hex,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrant {
    act: Hex,
    assertion: RawAssertion,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRevocation {
    entry: Hex,
    fact: Hex,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheckpoint {
    entry: Hex,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: String,
    record: RawRecord,
    chain: RawBundle,
    grant: RawGrant,
    revocations: Vec<RawRevocation>,
    checkpoint: RawCheckpoint,
    evidence: Vec<RawItem>,
    #[serde(rename = "rootSet")]
    root_set: Hex,
}

/// What a claim says of the delegate that signed the act. Its `sub` is the act's
/// actor, or the bundle is not one record.
struct Delegate {
    key: String,
    signature: Signature,
}

/// What a `delegation.grant` act grants.
struct Grant {
    act: Act,
    assertion: RawAssertion,
    delegate: String,
    key: PublicKey,
    not_after: u64,
    operations: Vec<String>,
    /// Each repository, and the specs of it; `None` is any.
    repositories: Vec<(String, Option<Vec<String>>)>,
}

/// A bundle whose parts are one record under the pinned root set. Nothing in it
/// is trusted yet.
pub struct DelegatedAct {
    act: Act,
    attestation: Attestation,
    delegate: Delegate,
    /// The record's entry, each revocation's and the checkpoint.
    entries: Vec<Entry>,
    grant: Grant,
    revocations: Vec<DelegationRevoked>,
    checkpoint: Hlc,
    chain: RawBundle,
    /// The records of the change, and those of them the act cites.
    evidence: Vec<Item>,
    cites: BTreeSet<Hash>,
    roots: VerifiedRootSet,
}

/// What each condition of section 3.6 answers by itself: nothing, or the
/// platform's word for what fails.
pub type Answer = Result<(), &'static str>;

/// Every condition of section 3.6, answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// Items 1 and 2: the policy chain and its disclosures.
    pub chain: Answer,
    /// Item 3: the links the act names are those in force at its time; `None`
    /// where the chain does not verify.
    pub policy: Option<Answer>,
    /// Item 3: those in force name this delegate for the kind, and do not ask
    /// for a judge's host where the kind has no judge; `None` where the chain
    /// does not verify.
    pub mode: Option<Answer>,
    /// The limits those links set on the kind that only the cell can check, of
    /// `cap` and `distinct` in that order (spec 218 section 3.3). Nothing is
    /// refused for one.
    pub cell_only: Vec<&'static str>,
    /// Items 4 and 6: a pinned owner's assertion over the grant, which is the
    /// one grant of the delegation's chain.
    pub grant_assertion: Answer,
    /// Item 4: the act's actor is the delegate the grant names.
    pub grant_delegate: Answer,
    /// Item 4: the grant reaches the act's kind, repository and spec.
    pub grant_scope: Answer,
    /// Item 4: the act is no later than the grant's end.
    pub grant_expiry: Answer,
    /// Item 4: no carried revocation names the grant.
    pub revocations: Answer,
    /// Item 5: the delegate's signature, by the key the grant names.
    pub signature: Answer,
    /// Item 7: the act is at most 24 hours newer than the checkpoint.
    pub freshness: Answer,
    /// Item 8: the independent records (spec 218 section 3.1). None is asked of
    /// a `spec.ratify`, and none of a `spec.complete` is read yet.
    pub evidence: Answer,
    /// Item 9: the issuer's signatures under the pinned root set.
    pub issuer: Answer,
    /// Item 10, as far as it asks nothing of a reason: the act is of the pinned
    /// cell and repository.
    pub binding: Answer,
}

impl Judged {
    /// The first condition that fails, in section 3.6's order; `None` when every
    /// one passes. An answer that could not be given is a failure of the chain,
    /// which comes first.
    pub fn refusal(&self) -> Option<&'static str> {
        let rests_on_chain = |a: Option<Answer>| a.unwrap_or(self.chain);
        [
            self.chain,
            rests_on_chain(self.policy),
            rests_on_chain(self.mode),
            self.grant_assertion,
            self.grant_delegate,
            self.grant_scope,
            self.grant_expiry,
            self.revocations,
            self.signature,
            self.freshness,
            self.evidence,
            self.issuer,
            self.binding,
        ]
        .into_iter()
        .find_map(Result::err)
    }
}

fn ensure(ok: bool, word: &'static str) -> Answer {
    if ok { Ok(()) } else { Err(word) }
}

fn cid(codec: Codec, bytes: &[u8]) -> Cid {
    Cid {
        codec,
        hash: Hash::of(bytes),
    }
}

fn text<'v>(m: &'v BTreeMap<String, Value>, k: &str) -> Option<&'v str> {
    m.get(k)?.as_text()
}

fn texts(v: &Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|t| t.as_text().map(str::to_string))
        .collect()
}

/// The attestations an act cites: hex text, distinct and in bytewise order.
fn cited(v: &Value) -> Option<BTreeSet<Hash>> {
    let named = texts(v)?;
    let read: Option<BTreeSet<Hash>> = named
        .iter()
        .map(|t| Hash::from_hex(t).ok().filter(|h| h.to_hex() == *t))
        .collect();
    read.filter(|_| named.is_sorted_by(|a, b| a < b))
}

/// An entry and the fact it commits.
fn committed(entry: &Hex, fact: &Hex) -> Option<(Entry, FactEnvelope)> {
    let entry = Entry::decode(&entry.0).ok()?;
    let read = FactEnvelope::decode(&fact.0).ok()?;
    (entry.body.payload == cid(Codec::DagCbor, &fact.0)).then_some((entry, read))
}

/// The claim's `delegate`, when it is exactly the four members and names `actor`,
/// and the delegation it names.
fn delegate_of<'c>(claim: &'c BTreeMap<String, Value>, actor: &str) -> Option<(Delegate, &'c str)> {
    let m = claim.get("delegate")?.as_map()?;
    let Value::Bytes(signature) = m.get("signature")? else {
        return None;
    };
    let read = Delegate {
        key: text(m, "key")?.to_string(),
        signature: Signature(signature.as_slice().try_into().ok()?),
    };
    let whole = m.len() == 4 && text(m, "sub") == Some(actor);
    whole.then_some((read, text(m, "delegation")?))
}

impl Grant {
    fn read(raw: RawGrant) -> Option<Grant> {
        let act = Act::parse(&raw.act.0).ok()?;
        if act.kind != "delegation.grant" || act.decision != Value::text("grant") {
            return None;
        }
        let subject = act.subject.as_map()?;
        let delegate = subject.get("delegate")?.as_map()?;
        let repositories = subject
            .get("repositories")?
            .as_array()?
            .iter()
            .map(|r| {
                let r = r.as_map()?;
                let specs = match r.get("specs")? {
                    v if v.as_text() == Some("any") => None,
                    v => Some(texts(v)?),
                };
                Some((text(r, "repository")?.to_string(), specs))
            })
            .collect::<Option<_>>()?;
        let Some(Value::Int(not_after)) = subject.get("notAfter") else {
            return None;
        };
        Some(Grant {
            delegate: text(delegate, "sub")?.to_string(),
            key: PublicKey::from_hex(text(delegate, "key")?).ok()?,
            not_after: u64::try_from(*not_after).ok()?,
            operations: texts(subject.get("operations")?)?,
            repositories,
            assertion: raw.assertion,
            act,
        })
    }

    /// Whether it reaches `act`: its kind, its repository and, where the
    /// repository's specs are listed, its spec.
    fn reaches(&self, act: &Act) -> bool {
        let repository = act.subject_text("repository");
        self.operations.contains(&act.kind)
            && self.repositories.iter().any(|(r, specs)| {
                Some(r.as_str()) == repository
                    && specs.as_ref().is_none_or(|specs| {
                        let spec = act.subject_text("spec");
                        specs.iter().any(|s| Some(s.as_str()) == spec)
                    })
            })
    }
}

impl DelegatedAct {
    /// Read a bundle's bytes. Nothing of its root set is read before its digest
    /// is the pinned one, and that is asked after everything else of the form.
    ///
    /// # Errors
    ///
    /// [`MALFORMED`] or [`ROOT_SET_NOT_PINNED`].
    pub fn read(bytes: &[u8], pins: &Pins) -> Result<DelegatedAct, &'static str> {
        let raw: Raw = serde_json::from_slice(bytes).map_err(|_| MALFORMED)?;
        if raw.format != DELEGATED_ACT_FORM || !raw.chain.is_form() {
            return Err(MALFORMED);
        }
        let root_set = raw.root_set.0.clone();
        let whole = Self::whole(raw).ok_or(MALFORMED)?;
        if pins.root_set.as_deref() != Some(sha256_hex(&root_set).as_str()) {
            return Err(ROOT_SET_NOT_PINNED);
        }
        let roots = RootSetV3::parse(&root_set)
            .and_then(|s| s.verify())
            .map_err(|_| MALFORMED)?;
        Ok(whole(roots))
    }

    /// Every check that the parts are one record, `None` at the first that
    /// fails. What is left to give is the root set.
    fn whole(raw: Raw) -> Option<impl FnOnce(VerifiedRootSet) -> DelegatedAct> {
        let r = &raw.record;
        let act = Act::parse(&r.act.0).ok()?;
        let object = Cid {
            codec: Codec::Raw,
            hash: act.id,
        };
        let (entry, fact) = committed(&r.entry, &r.fact)?;
        let attestation = Attestation::decode(&r.attestation.0).ok()?;
        let claim = crate::cbor::decode(&r.claim.0).ok()?;
        let claim = claim.as_map()?;
        let (delegate, delegation) = delegate_of(claim, &act.sub)?;
        let one_record = fact.kind == "attestation.issued"
            && fact.body.get("attestation")
                == Some(&Value::Link(cid(Codec::DagCbor, &r.attestation.0)))
            && attestation.body.predicate.0 == HUMAN_ACT
            && attestation.body.subject == act.id
            && attestation.body.claim == cid(Codec::DagCbor, &r.claim.0)
            && claim.get("act") == Some(&Value::Link(object))
            && text(claim, "assurance") == Some("delegate");
        let act_map = crate::cbor::decode(&r.act.0).ok()?;
        let role = act_map.as_map()?.get("role")?.as_map()?;
        let grant = Grant::read(raw.grant)?;
        let one_delegation = text(role, "over") == Some("delegation")
            && text(role, "role") == Some("delegate")
            && text(role, "id") == Some(delegation)
            && grant.act.id.to_hex() == delegation;
        // A `spec.ratify` cites no record and carries none.
        let cites = act_map.as_map()?.get("cites");
        let in_subject = act.subject.as_map()?.contains_key("cites");
        let none = raw.evidence.is_empty() && cites.is_none();
        if !one_record || !one_delegation || in_subject || (act.kind == "spec.ratify" && !none) {
            return None;
        }
        let cites = cites.map_or(Some(BTreeSet::new()), cited)?;
        let evidence = Item::read_all(&raw.evidence, &cites)?;
        let checkpoint = Entry::decode(&raw.checkpoint.entry.0).ok()?;
        let at = checkpoint.body.hlc;
        let mut entries = vec![entry];
        let mut revocations = Vec::new();
        for item in &raw.revocations {
            let (entry, fact) = committed(&item.entry, &item.fact)?;
            revocations.push(DelegationRevoked::from_fact(&fact).ok()?);
            entries.push(entry);
        }
        entries.push(checkpoint);
        Some(move |roots| DelegatedAct {
            act,
            attestation,
            delegate,
            entries,
            grant,
            revocations,
            checkpoint: at,
            chain: raw.chain,
            evidence,
            cites,
            roots,
        })
    }

    /// The act.
    pub fn act(&self) -> &Act {
        &self.act
    }

    /// Answer every condition of section 3.6 but the rest of item 10: that the
    /// act's kind, decision and subject are the reason's is the caller's. `tree`
    /// is the tree of the change in front of the gate (spec 218 section 3.2), for
    /// a kind whose records are about one.
    pub fn judge(&self, pins: &Pins, tree: Option<&CandidateTree>) -> Judged {
        let chain = Chain::read_raw(&self.chain, pins).and_then(|c| {
            if c.tenant == self.act.tenant {
                Ok(c)
            } else {
                Err(ChainRefusal::TenantMismatch)
            }
        });
        let in_force = chain.as_ref().ok().map(|c| {
            let repository = self.act.subject_text("repository");
            c.in_force_at(self.act.issued_at, repository)
        });
        let held = in_force.and_then(|f| self.held(f));
        let critical = held.as_ref().is_some_and(|d| d.critical);
        let limits = held
            .as_ref()
            .map_or([false; 2], |d| [d.cap.is_some(), d.distinct]);
        let grant = &self.grant;
        let id = grant.act.id.to_hex();
        let age = self.act.issued_at.saturating_sub(self.checkpoint.physical);
        Judged {
            policy: in_force.map(|f| ensure(self.names(f), "policy-not-in-force")),
            mode: in_force.map(|_| match held {
                None => Err(NOT_HELD),
                // A ratification has no judge that could be on another host.
                Some(_) => ensure(!critical || self.act.kind != "spec.ratify", NOT_ADMITTED),
            }),
            cell_only: ["cap", "distinct"]
                .into_iter()
                .zip(limits)
                .filter_map(|(word, set)| set.then_some(word))
                .collect(),
            chain: chain.map(|_| ()).map_err(ChainRefusal::word),
            grant_assertion: crate::authority_chain::owner_signed(
                &grant.act,
                &grant.assertion,
                pins,
            )
            .map(|_| ())
            .map_err(ChainRefusal::word),
            grant_delegate: ensure(
                self.act.sub == grant.delegate && self.act.tenant == grant.act.tenant,
                "delegation-invalid",
            ),
            grant_scope: ensure(grant.reaches(&self.act), "delegation-scope"),
            grant_expiry: ensure(self.act.issued_at <= grant.not_after, "delegation-expired"),
            revocations: ensure(
                self.revocations.iter().all(|r| r.id != id),
                "delegation-revoked",
            ),
            signature: ensure(
                self.delegate.key == hex::encode(grant.key.0)
                    && grant
                        .key
                        .verify_strict(
                            DELEGATE_ACT_DOMAIN,
                            &self.act.bytes,
                            &self.delegate.signature,
                        )
                        .is_ok(),
                "signature-invalid",
            ),
            freshness: ensure(age <= FRESHNESS_MS, "delegated-act-stale"),
            evidence: match self.act.kind.as_str() {
                "spec.ratify" => Ok(()),
                "spec.complete" => Err(NOT_ADMITTED),
                _ => {
                    evidence::independent(&self.evidence, &self.cites, tree, critical, &self.roots)
                }
            },
            issuer: self.issued(),
            binding: ensure(
                self.act.cell == pins.cell
                    && self.act.subject_text("repository") == Some(&pins.repository),
                NOT_BINDING,
            ),
        }
    }

    /// Whether the act names exactly the links in force at its time.
    fn names(&self, in_force: Option<InForce<'_>>) -> bool {
        let Some(f) = in_force else { return false };
        let named = crate::cbor::decode(&self.act.bytes)
            .ok()
            .and_then(|a| a.as_map()?.get("policy").cloned());
        let digest = |l: &crate::authority_chain::ChainLink| Value::text(l.link.digest.to_hex());
        let mut want = BTreeMap::from([("tenant".to_string(), digest(f.tenant))]);
        if let Some(over) = f.over {
            want.insert("override".into(), digest(over));
        }
        named.as_ref().and_then(Value::as_map) == Some(&want)
    }

    /// What the links in force give this delegate, under this delegation, for the
    /// act's kind, with the limits they set on it. An override decides the kinds
    /// it names.
    fn held(&self, in_force: Option<InForce<'_>>) -> Option<LinkDelegate> {
        let f = in_force?;
        let of = |l: &crate::authority_chain::ChainLink| l.link.modes.get(&self.act.kind).cloned();
        match f.over.and_then(of).or_else(|| of(f.tenant)) {
            Some(Mode::Delegate(d)) => {
                let named = d.principal == self.act.sub && d.delegation == self.grant.act.id;
                named.then_some(d)
            }
            _ => None,
        }
    }

    /// The issuer's signature on each entry and on the act's attestation.
    fn issued(&self) -> Answer {
        for e in &self.entries {
            let key = self.issuer(&e.body.issuer, e.body.hlc)?;
            e.verify_signature(&key).map_err(|_| "signature-invalid")?;
        }
        let a = &self.attestation;
        let key = self.issuer(&a.issuer_key, a.body.at)?;
        a.verify_signature(&key).map_err(|_| "signature-invalid")
    }

    fn issuer(&self, key: &KeyId, at: Hlc) -> Result<PublicKey, &'static str> {
        match self.roots.eligibility(key, at, PLATFORM_SCOPE) {
            IssuerEligibility::Eligible { .. } => self
                .roots
                .issuer_public_key(key)
                .ok_or("issuer-not-enrolled"),
            IssuerEligibility::Refused(_) => Err("issuer-refused"),
            IssuerEligibility::Unknown => Err("issuer-not-enrolled"),
        }
    }
}
