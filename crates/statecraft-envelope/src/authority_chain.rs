//! The chain of policy links a cell hands out with what confirmed each, read
//! under credentials the caller pins (statecraft-cli spec 172 section 3.6
//! items 1 and 2; platform spec 021 B-6, B-7 item 1 and B-9).
//!
//! The bundle is JSON of the form `statecraft/authority-chain/v1`: a tenant,
//! and every link of its chain and of each repository's override chain, in any
//! order, each with the bytes of the act that confirmed it and, for a passkey
//! act, the raw assertion. [`Chain::read`] accepts all of it or none of it: a
//! link counts only when a pinned owner's assertion verifies over an act that
//! names this link, the one before it, and what the change gives up. Nothing
//! the cell says beside those assertions is trusted, with one exception the
//! platform's text states: a link that is exactly what a `policy.reset`
//! writes needs no assertion, since it only takes power away.
//!
//! What it cannot show is a link the bundle leaves out at the end of a chain.
//!
//! Pure, like the rest of this crate. It admits no act: no verb and no gate
//! reads a chain until the rest of section 3.6 is built.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use crate::cell_act::{Pins, is_digest};
use crate::hash::Hash;
use crate::human_act::Act;
use crate::passkey::{self, AssertionRefusal};
use crate::policy_link::{Link, LinkRefusal, Scope, Standing, disclosure};
use crate::value::Value;

/// The bundle's form.
pub const CHAIN_FORM: &str = "statecraft/authority-chain/v1";

/// Why a chain is refused, whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainRefusal {
    /// Not the bundle's form.
    Malformed,
    /// A link is not one the platform writes.
    Link(LinkRefusal),
    /// A link or its act names another tenant than the bundle.
    TenantMismatch,
    /// A link is missing or there twice, a chain has two heads, or a version
    /// does not follow the one before it.
    Broken,
    /// A link's act is older than the act of the link it builds on.
    OutOfOrder,
    /// An override is over a tenant link the bundle does not carry.
    OverrideUnbound,
    /// The confirming act does not read.
    ActMalformed,
    /// The confirming act does not confirm this link.
    NotBinding,
    /// Only the exact `strict` link of a reset comes without an assertion.
    AssertionRequired,
    /// The assertion names a credential that is not pinned.
    CredentialNotPinned,
    /// The act was taken at another cell than the pinned one.
    CellMismatch,
    /// The act's actor is not the owner the credential is pinned to.
    ActorNotOwner,
    /// The assertion does not verify.
    Assertion(AssertionRefusal),
}

impl ChainRefusal {
    /// The platform's word.
    pub fn word(self) -> &'static str {
        match self {
            ChainRefusal::Malformed => "bundle-malformed",
            ChainRefusal::Link(r) => r.word(),
            ChainRefusal::TenantMismatch => "policy-tenant-mismatch",
            ChainRefusal::Broken => "policy-chain-broken",
            ChainRefusal::OutOfOrder => "policy-chain-out-of-order",
            ChainRefusal::OverrideUnbound => "policy-override-unbound",
            ChainRefusal::ActMalformed => "act-malformed",
            ChainRefusal::NotBinding => crate::cell_act::NOT_BINDING,
            ChainRefusal::AssertionRequired => "assertion-required",
            ChainRefusal::CredentialNotPinned => "credential-not-pinned",
            ChainRefusal::CellMismatch => "cell-mismatch",
            ChainRefusal::ActorNotOwner => "actor-not-owner",
            ChainRefusal::Assertion(r) => r.word(),
        }
    }
}

