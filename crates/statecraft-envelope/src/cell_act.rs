//! An owner act from the cell, judged by a credential the caller pins
//! (statecraft-cli spec 172 sections 3.3 to 3.5).
//!
//! [`crate::human_act::check`] trusts the issuer root a host pins, and the
//! credential key the record carries under it. Here the issuer decides
//! nothing: [`verify`] admits an act only by its raw passkey assertion under
//! the pinned credential the assertion names, and only when the act's kind,
//! decision and subject are the ones the caller computed for its reason. The
//! record's own key is compared with the pinned one and never used.
//!
//! A delegated act (section 3.6) admits nothing here.
//!
//! Pure, like the rest of this crate: no file, clock, entropy or network.

use std::collections::{BTreeMap, BTreeSet};

use crate::human_act::{self, Act, Record};
use crate::passkey::{self, Alg, CoseKey, Credential};
use crate::reference::GitOid;
use crate::value::Value;

/// The most credentials a policy pins.
pub const MAX_CREDENTIALS: usize = 16;

/// One pinned owner credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    /// The owner's rauthy subject.
    pub owner: String,
    /// The credential id and its COSE key, as the owner copied them.
    pub credential: Credential,
}

/// What a policy pins under `cellActs` (section 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    /// The cell's origin, which is also the relying party.
    pub cell: String,
    /// The platform `RepositoryId` the project maps to.
    pub repository: String,
    /// The statecraft-cli release whose verifier a gate runs.
    pub verifier: String,
    /// The owners' credentials.
    pub credentials: Vec<Pinned>,
    /// The version 3 root set's SHA-256, lowercase hex, when pinned.
    pub root_set: Option<String>,
    /// Whether a delegated act may be admitted at all.
    pub delegated: bool,
}

/// Whether `s` is 64 lowercase hexadecimal digits.
pub fn is_digest(s: &str) -> bool {
    is_hex(s, 64)
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Read `<format>:<oid>`, a git object id with its object format: `sha1` and
/// 40 lowercase hexadecimal digits, or `sha256` and 64.
pub fn git_oid(s: &str) -> Option<GitOid> {
    let (format, oid) = s.split_once(':')?;
    let len = match format {
        "sha1" => 40,
        "sha256" => 64,
        _ => return None,
    };
    is_hex(oid, len).then(|| GitOid {
        format: format.to_string(),
        oid: oid.to_string(),
    })
}

/// Whether `s` is an https origin: a lowercase host, no path, query, fragment
/// or userinfo, and no default port.
fn is_origin(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let (host, port) = match rest.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    let host_ok = !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    let port_ok = port.is_none_or(|p| {
        !p.starts_with('0')
            && p.bytes().all(|b| b.is_ascii_digit())
            && p.parse::<u16>().is_ok_and(|n| n != 443)
    });
    host_ok && port_ok
}

/// Whether `s` is an exact release version: three numbers without a leading
/// zero.
fn is_release(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            (1..=9).contains(&p.len())
                && p.bytes().all(|b| b.is_ascii_digit())
                && (*p == "0" || !p.starts_with('0'))
        })
}

fn cose_number(alg: Alg) -> i64 {
    match alg {
        Alg::Es256 => -7,
        Alg::EdDsa => -8,
        Alg::Ps256 => -37,
        Alg::Rs256 => -257,
    }
}

/// `obj`'s members when they are exactly `required` and any of `optional`.
fn members<'v>(
    v: &'v serde_json::Value,
    what: &str,
    required: &[&str],
    optional: &[&str],
) -> Result<&'v serde_json::Map<String, serde_json::Value>, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{what} is not an object"))?;
    if let Some(k) = required.iter().find(|k| !m.contains_key(**k)) {
        return Err(format!("{what} has no {k}"));
    }
    if let Some(k) = m
        .keys()
        .find(|k| !required.contains(&k.as_str()) && !optional.contains(&k.as_str()))
    {
        return Err(format!("{what} has the unknown member {k}"));
    }
    Ok(m)
}

