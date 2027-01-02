//! A link of the platform's authority policy and the record of what a change
//! to it gives up (statecraft-cli spec 172 sections 3.6 and 3.6.1; platform
//! spec 021 sections 3.1, 3.6 and 3.10).
//!
//! A policy is a chain of links, each canonical DAG-CBOR named by the BLAKE3
//! digest of its bytes. A tenant holds one chain; a repository may hold a
//! chain of overrides, each bound to the tenant link it was confirmed over.
//! [`Link::decode`] reads one link and refuses it whole unless it is exactly
//! the form the platform writes. [`disclosure`] rebuilds the record a
//! loosening change shows the owner from the links alone, so its digest can
//! be compared with the one the owner's act carries.
//!
//! Pure, like the rest of this crate. Who confirmed a link is not read here.

use std::collections::BTreeMap;

use crate::cell_act::is_digest;
use crate::hash::Hash;
use crate::value::Value;

/// The disclosure record's form.
pub const DISCLOSURE_FORM: &str = "statecraft/policy-disclosure/v1";

/// Who may take a kind of act, by where the kind stands in the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// No link moves it from the owner.
    OwnerOnly,
    /// A link may delegate it.
    Delegable,
    /// A link may delegate it or have it recorded.
    Recordable,
}

/// What a kind takes under one preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Owner,
    Delegate,
    Recorded,
}

/// Every act kind a link may name, with its rule and what the `balanced` and
/// `autonomous` presets give it; `strict` gives every kind to the owner.
/// Sorted by name.
const KINDS: [(&str, Rule, Rank, Rank); 28] = {
    use Rank::{Delegate as D, Owner as O, Recorded as R};
    use Rule::{Delegable, OwnerOnly, Recordable};
    [
        ("admission.set", OwnerOnly, O, O),
        ("call.allow", Delegable, O, D),
        ("call.deny", Delegable, D, D),
        ("change.hold", OwnerOnly, O, O),
        ("change.land", OwnerOnly, O, O),
        ("delegation.grant", OwnerOnly, O, O),
        ("delegation.revoke", OwnerOnly, O, O),
        ("host.hub-allow", OwnerOnly, O, O),
        ("host.key-enrol", OwnerOnly, O, O),
        ("host.key-revoke", OwnerOnly, O, O),
        ("host.update", Delegable, O, D),
        ("policy.reset", OwnerOnly, O, O),
        ("policy.set", OwnerOnly, O, O),
        ("principal.resume", OwnerOnly, O, O),
        ("principal.suspend", OwnerOnly, O, O),
        ("register.entry", Recordable, R, R),
        ("repository.authority", OwnerOnly, O, O),
        ("repository.halt", Delegable, D, D),
        ("repository.resume", Delegable, O, D),
        ("review.decide", Delegable, D, D),
        ("review.exception", Delegable, O, D),
        ("review.hold", Delegable, D, D),
        ("role.grant", OwnerOnly, O, O),
        ("run.decide", Delegable, D, D),
        ("run.dispatch", Delegable, O, D),
        ("run.take-over", Delegable, O, D),
        ("spec.complete", Delegable, D, D),
        ("spec.ratify", Delegable, O, O),
    ]
};

/// The kinds no preset names: they came after the presets, whose links keep
/// their bytes. A kind a link does not name is the owner's.
const NOT_IN_PRESETS: [&str; 6] = [
    "admission.set",
    "change.hold",
    "change.land",
    "host.hub-allow",
    "host.key-enrol",
    "host.key-revoke",
];

fn kind_of(name: &str) -> Option<&'static (&'static str, Rule, Rank, Rank)> {
    KINDS.iter().find(|k| k.0 == name)
}

/// The preset table a link says it started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Every kind is the owner's.
    Strict,
    /// The platform's default split.
    Balanced,
    /// Everything off the floor is delegated.
    Autonomous,
}

