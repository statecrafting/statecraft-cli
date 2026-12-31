//! The one HTTP client (spec 038 section 3.4): blocking, no redirects, no
//! cookies, and errors that name a request by method and route template.
//!
//! Redirects are not followed: a `3xx` is an answer like any other, so a
//! bearer token is never carried to a location the cell's response chose.
//! A plain `http` cell is reached on this computer directly (see
//! [`crate::loopback`]), whatever proxy the environment names.

use crate::Error;
use crate::loopback::Loopback;
use std::time::{Duration, Instant};
use ureq::unversioned::transport::DefaultConnector;

/// The largest response body read, in bytes.
pub const MAX_BODY: u64 = 64 << 20;

/// A response: its status, its `WWW-Authenticate` header and its body.
#[derive(Clone, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// `WWW-Authenticate`, when present.
    pub www_authenticate: Option<String>,
    /// The body bytes.
    pub body: Vec<u8>,
}

impl std::fmt::Debug for Reply {
    // A body can carry a token (a token response does), so it is never
    // rendered.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reply")
            .field("status", &self.status)
            .field("www_authenticate", &self.www_authenticate)
            .field("body", &format_args!("<{} bytes>", self.body.len()))
            .finish()
    }
}

/// One request's identity, for errors: never the URL.
#[derive(Debug, Clone, Copy)]
pub struct Route {
    /// The method.
    pub method: &'static str,
    /// The route template.
    pub template: &'static str,
}

/// The body a request sends.
pub enum Body<'a> {
    /// No body.
    None,
    /// `application/x-www-form-urlencoded`.
    Form(&'a [(&'a str, &'a str)]),
    /// A body with its content type.
    Bytes {
        /// The content type.
        content_type: &'a str,
        /// The bytes.
        bytes: &'a [u8],
    },
}

/// The client.
pub struct Http {
    /// For `https` cells.
    agent: ureq::Agent,
    /// For plain `http` cells: this computer only, and no proxy.
    direct: ureq::Agent,
    /// When every request must have ended, for a client made by
    /// [`Http::until`].
    deadline: Option<Instant>,
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    /// A client with a 60-second overall timeout per request.
    pub fn new() -> Http {
        Http::within(Duration::from_secs(60))
    }

    /// A client whose every request, its answer included, ends within `limit`.
    pub fn within(limit: Duration) -> Http {
        let config = || {
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(0)
                .save_redirect_history(false)
                .timeout_global(Some(limit))
                .user_agent(concat!("statecraft-cli/", env!("CARGO_PKG_VERSION")))
        };
        Http {
            agent: config().https_only(true).build().into(),
            direct: ureq::Agent::with_parts(
                config().proxy(None).build(),
                DefaultConnector::default(),
                Loopback,
            ),
            deadline: None,
        }
    }

    /// A client whose requests, all of them together, end within `limit` of
    /// now. One made after that is not sent and fails as `timed out`.
    pub fn until(limit: Duration) -> Http {
        Http {
            deadline: Some(Instant::now() + limit),
            ..Http::within(limit)
        }
    }

    /// Send one request. `bearer` adds `Authorization: Bearer`; `headers`
    /// adds the rest. Never a cookie.
    pub fn send(
        &self,
        route: Route,
        url: &str,
        bearer: Option<&str>,
        headers: &[(&str, &str)],
        body: Body<'_>,
    ) -> Result<Reply, Error> {
        let failed = |why: String| Error::Failed {
            method: route.method,
            route: route.template,
            why,
        };
        // A ureq error renders the URL; only its kind is kept.
        let describe = |e: ureq::Error| -> String {
            match e {
                ureq::Error::Io(io) => format!("transport: {}", io.kind()),
                ureq::Error::Timeout(_) => "timed out".to_string(),
                ureq::Error::HostNotFound => "host not found".to_string(),
                ureq::Error::ConnectionFailed => "connection failed".to_string(),
                ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "TLS failure".to_string(),
                ureq::Error::BodyExceedsLimit(_) => "response too large".to_string(),
                _ => "request failed".to_string(),
            }
        };
        let left = match self.deadline {
            None => None,
            Some(at) => match at.checked_duration_since(Instant::now()) {
                Some(left) if !left.is_zero() => Some(left),
                _ => return Err(failed("timed out".to_string())),
            },
        };
        let agent = if url.starts_with("http://") {
            &self.direct
        } else {
            &self.agent
        };
        let auth = bearer.map(|t| format!("Bearer {t}"));
        let result = match route.method {
            "GET" => {
                let mut req = agent.get(url);
                if let Some(left) = left {
                    req = req.config().timeout_global(Some(left)).build();
                }
                if let Some(a) = &auth {
                    req = req.header("Authorization", a.as_str());
                }
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.call()
            }
            "POST" => {
                let mut req = agent.post(url);
                if let Some(left) = left {
                    req = req.config().timeout_global(Some(left)).build();
                }
                if let Some(a) = &auth {
                    req = req.header("Authorization", a.as_str());
                }
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                match body {
                    Body::None => req.send_empty(),
                    Body::Form(fields) => req.send_form(fields.iter().copied()),
                    Body::Bytes {
                        content_type,
                        bytes,
                    } => req.header("Content-Type", content_type).send(bytes),
                }
            }
            other => return Err(failed(format!("unsupported method {other}"))),
        };
        let response = result.map_err(|e| failed(describe(e)))?;
        let status = response.status().as_u16();
        let www_authenticate = response
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = response
            .into_body()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .map_err(|e| failed(describe(e)))?;
        Ok(Reply {
            status,
            www_authenticate,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 213 section 3.2: the plain `http` side asks its own resolver. With
    /// the dot, the system's would answer with this computer, where something
    /// listens.
    #[test]
    fn the_plain_http_side_looks_up_no_name() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://localhost.:{port}/");
        let asked = Http::new().direct.get(url).call();
        assert!(matches!(asked, Err(ureq::Error::HostNotFound)), "{asked:?}");
        assert!(listener.accept().is_err());
    }
}