impl Pins {
    /// Read a policy's `cellActs` object. Anything that is not exactly
    /// section 3.3's form is refused.
    ///
    /// # Errors
    ///
    /// What is wrong, in words.
    pub fn parse(v: &serde_json::Value) -> Result<Pins, String> {
        let m = members(
            v,
            "cellActs",
            &["cell", "repository", "verifier", "credentials"],
            &["rootSet", "delegated"],
        )?;
        let text = |k: &str, ok: fn(&str) -> bool, form: &str| {
            m[k].as_str()
                .filter(|s| ok(s))
                .map(str::to_string)
                .ok_or_else(|| format!("cellActs {k} is not {form}"))
        };
        let cell = text(
            "cell",
            is_origin,
            "an https origin with no path and no default port",
        )?;
        let repository = text(
            "repository",
            is_digest,
            "a RepositoryId of 64 lowercase hex digits",
        )?;
        let verifier = text("verifier", is_release, "an exact release version")?;
        let root_set = match m.get("rootSet") {
            None => None,
            Some(v) => Some(
                v.as_str()
                    .and_then(|s| s.strip_prefix("sha256:"))
                    .filter(|s| is_digest(s))
                    .map(str::to_string)
                    .ok_or("cellActs rootSet is not sha256: and 64 lowercase hex digits")?,
            ),
        };
        let delegated = match m.get("delegated") {
            None => false,
            Some(serde_json::Value::Bool(true)) => true,
            Some(_) => return Err("cellActs delegated is not true".into()),
        };
        if delegated && root_set.is_none() {
            return Err("cellActs declares delegated without rootSet".into());
        }
        let list = m["credentials"]
            .as_array()
            .filter(|l| (1..=MAX_CREDENTIALS).contains(&l.len()))
            .ok_or("cellActs credentials is not a list of 1 to 16 entries")?;
        let mut credentials = Vec::new();
        let mut ids = BTreeSet::new();
        let mut owners: BTreeMap<String, usize> = BTreeMap::new();
        for entry in list {
            let pinned = Pinned::parse(entry)?;
            if !ids.insert(pinned.credential.id.clone()) {
                return Err("cellActs credentials repeats a credential id".into());
            }
            *owners.entry(pinned.owner.clone()).or_default() += 1;
            credentials.push(pinned);
        }
        if let Some((owner, _)) = owners.iter().find(|(_, n)| **n < 2) {
            return Err(format!(
                "cellActs credentials names the owner {owner} once; every owner needs two"
            ));
        }
        Ok(Pins {
            cell,
            repository,
            verifier,
            credentials,
            root_set,
            delegated,
        })
    }
}

impl Pinned {
    fn parse(v: &serde_json::Value) -> Result<Pinned, String> {
        let what = "a cellActs credential";
        let m = members(v, what, &["owner", "id", "alg", "key"], &[])?;
        let owner = m["owner"]
            .as_str()
            .filter(|s| (1..=256).contains(&s.len()) && !s.chars().any(char::is_control))
            .ok_or_else(|| format!("{what}'s owner is not a subject"))?;
        let bytes = |k: &str| {
            m[k].as_str()
                .and_then(passkey::from_b64url)
                .filter(|b| !b.is_empty())
                .ok_or_else(|| format!("{what}'s {k} is not unpadded base64url"))
        };
        let (id, cose_key) = (bytes("id")?, bytes("key")?);
        let key = CoseKey::parse(&cose_key)
            .map_err(|r| format!("{what}'s key is not a COSE public key: {}", r.word()))?;
        if m["alg"].as_i64() != Some(cose_number(key.alg)) {
            return Err(format!("{what}'s alg is not its key's"));
        }
        Ok(Pinned {
            owner: owner.to_string(),
            credential: Credential { id, cose_key },
        })
    }
}

/// The reason a gate needs the owner for, with the subject values the gate
/// computed itself (section 3.5). Every digest is 64 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// A ratification: the spec and the SHA-256 of its `spec.md` at the merge
    /// base.
    Ratification {
        /// The spec id.
        spec: String,
        /// The digest.
        digest: String,
    },
    /// A move to complete: the spec and the SHA-256 of its `spec.md` at the
    /// head.
    Completion {
        /// The spec id.
        spec: String,
        /// The digest.
        digest: String,
    },
    /// An authority change: the head's git tree.
    AuthorityChange {
        /// The tree.
        tree: GitOid,
    },
    /// Findings not all answered.
    UnansweredFindings {
        /// The head's git tree.
        tree: GitOid,
        /// The base branch's name.
        base: String,
        /// The change's content digest (spec 169 section 3.3).
        content: String,
        /// The SHA-256 of the review verdict record read for the head.
        verdict: String,
        /// The SHA-256 of that record's findings member.
        findings: String,
    },
}

