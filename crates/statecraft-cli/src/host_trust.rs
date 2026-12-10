//! The two host kinds of `trust issuer-sign` and `trust issuer-verify`:
//! `host-enrolment` and `host-revocation` (spec 127 section 3.5, amending
//! spec 036 sections 3.3 and 3.4).
//!
//! Every rule of spec 036 section 3.3 holds: the request is decoded
//! strictly, its public fields and digest are reported, and the seed is read
//! only after `--confirm` names that exact digest. Two things differ from the
//! issuer kinds. A host has no `identity.created` fact, so no `--identity` is
//! taken. And the history a host kind is checked against may be a root set of
//! version 3, which is where host enrolments live.

use serde_json::{Value, json};
use statecraft_envelope::Error as EnvelopeError;
use statecraft_envelope::dimensions::IssuerTrust;
use statecraft_envelope::hash::{Hash, KeyId};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::host::{
    HostDetachedSignature, HostPayload, HostRecordKind, SCOPE_HOST, verify_host_detached,
};
use statecraft_envelope::issuer::{
    OwnerRootPublic, RootSetDocument, RootSetPin, VerifiedRootSet, admit_pinned, strict_hash,
};
use statecraft_envelope::value::PORTABLE_MAX;

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};
use crate::trust::{
    ISSUER_SIGN_USAGE, ISSUER_VERIFY_USAGE, Opts, Outcome, envelope_refusal, failed, hlc_json,
    number, read_input, refused,
};

/// The decoded public fields, in this product's key convention.
fn fields(p: &HostPayload) -> Value {
    match p {
        HostPayload::Enrolment(e) => {
            let mut m = json!({
                "hostId": e.host_id,
                "publicKey": hex::encode(e.public_key.0),
                "keyId": e.public_key.id().0.to_hex(),
                "scope": SCOPE_HOST,
                "notBefore": hlc_json(e.not_before),
            });
            if let Some(na) = e.not_after {
                m["notAfter"] = hlc_json(na);
            }
            m
        }
        HostPayload::Revocation(r) => json!({
            "hostId": r.host_id,
            "key": r.key.0.to_hex(),
            "since": hlc_json(r.since),
            "reason": r.reason,
        }),
    }
}

fn describe(kind: HostRecordKind, root: &KeyId, digest: &Hash, p: &HostPayload) -> String {
    let mut s = format!(
        "kind: {}\nroot key id: {}\npayload digest: {}\n",
        kind.word(),
        root.0.to_hex(),
        digest.to_hex()
    );
    if let Some(m) = fields(p).as_object() {
        for (k, v) in m {
            s.push_str(&format!("{k}: {v}\n"));
        }
    }
    s
}

/// Read a pinned history for a host kind: a version 2 or version 3 root
/// set, verified whole. A legacy version 1 set proves nothing and is refused.
fn read_history(o: &Opts) -> Result<VerifiedRootSet, Answer<Value>> {
    let what = "--history-root-set";
    let bytes = read_input(&o.path("history-root-set").expect("given"), what)?;
    let verified = match RootSetDocument::parse(&bytes).map_err(|e| envelope_refusal(what, &e))? {
        RootSetDocument::V3(set) => set.verify(),
        RootSetDocument::V2(set) => set.verify(),
        RootSetDocument::LegacyV1(_) => {
            return Err(refused(
                ErrorKind::Validation,
                format!("{what}: a legacy version 1 root set authorizes nothing"),
                Value::Null,
            ));
        }
    };
    verified.map_err(|e| envelope_refusal(what, &e))
}

// ---------------------------------------------------------------------------
// trust issuer-sign --kind host-enrolment | host-revocation
// ---------------------------------------------------------------------------

