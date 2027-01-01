//! The request rules every hosted verb follows (spec 038 section 3.4), and
//! the three cell routes the verbs use: revision registration, evidence
//! submission and decision retrieval (sections 3.5 and 3.6).

use crate::credential::Credential;
use crate::executions::{self, CHAIN_HEADER, HOST_REQUEST_HEADER, SignRequest};
use crate::http::{Body, Http, Reply, Route};
use crate::{Error, Origin};
use serde::Deserialize;
use serde_json::Value;

const REGISTER: Route = Route {
    method: "POST",
    template: "/api/repositories/{id}/revisions",
};
const SUBMIT: Route = Route {
    method: "POST",
    template: "/api/evidence/submissions",
};
const DECISION: Route = Route {
    method: "GET",
    template: "/api/repositories/{id}/revisions/{revisionId}/decision",
};

/// Who a request is from.
#[derive(Clone, Copy)]
pub enum Caller<'a> {
    /// The person signed in on this host.
    Person(&'a Credential),
    /// This host, for an attempt of a delegated run (spec 154 section 3.7).
    Attempt(Under<'a>),
}

impl<'a> From<&'a Credential> for Caller<'a> {
    fn from(credential: &'a Credential) -> Self {
        Caller::Person(credential)
    }
}

/// What a request under an attempt's chain carries. It carries no bearer.
#[derive(Clone, Copy)]
pub struct Under<'a> {
    /// The chain.
    pub chain: &'a str,
    /// Signs a request, with the chain's digest in what is signed.
    pub sign: SignRequest<'a>,
    /// The spec the chain's block names.
    pub spec: &'a str,
    /// The branch the attempt's work is delivered on.
    pub branch: &'a str,
}

/// Send one request of `caller`'s. What the cell says of the chain is
/// [`Error::Delegation`], whatever the status (spec 154 R-10); every other
/// answer is the caller's to read.
fn send(
    http: &Http,
    origin: &Origin,
    route: Route,
    path: &str,
    caller: Caller<'_>,
    headers: &[(&str, &str)],
    content: (&str, &[u8]),
) -> Result<Reply, Error> {
    let reply = send_unread(http, origin, route, path, caller, headers, content)?;
    match of_chain(caller, &reply) {
        Some(error) => Err(error),
        None => Ok(reply),
    }
}

/// As [`send`], with the cell's answer as it came.
fn send_unread(
    http: &Http,
    origin: &Origin,
    route: Route,
    path: &str,
    caller: Caller<'_>,
    headers: &[(&str, &str)],
    (content_type, bytes): (&str, &[u8]),
) -> Result<Reply, Error> {
    let url = origin.url(path);
    let body = Body::Bytes {
        content_type,
        bytes,
    };
    let under = match caller {
        Caller::Person(person) => {
            let token = Some(person.access_token.expose());
            return http.send(route, &url, token, headers, body);
        }
        Caller::Attempt(under) => under,
    };
    let signed = (under.sign)(route.method, path, bytes)
        .map_err(|why| Error::Refused(format!("the request was not sent: {why}")))?;
    let mut headers = headers.to_vec();
    headers.extend([(CHAIN_HEADER, under.chain), (HOST_REQUEST_HEADER, &signed)]);
    http.send(route, &url, None, &headers, body)
}

/// What the cell says of the chain in an answer to a request under one.
fn of_chain(caller: Caller<'_>, reply: &Reply) -> Option<Error> {
    let Caller::Attempt(_) = caller else {
        return None;
    };
    executions::listed_word(reply).map(|word| {
        Error::Delegation(executions::Refusal {
            word,
            status: Some(reply.status),
        })
    })
}

/// Apply section 3.4 to a reply: `2xx` passes; `401` asks for a login; `403`
/// with `insufficient_scope` is final and names the scope; any other `4xx`
/// refuses and is not retried; a `5xx` failed.
pub fn classify(origin: &Origin, route: Route, reply: Reply) -> Result<Reply, Error> {
    match reply.status {
        200..=299 => Ok(reply),
        401 => Err(Error::LoginRequired(origin.to_string())),
        403 => {
            let header = reply.www_authenticate.as_deref().unwrap_or("");
            if header.contains("insufficient_scope") {
                let scope = header
                    .split("scope=\"")
                    .nth(1)
                    .and_then(|s| s.split('"').next())
                    .unwrap_or("(unnamed)");
                Err(Error::InsufficientScope(scope.to_string()))
            } else {
                Err(Error::Refused(format!(
                    "{} {} was refused (403)",
                    route.method, route.template
                )))
            }
        }
        400..=499 => Err(Error::Refused(format!(
            "{} {} was refused ({})",
            route.method, route.template, reply.status
        ))),
        status => Err(Error::Failed {
            method: route.method,
            route: route.template,
            why: format!("status {status}"),
        }),
    }
}

