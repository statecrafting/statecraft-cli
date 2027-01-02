//! Host keys a tenant owner enrolled by an act, and what the host records of a
//! bundle read under them (spec 204; platform spec 025 B-3, B-4, B-11, B-12).
//!
//! The member `host_keys` proves the enrolments: one run of the `platform`
//! scope, the host-key facts of that run, and the record of each enrolling
//! act. A member that is not whole fails the bundle. A whole one whose act
//! does not verify fails nothing, and its key reads as if no act existed.
//!
//! An entry names its payload by identifier alone, so a revocation the cell
//! left out cannot be seen here. Nothing here makes a decision count.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::carriage::{FILE_BYTES, keyed};
use super::erasure::{KEPT, TYPE, point, reference};
use super::evidence::git_object;
use super::late::{Dated, Until};
use super::{ARTIFACT, Reader, Resolved, parse_object_key, platform_run, text};
use crate::admission::{Assurance, CandidateTree, RecordSigner};
use crate::attestation::Attestation;
use crate::dimensions::{IssuerTrust, Signature};
use crate::entry::Entry;
use crate::fact::{FactEnvelope, Tombstone, TombstoneScope};
use crate::hash::{Cid, Codec, Hash, KeyId};
use crate::hlc::Hlc;
use crate::host::{
    HOST_SIGNATURE_EVIDENCE_TYPE, HostDomain, HostSignatureLine, evidence_time,
    verify_host_signature,
};
use crate::human_act;
use crate::issuer::VerifiedRootSet;
use crate::sign::PublicKey;
use crate::value::Value;

/// The fact that a tenant owner's act enrolled a host key.
pub const HOST_KEY_ENROLLED: &str = "host.key-enrolled";
/// The fact that an enrolled host key is revoked.
pub const HOST_KEY_REVOKED: &str = "host.key-revoked";
/// The kind of the act that enrols one.
const HOST_KEY_ENROL: &str = "host.key-enrol";
/// The evidence type of one record of a run.
const RUN_RECORD: &str = "statecraft-cli/run-record";
/// That of a segment manifest.
const SEGMENT: &str = "statecraft-cli/run-record-segment";
/// That of a receipt.
const RECEIPT: &str = "statecraft-cli/receipt";

/// The member `host_keys` (section 3.1).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HostKeyFacts {
    /// The `platform` scope's entry bytes, from its first to its head.
    pub entries: Vec<Vec<u8>>,
    /// Each `host.key-enrolled` and `host.key-revoked` fact, by identifier.
    pub facts: BTreeMap<String, Vec<u8>>,
    /// The record of each enrolling act, by identifier, or in place of an
    /// erased part the fact of the tombstone that names it.
    pub acts: BTreeMap<String, Vec<u8>>,
}

/// What the caller supplies to judge host records.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostReading<'a> {
    /// The tenant that owns the bundle's repository. A bundle does not state
    /// it; without it no enrolment by act counts.
    pub tenant: Option<&'a str>,
    /// Record and signature-line bytes the caller kept itself, by
    /// `<codec>:<hex>`, for a bundle that carries none. They are held to the
    /// reference the bundle carries. `hosted decision` supplies none.
    pub kept: Option<&'a BTreeMap<String, Vec<u8>>>,
}

/// What a host key's trust rests on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostAnchor {
    /// The pinned root set enrols the key; its digest.
    RootSet(Hash),
    /// A tenant owner's act enrolled it.
    TenantAct {
        /// The `host.key-enrolled` fact.
        fact: Hash,
        /// The act's assurance.
        assurance: Assurance,
    },
}

/// One host record of the bundle, as judged (section 3.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRecord {
    /// Its artifact attestation.
    pub attestation: Hash,
    /// Its evidence type.
    pub evidence_type: String,
    /// `signature`.
    pub signature: Signature,
    /// `issuerTrust`.
    pub issuer_trust: IssuerTrust,
    /// Why, unless both pass.
    pub reason: Option<&'static str>,
    /// What the key rests on, when something enrols it.
    pub anchor: Option<HostAnchor>,
    /// The host the signature line names, when the line's signature passes.
    pub host: Option<String>,
    /// For a key enrolled by act, `counts` or why the record is no evidence
    /// for a delegated decision (section 3.5).
    pub for_delegate: Option<&'static str>,
}

/// A `host.key-enrolled` fact, as recorded.
struct Enrolled {
    /// The first entry that records it, and by its time.
    entry: usize,
    recorded: Dated,
    tenant: String,
    host: String,
    key: PublicKey,
    not_before: Hlc,
    not_after: Hlc,
    /// The attestation of the enrolling act.
    act: Hash,
}