/// Sign one host enrolment or host revocation with an offline owner seed.
/// `o` already holds `--seed-file`, `--root-key-id`, `--request` and `--out`.
pub(crate) fn issuer_sign(kind: HostRecordKind, o: &Opts) -> Outcome {
    if o.get("identity").is_some() {
        return Err(format!(
            "--identity is not taken by {}: a host has no identity fact\n{ISSUER_SIGN_USAGE}",
            kind.word()
        ));
    }
    if kind == HostRecordKind::Revocation && o.get("history-root-set").is_none() {
        return Err(format!(
            "--history-root-set is required for {}\n{ISSUER_SIGN_USAGE}",
            kind.word()
        ));
    }
    #[cfg(not(unix))]
    {
        Ok(crate::trust::unsupported())
    }
    #[cfg(unix)]
    {
        Ok(sign(kind, o).unwrap_or_else(|a| a))
    }
}

#[cfg(unix)]
fn sign(kind: HostRecordKind, o: &Opts) -> Result<Answer<Value>, Answer<Value>> {
    let root_key_id = KeyId(
        strict_hash(o.get("root-key-id").expect("required"), "--root-key-id")
            .map_err(|e| envelope_refusal("--root-key-id", &e))?,
    );
    let out = o.path("out").expect("required");
    crate::trust::check_new_output(&out, "--out")?;
    let request = read_input(&o.path("request").expect("required"), "--request")?;
    let payload =
        HostPayload::decode(kind, &request).map_err(|e| envelope_refusal("--request", &e))?;
    let mut history = Value::Null;
    if o.get("history-root-set").is_some() {
        let set = read_history(o)?;
        let step = match &payload {
            HostPayload::Enrolment(e) => set.check_host_enrolment(&root_key_id, e),
            HostPayload::Revocation(r) => set.check_host_revocation(&root_key_id, r),
        };
        step.map_err(|e| envelope_refusal("--request against the pinned history", &e))?;
        history = json!({
            "rootSetVersion": set.root_set_version,
            "rootSetDigest": set.digest.to_hex(),
        });
    }
    let digest = Hash::of(&request);
    let mut report = json!({
        "kind": kind.word(),
        "rootKeyId": root_key_id.0.to_hex(),
        "payloadDigest": digest.to_hex(),
        "fields": fields(&payload),
    });
    if !history.is_null() {
        report["history"] = history;
    }
    let inspected = describe(kind, &root_key_id, &digest, &payload);
    match o.get("confirm") {
        None => {
            return Err(refused(
                ErrorKind::Refused,
                format!(
                    "{inspected}not signed: inspect the fields above, then rerun with --confirm {}",
                    digest.to_hex()
                ),
                report,
            ));
        }
        Some(c) if c != digest.to_hex() => {
            return Err(refused(
                ErrorKind::Refused,
                format!("{inspected}not signed: --confirm does not name this payload digest"),
                report,
            ));
        }
        Some(_) => {}
    }
    let signer = crate::trust::load_seed(&o.path("seed-file").expect("required"))?;
    if signer.public().id() != root_key_id {
        return Err(refused(
            ErrorKind::Refused,
            "not signed: the seed file is not the root --root-key-id names",
            report,
        ));
    }
    let signature = HostDetachedSignature::sign(&signer, kind, &request);
    let public = signer.public();
    drop(signer);
    if let Err(e) = signature.verify(&public, kind, &request) {
        return Err(failed(
            format!("the signature made does not verify: {e}"),
            report,
        ));
    }
    crate::trust::create_new(&out, &signature.to_bytes(), 0o644).map_err(|e| {
        failed(
            format!("--out {}: {e}; nothing was written", out.display()),
            report.clone(),
        )
    })?;
    report["signatureFile"] = json!(out.display().to_string());
    Ok(Answer::new(
        report,
        Exit::Ok,
        format!(
            "{inspected}signed: detached signature written to {}\n",
            out.display()
        ),
    ))
}

// ---------------------------------------------------------------------------
// trust issuer-verify --kind host-enrolment | host-revocation
// ---------------------------------------------------------------------------