/// A registered revision, and whether this request registered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    /// The `RevisionId`, lowercase hexadecimal.
    pub revision: String,
    /// `true` when the cell already held it (`200`), `false` when this request
    /// registered it (`201`).
    pub existed: bool,
}

#[derive(Deserialize)]
struct RegisteredBody {
    revision: String,
}

/// The Git subject a revision is registered by: object ids in one format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject<'a> {
    /// `sha1` or `sha256`.
    pub format: &'a str,
    /// The commit.
    pub commit: &'a str,
    /// The tree, where known.
    pub tree: Option<&'a str>,
    /// The base, where there is one.
    pub base: Option<&'a str>,
}

/// Register `subject` under `repository` (section 3.5 rule 3). A repeat
/// returns the existing `RevisionId`, which is success. Any other answer is
/// [`Error::Unregistered`], with the cell's word where it is a listed one.
///
/// Under an attempt's chain the body also names the block's spec and the
/// branch (spec 154 section 3.7).
pub fn register_revision<'a>(
    http: &Http,
    origin: &Origin,
    caller: impl Into<Caller<'a>>,
    repository: &str,
    subject: &Subject<'_>,
) -> Result<Registered, Error> {
    require_id("repository", repository)?;
    // Each object id travels with its format, as the platform's
    // registration names a Git object (its 005 B-1).
    let oid = |o: &str| serde_json::json!({ "format": subject.format, "oid": o });
    let mut body = serde_json::json!({ "commit": oid(subject.commit) });
    if let Some(t) = subject.tree {
        body["tree"] = oid(t);
    }
    if let Some(b) = subject.base {
        body["base"] = oid(b);
    }
    let caller = caller.into();
    if let Caller::Attempt(under) = caller {
        body["spec"] = under.spec.into();
        body["branch"] = under.branch.into();
    }
    let bytes = serde_json::to_vec(&body).expect("serializable");
    let reply = send(
        http,
        origin,
        REGISTER,
        &format!("/api/repositories/{repository}/revisions"),
        caller,
        &[("Accept", "application/json")],
        ("application/json", &bytes),
    )?;
    let reply = crate::registration::classify(origin, REGISTER, reply)?;
    let parsed: RegisteredBody = serde_json::from_slice(&reply.body)
        .map_err(|_| Error::Refused("the registration answer names no revision".to_string()))?;
    if !is_hex64(&parsed.revision) {
        return Err(Error::Refused(
            "the registration answer's revision is not a 64-character hexadecimal id".to_string(),
        ));
    }
    Ok(Registered {
        revision: parsed.revision,
        existed: reply.status == 200,
    })
}

/// Refuse an id that is not a lowercase 64-character hexadecimal hash before
/// it is placed in a request path, so no caller can steer the URL.
fn require_id(what: &str, id: &str) -> Result<(), Error> {
    if is_hex64(id) {
        Ok(())
    } else {
        Err(Error::Refused(format!(
            "the {what} id is not a lowercase 64-character hexadecimal hash"
        )))
    }
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The idempotency key of a submission (section 3.5 rule 4): a digest over
/// the repository id, the `RevisionId` and the submission field's bytes,
/// which carry the manifest. The same submission always has the same key.
pub fn idempotency_key(repository: &str, revision: &str, submission: &[u8]) -> String {
    let mut input = b"statecraft-hosted-submission/1\0".to_vec();
    input.extend_from_slice(repository.as_bytes());
    input.push(0);
    input.extend_from_slice(revision.as_bytes());
    input.push(0);
    input.extend_from_slice(submission);
    crate::sha256_hex(&input)
}

/// What a submission answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Submitted {
    /// The HTTP status.
    pub status: u16,
    /// The answer, as the platform returned it.
    pub answer: Value,
    /// The key the request carried.
    pub idempotency_key: String,
    /// SHA-256 of the answer's bytes.
    pub response_digest: String,
}

/// A submission the cell refused with a `4xx` (section 3.4): the refusal,
/// and what a caller that keeps a record of each outcome needs of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The refusal [`classify`] names: a login, a scope, or the route and
    /// status. Never the body.
    pub error: Error,
    /// The HTTP status.
    pub status: u16,
    /// The key the request carried.
    pub idempotency_key: String,
    /// SHA-256 of the answer's bytes.
    pub response_digest: String,
}

/// How the cell answered a submission that reached it.
#[derive(Debug, PartialEq)]
pub enum SubmissionOutcome {
    /// A `2xx`.
    Accepted(Submitted),
    /// A `4xx`: final, and not retried.
    Refused(Refusal),
}