/// A `host.key-revoked` fact, as recorded.
struct Revoked {
    tenant: String,
    key: KeyId,
    since: Hlc,
    /// The first entry that records it, by its time.
    recorded: Dated,
}

/// A carried act record that is whole.
struct ActRecord {
    act: Vec<u8>,
    record: human_act::Record,
}

/// The member, once it is whole.
pub(super) struct HostKeys {
    enrolled: Vec<(Enrolled, Option<ActRecord>)>,
    revoked: Vec<Revoked>,
}

/// An enrolment by act that counts (section 3.3), and its key's revocations.
struct Counting<'k> {
    enrolled: &'k Enrolled,
    assurance: Assurance,
    /// The earliest `since`, and the earliest revocation entry's time.
    revoked: Option<(Hlc, Hlc)>,
}

fn time(m: &BTreeMap<String, Value>, k: &str) -> Result<Hlc, String> {
    m.get(k)
        .ok_or_else(|| format!("{k} is missing"))
        .and_then(|v| Hlc::from_value(v).map_err(|e| format!("{k}: {e}")))
}

fn named<'v>(m: &'v BTreeMap<String, Value>, k: &str) -> Result<&'v str, String> {
    text(m, k)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| format!("{k} is missing or not text"))
}

fn hash(m: &BTreeMap<String, Value>, k: &str) -> Result<Hash, String> {
    let t = named(m, k)?;
    Hash::from_hex(t)
        .ok()
        .filter(|h| h.to_hex() == t)
        .ok_or_else(|| format!("{k} is not a lowercase hex hash"))
}

/// Check that the bundle's `host_keys` is whole (section 3.2). With no pinned
/// set, every check but those of a signature is made.
pub(super) fn read(
    bundle: &super::DecisionBundle,
    pinned: Option<&VerifiedRootSet>,
) -> Result<Option<HostKeys>, String> {
    let Some(member) = &bundle.host_keys else {
        return Ok(None);
    };
    let run = platform_run("host_keys: ", &member.entries, pinned)?;
    let mut first: BTreeMap<Cid, usize> = BTreeMap::new();
    for (i, e) in run.iter().enumerate() {
        first.entry(e.body.payload).or_insert(i);
    }
    let mut enrolled = Vec::new();
    let mut revoked = Vec::new();
    let mut tenant: Option<String> = None;
    for (cid, bytes) in keyed(&member.facts, "host_keys.facts")? {
        let what = format!("host_keys.facts {}", cid.to_string_key());
        let Some(at) = first.get(&cid).copied() else {
            return Err(format!("{what} is recorded by no entry of the run"));
        };
        let fact =
            FactEnvelope::decode(bytes).map_err(|e| format!("{what} does not decode: {e}"))?;
        let m = &fact.body;
        let dated = || Dated {
            at: run[at].body.hlc,
            digest: cid.hash,
            kind: fact.kind.clone(),
        };
        let of = match (fact.kind.as_str(), fact.v) {
            (HOST_KEY_ENROLLED, 1) => {
                let e = enrolment(at, dated(), m).map_err(|e| format!("{what}: {e}"))?;
                let of = e.tenant.clone();
                enrolled.push(e);
                of
            }
            (HOST_KEY_REVOKED, 1) => {
                let r = revocation(dated(), m).map_err(|e| format!("{what}: {e}"))?;
                let of = r.tenant.clone();
                revoked.push(r);
                of
            }
            (kind, v) => {
                return Err(format!("{what} is a {kind} v{v} fact, not a host key's"));
            }
        };
        if tenant.get_or_insert_with(|| of.clone()) != &of {
            return Err(format!("{what} names another tenant than the others"));
        }
    }
    if enrolled.is_empty() {
        return Err("host_keys.facts holds no enrolment".into());
    }
    if let Some(r) = revoked
        .iter()
        .find(|r| !enrolled.iter().any(|e| e.key.id() == r.key))
    {
        return Err(format!(
            "host_keys.facts revokes key {} and holds no enrolment of it",
            r.key.0.to_hex()
        ));
    }
    // In the order the run records them: only a key's first enrolment counts.
    enrolled.sort_by_key(|e| e.entry);
    let records = acts(&keyed(&member.acts, "host_keys.acts")?, &enrolled, &run)?;
    Ok(Some(HostKeys {
        enrolled: enrolled.into_iter().zip(records).collect(),
        revoked,
    }))
}