/// An act that admits a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted {
    /// The id of the pinned credential whose assertion verified.
    pub credential: Vec<u8>,
    /// For a ratification, the commit the act names. Whether it is on the
    /// base branch is the caller's to check: this crate reads no repository.
    pub head: Option<String>,
    /// Whether an exception was taken on another tree and admits this one
    /// because its content and findings are unchanged.
    pub carried: bool,
}

/// The first check that fails: its word and what was seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The platform's word for the check.
    pub word: &'static str,
    /// The words for a reader.
    pub detail: String,
}

fn refused(word: &'static str, detail: impl Into<String>) -> Refused {
    Refused {
        word,
        detail: detail.into(),
    }
}

/// The word for an act that verifies and is not for this reason.
pub const NOT_BINDING: &str = "act-not-binding";

/// The word for a delegated act whose rules are not all built.
pub const NOT_ADMITTED: &str = "delegation-not-admitted";

/// Whether `record` holds an owner act that admits `reason` under `pins`.
///
/// # Errors
///
/// [`Refused`], naming the first check that fails.
pub fn verify(
    act: &Act,
    record: &Record,
    pins: &Pins,
    reason: &Reason,
) -> Result<Admitted, Refused> {
    let claim =
        human_act::unsigned_claim(act, record).map_err(|r| refused(r.word(), format!("{r:?}")))?;
    match claim.get("assurance").and_then(Value::as_text) {
        Some("passkey") => {}
        Some("delegate") => {
            return Err(refused(
                NOT_ADMITTED,
                "a delegate took this act, and no delegated act is admitted",
            ));
        }
        other => {
            return Err(refused(
                "assertion-required",
                format!(
                    "the record's assurance is {}, not passkey",
                    other.unwrap_or("absent")
                ),
            ));
        }
    }
    if act.cell != pins.cell {
        return Err(refused(
            "client-data-mismatch",
            "the act was taken at another cell than the pinned one",
        ));
    }
    let (assertion, carried_key) = human_act::passkey_members(&claim).ok_or_else(|| {
        refused(
            "signature-invalid",
            "the claim's passkey members do not read",
        )
    })?;
    let unknown = |detail: &str| refused("credential-unknown", detail);
    let pinned = pins
        .credentials
        .iter()
        .find(|p| p.credential.id == assertion.credential_id)
        .ok_or_else(|| unknown("the assertion names a credential the policy does not pin"))?;
    if carried_key != pinned.credential {
        return Err(unknown(
            "the record carries another key than the one pinned for that credential",
        ));
    }
    if act.sub != pinned.owner {
        return Err(unknown("the credential is pinned to another owner"));
    }
    passkey::verify(
        &passkey::challenge(&act.bytes),
        &pins.cell,
        &assertion,
        Some(&pinned.credential),
        None,
    )
    .map_err(|r| refused(r.word(), "the assertion does not verify"))?;
    let (head, carried) = binds(act, pins, reason)?;
    Ok(Admitted {
        credential: pinned.credential.id.clone(),
        head,
        carried,
    })
}

/// Whether `v` is the map of exactly these text members.
fn is_map(v: Option<&Value>, want: &[(&str, &str)]) -> bool {
    v.and_then(Value::as_map).is_some_and(|m| {
        m.len() == want.len()
            && want
                .iter()
                .all(|(k, w)| m.get(*k).and_then(Value::as_text) == Some(*w))
    })
}