/// Bytes written as lowercase hex, and in no other spelling.
#[derive(Clone)]
pub(crate) struct Hex(pub(crate) Vec<u8>);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        if s.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(serde::de::Error::custom("hex is not lowercase"));
        }
        hex::decode(&s).map(Hex).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawAssertion {
    credential_id: Hex,
    authenticator_data: Hex,
    client_data_json: Hex,
    signature: Hex,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLink {
    link: Hex,
    act: Hex,
    #[serde(default)]
    assertion: Option<RawAssertion>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawBundle {
    format: String,
    tenant: String,
    links: Vec<RawLink>,
}

impl RawBundle {
    /// Whether it says it is of the form this module reads.
    pub(crate) fn is_form(&self) -> bool {
        self.format == CHAIN_FORM
    }
}

/// Who confirmed a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    /// A pinned owner, by an assertion that verifies.
    Owner {
        /// The owner's subject.
        owner: String,
        /// The credential's id.
        credential: Vec<u8>,
    },
    /// Nobody the reader can check: the exact `strict` link of a
    /// `policy.reset`.
    Reset,
}

/// One link of a chain that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainLink {
    /// The link.
    pub link: Link,
    /// The confirming act's id.
    pub act: Hash,
    /// The act's `issued_at`, Unix milliseconds: the link is in force from
    /// then on.
    pub at: u64,
    /// Who confirmed it.
    pub confirmed: Confirmed,
}

/// The links in force at one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InForce<'a> {
    /// The tenant's link.
    pub tenant: &'a ChainLink,
    /// The repository's override, when one is bound to that tenant link.
    pub over: Option<&'a ChainLink>,
}

/// A tenant's chain and its repositories' override chains, each from its first
/// link to its head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    /// The tenant.
    pub tenant: String,
    /// The tenant's links; empty where it has set no policy.
    pub links: Vec<ChainLink>,
    /// Each repository's overrides, by `RepositoryId`.
    pub overrides: BTreeMap<String, Vec<ChainLink>>,
}

/// A link with its confirmation checked, and the act an owner signed for it.
/// Whether that act names this link is asked once every chain is in order.
struct Walked {
    entry: ChainLink,
    signed: Option<Act>,
}

impl Chain {
    /// Read a bundle's bytes under `pins`' cell and credentials.
    ///
    /// # Errors
    ///
    /// [`ChainRefusal`]; nothing of the bundle is accepted.
    pub fn read(bytes: &[u8], pins: &Pins) -> Result<Chain, ChainRefusal> {
        let raw: RawBundle = serde_json::from_slice(bytes).map_err(|_| ChainRefusal::Malformed)?;
        Self::read_raw(&raw, pins)
    }

    /// [`Chain::read`], of a bundle that another one carries.
    pub(crate) fn read_raw(raw: &RawBundle, pins: &Pins) -> Result<Chain, ChainRefusal> {
        if !raw.is_form() {
            return Err(ChainRefusal::Malformed);
        }
        let mut seen = BTreeSet::new();
        let mut tenant_links = Vec::new();
        let mut by_repository: BTreeMap<String, Vec<(Link, RawLink)>> = BTreeMap::new();
        for r in raw.links.iter().cloned() {
            let link = Link::decode(&r.link.0).map_err(ChainRefusal::Link)?;
            if link.tenant != raw.tenant {
                return Err(ChainRefusal::TenantMismatch);
            }
            if !seen.insert(link.digest) {
                return Err(ChainRefusal::Broken);
            }
            match &link.scope {
                Scope::Tenant => tenant_links.push((link, r)),
                Scope::Repository { repository, .. } => by_repository
                    .entry(repository.clone())
                    .or_default()
                    .push((link, r)),
            }
        }
        let links = walk(tenant_links, pins)?;
        let mut overrides = BTreeMap::new();
        for (repository, chain) in by_repository {
            let chain = walk(chain, pins)?;
            check_positions(&links, &chain)?;
            overrides.insert(repository, chain);
        }
        for (i, w) in links.iter().enumerate() {
            check_binding(w, &standing_of_link(&links, i, &overrides))?;
        }
        for chain in overrides.values() {
            for (j, w) in chain.iter().enumerate() {
                let standing = Standing {
                    tenant: Some(&links[position(&links, w)?].entry.link),
                    overrides: chain[..j]
                        .last()
                        .map(|p| &p.entry.link)
                        .into_iter()
                        .collect(),
                };
                check_binding(w, &standing)?;
            }
        }
        let entries = |c: Vec<Walked>| c.into_iter().map(|w| w.entry).collect();
        Ok(Chain {
            tenant: raw.tenant.clone(),
            links: entries(links),
            overrides: overrides
                .into_iter()
                .map(|(r, c)| (r, entries(c)))
                .collect(),
        })
    }