impl Preset {
    fn word(self) -> &'static str {
        match self {
            Preset::Strict => "strict",
            Preset::Balanced => "balanced",
            Preset::Autonomous => "autonomous",
        }
    }

    fn parse(word: &str) -> Option<Preset> {
        [Preset::Strict, Preset::Balanced, Preset::Autonomous]
            .into_iter()
            .find(|p| p.word() == word)
    }

    fn rank(self, kind: &(&str, Rule, Rank, Rank)) -> Rank {
        match self {
            Preset::Strict => Rank::Owner,
            Preset::Balanced => kind.2,
            Preset::Autonomous => kind.3,
        }
    }
}

/// A delegate a link names for a kind, and its terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegate {
    /// The delegate principal's subject.
    pub principal: String,
    /// The delegation it acts under.
    pub delegation: Hash,
    /// The most acts a day, when capped.
    pub cap: Option<u32>,
    /// Whether the confirmer must act under another delegation than the
    /// author.
    pub distinct: bool,
    /// Whether the kind is critical.
    pub critical: bool,
}

/// Who takes a kind of act under a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The owner, by passkey.
    Owner,
    /// A named delegate, beside the owner.
    Delegate(Delegate),
    /// Nobody confirms it; it is recorded.
    Recorded,
}

impl Mode {
    fn rank(&self) -> Rank {
        match self {
            Mode::Owner => Rank::Owner,
            Mode::Delegate(_) => Rank::Delegate,
            Mode::Recorded => Rank::Recorded,
        }
    }

    /// The mode as a disclosure item states it: every term in force.
    fn disclosed(&self) -> Value {
        match self {
            Mode::Owner => Value::text("owner"),
            Mode::Recorded => Value::text("recorded"),
            Mode::Delegate(d) => one(
                "delegate",
                map([
                    ("principal", Value::text(d.principal.clone())),
                    ("delegation", Value::text(d.delegation.to_hex())),
                    ("cap", cap(d.cap)),
                    ("distinct", Value::Bool(d.distinct)),
                    ("critical", Value::Bool(d.critical)),
                ]),
            ),
        }
    }
}

/// Whom an open item reaches when its time limit lapses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Every active owner.
    Owners,
    /// One owner.
    Owner(String),
    /// The kind's delegate.
    Delegate {
        /// Its subject.
        principal: String,
        /// Its delegation.
        delegation: Hash,
    },
}

/// A kind's time limit and its targets in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Latency {
    /// The limit, in seconds.
    pub limit: u32,
    /// The targets.
    pub targets: Vec<Target>,
}

impl Latency {
    fn to_value(&self) -> Value {
        let targets = self
            .targets
            .iter()
            .map(|t| match t {
                Target::Owners => Value::text("owners"),
                Target::Owner(sub) => one("owner", Value::text(sub.clone())),
                Target::Delegate {
                    principal,
                    delegation,
                } => map([
                    ("delegate", Value::text(principal.clone())),
                    ("delegation", Value::text(delegation.to_hex())),
                ]),
            })
            .collect();
        map([
            ("limit", Value::Int(i64::from(self.limit))),
            ("targets", Value::Array(targets)),
        ])
    }

    /// Whether going from this entry to `to` lets an open item reach an owner
    /// later or not at all.
    fn loosened_by(&self, to: Option<&Latency>) -> bool {
        let Some(to) = to else { return true };
        let place = |l: &Latency, t: &Target| l.targets.iter().position(|x| x == t);
        to.limit > self.limit
            || self
                .targets
                .iter()
                .filter(|t| !matches!(t, Target::Delegate { .. }))
                .any(|t| match (place(self, t), place(to, t)) {
                    (Some(was), Some(is)) => is > was,
                    _ => true,
                })
    }
}

/// Whose policy a link is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// The tenant's.
    Tenant,
    /// One repository's override.
    Repository {
        /// The `RepositoryId`.
        repository: String,
        /// The tenant link it was confirmed over.
        over: Hash,
    },
}