/// Section 3.5's row for `reason`: the kind, the decision and the subject.
fn binds(act: &Act, pins: &Pins, reason: &Reason) -> Result<(Option<String>, bool), Refused> {
    let not = |detail: String| refused(NOT_BINDING, detail);
    let (kind, decision, names): (_, _, &[&str]) = match reason {
        Reason::Ratification { .. } => (
            "spec.ratify",
            "approved",
            &["repository", "spec", "head", "digest"],
        ),
        Reason::Completion { .. } => (
            "spec.complete",
            "complete",
            &["repository", "spec", "digest", "verification"],
        ),
        Reason::AuthorityChange { .. } => {
            ("repository.authority", "accept", &["repository", "tree"])
        }
        Reason::UnansweredFindings { .. } => (
            "review.exception",
            "accept",
            &["repository", "tree", "content", "verdict", "findings"],
        ),
    };
    if act.kind != kind {
        return Err(not(format!("the act is a {}, not a {kind}", act.kind)));
    }
    if act.decision != Value::text(decision) {
        return Err(not(format!("the act's decision is not {decision}")));
    }
    let subject = act
        .subject
        .as_map()
        .filter(|m| m.len() == names.len() && names.iter().all(|n| m.contains_key(*n)))
        .ok_or_else(|| not(format!("the subject is not a {kind}'s")))?;
    let same = |k: &str, want: &str| {
        if subject.get(k).and_then(Value::as_text) == Some(want) {
            Ok(())
        } else {
            Err(not(format!("the subject's {k} is not {want}")))
        }
    };
    let on_tree = |tree: &GitOid| {
        is_map(
            subject.get("tree"),
            &[("format", &tree.format), ("oid", &tree.oid)],
        )
    };
    same("repository", &pins.repository)?;
    match reason {
        Reason::Ratification { spec, digest } => {
            same("spec", spec)?;
            if !is_map(
                subject.get("digest"),
                &[("construction", "file-bytes-sha256"), ("value", digest)],
            ) {
                return Err(not(format!(
                    "the subject's digest is not file-bytes-sha256 {digest}"
                )));
            }
            let head = act
                .subject_text("head")
                .filter(|h| is_hex(h, 40) || is_hex(h, 64))
                .ok_or_else(|| not("the subject's head is not a commit id".into()))?;
            Ok((Some(head.to_string()), false))
        }
        Reason::Completion { spec, digest } => {
            same("spec", spec)?;
            same("digest", digest)?;
            if subject.get("verification") == Some(&Value::Null) {
                return Err(not("the subject names no verification".into()));
            }
            Ok((None, false))
        }
        Reason::AuthorityChange { tree } => {
            if !on_tree(tree) {
                return Err(not(format!("the subject's tree is not {}", tree.oid)));
            }
            Ok((None, false))
        }
        Reason::UnansweredFindings {
            tree,
            base,
            content,
            verdict,
            findings,
        } => {
            same("findings", findings)?;
            if on_tree(tree) {
                same("verdict", verdict)?;
                return Ok((None, false));
            }
            if !is_map(
                subject.get("content"),
                &[("base", base), ("digest", content)],
            ) {
                return Err(not(format!(
                    "the subject's tree is not {} and its content is not {content} on {base}",
                    tree.oid
                )));
            }
            Ok((None, true))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_has_no_path_default_port_userinfo_or_upper_case() {
        for ok in ["https://cell.example", "https://cell.example:8443"] {
            assert!(is_origin(ok), "{ok}");
        }
        for bad in [
            "http://cell.example",
            "https://cell.example/",
            "https://cell.example:443",
            "https://cell.example:",
            "https://cell.example:08",
            "https://cell.example:70000",
            "https://Cell.example",
            "https://a@cell.example",
            "https://cell..example",
            "https://",
        ] {
            assert!(!is_origin(bad), "{bad}");
        }
    }

    #[test]
    fn a_release_is_three_plain_numbers() {
        for ok in ["0.4.0", "10.20.30"] {
            assert!(is_release(ok), "{ok}");
        }
        for bad in ["0.4", "v0.4.0", "0.4.0-rc.1", "0.04.0", "0.4.0.1", ">0.4.0"] {
            assert!(!is_release(bad), "{bad}");
        }
    }

    #[test]
    fn a_tree_carries_its_format() {
        assert!(git_oid(&format!("sha1:{}", "a".repeat(40))).is_some());
        assert!(git_oid(&format!("sha256:{}", "a".repeat(64))).is_some());
        assert!(git_oid(&"a".repeat(40)).is_none());
        assert!(git_oid(&format!("sha256:{}", "a".repeat(40))).is_none());
        assert!(git_oid(&format!("sha1:{}", "A".repeat(40))).is_none());
    }
}