fn enrolment(
    entry: usize,
    recorded: Dated,
    m: &BTreeMap<String, Value>,
) -> Result<Enrolled, String> {
    let key = PublicKey::from_hex(named(m, "publicKey")?)
        .map_err(|_| "publicKey is not a public key".to_string())?;
    if hash(m, "keyId")? != key.id().0 {
        return Err("keyId is not derived from publicKey".into());
    }
    Ok(Enrolled {
        entry,
        recorded,
        tenant: named(m, "tenantId")?.to_string(),
        host: named(m, "hostId")?.to_string(),
        key,
        not_before: time(m, "notBefore")?,
        not_after: time(m, "notAfter")?,
        act: hash(m, "act")?,
    })
}

fn revocation(recorded: Dated, m: &BTreeMap<String, Value>) -> Result<Revoked, String> {
    named(m, "hostId")?;
    hash(m, "act")?;
    Ok(Revoked {
        tenant: named(m, "tenantId")?.to_string(),
        key: KeyId(hash(m, "keyId")?),
        since: time(m, "since")?,
        recorded,
    })
}

/// Each enrolment's act record, `None` where a part of it is erased. Every part
/// is carried, or a carried tombstone of the run names it, and never both;
/// `acts` holds nothing else.
fn acts(
    acts: &BTreeMap<Cid, &[u8]>,
    enrolled: &[Enrolled],
    run: &[Entry],
) -> Result<Vec<Option<ActRecord>>, String> {
    let mut entry_of: BTreeMap<Cid, &Entry> = BTreeMap::new();
    for e in run {
        entry_of.entry(e.body.payload).or_insert(e);
    }
    // By what each names: the facts of the run that issue an attestation, and
    // the tombstones.
    let mut issued: BTreeMap<Cid, Cid> = BTreeMap::new();
    let mut tombstones: BTreeMap<Cid, Cid> = BTreeMap::new();
    for (cid, bytes) in acts {
        if cid.codec != Codec::DagCbor || !entry_of.contains_key(cid) {
            continue;
        }
        let Ok(fact) = FactEnvelope::decode(bytes) else {
            continue;
        };
        if let Ok(t) = Tombstone::from_fact(&fact)
            && t.scope == TombstoneScope::Object
        {
            tombstones.insert(t.target, *cid);
        } else if fact.kind == "attestation.issued"
            && let Some(Value::Link(attestation)) = fact.body.get("attestation")
        {
            issued.insert(*attestation, *cid);
        }
    }
    let mut used: BTreeSet<Cid> = BTreeSet::new();
    // Erased parts that nothing carried still names, by the act they belong to.
    let mut unnamed: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for e in enrolled {
        let what = format!(
            "host_keys.acts: the act of enrolment {}",
            e.recorded.digest.to_hex()
        );
        // Whether the part is carried. One that is not must be named by a
        // tombstone, and one that is must not.
        let mut part = |cid: Cid, name: &str| match (acts.contains_key(&cid), tombstones.get(&cid))
        {
            (true, None) => {
                used.insert(cid);
                Ok(true)
            }
            (false, Some(tombstone)) => {
                used.insert(*tombstone);
                Ok(false)
            }
            (true, Some(_)) => Err(format!(
                "{what}: its {name} is carried and a tombstone names it"
            )),
            (false, None) => Err(format!(
                "{what}: its {name} is not carried and no carried tombstone names it"
            )),
        };
        let id = Cid {
            codec: Codec::DagCbor,
            hash: e.act,
        };
        let mut whole = part(id, "attestation")?;
        let attestation = acts.get(&id).and_then(|b| Attestation::decode(b).ok());
        let fact = issued.get(&id).copied();
        match fact {
            Some(fact) => whole &= part(fact, "attestation.issued fact")?,
            None => {
                whole = false;
                unnamed.push(format!("{what}: its attestation.issued fact"));
            }
        }
        // What the act is: by its attestation, or where that is erased by the
        // fact that issued it.
        let subject = attestation.as_ref().map(|a| a.body.subject).or_else(|| {
            let fact = FactEnvelope::decode(acts.get(&fact?)?).ok()?;
            match fact.body.get("subject") {
                Some(Value::Bytes(b)) => Hash::from_bytes(b).ok(),
                _ => None,
            }
        });
        let act = subject.map(|hash| Cid {
            codec: Codec::Raw,
            hash,
        });
        match act {
            Some(act) => whole &= part(act, "act object")?,
            None => {
                whole = false;
                unnamed.push(format!("{what}: its act object"));
            }
        }
        // Its claim: by its attestation, or by the act it links.
        let claim = attestation.map(|a| a.body.claim).or_else(|| {
            let link = Value::Link(act?);
            acts.iter()
                .filter(|(cid, _)| cid.codec == Codec::DagCbor)
                .find(|(_, bytes)| {
                    crate::cbor::decode(bytes)
                        .ok()
                        .is_some_and(|v| v.as_map().and_then(|m| m.get("act")) == Some(&link))
                })
                .map(|(cid, _)| *cid)
        });
        match claim {
            Some(claim) => whole &= part(claim, "claim")?,
            None => {
                whole = false;
                unnamed.push(format!("{what}: its claim"));
            }
        }
        out.push(match (act, claim, fact) {
            (Some(act), Some(claim), Some(fact)) if whole => Some(ActRecord {
                act: acts[&act].to_vec(),
                record: human_act::Record {
                    attestation: e.act,
                    entry: entry_of[&fact].canonical_bytes(),
                    objects: [id, act, claim, fact]
                        .into_iter()
                        .map(|cid| (cid.to_string_key(), acts[&cid].to_vec()))
                        .collect(),
                },
            }),
            _ => None,
        });
    }
    // A part nothing names is accounted for by one tombstone that no other
    // part used.
    let mut unnamed = unnamed.into_iter();
    for cid in acts.keys().filter(|cid| !used.contains(*cid)) {
        let tombstone = tombstones.values().any(|t| t == cid);
        if !tombstone || unnamed.next().is_none() {
            return Err(format!(
                "host_keys.acts {}, which no carried enrolment names",
                cid.to_string_key()
            ));
        }
    }
    match unnamed.next() {
        Some(part) => Err(format!(
            "{part} is not carried and no carried tombstone names it"
        )),
        None => Ok(out),
    }
}