/// One policy link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The digest of its bytes.
    pub digest: Hash,
    /// Its place in its chain, from 1.
    pub version: i64,
    /// The tenant.
    pub tenant: String,
    /// The preset it says it started from.
    pub preset: Option<Preset>,
    /// The mode of each kind it names.
    pub modes: BTreeMap<String, Mode>,
    /// The link it replaced.
    pub previous: Option<Hash>,
    /// Whose it is.
    pub scope: Scope,
    /// The time limits it sets.
    pub latency: BTreeMap<String, Latency>,
}

/// Why a link is refused, by the platform's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// Not the form a link takes, or a bound is broken.
    Malformed,
    /// It names a kind outside the platform's table.
    KindUnknown,
    /// It moves a floor kind from the owner.
    FloorNotOwner,
    /// It has a kind recorded that may not be.
    RecordedNotAdmitted,
}

impl LinkRefusal {
    /// The platform's word.
    pub fn word(self) -> &'static str {
        match self {
            LinkRefusal::Malformed => "policy-malformed",
            LinkRefusal::KindUnknown => "act-kind-unknown",
            LinkRefusal::FloorNotOwner => "policy-floor-not-owner",
            LinkRefusal::RecordedNotAdmitted => "policy-recorded-not-admitted",
        }
    }
}

type Members = BTreeMap<String, Value>;

const BAD: LinkRefusal = LinkRefusal::Malformed;

/// `v`'s members when they are exactly `required` and any of `optional`.
fn exact<'v>(
    v: Option<&'v Value>,
    required: &[&str],
    optional: &[&str],
) -> Result<&'v Members, LinkRefusal> {
    let m = v.and_then(Value::as_map).ok_or(BAD)?;
    let known = |k: &String| required.contains(&k.as_str()) || optional.contains(&k.as_str());
    if m.keys().all(known) && required.iter().all(|k| m.contains_key(*k)) {
        Ok(m)
    } else {
        Err(BAD)
    }
}

/// A subject or tenant: 1 to 256 bytes of 0x21 to 0x7E.
fn name(v: Option<&Value>) -> Result<String, LinkRefusal> {
    v.and_then(Value::as_text)
        .filter(|s| (1..=256).contains(&s.len()) && s.bytes().all(|b| (0x21..=0x7e).contains(&b)))
        .map(str::to_string)
        .ok_or(BAD)
}

fn digest(v: Option<&Value>) -> Result<Hash, LinkRefusal> {
    v.and_then(Value::as_text)
        .filter(|s| is_digest(s))
        .and_then(|s| Hash::from_hex(s).ok())
        .ok_or(BAD)
}

fn uint(v: Option<&Value>, least: u32, most: u32) -> Result<u32, LinkRefusal> {
    match v {
        Some(Value::Int(n)) => u32::try_from(*n)
            .ok()
            .filter(|n| (least..=most).contains(n))
            .ok_or(BAD),
        _ => Err(BAD),
    }
}

/// An option written only when it is set.
fn set(v: Option<&Value>) -> Result<bool, LinkRefusal> {
    match v {
        None => Ok(false),
        Some(Value::Bool(true)) => Ok(true),
        Some(_) => Err(BAD),
    }
}

fn mode(kind: &str, v: &Value) -> Result<Mode, LinkRefusal> {
    let rule = kind_of(kind).ok_or(LinkRefusal::KindUnknown)?.1;
    let mode = match v.as_text() {
        Some("owner") => Mode::Owner,
        Some("recorded") => Mode::Recorded,
        Some(_) => return Err(BAD),
        None => {
            let m = exact(
                Some(v),
                &["delegate", "delegation"],
                &["cap", "distinct", "critical"],
            )?;
            Mode::Delegate(Delegate {
                principal: name(m.get("delegate"))?,
                delegation: digest(m.get("delegation"))?,
                cap: match m.get("cap") {
                    None => None,
                    c => Some(uint(c, 1, u32::MAX)?),
                },
                distinct: set(m.get("distinct"))?,
                critical: set(m.get("critical"))?,
            })
        }
    };
    match (&mode, rule) {
        (Mode::Owner, _) => Ok(mode),
        (_, Rule::OwnerOnly) => Err(LinkRefusal::FloorNotOwner),
        (Mode::Recorded, Rule::Delegable) => Err(LinkRefusal::RecordedNotAdmitted),
        _ => Ok(mode),
    }
}

