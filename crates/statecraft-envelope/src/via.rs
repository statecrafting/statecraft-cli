//! The means of a delegated submission (spec 151; platform spec 019 B-2).
//!
//! A submission made under a delegation names the human as its submitting
//! party and the delegation as its means, in one typed top-level member,
//! `via`. It sits on a `revision.registered` body and a
//! `statecraft/artifact/v1` claim, and inside the optional `submitter` of a
//! `statecraft/policy-eval/v1` claim; never in an `extra` map. Its members are
//! spelled in camelCase, as platform spec 019 section 3.2 writes them.
//!
//! This module reads and writes the value; it decides nothing. The members
//! under `claimed`, and `branch`, are the host's statements, carried as
//! claimed: no admission check, dimension or refusal reads them (spec 151
//! section 3.3). The crate verifies no delegation chain (section 3.5).

use std::collections::BTreeMap;

use crate::Error;
use crate::attestation::Principal;
use crate::fact::FactEnvelope;
use crate::value::Value;

/// The member's key, wherever it sits.
pub const VIA: &str = "via";
/// The `submitter` member of a `statecraft/policy-eval/v1` claim.
pub const SUBMITTER: &str = "submitter";
/// The one fact kind that carries `via`.
pub const REVISION_REGISTERED: &str = "revision.registered";

/// Where the delegated work ran: the Execution block of the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Execution {
    /// The repository.
    pub repository: String,
    /// The spec.
    pub spec: String,
    /// The run.
    pub run: String,
    /// The attempt.
    pub attempt: String,
    /// The branch prefix the delegation allows (`branchPrefix`).
    pub branch_prefix: String,
    /// The spec 127 host id.
    pub host: String,
    /// The host's enrolled key (`hostKey`).
    pub host_key: String,
}

/// What the host states and signs; the cell does not verify it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    /// The provider.
    pub provider: String,
    /// An opaque label the owner assigns, never a credential.
    pub account: String,
    /// The model, when stated: provenance only.
    pub model: Option<String>,
}

/// The `via` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Via {
    /// The delegation id.
    pub delegation: String,
    /// The digest of the chain as presented.
    pub chain: String,
    /// The Execution block.
    pub execution: Execution,
    /// The branch a registration request names; a registration's only, and claimed.
    pub branch: Option<String>,
    /// The host's claims.
    pub claimed: Claimed,
}

fn take_text(
    m: &mut BTreeMap<String, Value>,
    key: &str,
    what: &str,
    required: bool,
) -> Result<Option<String>, Error> {
    match m.remove(key) {
        None if required => Err(Error::Validation(format!("{what}.{key} is missing"))),
        None => Ok(None),
        Some(Value::Text(t)) if !t.is_empty() => Ok(Some(t)),
        Some(Value::Text(_)) => Err(Error::Validation(format!("{what}.{key} is empty"))),
        Some(_) => Err(Error::Validation(format!("{what}.{key} is not text"))),
    }
}

fn req(m: &mut BTreeMap<String, Value>, key: &str, what: &str) -> Result<String, Error> {
    Ok(take_text(m, key, what, true)?.expect("required"))
}

fn owned_map(v: &Value, what: &str) -> Result<BTreeMap<String, Value>, Error> {
    v.as_map()
        .cloned()
        .ok_or_else(|| Error::Validation(format!("{what} is not a map")))
}

fn no_rest(m: &BTreeMap<String, Value>, what: &str) -> Result<(), Error> {
    match m.keys().next() {
        None => Ok(()),
        Some(k) => Err(Error::Validation(format!(
            "{what} carries an unknown member {k:?}"
        ))),
    }
}