/// Whether the pinned set names the key, for a host or for anything else.
fn names(pinned: &VerifiedRootSet, key: &PublicKey) -> bool {
    let id = key.id();
    pinned.hosts.contains_key(&id)
        || pinned.commit_keys.contains_key(&id)
        || pinned.roots.contains_key(&id)
        || pinned.issuer_public_key(&id).is_some()
}

impl HostKeys {
    /// Every fact of the member, by its time.
    pub(super) fn dated(&self) -> impl Iterator<Item = &Dated> {
        let enrolled = self.enrolled.iter().map(|(e, _)| &e.recorded);
        enrolled.chain(self.revoked.iter().map(|r| &r.recorded))
    }

    /// The key's enrolment by act, when it counts for `tenant` (section 3.3),
    /// by the facts `until` holds.
    fn counting(
        &self,
        key: &PublicKey,
        tenant: Option<&str>,
        pinned: &VerifiedRootSet,
        until: Option<Until>,
    ) -> Option<Counting<'_>> {
        let held = |d: &Dated| until.is_none_or(|u| u.holds(d.at));
        let (e, record) = self.enrolled.iter().find(|(e, _)| e.key == *key)?;
        if !held(&e.recorded) {
            return None;
        }
        let record = record.as_ref()?;
        if tenant != Some(e.tenant.as_str()) || names(pinned, key) {
            return None;
        }
        let act = human_act::Act::parse(&record.act).ok()?;
        let checked = human_act::check(&act, &record.record, pinned).ok()?;
        let subject = act.subject.as_map()?;
        let same = act.kind == HOST_KEY_ENROL
            && act.tenant == e.tenant
            && text(subject, "tenant") == Some(&e.tenant)
            && text(subject, "host") == Some(&e.host)
            && text(subject, "public_key").and_then(|k| PublicKey::from_hex(k).ok()) == Some(e.key)
            && time(subject, "not_before") == Ok(e.not_before)
            && time(subject, "not_after") == Ok(e.not_after);
        if !same || !matches!(checked.assurance, Assurance::Passkey | Assurance::Idp) {
            return None;
        }
        let of = || {
            let mut of_key = self.revoked.iter().filter(|r| r.key == e.key.id());
            std::iter::from_fn(move || of_key.find(|r| held(&r.recorded)))
        };
        Some(Counting {
            enrolled: e,
            assurance: checked.assurance,
            revoked: of()
                .map(|r| r.since)
                .min()
                .zip(of().map(|r| r.recorded.at).min()),
        })
    }
}

