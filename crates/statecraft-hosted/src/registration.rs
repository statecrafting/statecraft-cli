//! What the cell answers when it does not register a revision (spec 155): a
//! closed list of words, each under one status.

use crate::{Error, Origin};
use crate::{api, http::Reply, http::Route};
use serde_json::Value;

/// The longest `detail` that is passed on, in bytes.
const DETAIL_LIMIT: usize = 512;

/// What a listed word says about the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// The request is wrong, and fails the same way again.
    CallerInput,
    /// The repository id names nothing this caller can see.
    NotFound,
    /// The cell cannot register now; the same request may succeed later.
    Unavailable,
    /// The cell failed.
    Internal,
}

impl Class {
    /// The word an answer carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Class::CallerInput => "caller-input",
            Class::NotFound => "not-found",
            Class::Unavailable => "unavailable",
            Class::Internal => "internal",
        }
    }
}

/// Section 3.1's table: the status, the word, its class, and whether its
/// `detail` is read.
const WORDS: [(u16, &str, Class, bool); 13] = [
    (422, "object-format-unsupported", Class::CallerInput, true),
    (422, "origin-required", Class::CallerInput, true),
    (422, "commit-required", Class::CallerInput, true),
    (422, "registration-invalid", Class::CallerInput, true),
    (404, "not found", Class::NotFound, false),
    (503, "no-cell", Class::Unavailable, false),
    (503, "signing-unavailable", Class::Unavailable, false),
    (503, "issuer-not-enrolled", Class::Unavailable, false),
    (503, "issuer-refused", Class::Unavailable, true),
    (503, "object-store-not-ready", Class::Unavailable, false),
    (503, "object-store-unavailable", Class::Unavailable, false),
    (503, "store-unavailable", Class::Unavailable, false),
    (500, "internal", Class::Internal, false),
];

/// The words only the cell's operator can act on (section 5).
const OPERATOR: [&str; 3] = [
    "signing-unavailable",
    "issuer-not-enrolled",
    "issuer-refused",
];

/// A listed word, under the status that lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// The word, unchanged.
    pub word: &'static str,
    /// Its class.
    pub class: Class,
    /// The cell's `detail`, where the word admits one: data, never read.
    pub detail: Option<String>,
}

/// A registration the cell answered with something other than a `2xx`.
#[derive(Debug, PartialEq, Eq)]
pub struct Unregistered {
    /// The HTTP status.
    pub status: u16,
    /// The listed word, or none. An answer with none is never quoted.
    pub reason: Option<Reason>,
    /// The answer by its status alone (spec 038 section 3.4).
    pub error: Error,
}

impl std::fmt::Display for Unregistered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error)?;
        let Some(reason) = &self.reason else {
            return Ok(());
        };
        write!(f, ": {}", reason.word)?;
        if let Some(detail) = &reason.detail {
            write!(f, ": {detail}")?;
        }
        if OPERATOR.contains(&reason.word) {
            write!(f, "; the cell's operator must act")?;
        }
        if reason.class == Class::Unavailable {
            write!(f, "; the same request may succeed later")?;
        }
        Ok(())
    }
}

/// As [`api::classify`], with the listed word a refused or failed
/// registration carries.
pub(crate) fn classify(origin: &Origin, route: Route, reply: Reply) -> Result<Reply, Error> {
    let status = reply.status;
    let reason = read(status, &reply.body);
    api::classify(origin, route, reply).map_err(|error| {
        Error::Unregistered(Box::new(Unregistered {
            status,
            reason,
            error,
        }))
    })
}

/// The listed word `body` carries under `status`, compared byte for byte.
fn read(status: u16, body: &[u8]) -> Option<Reason> {
    let Ok(Value::Object(members)) = serde_json::from_slice(body) else {
        return None;
    };
    let said = members.get("error")?.as_str()?;
    let (_, word, class, detailed) = WORDS
        .into_iter()
        .find(|(under, word, ..)| *under == status && *word == said)?;
    let detail = members
        .get("detail")
        .filter(|_| detailed)
        .and_then(Value::as_str)
        .filter(|d| d.len() <= DETAIL_LIMIT && !d.chars().any(char::is_control))
        .map(str::to_string);
    Some(Reason {
        word,
        class,
        detail,
    })
}