    /// The links in force at `at`, Unix milliseconds, for an act on
    /// `repository`; `None` before the tenant's first link. An override that
    /// is bound to an earlier tenant link is not in force.
    pub fn in_force_at(&self, at: u64, repository: Option<&str>) -> Option<InForce<'_>> {
        let latest = |c: &'_ [ChainLink]| c.iter().rposition(|l| l.at <= at);
        let tenant = &self.links[latest(&self.links)?];
        let over = repository
            .and_then(|r| self.overrides.get(r))
            .and_then(|c| Some(&c[latest(c)?]))
            .filter(|o| o.link.over() == Some(&tenant.link.digest));
        Some(InForce { tenant, over })
    }
}

/// Put one chain in order, from its first link to its single head, and check
/// who confirmed each link.
fn walk(chain: Vec<(Link, RawLink)>, pins: &Pins) -> Result<Vec<Walked>, ChainRefusal> {
    if chain.is_empty() {
        return Ok(Vec::new());
    }
    let named: BTreeSet<Hash> = chain.iter().filter_map(|(l, _)| l.previous).collect();
    let mut heads = chain.iter().filter(|(l, _)| !named.contains(&l.digest));
    let (Some((head, _)), None) = (heads.next(), heads.next()) else {
        return Err(ChainRefusal::Broken);
    };
    let mut next = Some(head.digest);
    let mut left: BTreeMap<Hash, (Link, RawLink)> =
        chain.into_iter().map(|c| (c.0.digest, c)).collect();
    let mut out: Vec<Walked> = Vec::with_capacity(left.len());
    while let Some(digest) = next {
        let (link, raw) = left.remove(&digest).ok_or(ChainRefusal::Broken)?;
        if let Some(after) = out.last()
            && link.version.checked_add(1) != Some(after.entry.link.version)
        {
            return Err(ChainRefusal::Broken);
        }
        next = link.previous;
        out.push(confirm(link, raw, pins)?);
    }
    if !left.is_empty() {
        return Err(ChainRefusal::Broken);
    }
    out.reverse();
    if out.windows(2).any(|w| w[1].entry.at < w[0].entry.at) {
        return Err(ChainRefusal::OutOfOrder);
    }
    Ok(out)
}

/// Who confirmed `link`: a pinned owner's assertion over the act, or, for the
/// exact `strict` link alone, a `policy.reset` that names the link it replaced.
fn confirm(link: Link, raw: RawLink, pins: &Pins) -> Result<Walked, ChainRefusal> {
    let act = Act::parse(&raw.act.0).map_err(|_| ChainRefusal::ActMalformed)?;
    if act.tenant != link.tenant {
        return Err(ChainRefusal::TenantMismatch);
    }
    let (id, at) = (act.id, act.issued_at);
    let (confirmed, signed) = match raw.assertion {
        Some(a) => (owner_signed(&act, &a, pins)?, Some(act)),
        None if !link.is_strict_reset() => return Err(ChainRefusal::AssertionRequired),
        None if resets(&act, &link) => (Confirmed::Reset, None),
        None => return Err(ChainRefusal::NotBinding),
    };
    Ok(Walked {
        entry: ChainLink {
            link,
            act: id,
            at,
            confirmed,
        },
        signed,
    })
}

/// The pinned owner whose assertion `a` is over `act`.
pub(crate) fn owner_signed(
    act: &Act,
    a: &RawAssertion,
    pins: &Pins,
) -> Result<Confirmed, ChainRefusal> {
    let assertion = passkey::Assertion {
        credential_id: a.credential_id.0.clone(),
        authenticator_data: a.authenticator_data.0.clone(),
        client_data_json: a.client_data_json.0.clone(),
        signature: a.signature.0.clone(),
    };
    let pinned = pins
        .credentials
        .iter()
        .find(|p| p.credential.id == assertion.credential_id)
        .ok_or(ChainRefusal::CredentialNotPinned)?;
    if act.cell != pins.cell {
        return Err(ChainRefusal::CellMismatch);
    }
    if act.sub != pinned.owner {
        return Err(ChainRefusal::ActorNotOwner);
    }
    passkey::verify(
        &passkey::challenge(&act.bytes),
        &pins.cell,
        &assertion,
        Some(&pinned.credential),
        None,
    )
    .map_err(ChainRefusal::Assertion)?;
    Ok(Confirmed::Owner {
        owner: pinned.owner.clone(),
        credential: assertion.credential_id,
    })
}