impl Counting<'_> {
    /// Section 3.4's rows after a passing signature by a line naming `host`,
    /// over a record of time `at` whose attestation was made at `received`.
    fn trust(
        &self,
        host: &str,
        at: Option<Hlc>,
        received: Hlc,
    ) -> (IssuerTrust, Option<&'static str>) {
        let e = self.enrolled;
        if host != e.host {
            return (IssuerTrust::Fail, Some("host-id-mismatch"));
        }
        if self.revoked.is_some_and(|(_, entry)| received >= entry) {
            return (IssuerTrust::Fail, Some("received-after-revocation"));
        }
        let Some(at) = at else {
            return (IssuerTrust::Unknown, Some("evidence-time-unknown"));
        };
        if self.revoked.is_some_and(|(since, _)| at >= since) {
            return (IssuerTrust::Fail, Some("key-revoked"));
        }
        match self.outside(at) {
            Some(why) => (IssuerTrust::Fail, Some(why)),
            None => (IssuerTrust::Pass, None),
        }
    }

    fn outside(&self, at: Hlc) -> Option<&'static str> {
        if at < self.enrolled.not_before {
            Some("key-not-yet-effective")
        } else if at > self.enrolled.not_after {
            Some("key-expired")
        } else {
            None
        }
    }

    /// Section 3.5: the first of its rules that fails, or `counts`.
    fn for_delegate(&self, host: &str, at: Option<Hlc>, received: Hlc) -> &'static str {
        if self.assurance != Assurance::Passkey {
            return "enrolment-not-by-passkey";
        }
        if host != self.enrolled.host {
            return "host-id-mismatch";
        }
        let Some(at) = at else {
            return "evidence-time-unknown";
        };
        if let Some(why) = self.outside(at) {
            return why;
        }
        if self.revoked.is_some() {
            return "key-revoked";
        }
        self.trust(host, Some(at), received).1.unwrap_or("counts")
    }
}

/// An artifact of a kind this module reads.
struct Artifact {
    id: Hash,
    /// The time its attestation states.
    received: Hlc,
    kind: String,
    /// Its kept bytes.
    bytes: Bytes,
    /// What its kept bytes are found by, where that is still stated.
    cid: Option<Cid>,
    /// The tree of the revision the cell recorded it for.
    tree: Option<CandidateTree>,
    /// Whether its claim says that it is an attempt's session record, and of
    /// which run and attempt, where that is stated.
    session: Option<Option<(String, String)>>,
}

enum Bytes {
    Carried(Vec<u8>),
    Erased,
    NotCarried,
}

/// The host records and the signature lines of the bundle, in scope order, and
/// whether an artifact beside them states no kind any more: its claim is erased
/// and its attestation names none (spec 199 section 3.2).
fn artifacts(
    r: &mut Reader<'_>,
    resolved: &Resolved,
    kept: Option<&BTreeMap<String, Vec<u8>>>,
) -> (Vec<Artifact>, bool) {
    let mut out = Vec::new();
    let mut untyped = false;
    for (id, a) in &resolved.attestations {
        if a.body.predicate.0 != ARTIFACT {
            continue;
        }
        // A claim that does not read is the walk's to refuse, never this one's.
        let claim = r.claim_of(a, "artifact").ok().flatten();
        let session = claim.as_ref().and_then(session_record);
        let stated = claim.and_then(|c| reference(ARTIFACT, &c));
        // An erased claim leaves what the signed attestation says itself.
        let kind = stated
            .as_ref()
            .and_then(|m| text(m, "evidence_type"))
            .or_else(|| text(&a.body.extra, TYPE));
        untyped |= kind.is_none();
        let Some(kind) = kind
            .filter(|k| [RUN_RECORD, SEGMENT, RECEIPT, HOST_SIGNATURE_EVIDENCE_TYPE].contains(k))
        else {
            continue;
        };
        let cid = stated
            .as_ref()
            .and_then(|m| m.get("native")?.as_map())
            .and_then(|m| parse_object_key(text(m, "cid")?))
            .or(match a.body.extra.get(KEPT) {
                Some(Value::Link(cid)) => Some(*cid),
                _ => None,
            });
        let bytes = match cid {
            None => Bytes::NotCarried,
            Some(cid) => {
                let key = cid.to_string_key();
                let held = r.bundle.artifacts.as_ref().and_then(|m| m.get(&key));
                if r.erased(&cid, held.is_some()) {
                    Bytes::Erased
                } else {
                    held.or_else(|| kept?.get(&key))
                        .filter(|b| {
                            Hash::of(b) == cid.hash && stated.as_ref().is_none_or(|m| states(m, b))
                        })
                        .map_or(Bytes::NotCarried, |b| Bytes::Carried(b.clone()))
                }
            }
        };
        out.push(Artifact {
            id: *id,
            received: a.body.at,
            kind: kind.to_string(),
            bytes,
            cid,
            session,
            tree: stated
                .as_ref()
                .and_then(|m| m.get("subject")?.as_map())
                .and_then(|m| git_object(m.get("tree"))),
        });
    }
    out.sort_by_key(|a| resolved.issued_at[&a.id]);
    (out, untyped)
}

