//! The two routes that give a host an attempt's Execution block (spec 154
//! sections 3.1 to 3.3; platform spec 028): the mint and the renewal.
//!
//! Each request is signed by the host, and the signer is the caller's: this
//! crate holds no host key. It sends no chain, since none exists yet. What the
//! cell answers is a chain's text, or a word. Reading the block is the
//! caller's.

use crate::credential::Credential;
use crate::http::{Body, Http, Reply, Route};
use crate::{Error, Origin};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::{Value, json};

const MINT: Route = Route {
    method: "POST",
    template: "/api/executions",
};
const RENEW: Route = Route {
    method: "POST",
    template: "/api/executions/renew",
};

/// The header that carries a request's host signature (platform 017 B-2).
pub const HOST_REQUEST_HEADER: &str = "Statecraft-Host-Request";
/// The header that carries a delegation chain.
pub const CHAIN_HEADER: &str = "Statecraft-Delegation-Chain";
/// The longest chain header line, name and line end included (platform B-9).
pub const CHAIN_LINE_MAX: usize = 7680;

/// The word for a cell that did not answer in a way this reader knows.
pub const HUB_REQUIRED: &str = "hub-required";

/// The words of section 3.3's table that a refusal passes through unchanged.
const WORDS: [&str; 12] = [
    "delegation-lease-held",
    "rate-limited",
    "delegation-host-unbound",
    "delegation-expired",
    "delegation-revoked",
    "delegation-scope",
    "delegation-invalid",
    "delegation-not-admitted",
    "host-request-invalid",
    "host-request-malformed",
    "body-too-large",
    "execution-request-invalid",
];

/// The attempt a block is for. A run and attempt alone would be ambiguous
/// between repositories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// The delegation's id.
    pub delegation: String,
    /// The repository's id at the cell.
    pub repository: String,
    /// The run.
    pub run: String,
    /// The attempt's number in it.
    pub attempt: u32,
}

/// What a mint asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mint {
    /// The attempt.
    pub of: Attempt,
    /// The spec the run is for.
    pub spec: String,
    /// `anthropic` or `openai`.
    pub provider: String,
    /// The placed account's reference, never its label.
    pub provider_account: String,
    /// The operations the attempt needs.
    pub operations: Vec<String>,
}

impl Attempt {
    fn members(&self) -> Value {
        json!({
            "attempt": self.attempt,
            "delegation": self.delegation,
            "repository": self.repository,
            "run": self.run,
        })
    }

    /// The renewal's body: exactly these four members.
    #[must_use]
    pub fn renewal_body(&self) -> Vec<u8> {
        self.members().to_string().into_bytes()
    }
}

impl Mint {
    /// The mint's body: exactly the members of section 3.1's table.
    #[must_use]
    pub fn body(&self) -> Vec<u8> {
        let mut body = self.of.members();
        body["spec"] = self.spec.as_str().into();
        body["provider"] = self.provider.as_str().into();
        body["providerAccount"] = self.provider_account.as_str().into();
        body["operations"] = self.operations.as_slice().into();
        body.to_string().into_bytes()
    }
}

/// Why no chain came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// A listed word, or [`HUB_REQUIRED`].
    pub word: &'static str,
    /// The HTTP status, where there was an answer. An answer with no listed
    /// word is never quoted.
    pub status: Option<u16>,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.word)?;
        match self.status {
            Some(status) => write!(f, " (the cell answered {status})"),
            None => f.write_str(" (the cell did not answer)"),
        }
    }
}

/// A request that gave no chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoChain {
    /// The host could not sign, so nothing was sent.
    Unsigned(String),
    /// The cell refused, or gave no answer this reader knows.
    Refused(Refusal),
}

/// Signs one request: its method, path and body in, the value of
/// [`HOST_REQUEST_HEADER`] out. Called once for each request sent, so that each
/// has a nonce of its own.
pub type SignRequest<'a> = &'a dyn Fn(&str, &str, &[u8]) -> Result<String, String>;

/// Ask for the block of a new attempt (section 3.1). `bearer` is the person's,
/// for the first mint of a delegation on this host. A mint whose answer was
/// lost is sent once more with the same members; the cell answers an equal
/// repeat with the block it stored.
pub fn mint(
    http: &Http,
    origin: &Origin,
    bearer: Option<&Credential>,
    sign: SignRequest<'_>,
    asked: &Mint,
) -> Result<String, NoChain> {
    let body = asked.body();
    let reply = match send(http, origin, MINT, bearer, sign, &body)? {
        Some(reply) => reply,
        None => send(http, origin, MINT, bearer, sign, &body)?.ok_or_else(unanswered)?,
    };
    // At a mint every `503` is `hub-required` (section 3.3's table).
    let word = listed_word(&reply).filter(|_| reply.status != 503);
    chain(&reply, word)
}