/// A kind's latency entry, under the `mode` the same link gives the kind.
fn latency(mode: &Mode, v: &Value) -> Result<Latency, LinkRefusal> {
    let m = exact(Some(v), &["limit", "targets"], &[])?;
    let limit = uint(m.get("limit"), 60, 2_592_000)?;
    let list = m
        .get("targets")
        .and_then(Value::as_array)
        .filter(|l| (1..=8).contains(&l.len()))
        .ok_or(BAD)?;
    let mut targets: Vec<Target> = Vec::new();
    for t in list {
        let target = if t.as_text() == Some("owners") {
            Target::Owners
        } else if let Ok(m) = exact(Some(t), &["owner"], &[]) {
            Target::Owner(name(m.get("owner"))?)
        } else {
            let m = exact(Some(t), &["delegate", "delegation"], &[])?;
            let (principal, delegation) = (name(m.get("delegate"))?, digest(m.get("delegation"))?);
            // Only the delegate the same link names for the kind.
            if !matches!(mode, Mode::Delegate(d)
                if d.principal == principal && d.delegation == delegation)
            {
                return Err(BAD);
            }
            Target::Delegate {
                principal,
                delegation,
            }
        };
        if targets.contains(&target) {
            return Err(BAD);
        }
        targets.push(target);
    }
    Ok(Latency { limit, targets })
}

impl Link {
    /// Read a link's canonical bytes.
    ///
    /// # Errors
    ///
    /// [`LinkRefusal`]; the link is refused whole.
    pub fn decode(bytes: &[u8]) -> Result<Link, LinkRefusal> {
        let v = crate::cbor::decode(bytes).map_err(|_| BAD)?;
        if crate::cbor::encode(&v) != bytes {
            return Err(BAD);
        }
        let m = exact(
            Some(&v),
            &["version", "tenant", "modes", "previous"],
            &["preset", "repository", "over", "latency"],
        )?;
        let version = match m.get("version") {
            Some(Value::Int(n)) if *n >= 1 => *n,
            _ => return Err(BAD),
        };
        let previous = match m.get("previous") {
            Some(Value::Null) => None,
            p => Some(digest(p)?),
        };
        // The first link, and only it, replaces none.
        if (version == 1) != previous.is_none() {
            return Err(BAD);
        }
        let preset = match m.get("preset") {
            None => None,
            p => {
                let p = exact(p, &["name", "version"], &[])?;
                // A label: what a link enforces is its own modes and limits, so
                // the version is checked and not kept.
                if !matches!(p.get("version"), Some(Value::Int(1 | 2))) {
                    return Err(BAD);
                }
                let word = p.get("name").and_then(Value::as_text).ok_or(BAD)?;
                Some(Preset::parse(word).ok_or(BAD)?)
            }
        };
        let scope = match (m.get("repository"), m.get("over")) {
            (None, None) => Scope::Tenant,
            (r, o) => Scope::Repository {
                repository: digest(r)?.to_hex(),
                over: digest(o)?,
            },
        };
        let mut modes = BTreeMap::new();
        for (kind, v) in m.get("modes").and_then(Value::as_map).ok_or(BAD)? {
            modes.insert(kind.clone(), mode(kind, v)?);
        }
        let mut limits = BTreeMap::new();
        if let Some(l) = m.get("latency") {
            for (kind, v) in l.as_map().filter(|l| !l.is_empty()).ok_or(BAD)? {
                kind_of(kind).ok_or(LinkRefusal::KindUnknown)?;
                let mode = modes.get(kind).ok_or(BAD)?;
                limits.insert(kind.clone(), latency(mode, v)?);
            }
        }
        Ok(Link {
            digest: Hash::of(bytes),
            version,
            tenant: name(m.get("tenant"))?,
            preset,
            modes,
            previous,
            scope,
            latency: limits,
        })
    }