/// Submit the `submission` field (repository, revision and manifest, as
/// JSON) and each artifact's bytes in manifest order, as one multipart body
/// (platform 003 B-21).
pub fn submit<'a>(
    http: &Http,
    origin: &Origin,
    caller: impl Into<Caller<'a>>,
    repository: &str,
    revision: &str,
    submission: &[u8],
    artifacts: &[Vec<u8>],
) -> Result<Submitted, Error> {
    match submit_recorded(
        http, origin, caller, repository, revision, submission, artifacts,
    )? {
        SubmissionOutcome::Accepted(submitted) => Ok(submitted),
        SubmissionOutcome::Refused(refusal) => Err(refusal.error),
    }
}

/// As [`submit`], for a caller that records each outcome (spec 123 section
/// 3.6 rule 6): a `4xx` is answered as a [`Refusal`] carrying the digest of
/// the cell's answer, instead of as an error. A transport failure or a `5xx`
/// is still [`Error::Failed`], and nothing is known of its outcome.
pub fn submit_recorded<'a>(
    http: &Http,
    origin: &Origin,
    caller: impl Into<Caller<'a>>,
    repository: &str,
    revision: &str,
    submission: &[u8],
    artifacts: &[Vec<u8>],
) -> Result<SubmissionOutcome, Error> {
    require_id("repository", repository)?;
    require_id("revision", revision)?;
    let key = idempotency_key(repository, revision, submission);
    let (content_type, body) = multipart(submission, artifacts);
    let caller = caller.into();
    let reply = send_unread(
        http,
        origin,
        SUBMIT,
        SUBMIT.template,
        caller,
        &[("Accept", "application/json"), ("Idempotency-Key", &key)],
        (&content_type, &body),
    )?;
    let status = reply.status;
    let response_digest = crate::sha256_hex(&reply.body);
    let read = match of_chain(caller, &reply) {
        Some(error) if status >= 500 => return Err(error),
        Some(error) => Err(error),
        None => classify(origin, SUBMIT, reply),
    };
    let reply = match read {
        Ok(reply) => reply,
        Err(failed @ Error::Failed { .. }) => return Err(failed),
        Err(error) => {
            return Ok(SubmissionOutcome::Refused(Refusal {
                error,
                status,
                idempotency_key: key,
                response_digest,
            }));
        }
    };
    let answer: Value = serde_json::from_slice(&reply.body)
        .map_err(|_| Error::Refused("the submission answer is not JSON".to_string()))?;
    Ok(SubmissionOutcome::Accepted(Submitted {
        status,
        answer,
        idempotency_key: key,
        response_digest,
    }))
}

/// The most bytes the cell reads of a request's body under a delegation
/// chain. A longer one is refused `body-too-large`.
pub const DELEGATED_BODY_MAX: usize = 1 << 20;

/// A `multipart/form-data` body: one `submission` field, then one
/// `artifact` field per artifact. The boundary is derived from the content
/// and checked against it, so the body is a function of its parts.
pub fn multipart(submission: &[u8], artifacts: &[Vec<u8>]) -> (String, Vec<u8>) {
    let mut seed = submission.to_vec();
    for a in artifacts {
        seed.extend_from_slice(crate::sha256_hex(a).as_bytes());
    }
    let digest = crate::sha256_hex(&seed);
    let mut n = 0u32;
    let boundary = loop {
        let candidate = format!("statecraft-{}-{n}", &digest[..32]);
        let needle = candidate.as_bytes();
        let occurs = |hay: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
        if !occurs(submission) && !artifacts.iter().any(|a| occurs(a)) {
            break candidate;
        }
        n += 1;
    };
    let mut body = Vec::new();
    let mut part = |name: &str, content_type: &str, bytes: &[u8]| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n").as_bytes(),
        );
        body.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    };
    part("submission", "application/json", submission);
    for a in artifacts {
        part("artifact", "application/octet-stream", a);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// What a decision retrieval returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retrieved {
    /// The revision is not registered (`404`).
    NotRegistered,
    /// The bundle's bytes, exactly as the cell sent them.
    Bundle(Vec<u8>),
}

/// Retrieve the decision bundle for `revision` (section 3.6 rule 1).
pub fn decision(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    repository: &str,
    revision: &str,
) -> Result<Retrieved, Error> {
    require_id("repository", repository)?;
    require_id("revision", revision)?;
    let reply = http.send(
        DECISION,
        &origin.url(&format!(
            "/api/repositories/{repository}/revisions/{revision}/decision"
        )),
        Some(credential.access_token.expose()),
        &[("Accept", "application/json")],
        Body::None,
    )?;
    if reply.status == 404 {
        return Ok(Retrieved::NotRegistered);
    }
    let reply = classify(origin, DECISION, reply)?;
    Ok(Retrieved::Bundle(reply.body))
}