/// Ask for a new block for an attempt the cell knows (section 3.2). Sent once:
/// how often to ask again is the caller's. A listed word counts under `503` too
/// (R-10): a delegation the cell says is revoked is not asked for again.
pub fn renew(
    http: &Http,
    origin: &Origin,
    sign: SignRequest<'_>,
    attempt: &Attempt,
) -> Result<String, NoChain> {
    match send(http, origin, RENEW, None, sign, &attempt.renewal_body())? {
        Some(reply) => chain(&reply, listed_word(&reply)),
        None => Err(unanswered()),
    }
}

/// The value of [`HOST_REQUEST_HEADER`]: the signed bytes and the signature
/// over them, each in unpadded base64url, with a dot between them.
#[must_use]
pub fn host_request_value(signed: &[u8], signature: &[u8; 64]) -> String {
    format!("{}.{}", B64.encode(signed), B64.encode(signature))
}

/// The payload of the one block in `chain`. A chain is the Root's three
/// segments and the block's three: payload, key id and signature, each in
/// unpadded base64url, with dots between them. No signature is verified.
#[must_use]
pub fn block_payload(chain: &str) -> Option<Vec<u8>> {
    let mut segments = chain.split('.');
    let payload = segments.nth(3)?;
    (segments.count() == 2).then_some(())?;
    B64.decode(payload).ok()
}

/// The payload of the Root in `chain`, its first segment. No signature is
/// verified.
#[must_use]
pub fn root_payload(chain: &str) -> Option<Vec<u8>> {
    B64.decode(chain.split('.').next()?).ok()
}

/// Whether the cell takes this chain's header line (section 3.1).
#[must_use]
pub fn chain_line_fits(chain: &str) -> bool {
    CHAIN_HEADER.len() + ": ".len() + chain.len() + "\r\n".len() <= CHAIN_LINE_MAX
}

fn listed(said: &str) -> Option<&'static str> {
    WORDS.into_iter().find(|word| *word == said)
}

/// The word of section 3.3's table that an answer under any `4xx` or `503`
/// carries, compared byte for byte (spec 154 R-10).
pub(crate) fn listed_word(reply: &Reply) -> Option<&'static str> {
    if !(400..500).contains(&reply.status) && reply.status != 503 {
        return None;
    }
    let body: Value = serde_json::from_slice(&reply.body).ok()?;
    listed(body.get("error")?.as_str()?)
}

fn unanswered() -> NoChain {
    NoChain::Refused(Refusal {
        word: HUB_REQUIRED,
        status: None,
    })
}

/// One signed request; `None` when no answer came back.
fn send(
    http: &Http,
    origin: &Origin,
    route: Route,
    bearer: Option<&Credential>,
    sign: SignRequest<'_>,
    body: &[u8],
) -> Result<Option<Reply>, NoChain> {
    let signed = sign(route.method, route.template, body).map_err(NoChain::Unsigned)?;
    let sent = http.send(
        route,
        &origin.url(route.template),
        bearer.map(|c| c.access_token.expose()),
        &[
            ("Accept", "application/json"),
            (HOST_REQUEST_HEADER, &signed),
        ],
        Body::Bytes {
            content_type: "application/json",
            bytes: body,
        },
    );
    match sent {
        Ok(reply) => Ok(Some(reply)),
        Err(Error::Failed { .. }) => Ok(None),
        Err(other) => Err(NoChain::Unsigned(other.to_string())),
    }
}

/// The chain in a `200` or `201`, or the refusal `word` names. A refusal reads
/// the same under `403` in the caller's tenant and `404` outside it, so the word
/// decides and not the status (section 3.10).
fn chain(reply: &Reply, word: Option<&'static str>) -> Result<String, NoChain> {
    let body: Option<Value> = serde_json::from_slice(&reply.body).ok();
    if matches!(reply.status, 200 | 201)
        && let Some(chain) = body.as_ref().and_then(|b| b.get("chain")?.as_str())
    {
        return Ok(chain.to_string());
    }
    Err(NoChain::Refused(Refusal {
        word: word.unwrap_or(HUB_REQUIRED),
        status: Some(reply.status),
    }))
}