    /// Whether this is exactly the tenant link a `policy.reset` writes: the
    /// `strict` preset, every kind the preset names given to the owner, and
    /// nothing else.
    pub fn is_strict_reset(&self) -> bool {
        self.scope == Scope::Tenant
            && self.preset == Some(Preset::Strict)
            && self.latency.is_empty()
            && self.modes.len() == KINDS.len() - NOT_IN_PRESETS.len()
            && !NOT_IN_PRESETS.iter().any(|k| self.modes.contains_key(*k))
            && self.modes.values().all(|m| *m == Mode::Owner)
    }

    /// The tenant link an override was confirmed over.
    pub fn over(&self) -> Option<&Hash> {
        match &self.scope {
            Scope::Tenant => None,
            Scope::Repository { over, .. } => Some(over),
        }
    }
}

/// The links in force where a new link lands.
#[derive(Debug, Clone, Default)]
pub struct Standing<'a> {
    /// The tenant link, unless there is none yet.
    pub tenant: Option<&'a Link>,
    /// For a new tenant link, each repository's last override; for a new
    /// override, the same repository's previous one. One bound to another
    /// tenant link than `tenant` is not in force and is not read.
    pub overrides: Vec<&'a Link>,
}

fn map<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Map(
        members
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn one(key: &str, v: Value) -> Value {
    map([(key, v)])
}

fn cap(cap: Option<u32>) -> Value {
    cap.map_or(Value::Null, |n| Value::Int(i64::from(n)))
}

fn from_to(from: Value, to: Value) -> Value {
    map([("from", from), ("to", to)])
}

/// An item's scope, in the order the record sorts them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Where {
    Tenant,
    Repository(String),
    LeftBehind(String),
}

impl Where {
    fn to_value(&self) -> Value {
        match self {
            Where::Tenant => Value::text("tenant"),
            Where::Repository(id) => one("repository", Value::text(id.clone())),
            Where::LeftBehind(id) => one("left_behind", Value::text(id.clone())),
        }
    }
}

/// What a change gives up, keyed by scope, kind and the change's one tag, so
/// the record's order is the map's.
type Items = BTreeMap<(Where, &'static str, &'static str), Value>;

/// The mode and the latency entry of `kind` under an override and a tenant
/// link: the override's when it names one, else the tenant's.
fn in_force<'a>(
    kind: &str,
    over: Option<&'a Link>,
    tenant: Option<&'a Link>,
) -> (&'a Mode, Option<&'a Latency>) {
    let links = [over, tenant];
    let mode = links
        .iter()
        .flatten()
        .find_map(|l| l.modes.get(kind))
        .unwrap_or(&Mode::Owner);
    let latency = links.iter().flatten().find_map(|l| l.latency.get(kind));
    (mode, latency)
}

/// Add what `kind` gives up in `at` going from one state to the other.
fn compare(
    items: &mut Items,
    at: &Where,
    kind: &'static str,
    from: (&Mode, Option<&Latency>),
    to: (&Mode, Option<&Latency>),
) {
    let mut add = |tag: &'static str, v: Value| {
        items.insert((at.clone(), kind, tag), v);
    };
    let replaced = matches!((from.0, to.0), (Mode::Delegate(a), Mode::Delegate(b))
        if a.principal != b.principal || a.delegation != b.delegation);
    if to.0.rank() > from.0.rank() || replaced {
        add("mode", from_to(from.0.disclosed(), to.0.disclosed()));
    } else if let (Mode::Delegate(a), Mode::Delegate(b)) = (from.0, to.0) {
        if a.cap.is_some_and(|was| b.cap.is_none_or(|is| is > was)) {
            add("cap", from_to(cap(a.cap), cap(b.cap)));
        }
        if a.distinct && !b.distinct {
            add("distinct_dropped", Value::Bool(true));
        }
        if a.critical && !b.critical {
            add("critical_dropped", Value::Bool(true));
        }
    }
    if let Some(was) = from.1
        && was.loosened_by(to.1)
    {
        let to = to.1.map_or(Value::Null, Latency::to_value);
        add("latency", from_to(was.to_value(), to));
    }
}

