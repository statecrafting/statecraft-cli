//! The hub's host routes (spec 121, platform draft 008 sections 3.2 to 3.5):
//! the heartbeat that registers and reports, the acknowledgement of one
//! delivery, and retirement.
//!
//! A host is not a project: its client id and its scope are constants here
//! (spec 121 section 3.2 rule 3 and section 5), never read from a project's
//! `hosted.json` or from the cell. Every id placed in a request path is
//! checked first, so no relayed value can steer a URL, and every reply goes
//! through spec 038 section 3.4's rules ([`crate::api::classify`]). No token
//! reaches an error.

use crate::api::classify;
use crate::credential::Credential;
use crate::http::{Body, Http, Route};
use crate::{Error, Origin};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The cell's public native client a host logs in with: the same client
/// spec 038 uses, as the platform manifest's `[[auth.native_clients]]`
/// declares it.
pub const HOST_CLIENT_ID: &str = "statecraft-cli";

/// The one scope a host requests, exactly (platform draft 008 section 3.2).
pub const HOST_SCOPE: &str = "hub:host";

const HEARTBEAT: Route = Route {
    method: "POST",
    template: "/api/hub/hosts/{hostId}/heartbeat",
};
const ACK: Route = Route {
    method: "POST",
    template: "/api/hub/hosts/{hostId}/deliveries/{deliveryId}/ack",
};
const RETIRE: Route = Route {
    method: "POST",
    template: "/api/hub/hosts/{hostId}/retire",
};

/// How a host handled a delivery (platform draft 008 section 3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Handled.
    Ok,
    /// Refused by the host.
    Refused,
    /// Attempted and failed.
    Failed,
}

impl Outcome {
    /// The wire word.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Ok => "ok",
            Outcome::Refused => "refused",
            Outcome::Failed => "failed",
        }
    }
}

/// One delivery's answer: `{ deliveryId, outcome, reason }`, the reason one
/// word of at most 64 bytes and absent for `ok`. Built only by
/// [`Acked::new`], so no answer can carry a reason the rule refuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Acked {
    delivery_id: String,
    outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

/// The longest reason word the hub keeps.
pub const MAX_REASON: usize = 64;

impl Acked {
    /// An answer to `delivery_id`. A reason is kept only for `refused` and
    /// `failed`, and only when it is one word of 1 to 64 bytes of `a-z`,
    /// `0-9` and `-`; any other reason is sent as `invalid-reason`, so a
    /// verb's text never reaches the hub.
    pub fn new(delivery_id: &str, outcome: Outcome, reason: &str) -> Acked {
        let reason = match outcome {
            Outcome::Ok => None,
            _ if is_word(reason) => Some(reason.to_string()),
            _ => Some("invalid-reason".to_string()),
        };
        Acked {
            delivery_id: delivery_id.to_string(),
            outcome,
            reason,
        }
    }

    /// The delivery answered.
    pub fn delivery_id(&self) -> &str {
        &self.delivery_id
    }

    /// The outcome.
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// The reason word; `None` for `ok`.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// Whether `s` is one reason word: 1 to 64 bytes of `a-z`, `0-9` and `-`.
pub fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_REASON
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The hub's desired state for this host (platform draft 008 B-10).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Directives {
    /// The hub pause: no admissions on the whole host.
    #[serde(default)]
    pub paused: bool,
    /// The most lanes the host may run; absent is no limit.
    #[serde(default)]
    pub lane_limit: Option<u64>,
    /// Per meter name, a further limit.
    #[serde(default)]
    pub quota_limits: BTreeMap<String, f64>,
}

/// A delivery as a host receives it (platform draft 008 B-11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    /// Its id, a UUID the hub minted.
    pub delivery_id: String,
    /// A registered kind.
    pub kind: String,
    /// Its body, as the producer queued it.
    pub body: Value,
    /// When it was queued, Unix milliseconds.
    pub created: u64,
    /// When it stops being delivered, Unix milliseconds.
    pub expires: u64,
}

/// The heartbeat acknowledgement (platform draft 008 B-7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatAck {
    /// The hub's time, Unix milliseconds.
    pub server_time: u64,
    /// The hub's store epoch: 32 lowercase hexadecimal characters.
    pub store_epoch: String,
    /// The desired state.
    pub directives: Directives,
    /// Its generation, compared only within one store epoch.
    pub generation: u64,
    /// The pending deliveries.
    #[serde(default)]
    pub deliveries: Vec<Delivery>,
}

/// Whether `s` is a UUID in its 8-4-4-4-12 hexadecimal form. Host and
/// delivery ids are UUIDs; anything else is never placed in a path.
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn require_uuid(what: &str, id: &str) -> Result<(), Error> {
    if is_uuid(id) {
        Ok(())
    } else {
        Err(Error::Refused(format!("the {what} id is not a UUID")))
    }
}

fn post_json(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    route: Route,
    path: &str,
    body: &Value,
) -> Result<crate::http::Reply, Error> {
    let bytes = serde_json::to_vec(body).expect("serializable");
    let reply = http.send(
        route,
        &origin.url(path),
        Some(credential.access_token.expose()),
        &[("Accept", "application/json")],
        Body::Bytes {
            content_type: "application/json",
            bytes: &bytes,
        },
    )?;
    classify(origin, route, reply)
}

/// Send one heartbeat for `host_id` (platform draft 008 section 3.3). The
/// first one registers the host to the person whose token it carries; a
/// heartbeat for a host id another person registered answers `404`, which
/// is refused here.
pub fn heartbeat(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    body: &Value,
) -> Result<HeartbeatAck, Error> {
    require_uuid("host", host_id)?;
    let path = format!("/api/hub/hosts/{host_id}/heartbeat");
    let reply = post_json(http, origin, credential, HEARTBEAT, &path, body)?;
    let ack: HeartbeatAck = serde_json::from_slice(&reply.body)
        .map_err(|_| Error::Refused("the heartbeat acknowledgement is malformed".to_string()))?;
    if ack.store_epoch.len() != 32
        || !ack
            .store_epoch
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Refused(
            "the heartbeat acknowledgement's storeEpoch is not 32 lowercase hexadecimal characters"
                .to_string(),
        ));
    }
    Ok(ack)
}

/// Answer one delivery on the ack route, `{ outcome, reason }`.
pub fn ack(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    acked: &Acked,
) -> Result<(), Error> {
    require_uuid("host", host_id)?;
    require_uuid("delivery", acked.delivery_id())?;
    let path = format!(
        "/api/hub/hosts/{host_id}/deliveries/{}/ack",
        acked.delivery_id()
    );
    let mut body = serde_json::json!({ "outcome": acked.outcome().as_str() });
    if let Some(r) = acked.reason() {
        body["reason"] = Value::String(r.to_string());
    }
    post_json(http, origin, credential, ACK, &path, &body).map(|_| ())
}

/// Ask the hub to retire `host_id` (platform draft 008 section 3.4).
pub fn retire(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
) -> Result<(), Error> {
    require_uuid("host", host_id)?;
    let path = format!("/api/hub/hosts/{host_id}/retire");
    post_json(
        http,
        origin,
        credential,
        RETIRE,
        &path,
        &Value::Object(Default::default()),
    )
    .map(|_| ())
}