/// Whether the claim of a run's record, which holds the record's content, says
/// that it is an `attempt-session` record, and whose. It is the cell's word, and
/// it is asked only of a record whose bytes are lost.
fn session_record(claim: &Value) -> Option<Option<(String, String)>> {
    let claims = claim.as_map()?.get("producer_claims")?.as_map()?;
    let document = claims.get("document")?.as_map()?;
    let payload = document.get("payload")?.as_map()?;
    let session = text(payload, "kind") == Some("evidence")
        && text(payload, "subject") == Some(super::evidence::SESSION);
    session.then(|| {
        let Some(Value::Int(attempt)) = payload.get("attempt") else {
            return None;
        };
        Some((text(payload, "run_id")?.to_string(), attempt.to_string()))
    })
}

/// Whether an evidence reference states these bytes' digest and length.
pub(crate) fn states(m: &BTreeMap<String, Value>, bytes: &[u8]) -> bool {
    let digest = crate::hash::sha256_hex(bytes);
    text(m, "construction") == Some(FILE_BYTES)
        && text(m, "digest") == Some(digest.as_str())
        && m.get("bytes") == i64::try_from(bytes.len()).ok().map(Value::Int).as_ref()
}

/// A record of a run, with what its signature says of it as evidence for a
/// delegated decision.
pub(super) struct RunRecord {
    /// Its bytes; `None` when they are erased or not carried.
    pub bytes: Option<Vec<u8>>,
    /// The host whose enrolled key signed it (spec 170 section 3.4 rule 4,
    /// spec 204 section 3.5), or why none did.
    pub signer: RecordSigner,
    /// Every host whose enrolled key signed it (spec 222 section 3.2).
    pub hosts: Vec<String>,
    /// The tree of the revision it was submitted for, by the cell's word (spec
    /// 219 section 3.2); `None` when that is not stated.
    pub submitted: Option<CandidateTree>,
    /// The digest of its bytes, where they were first erased after the
    /// admission's entry (spec 219 section 3.4).
    pub erased_since: Option<Hash>,
    /// Where its bytes are lost and what is left shows that it was an attempt's
    /// session record: of which run and attempt, if that shows too.
    pub lost_session: Option<Option<(String, String)>>,
}

/// The run records of the bundle, each with the judgement `judged` holds, or
/// `None` when something erased may have been one and no longer says so.
pub(super) fn run_records(
    r: &mut Reader<'_>,
    resolved: &Resolved,
    judged: &[Judged],
    reading: HostReading<'_>,
) -> Option<Vec<RunRecord>> {
    let (carried, untyped) = artifacts(r, resolved, reading.kept);
    if untyped || !resolved.erased_artifacts.is_empty() {
        return None;
    }
    let point = point(r, resolved);
    let since = |cid: &Cid| resolved.erased_at.get(cid).is_some_and(|at| *at > point);
    let records = carried
        .into_iter()
        .filter(|a| a.kind == RUN_RECORD)
        .map(|a| (judged.iter().find(|j| j.record.attestation == a.id), a))
        .map(|(judged, a)| RunRecord {
            lost_session: a.session.filter(|_| !matches!(a.bytes, Bytes::Carried(_))),
            erased_since: a
                .cid
                .filter(|cid| matches!(a.bytes, Bytes::Erased) && since(cid))
                .map(|cid| cid.hash),
            bytes: match a.bytes {
                Bytes::Carried(b) => Some(b),
                Bytes::Erased | Bytes::NotCarried => None,
            },
            signer: judged.map_or_else(
                || RecordSigner::Unqualified("not-judged".into()),
                |j| j.signer.clone(),
            ),
            hosts: judged.map(|j| j.hosts.clone()).unwrap_or_default(),
            submitted: a.tree,
        })
        .collect();
    Some(records)
}

/// What a record signed by the qualifying keys of two hosts says of its signer.
const TWO_HOSTS: &str = "signed-by-two-hosts";

/// A host record as judged, and who signed it as evidence for a delegated
/// decision. The first is its best line's answer. The second is asked of every
/// line, so that none hides another by standing first (spec 222 section 3.2).
pub(super) struct Judged {
    pub record: HostRecord,
    signer: RecordSigner,
    hosts: Vec<String>,
}

