//! The two `delegation.*` facts of the `platform` scope, as the offline
//! reader reads them (spec 153 section 3.5; platform spec 019 B-1).
//!
//! `delegation.granted { id, tenantId, sub, role, repositories, operations,
//! notAfter, actRef }` and `delegation.revoked { id, by, reason }`, spelled in
//! camelCase, with `repositories` a non-empty list of `{ repository, specs }`
//! and each `specs` the text `"any"` or a non-empty list of spec ids. A body
//! member this reader does not know is kept, never refused, as every fact's
//! is.
//!
//! This module decodes the two bodies and registers them in the fact
//! registry; it decides nothing about a submission. No member of a grant is
//! checked against what was submitted under it (section 3.5 rule 4), and no
//! delegation chain is verified here or anywhere in this crate.

use std::collections::BTreeMap;

use crate::Error;
use crate::attestation::Principal;
use crate::fact::{FactEnvelope, FactValidator};
use crate::hash::Hash;
use crate::value::Value;

/// The grant's fact kind.
pub const DELEGATION_GRANTED: &str = "delegation.granted";
/// The revocation's fact kind.
pub const DELEGATION_REVOKED: &str = "delegation.revoked";
/// The one version of either kind.
pub const DELEGATION_FACT_V: u32 = 1;
/// The scope both are appended in, and the only one.
pub const PLATFORM_SCOPE: &str = "platform";

fn bad(why: impl Into<String>) -> Error {
    Error::Validation(why.into())
}

fn text<'a>(m: &'a BTreeMap<String, Value>, k: &str, what: &str) -> Result<&'a str, Error> {
    match m.get(k).and_then(Value::as_text) {
        Some(t) if !t.is_empty() => Ok(t),
        _ => Err(bad(format!("{what}.{k} is missing or not text"))),
    }
}

/// A lowercase hex hash, as the platform writes a delegation id.
fn hex_hash<'a>(m: &'a BTreeMap<String, Value>, k: &str, what: &str) -> Result<&'a str, Error> {
    let t = text(m, k, what)?;
    match Hash::from_hex(t) {
        Ok(h) if h.to_hex() == t => Ok(t),
        _ => Err(bad(format!("{what}.{k} is not a lowercase hex hash"))),
    }
}

fn texts(v: Option<&Value>, what: &str) -> Result<Vec<String>, Error> {
    let items = v
        .and_then(Value::as_array)
        .ok_or_else(|| bad(format!("{what} is not a list")))?;
    if items.is_empty() {
        return Err(bad(format!("{what} is empty")));
    }
    items
        .iter()
        .map(|i| match i.as_text() {
            Some(t) if !t.is_empty() => Ok(t.to_string()),
            _ => Err(bad(format!("{what} holds an item that is not text"))),
        })
        .collect()
}

/// Which specs one repository of a grant reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecReach {
    /// `"any"`.
    Any,
    /// The listed spec ids.
    Listed(Vec<String>),
}

/// A `delegation.granted` body, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegationGranted {
    /// The delegation id, in lowercase hex.
    pub id: String,
    /// The tenant.
    pub tenant_id: String,
    /// The human who granted it.
    pub sub: String,
    /// The role the grant relies on.
    pub role: String,
    /// Each repository it reaches, and which of its specs.
    pub repositories: Vec<(String, SpecReach)>,
    /// The operations it allows.
    pub operations: Vec<String>,
    /// Milliseconds after which it no longer authorizes.
    pub not_after: i64,
    /// The grant act's `HumanActRef`: its act and attestation, in hex.
    pub act_ref: (String, String),
}

/// A `delegation.revoked` body, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegationRevoked {
    /// The delegation id, in lowercase hex.
    pub id: String,
    /// Who revoked it.
    pub by: Principal,
    /// Why, as recorded.
    pub reason: String,
}

fn kind_and_version(f: &FactEnvelope, kind: &str) -> Result<(), Error> {
    if f.kind != kind || f.v != DELEGATION_FACT_V {
        return Err(bad(format!("not a {kind} v{DELEGATION_FACT_V} fact")));
    }
    Ok(())
}

impl DelegationGranted {
    /// Read a grant's body; unknown members are kept and ignored.
    pub fn from_fact(f: &FactEnvelope) -> Result<Self, Error> {
        kind_and_version(f, DELEGATION_GRANTED)?;
        Self::from_body(&f.body)
    }