/// Whether `act` is the `policy.reset` of `link`'s tenant that replaced the
/// link before it. One that replaced none has no `policy` member.
fn resets(act: &Act, link: &Link) -> bool {
    let policy = act.subject.as_map().map(|m| m.get("policy"));
    let replaced = match (policy, link.previous) {
        (Some(None), None) => true,
        (Some(Some(p)), Some(previous)) => p.as_text() == Some(previous.to_hex().as_str()),
        _ => false,
    };
    act.kind == "policy.reset" && act.subject_text("tenant") == Some(&link.tenant) && replaced
}

/// The place of the tenant link that `over` is bound to.
fn position(links: &[Walked], over: &Walked) -> Result<usize, ChainRefusal> {
    links
        .iter()
        .position(|l| over.entry.link.over() == Some(&l.entry.link.digest))
        .ok_or(ChainRefusal::OverrideUnbound)
}

/// Every override is over a carried tenant link that is no younger than it,
/// and never over an earlier one than the override before it: such a link has
/// no place in the chain, so no act confirms it.
fn check_positions(links: &[Walked], chain: &[Walked]) -> Result<(), ChainRefusal> {
    let mut least = 0;
    for o in chain {
        let place = position(links, o)?;
        if o.entry.at < links[place].entry.at {
            return Err(ChainRefusal::OutOfOrder);
        }
        if place < least {
            return Err(ChainRefusal::NotBinding);
        }
        least = place;
    }
    Ok(())
}

/// What was in force where the tenant's link `i` landed: the link before it,
/// and each repository's last override bound to that one. An override lands
/// only while its `over` is the head, so this holds whatever its act's time is.
fn standing_of_link<'a>(
    links: &'a [Walked],
    i: usize,
    overrides: &'a BTreeMap<String, Vec<Walked>>,
) -> Standing<'a> {
    let Some(previous) = links[..i].last().map(|p| &p.entry.link) else {
        return Standing::default();
    };
    Standing {
        tenant: Some(previous),
        overrides: overrides
            .values()
            .filter_map(|c| {
                c.iter()
                    .map(|o| &o.entry.link)
                    .rfind(|o| o.over() == Some(&previous.digest))
            })
            .collect(),
    }
}

fn check_binding(w: &Walked, standing: &Standing<'_>) -> Result<(), ChainRefusal> {
    match &w.signed {
        Some(act) if !sets(act, &w.entry.link, standing) => Err(ChainRefusal::NotBinding),
        _ => Ok(()),
    }
}

/// Whether `act` is the `policy.set` that puts `link` in force over
/// `standing`: its subject names exactly the link's tenant, repository, digest
/// and `previous`, and it carries the digest of what the change gives up, or
/// none where it gives nothing up.
fn sets(act: &Act, link: &Link, standing: &Standing<'_>) -> bool {
    let Some(subject) = act.subject.as_map() else {
        return false;
    };
    let mut want = BTreeMap::from([
        ("tenant", Value::text(link.tenant.clone())),
        ("policy", Value::text(link.digest.to_hex())),
        (
            "previous",
            link.previous
                .map_or(Value::Null, |p| Value::text(p.to_hex())),
        ),
    ]);
    if let Scope::Repository { repository, .. } = &link.scope {
        want.insert("repository", Value::text(repository.clone()));
    }
    // The rehearsal a change cites is the platform's to read: no link names it.
    let cited = subject.get("rehearsal");
    let named = subject.len() == want.len() + usize::from(cited.is_some())
        && want.iter().all(|(k, v)| subject.get(*k) == Some(v))
        && cited.is_none_or(|r| r.as_text().is_some_and(is_digest));
    let built = disclosure(standing, link).map(|r| Value::text(Hash::of(&r).to_hex()));
    act.kind == "policy.set"
        && act.decision == Value::text("set")
        && named
        && act.disclosure == built
}