/// The disclosure record of the change that puts `new` in force over
/// `standing`: its canonical bytes, or `None` when the change gives nothing
/// up. The act that confirms a loosening change carries the BLAKE3-256 digest
/// of these bytes.
pub fn disclosure(standing: &Standing<'_>, new: &Link) -> Option<Vec<u8>> {
    let tenant = standing.tenant;
    let current: Vec<(&str, &Link)> = standing
        .overrides
        .iter()
        .filter(|o| tenant.is_some_and(|t| o.over() == Some(&t.digest)))
        .filter_map(|o| match &o.scope {
            Scope::Repository { repository, .. } => Some((repository.as_str(), *o)),
            Scope::Tenant => None,
        })
        .collect();
    let mut items = Items::new();
    let mut previous = vec![(
        "tenant",
        tenant.map_or(Value::Null, |t| Value::text(t.digest.to_hex())),
    )];
    let (at, declared) = match &new.scope {
        Scope::Tenant => {
            for (kind, ..) in &KINDS {
                compare(
                    &mut items,
                    &Where::Tenant,
                    kind,
                    in_force(kind, None, tenant),
                    in_force(kind, None, Some(new)),
                );
                for (id, over) in &current {
                    if over.modes.contains_key(*kind) {
                        compare(
                            &mut items,
                            &Where::LeftBehind((*id).to_string()),
                            kind,
                            in_force(kind, Some(over), tenant),
                            in_force(kind, None, Some(new)),
                        );
                    }
                }
            }
            (Where::Tenant, tenant.and_then(|t| t.preset))
        }
        Scope::Repository { repository, .. } => {
            let over = current
                .iter()
                .find(|(id, _)| id == repository)
                .map(|(_, o)| *o);
            let at = Where::Repository(repository.clone());
            for (kind, ..) in &KINDS {
                if new.modes.contains_key(*kind)
                    || over.is_some_and(|o| o.modes.contains_key(*kind))
                {
                    compare(
                        &mut items,
                        &at,
                        kind,
                        in_force(kind, over, tenant),
                        in_force(kind, Some(new), tenant),
                    );
                }
            }
            previous.push((
                "override",
                map([
                    ("repository", Value::text(repository.clone())),
                    (
                        "digest",
                        over.map_or(Value::Null, |o| Value::text(o.digest.to_hex())),
                    ),
                ]),
            ));
            (at, over.or(tenant).and_then(|l| l.preset))
        }
    };
    if let Some(to) = new.preset {
        let from = declared.unwrap_or(Preset::Strict);
        for kind in KINDS.iter().filter(|k| to.rank(k) > from.rank(k)) {
            items.insert(
                (at.clone(), kind.0, "preset"),
                from_to(Value::text(from.word()), Value::text(to.word())),
            );
        }
    }
    if items.is_empty() {
        return None;
    }
    let items = items
        .into_iter()
        .map(|((at, kind, tag), v)| {
            map([
                ("scope", at.to_value()),
                ("kind", Value::text(kind)),
                ("change", one(tag, v)),
            ])
        })
        .collect();
    let previous = Value::Map(
        previous
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    );
    Some(crate::cbor::encode(&map([
        ("form", Value::text(DISCLOSURE_FORM)),
        ("tenant", Value::text(new.tenant.clone())),
        ("previous", previous),
        ("policy", Value::text(new.digest.to_hex())),
        ("items", Value::Array(items)),
    ])))
}