impl Judged {
    fn new(record: HostRecord, lines: &[HostRecord]) -> Judged {
        let mut hosts: Vec<String> = lines
            .iter()
            .filter_map(|line| match signer(line) {
                RecordSigner::Host(host) => Some(host),
                _ => None,
            })
            .collect();
        hosts.sort();
        hosts.dedup();
        let signer = match hosts.as_slice() {
            [] => signer(&record),
            [one] => RecordSigner::Host(one.clone()),
            _ => RecordSigner::Unqualified(TWO_HOSTS.into()),
        };
        Judged {
            record,
            signer,
            hosts,
        }
    }
}

fn signer(j: &HostRecord) -> RecordSigner {
    let why = |w: &str| RecordSigner::Unqualified(w.into());
    let (Signature::Pass, IssuerTrust::Pass, Some(host)) = (j.signature, j.issuer_trust, &j.host)
    else {
        return why(j.reason.unwrap_or("unsigned"));
    };
    match (&j.anchor, j.for_delegate) {
        (Some(HostAnchor::RootSet(_)), _) | (Some(_), Some("counts")) => {
            RecordSigner::Host(host.clone())
        }
        (_, word) => why(word.unwrap_or("not-enrolled")),
    }
}

/// Judge every host record of `resolved` (sections 3.4 to 3.6), by the facts of
/// its keys that `until` holds.
pub(super) fn judge(
    r: &mut Reader<'_>,
    pinned: &VerifiedRootSet,
    resolved: &Resolved,
    keys: Option<&HostKeys>,
    reading: HostReading<'_>,
    until: Option<Until>,
) -> Vec<Judged> {
    let (all, _) = artifacts(r, resolved, reading.kept);
    let (lines, records): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|a| a.kind == HOST_SIGNATURE_EVIDENCE_TYPE);
    // A line that cannot be read may be the one that signed a record.
    let any = |f: fn(&Bytes) -> bool| lines.iter().any(|a| f(&a.bytes));
    let unread = if any(|b| matches!(b, Bytes::Erased)) {
        Some("signature-erased")
    } else if any(|b| matches!(b, Bytes::NotCarried)) {
        Some("signature-not-carried")
    } else {
        None
    };
    let lines: Vec<(HostSignatureLine, Vec<u8>)> = lines
        .into_iter()
        .filter_map(|a| match a.bytes {
            Bytes::Carried(b) => {
                let line = b.strip_suffix(b"\n").unwrap_or(&b);
                Some((HostSignatureLine::parse(line).ok()?, line.to_vec()))
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for a in records {
        let unknown = |reason| HostRecord {
            attestation: a.id,
            evidence_type: a.kind.clone(),
            signature: Signature::Unknown,
            issuer_trust: IssuerTrust::Unknown,
            reason: Some(reason),
            anchor: None,
            host: None,
            for_delegate: None,
        };
        let bytes = match &a.bytes {
            Bytes::Carried(b) => b,
            Bytes::Erased => {
                out.push(Judged::new(unknown("bytes-erased"), &[]));
                continue;
            }
            Bytes::NotCarried => {
                out.push(Judged::new(unknown("bytes-not-carried"), &[]));
                continue;
            }
        };
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        let domain = match a.kind.as_str() {
            RUN_RECORD => Some(HostDomain::RunRecord),
            SEGMENT => Some(HostDomain::RunRecordSegment),
            _ => None,
        };
        // Only a record of a run states a time of its own.
        let at = (a.kind == RUN_RECORD)
            .then(|| serde_json::from_slice::<serde_json::Value>(bytes).ok())
            .flatten()
            .and_then(|v| evidence_time(v.get("timestamp")?.as_str()?));
        let judged: Vec<HostRecord> = lines
            .iter()
            .filter(|(l, _)| l.payload_digest == digest && domain.is_none_or(|d| d == l.domain))
            .map(|(line, raw)| {
                let v = verify_host_signature(bytes, Some(raw), Some(pinned), at);
                let mut out = HostRecord {
                    signature: v.signature,
                    issuer_trust: v.issuer_trust,
                    reason: v.reason,
                    ..unknown("")
                };
                if v.signature != Signature::Pass {
                    return out;
                }
                out.host = Some(line.host_id.clone());
                let key = &line.public_key;
                if pinned.hosts.contains_key(&key.id()) {
                    out.anchor = Some(HostAnchor::RootSet(pinned.digest));
                } else if let Some(c) =
                    keys.and_then(|k| k.counting(key, reading.tenant, pinned, until))
                {
                    (out.issuer_trust, out.reason) = c.trust(&line.host_id, at, a.received);
                    out.anchor = Some(HostAnchor::TenantAct {
                        fact: c.enrolled.recorded.digest,
                        assurance: c.assurance,
                    });
                    out.for_delegate = Some(c.for_delegate(&line.host_id, at, a.received));
                }
                out
            })
            .collect();
        // The best line's answer; of two alike, the earlier line's.
        let best = judged
            .iter()
            .min_by_key(|v| match (v.signature, v.issuer_trust) {
                (Signature::Pass, IssuerTrust::Pass) => 0,
                (Signature::Pass, IssuerTrust::Fail) => 1,
                (Signature::Pass, _) => 2,
                _ => 3,
            });
        let best = best.cloned().unwrap_or_else(|| match unread {
            Some(why) => unknown(why),
            None => HostRecord {
                signature: Signature::Unsigned,
                ..unknown("unsigned")
            },
        });
        out.push(Judged::new(best, &judged));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which judged records a host's enrolled key signed as evidence for a
    /// delegated decision.
    #[test]
    fn only_a_passing_line_of_a_key_that_qualifies_names_its_host() {
        let tenant_act = HostAnchor::TenantAct {
            fact: Hash::of(b"fact"),
            assurance: Assurance::Idp,
        };
        let whole = HostRecord {
            attestation: Hash::of(b"a"),
            evidence_type: RUN_RECORD.into(),
            signature: Signature::Pass,
            issuer_trust: IssuerTrust::Pass,
            reason: None,
            anchor: Some(HostAnchor::RootSet(Hash::of(b"set"))),
            host: Some("h".into()),
            for_delegate: None,
        };
        let enrolled = |word| HostRecord {
            anchor: Some(tenant_act.clone()),
            for_delegate: Some(word),
            ..whole.clone()
        };
        let host = RecordSigner::Host("h".into());
        assert_eq!(signer(&whole), host);
        assert_eq!(signer(&enrolled("counts")), host);
        let why = |w: &str| RecordSigner::Unqualified(w.into());
        // It passes, and is no evidence for a delegate all the same.
        assert_eq!(
            signer(&enrolled("enrolment-not-by-passkey")),
            why("enrolment-not-by-passkey")
        );
        for (record, expected) in [
            (
                HostRecord {
                    issuer_trust: IssuerTrust::Fail,
                    reason: Some("key-expired"),
                    ..whole.clone()
                },
                "key-expired",
            ),
            (
                HostRecord {
                    signature: Signature::Unsigned,
                    reason: Some("unsigned"),
                    ..whole.clone()
                },
                "unsigned",
            ),
            (
                HostRecord {
                    anchor: None,
                    ..whole.clone()
                },
                "not-enrolled",
            ),
        ] {
            assert_eq!(signer(&record), why(expected));
        }
    }

    /// A line by `host`, whose key an act enrols, and the word of section 3.5.
    fn line(host: &str, word: &'static str) -> HostRecord {
        HostRecord {
            attestation: Hash::of(b"record"),
            evidence_type: RUN_RECORD.into(),
            signature: Signature::Pass,
            issuer_trust: IssuerTrust::Pass,
            reason: None,
            anchor: Some(HostAnchor::TenantAct {
                fact: Hash::of(b"fact"),
                assurance: Assurance::Passkey,
            }),
            host: Some(host.into()),
            for_delegate: Some(word),
        }
    }

    /// Spec 222 section 3.2: every line is asked, and the order of two says
    /// nothing.
    #[test]
    fn every_author_is_read_from_each_line_of_a_record() {
        let weak = "enrolment-not-by-passkey";
        let host = |h: &str| RecordSigner::Host(h.into());
        let none = |w: &str| RecordSigner::Unqualified(w.into());
        let (one, two, no): (&[&str], &[&str], &[&str]) = (&["a"], &["a", "b"], &[]);
        for (a, b, expected, hosts) in [
            (line("a", "counts"), line("b", weak), host("a"), one),
            (line("a", "counts"), line("a", "counts"), host("a"), one),
            (
                line("a", "counts"),
                line("b", "counts"),
                none(TWO_HOSTS),
                two,
            ),
            (line("a", weak), line("b", weak), none(weak), no),
        ] {
            for lines in [[a.clone(), b.clone()], [b, a]] {
                let judged = Judged::new(lines[0].clone(), &lines);
                assert_eq!(judged.signer, expected, "{lines:?}");
                assert_eq!(judged.hosts, hosts, "{lines:?}");
            }
        }
    }
}