    fn from_body(b: &BTreeMap<String, Value>) -> Result<Self, Error> {
        const W: &str = "delegation.granted";
        let id = hex_hash(b, "id", W)?.to_string();
        let entries = b
            .get("repositories")
            .and_then(Value::as_array)
            .ok_or_else(|| bad(format!("{W}.repositories is not a list")))?;
        if entries.is_empty() {
            return Err(bad(format!("{W}.repositories is empty")));
        }
        let mut repositories = Vec::new();
        for e in entries {
            let m = e
                .as_map()
                .ok_or_else(|| bad(format!("a {W}.repositories entry is not a map")))?;
            let repository = text(m, "repository", "repositories")?.to_string();
            let specs = match m.get("specs") {
                Some(v) if v.as_text() == Some("any") => SpecReach::Any,
                v => SpecReach::Listed(texts(v, "repositories.specs")?),
            };
            repositories.push((repository, specs));
        }
        let not_after = match b.get("notAfter") {
            Some(Value::Int(n)) if *n >= 0 => *n,
            _ => return Err(bad(format!("{W}.notAfter is not a non-negative integer"))),
        };
        let act_ref = b
            .get("actRef")
            .and_then(Value::as_map)
            .ok_or_else(|| bad(format!("{W}.actRef is not a map")))?;
        let act = hex_hash(act_ref, "act", "actRef")?.to_string();
        let attestation = hex_hash(act_ref, "attestation", "actRef")?.to_string();
        if act != id {
            return Err(bad(format!("{W}.id is not its grant act's id")));
        }
        Ok(DelegationGranted {
            id,
            tenant_id: text(b, "tenantId", W)?.to_string(),
            sub: text(b, "sub", W)?.to_string(),
            role: text(b, "role", W)?.to_string(),
            repositories,
            operations: texts(b.get("operations"), "delegation.granted.operations")?,
            not_after,
            act_ref: (act, attestation),
        })
    }
}

impl DelegationRevoked {
    /// Read a revocation's body; unknown members are kept and ignored.
    pub fn from_fact(f: &FactEnvelope) -> Result<Self, Error> {
        kind_and_version(f, DELEGATION_REVOKED)?;
        Self::from_body(&f.body)
    }

    fn from_body(b: &BTreeMap<String, Value>) -> Result<Self, Error> {
        const W: &str = "delegation.revoked";
        Ok(DelegationRevoked {
            id: hex_hash(b, "id", W)?.to_string(),
            by: Principal::from_value(
                b.get("by")
                    .ok_or_else(|| bad(format!("{W}.by is missing")))?,
            )?,
            reason: text(b, "reason", W)?.to_string(),
        })
    }
}

/// A `delegation.*` fact, read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DelegationFact {
    /// A grant.
    Granted(DelegationGranted),
    /// A revocation.
    Revoked(DelegationRevoked),
}

impl DelegationFact {
    /// Read `f`: `Ok(None)` for a fact of any other kind, an error for a
    /// `delegation.*` fact whose body does not read.
    pub fn read(f: &FactEnvelope) -> Result<Option<Self>, Error> {
        Ok(match f.kind.as_str() {
            DELEGATION_GRANTED => Some(DelegationFact::Granted(DelegationGranted::from_fact(f)?)),
            DELEGATION_REVOKED => Some(DelegationFact::Revoked(DelegationRevoked::from_fact(f)?)),
            _ => None,
        })
    }

    /// The delegation it is about.
    pub fn id(&self) -> &str {
        match self {
            DelegationFact::Granted(g) => &g.id,
            DelegationFact::Revoked(r) => &r.id,
        }
    }
}

/// The registry's validator for both kinds.
pub(crate) struct Validator(pub(crate) &'static str);

impl FactValidator for Validator {
    fn validate(&self, v: u32, body: &BTreeMap<String, Value>) -> Result<(), Error> {
        if v != DELEGATION_FACT_V {
            return Err(bad(format!("version {v} is not {DELEGATION_FACT_V}")));
        }
        if self.0 == DELEGATION_GRANTED {
            DelegationGranted::from_body(body).map(|_| ())
        } else {
            DelegationRevoked::from_body(body).map(|_| ())
        }
    }
}