impl Execution {
    fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert("attempt".into(), Value::text(&self.attempt));
        m.insert("branchPrefix".into(), Value::text(&self.branch_prefix));
        m.insert("host".into(), Value::text(&self.host));
        m.insert("hostKey".into(), Value::text(&self.host_key));
        m.insert("repository".into(), Value::text(&self.repository));
        m.insert("run".into(), Value::text(&self.run));
        m.insert("spec".into(), Value::text(&self.spec));
        Value::Map(m)
    }

    fn from_value(v: &Value) -> Result<Self, Error> {
        const W: &str = "via.execution";
        let mut m = owned_map(v, W)?;
        let e = Execution {
            repository: req(&mut m, "repository", W)?,
            spec: req(&mut m, "spec", W)?,
            run: req(&mut m, "run", W)?,
            attempt: req(&mut m, "attempt", W)?,
            branch_prefix: req(&mut m, "branchPrefix", W)?,
            host: req(&mut m, "host", W)?,
            host_key: req(&mut m, "hostKey", W)?,
        };
        no_rest(&m, W)?;
        Ok(e)
    }
}

impl Claimed {
    fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert("account".into(), Value::text(&self.account));
        if let Some(model) = &self.model {
            m.insert("model".into(), Value::text(model));
        }
        m.insert("provider".into(), Value::text(&self.provider));
        Value::Map(m)
    }

    fn from_value(v: &Value) -> Result<Self, Error> {
        const W: &str = "via.claimed";
        let mut m = owned_map(v, W)?;
        let c = Claimed {
            provider: req(&mut m, "provider", W)?,
            account: req(&mut m, "account", W)?,
            model: take_text(&mut m, "model", W, false)?,
        };
        no_rest(&m, W)?;
        Ok(c)
    }
}

impl Via {
    /// The canonical value.
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        if let Some(b) = &self.branch {
            m.insert("branch".into(), Value::text(b));
        }
        m.insert("chain".into(), Value::text(&self.chain));
        m.insert("claimed".into(), self.claimed.to_value());
        m.insert("delegation".into(), Value::text(&self.delegation));
        m.insert("execution".into(), self.execution.to_value());
        Value::Map(m)
    }

    /// Decode the whole value; a missing, mistyped or unknown member is refused.
    pub fn from_value(v: &Value) -> Result<Self, Error> {
        const W: &str = "via";
        let mut m = owned_map(v, W)?;
        let execution = Execution::from_value(
            &m.remove("execution")
                .ok_or_else(|| Error::Validation("via.execution is missing".into()))?,
        )?;
        let claimed = Claimed::from_value(
            &m.remove("claimed")
                .ok_or_else(|| Error::Validation("via.claimed is missing".into()))?,
        )?;
        let via = Via {
            delegation: req(&mut m, "delegation", W)?,
            chain: req(&mut m, "chain", W)?,
            execution,
            branch: take_text(&mut m, "branch", W, false)?,
            claimed,
        };
        no_rest(&m, W)?;
        Ok(via)
    }

    fn refuse_branch(&self, on: &str) -> Result<(), Error> {
        if self.branch.is_some() {
            return Err(Error::Validation(format!(
                "via.branch is a registration's only and cannot sit on {on}"
            )));
        }
        Ok(())
    }
}

fn read_member(m: &BTreeMap<String, Value>) -> Result<Option<Via>, Error> {
    m.get(VIA).map(Via::from_value).transpose()
}

fn refuse_present(m: &BTreeMap<String, Value>, on: &str) -> Result<(), Error> {
    if m.contains_key(VIA) {
        return Err(Error::Validation(format!("{on} already carries via")));
    }
    Ok(())
}

/// The `via` of a `revision.registered` fact, when it carries one.
pub fn registration_via(fact: &FactEnvelope) -> Result<Option<Via>, Error> {
    if fact.kind != REVISION_REGISTERED {
        return Err(Error::Validation(format!(
            "a {:?} fact carries no via",
            fact.kind
        )));
    }
    read_member(&fact.body)
}

/// Write `via` into a `revision.registered` body as a typed top-level member.
pub fn with_registration_via(mut fact: FactEnvelope, via: &Via) -> Result<FactEnvelope, Error> {
    registration_via(&fact)?;
    refuse_present(&fact.body, "the revision.registered body")?;
    fact.body.insert(VIA.into(), via.to_value());
    crate::attestation::refuse_historical_principal(&Value::Map(fact.body.clone()))?;
    Ok(fact)
}