/// Verify a detached owner authorization of a host kind against a pinned
/// owner public record. With the full option group, also verify the pinned
/// history under the operator's exact version and digest, and answer the
/// trust of the key the request concerns, for the host id it names, at an
/// explicit time. A host key is eligible in scope `host` and no other.
pub(crate) fn issuer_verify(kind: HostRecordKind, o: &Opts, full: bool) -> Outcome {
    if o.get("identity").is_some() {
        return Err(format!(
            "--identity is not taken by {}: a host has no identity fact\n{ISSUER_VERIFY_USAGE}",
            kind.word()
        ));
    }
    Ok(verify(kind, o, full).unwrap_or_else(|a| a))
}

fn verify(kind: HostRecordKind, o: &Opts, full: bool) -> Result<Answer<Value>, Answer<Value>> {
    let root = OwnerRootPublic::parse(&read_input(
        &o.path("root-public").expect("required"),
        "--root-public",
    )?)
    .map_err(|e| envelope_refusal("--root-public", &e))?;
    let request = read_input(&o.path("request").expect("required"), "--request")?;
    let signature = HostDetachedSignature::parse(&read_input(
        &o.path("signature").expect("required"),
        "--signature",
    )?)
    .map_err(|e| envelope_refusal("--signature", &e))?;
    let digest = Hash::of(&request);
    let mut report = json!({
        "kind": kind.word(),
        "rootKeyId": root.key_id().0.to_hex(),
        "payloadDigest": digest.to_hex(),
    });
    let payload = match verify_host_detached(&root, kind, &request, &signature) {
        Ok(p) => p,
        Err(EnvelopeError::Crypto(why)) => {
            report["verdict"] = json!("not-verified");
            report["reason"] = json!(why);
            return Ok(Answer::new(
                report,
                Exit::Finding,
                format!("not verified: {why}\n"),
            ));
        }
        Err(e) => return Err(envelope_refusal("the authorization", &e)),
    };
    report["verdict"] = json!("verified");
    report["fields"] = fields(&payload);
    let mut summary = format!(
        "verified: {} authorized by root {}\n",
        kind.word(),
        root.key_id().0.to_hex()
    );
    let mut exit = Exit::Ok;
    if full {
        let pin = RootSetPin {
            root_set_version: number(o, "pin-version", PORTABLE_MAX as u64)?,
            digest: strict_hash(o.get("pin-digest").expect("given"), "--pin-digest")
                .map_err(|e| envelope_refusal("--pin-digest", &e))?,
        };
        let at = Hlc::new(
            number(o, "at-physical", PORTABLE_MAX as u64)?,
            number(o, "at-logical", u32::MAX as u64)? as u32,
        );
        let scope = o.get("scope").expect("given");
        let set = read_history(o)?;
        admit_pinned(None, &pin, &set).map_err(|e| envelope_refusal("--history-root-set", &e))?;
        if !set.holds_root(&root) {
            return Err(refused(
                ErrorKind::Refused,
                "--root-public is not an owner root of the pinned history",
                report,
            ));
        }
        let key = payload.subject_key();
        let (trust, reason) = if scope == SCOPE_HOST {
            set.host_trust(&key, payload.host_id(), Some(at))
        } else {
            (IssuerTrust::Fail, Some("scope-mismatch"))
        };
        let mut e = json!({
            "issuerTrust": trust,
            "key": key.0.to_hex(),
            "hostId": payload.host_id(),
            "at": hlc_json(at),
            "scope": scope,
            "rootSetVersion": set.root_set_version,
            "rootSetDigest": set.digest.to_hex(),
        });
        if let Some(reason) = reason {
            e["reason"] = json!(reason);
        }
        let word = e["issuerTrust"].as_str().unwrap_or("unknown").to_string();
        report["eligibility"] = e;
        summary.push_str(&format!(
            "issuer trust at {}.{} in scope {scope}: {word}{}\n",
            at.physical,
            at.logical,
            reason.map(|r| format!(" ({r})")).unwrap_or_default()
        ));
        if trust != IssuerTrust::Pass {
            exit = Exit::Finding;
        }
    }
    Ok(Answer::new(report, exit, summary))
}
