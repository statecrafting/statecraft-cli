//! Plain session events to the person's own aicortex (spec 182): where they
//! go, the one request that sends one, and what its answer means.
//!
//! The destination is no cell. It has its own origin, its own credential file
//! and its own scope, and nothing here is evidence of anything. Which records
//! become events, the log and the verbs are the command surface's.

use crate::credential::{Credential, Store};
use crate::http::{Body, Http, Route};
use crate::{Error, Origin};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The only scope asked for and accepted.
pub const SCOPE: &str = "memory.write";

/// What the names of aicortex's own scopes begin with.
const PRODUCT_SCOPES: &str = "memory.";

/// The credential's file, in [`directory`].
const CREDENTIAL: &str = "credential";

const EVENTS: Route = Route {
    method: "POST",
    template: "/api/v1/ingest/sessions",
};

/// The product home's directory of the credential and the logs.
pub fn directory(home: &Path) -> PathBuf {
    home.join("session-events")
}

/// The store of the one credential.
pub fn store(home: &Path) -> Store {
    Store::only(&directory(home), CREDENTIAL)
}

/// `home.json`'s `sessionEvents` (section 3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// aicortex's origin.
    pub origin: Origin,
    /// The public native client id.
    pub client_id: String,
    /// Each listed repository's root, with the name its events are filed
    /// under.
    pub repositories: BTreeMap<PathBuf, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Member {
    origin: String,
    client_id: String,
    repositories: BTreeMap<String, Repository>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Repository {
    project: String,
}

impl Config {
    /// Read the member. The error names what is wrong with it.
    pub fn parse(member: &Value) -> Result<Config, String> {
        let wrong = |why: String| format!("home.json sessionEvents: {why}");
        let m = Member::deserialize(member).map_err(|e| wrong(e.to_string()))?;
        let origin = Origin::parse(&m.origin).map_err(|e| wrong(format!("origin: {e}")))?;
        if m.client_id.is_empty() || !m.client_id.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(wrong("clientId is not a client id".to_string()));
        }
        let mut repositories = BTreeMap::new();
        for (root, Repository { project }) in m.repositories {
            let path = PathBuf::from(&root);
            if !path.is_absolute() {
                return Err(wrong(format!(
                    "repositories: `{root}` is not an absolute path"
                )));
            }
            if !project_valid(&project) {
                return Err(wrong(format!(
                    "repositories: the project of `{root}` is not 1 to 128 of A-Z a-z 0-9 . _ -"
                )));
            }
            // Two spellings of one root would make its name a matter of order.
            if repositories.insert(path, project).is_some() {
                return Err(wrong(format!("repositories: `{root}` is listed twice")));
            }
        }
        Ok(Config {
            origin,
            client_id: m.client_id,
            repositories,
        })
    }

    /// The name `root`'s events are filed under, when it is listed.
    pub fn project(&self, root: &Path) -> Option<&str> {
        self.repositories.get(root).map(String::as_str)
    }
}

fn project_valid(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Whether a credential just granted is for writing only (section 3.7). The
/// token's own `scope` claim is read beside the response's, since the token is
/// what aicortex reads; where neither says, the scope is the one asked for
/// (RFC 6749 section 5.1).
///
/// # Errors
///
/// The refusal, which names a scope and never a token.
pub fn writes_only(credential: &Credential) -> Result<(), Error> {
    let refuse = |why: String| Error::Refused(format!("the token was not stored: {why}"));
    let claimed = match claimed_scope(credential.access_token.expose()) {
        None | Some(Value::Null) => None,
        Some(Value::String(scope)) => Some(scope),
        Some(_) => return Err(refuse("its scope claim is not text".to_string())),
    };
    for scope in [credential.scope.as_deref(), claimed.as_deref()]
        .into_iter()
        .flatten()
    {
        if let Some(other) = scope
            .split_whitespace()
            .find(|s| s.starts_with(PRODUCT_SCOPES) && *s != SCOPE)
        {
            return Err(refuse(format!(
                "it carries {other}, and session events are sent with {SCOPE} alone"
            )));
        }
        if !scope.split_whitespace().any(|s| s == SCOPE) {
            return Err(refuse(format!("it does not carry {SCOPE}")));
        }
    }
    Ok(())
}

/// The access token's `scope` claim, unverified, when it has one.
fn claimed_scope(token: &str) -> Option<Value> {
    use base64::Engine;
    let claims = token.split('.').nth(1)?.trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(claims)
        .ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    claims.get("scope").cloned()
}

/// What aicortex answered to one event (section 3.6's table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// 200: the event has its answer and is never sent again.
    Answered {
        /// `admitted`, `merged`, `quarantined`, `duplicate` or `refused`.
        state: &'static str,
        /// The memory's id, when given.
        memory: Option<String>,
    },
    /// 400 or 413: never sent again. The problem's `code`, when it has one.
    Rejected(Option<String>),
    /// 401: one renewal may help.
    Unauthorized,
    /// Any other answer, or none: a later verb sends it again.
    NotSent(String),
}

const STATES: [&str; 5] = ["admitted", "merged", "quarantined", "duplicate", "refused"];

/// Post one event, as its exact bytes.
pub fn post(http: &Http, origin: &Origin, token: &str, event: &[u8]) -> Sent {
    let reply = match http.send(
        EVENTS,
        &origin.url(EVENTS.template),
        Some(token),
        &[("Accept", "application/json")],
        Body::Bytes {
            content_type: "application/json",
            bytes: event,
        },
    ) {
        Ok(reply) => reply,
        Err(Error::Failed { why, .. }) => return Sent::NotSent(why),
        Err(e) => return Sent::NotSent(e.to_string()),
    };
    match reply.status {
        200 => answered(&reply.body)
            .unwrap_or_else(|| Sent::NotSent("its answer could not be read".to_string())),
        400 | 413 => Sent::Rejected(problem_code(&reply.body)),
        401 => Sent::Unauthorized,
        status @ (403 | 404) => Sent::NotSent(format!(
            "it answered {status}; log in with `events login`, or check sessionEvents in home.json"
        )),
        status => Sent::NotSent(format!("it answered {status}")),
    }
}

#[derive(Deserialize)]
struct Acknowledged {
    id: Option<String>,
    state: String,
}

/// The answer to one event: an array of one.
fn answered(body: &[u8]) -> Option<Sent> {
    let [one] = serde_json::from_slice::<[Acknowledged; 1]>(body).ok()?;
    let state = STATES.into_iter().find(|s| *s == one.state)?;
    Some(Sent::Answered {
        state,
        memory: one.id.filter(|id| word(id)),
    })
}

fn problem_code(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Problem {
        code: String,
    }
    serde_json::from_slice::<Problem>(body)
        .ok()
        .map(|p| p.code)
        .filter(|code| word(code))
}

/// Whether text from an answer is an identifier short and plain enough to keep
/// and print.
fn word(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