/// The `via` of a `statecraft/artifact/v1` claim, when it carries one.
pub fn artifact_via(claim: &Value) -> Result<Option<Via>, Error> {
    let m = claim
        .as_map()
        .ok_or_else(|| Error::Validation("claim is not a map".into()))?;
    let via = read_member(m)?;
    if let Some(v) = &via {
        v.refuse_branch("an artifact claim")?;
    }
    Ok(via)
}

/// The `via` of a decision's claim, when a delegation made it (spec 190
/// section 3.2). It is a typed top-level member: one inside `extra`, or one
/// carrying `branch`, is refused.
pub fn decision_via(claim: &Value) -> Result<Option<Via>, Error> {
    let m = claim
        .as_map()
        .ok_or_else(|| Error::Validation("claim is not a map".into()))?;
    if m.get("extra")
        .and_then(Value::as_map)
        .is_some_and(|x| x.contains_key(VIA))
    {
        return Err(Error::Validation(
            "a decision claim carries it in extra: via is a top-level member".into(),
        ));
    }
    let via = read_member(m)?;
    if let Some(v) = &via {
        v.refuse_branch("a decision claim")?;
    }
    Ok(via)
}

/// Write `via` into a `statecraft/artifact/v1` claim as a typed top-level member.
pub fn with_artifact_via(claim: Value, via: &Via) -> Result<Value, Error> {
    artifact_via(&claim)?;
    via.refuse_branch("an artifact claim")?;
    let Value::Map(mut m) = claim else {
        unreachable!("artifact_via refused a non-map")
    };
    refuse_present(&m, "the artifact claim")?;
    m.insert(VIA.into(), via.to_value());
    let claim = Value::Map(m);
    crate::attestation::refuse_historical_principal(&claim)?;
    Ok(claim)
}

/// The `submitter` of a `statecraft/policy-eval/v1` claim: who submitted, and
/// by what means when a delegation did. Its `via` is the evaluated
/// submission's, so it may carry the registration's `branch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submitter {
    principal: Principal,
    via: Option<Via>,
}

impl Submitter {
    /// Build one to write. A principal of a historical kind (`agent`, `org`) is refused.
    pub fn new(principal: Principal, via: Option<Via>) -> Result<Self, Error> {
        principal.refuse_historical()?;
        Ok(Submitter { principal, via })
    }

    /// The submitting party.
    pub fn principal(&self) -> &Principal {
        &self.principal
    }

    /// The means, when a delegation was one.
    pub fn via(&self) -> Option<&Via> {
        self.via.as_ref()
    }

    /// The canonical value.
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::new();
        m.insert("principal".into(), self.principal.to_value());
        if let Some(v) = &self.via {
            m.insert(VIA.into(), v.to_value());
        }
        Value::Map(m)
    }

    /// Decode; a missing, malformed or unknown member is refused, and so is
    /// a principal of a historical kind (`agent`, `org`).
    pub fn from_value(v: &Value) -> Result<Self, Error> {
        const W: &str = "submitter";
        let mut m = owned_map(v, W)?;
        let principal = Principal::from_value(
            &m.remove("principal")
                .ok_or_else(|| Error::Validation("submitter.principal is missing".into()))?,
        )?;
        let via = m.remove(VIA).as_ref().map(Via::from_value).transpose()?;
        no_rest(&m, W)?;
        // No claim before spec 151 carried a submitter, so refusing the
        // historical kinds here changes no existing record's reading, and a
        // decoded submitter can never be written back as a new `agent` or `org`.
        Submitter::new(principal, via)
    }
}

/// The `submitter` of a `statecraft/policy-eval/v1` claim, when it carries one.
pub fn policy_eval_submitter(claim: &Value) -> Result<Option<Submitter>, Error> {
    claim
        .as_map()
        .ok_or_else(|| Error::Validation("claim is not a map".into()))?
        .get(SUBMITTER)
        .map(Submitter::from_value)
        .transpose()
}
