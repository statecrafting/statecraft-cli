//! The loopback authentication gateway (spec 051).
//!
//! For an unwitnessed authenticated attempt the supervisor binds a gateway on
//! a loopback port before the child starts (section 3.1). The child is given
//! the gateway's address and a token minted for its attempt (section 3.2);
//! the gateway checks that token, replaces it with the operator's token read
//! from spec 042's store, and forwards to the one provider authority the
//! adapter names. It answers anything else with 401 and forwards nothing, and
//! once the attempt has an outcome it drops the attempt's token, so a copy
//! the child made is refused.
//!
//! The operator's token is held in this process's memory only. The gateway
//! writes it to no file, no record and no answer; the one file it writes is
//! the attempt's token, owner-only and no-replace, in the attempt's per-run
//! configuration directory.
//!
//! The gateway is not a proxy. It accepts origin-form requests only (no
//! `CONNECT`, no absolute URI), forwards one request per connection with
//! `Connection: close` on both sides, and its destination is the
//! [`Upstream`] it was started with, never a header the child sent.
//!
//! Spec 095: as it relays a response to a usage-bearing request, the gateway
//! reads the usage the provider reported into the attempt's [`Meter`], and
//! once a limit of the work order is spent it forwards nothing further.
//!
//! Spec 114: while a limit is set, it forwards only a request it can count,
//! and a usage-bearing response it cannot read spends the limit.

pub mod usage;
pub use usage::{Limits, Meter, Spent};

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use statecraft_adapter_claude_code::gateway::Route;
use statecraft_secret::SecretString;

/// The attempt token's file name inside the per-run configuration directory.
pub const TOKEN_FILE: &str = "gateway-token";

/// A prefix that names a leaked attempt token for what it is.
const TOKEN_PREFIX: &str = "statecraft-attempt-";

/// The largest request or response head accepted, in bytes.
const MAX_HEAD: usize = 64 * 1024;

/// The largest single head line or chunk-size line, in bytes.
const MAX_LINE: usize = 8 * 1024;

/// The largest request body forwarded, in bytes after chunk framing is
/// removed (spec 098 R-1). It is set at or above the provider's published
/// Messages API request limit, so it never refuses a request the provider
/// would serve; a body of exactly this size is forwarded.
const MAX_BODY: u64 = 128 * 1024 * 1024;

/// How long the gateway waits on the child between bytes of a request.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(60);

/// How long an [`Upstream`] connection waits on the provider between bytes
/// of a response. A streamed response can be quiet for a long time while the
/// model works.
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(600);

/// Request headers that are the gateway's to set, or are hop-by-hop, and are
/// never forwarded as the child sent them.
const DROPPED: &[&str] = &[
    "host",
    "authorization",
    "x-api-key",
    "proxy-authorization",
    "proxy-connection",
    "connection",
    "keep-alive",
    "te",
    "upgrade",
    "content-length",
    "transfer-encoding",
    // Spec 095 section 3.1: the gateway asks for an unencoded response.
    "accept-encoding",
];

/// A connection to the provider authority.
pub trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// Where the gateway forwards: the one authority its adapter names.
pub trait Upstream: Send + Sync {
    /// The authority's host, sent as `Host`.
    fn host(&self) -> &str;
    /// A fresh connection to the authority, over TLS in production.
    fn connect(&self) -> io::Result<Box<dyn Stream>>;
}

/// The production upstream for `route`: TLS to `route.host:route.port`,
/// verified against the bundled web PKI roots with the `ring` provider (spec
/// 051 section 5, 2026-11-02). No system trust store is read, so what the
/// gateway trusts does not depend on the host it runs on.
#[must_use]
pub fn provider_upstream(route: &Route) -> Arc<dyn Upstream> {
    Arc::new(Tls {
        host: route.host,
        port: route.port,
        config: tls_config(),
    })
}

fn tls_config() -> Option<Arc<rustls::ClientConfig>> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()
        .map(|builder| Arc::new(builder.with_root_certificates(roots).with_no_client_auth()))
}

struct Tls {
    host: &'static str,
    port: u16,
    /// `None` only if the provider offers no safe protocol version, which
    /// the bundled `ring` provider always does; every forward then fails.
    config: Option<Arc<rustls::ClientConfig>>,
}

impl Upstream for Tls {
    fn host(&self) -> &str {
        self.host
    }
    fn connect(&self) -> io::Result<Box<dyn Stream>> {
        let config = self
            .config
            .clone()
            .ok_or_else(|| io::Error::other("no TLS protocol version is available"))?;
        let name = rustls::pki_types::ServerName::try_from(self.host)
            .map_err(io::Error::other)?
            .to_owned();
        let connection = rustls::ClientConnection::new(config, name).map_err(io::Error::other)?;
        let tcp = TcpStream::connect((self.host, self.port))?;
        tcp.set_read_timeout(Some(UPSTREAM_TIMEOUT))?;
        tcp.set_write_timeout(Some(UPSTREAM_TIMEOUT))?;
        Ok(Box::new(rustls::StreamOwned::new(connection, tcp)))
    }
}

/// A token held in memory only, as spec 046's one secret type: redacted when
/// shown, zeroed when dropped, and read only through `expose`.
#[derive(Debug)]
struct Held(SecretString);

impl Held {
    fn new(value: SecretString) -> Self {
        Self(value)
    }
    fn matches(&self, presented: &[u8]) -> bool {
        let held = self.0.expose().as_bytes();
        // Constant time in the presented token's content.
        held.len() == presented.len()
            && held
                .iter()
                .zip(presented)
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }
}

/// Why a gateway could not be opened. Never carries a token.
#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    /// The listener could not be bound, or is not on loopback.
    #[error("the provider gateway could not bind a loopback endpoint: {0}")]
    Bind(String),
    /// The attempt token could not be minted or written.
    #[error("the provider gateway's attempt token could not be written: {0}")]
    Token(String),
    /// The operator's credential is not one header value: it is empty or
    /// carries a control byte, so forwarding it would end the header line.
    #[error("the operator's provider credential is not a single header value")]
    Credential,
}

struct State {
    preflight: (&'static str, &'static str),
    route: Route,
    meter: Arc<Meter>,
    attempt: Mutex<Option<Held>>,
    operator: Held,
    upstream: Arc<dyn Upstream>,
    stopping: AtomicBool,
}

impl State {
    fn admits(&self, presented: Option<&[u8]>) -> bool {
        let Some(presented) = presented else {
            return false;
        };
        self.attempt
            .lock()
            .map(|held| held.as_ref().is_some_and(|t| t.matches(presented)))
            .unwrap_or(false)
    }
}

/// A running gateway for one attempt. Dropping it revokes the attempt's
/// token, stops accepting and waits for the acceptor.
pub struct Gateway {
    address: SocketAddr,
    attempt_token: SecretString,
    token_file: PathBuf,
    state: Arc<State>,
    acceptor: Option<JoinHandle<()>>,
}

#[cfg(debug_assertions)]
struct PlainUpstream {
    address: SocketAddr,
}

#[cfg(debug_assertions)]
impl Upstream for PlainUpstream {
    fn host(&self) -> &str {
        "provider.invalid"
    }
    fn connect(&self) -> io::Result<Box<dyn Stream>> {
        let stream = TcpStream::connect(self.address)?;
        stream.set_read_timeout(Some(UPSTREAM_TIMEOUT))?;
        Ok(Box::new(stream))
    }
}

/// The upstream an attempt's gateway forwards to: [`provider_upstream`], or
/// in a debug build a plain-TCP stand-in on the loopback address
/// `STATECRAFT_TEST_GATEWAY_UPSTREAM` names, so the run path's tests can
/// account a stand-in provider's responses end to end (spec 095 V-1). A
/// release build never reads the variable.
#[must_use]
pub fn attempt_upstream(route: &Route) -> Arc<dyn Upstream> {
    #[cfg(debug_assertions)]
    if let Some(address) = std::env::var("STATECRAFT_TEST_GATEWAY_UPSTREAM")
        .ok()
        .and_then(|a| a.parse::<SocketAddr>().ok())
        .filter(|a| a.ip().is_loopback())
    {
        return Arc::new(PlainUpstream { address });
    }
    provider_upstream(route)
}

impl std::fmt::Debug for Gateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gateway")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Gateway {
    /// Open a gateway for one attempt on a fresh `127.0.0.1` port: bind
    /// first, then mint the attempt's token and write it, owner-only and
    /// no-replace, as [`TOKEN_FILE`] in `configuration`, then accept. A bind
    /// that fails writes nothing.
    pub fn open(
        route: &Route,
        operator: SecretString,
        configuration: &Path,
        upstream: Arc<dyn Upstream>,
    ) -> Result<Self, GatewayError> {
        Self::open_at(loopback(), route, operator, configuration, upstream)
    }

    /// [`Gateway::open`] at an exact address, which must be loopback.
    pub fn open_at(
        address: SocketAddr,
        route: &Route,
        operator: SecretString,
        configuration: &Path,
        upstream: Arc<dyn Upstream>,
    ) -> Result<Self, GatewayError> {
        // The credential is written into every forwarded request's head, so
        // it is checked as the client's header values are (RFC 9110 section
        // 5.5): a trailing newline from a credential file would otherwise
        // add a header to each upstream request.
        let value = operator.expose().as_bytes();
        if value.is_empty() || value.iter().any(|&b| b < 0x20 || b == 0x7f) {
            return Err(GatewayError::Credential);
        }
        let operator = Held::new(operator);
        if !address.ip().is_loopback() {
            return Err(GatewayError::Bind(format!("{address} is not loopback")));
        }
        let listener =
            TcpListener::bind(address).map_err(|e| GatewayError::Bind(refused(address, &e)))?;
        // The acceptor polls, so stopping never depends on a wake-up
        // connection reaching it.
        listener
            .set_nonblocking(true)
            .map_err(|e| GatewayError::Bind(e.kind().to_string()))?;
        let address = listener
            .local_addr()
            .map_err(|e| GatewayError::Bind(e.kind().to_string()))?;
        let attempt_token =
            SecretString::new(mint().map_err(|e| GatewayError::Token(e.kind().to_string()))?);
        let token_file = configuration.join(TOKEN_FILE);
        write_token_file(&token_file, attempt_token.expose())
            .map_err(|e| GatewayError::Token(e.kind().to_string()))?;
        let state = Arc::new(State {
            preflight: route.preflight,
            route: *route,
            meter: Arc::new(Meter::new(route.usage_dialect)),
            attempt: Mutex::new(Some(Held::new(attempt_token.clone()))),
            operator,
            upstream,
            stopping: AtomicBool::new(false),
        });
        let accepting = Arc::clone(&state);
        let acceptor = std::thread::Builder::new()
            .name("statecraft-provider-gateway".into())
            .spawn(move || accept(&listener, &accepting))
            .map_err(|e| {
                // No gateway will serve this token: its file goes with it.
                let _ = std::fs::remove_file(&token_file);
                GatewayError::Bind(e.kind().to_string())
            })?;
        Ok(Self {
            address,
            attempt_token,
            token_file,
            state,
            acceptor: Some(acceptor),
        })
    }

    /// The loopback endpoint the child's confinement grants.
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The base URL the provider is pointed at.
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// The attempt's token: the child's, and worth nothing once revoked.
    #[must_use]
    pub fn attempt_token(&self) -> &str {
        self.attempt_token.expose()
    }

    /// The owner-only file the attempt's token was written to.
    #[must_use]
    pub fn token_file(&self) -> &Path {
        &self.token_file
    }

    /// The attempt's usage and limits (spec 095), shared with the supervisor.
    #[must_use]
    pub fn meter(&self) -> Arc<Meter> {
        Arc::clone(&self.state.meter)
    }

    /// The attempt has an outcome: refuse its token from now on. Idempotent.
    pub fn revoke(&self) {
        if let Ok(mut held) = self.state.attempt.lock() {
            *held = None;
        }
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.revoke();
        self.state.stopping.store(true, Ordering::SeqCst);
        // The acceptor sees `stopping` within one poll interval and returns.
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
        // The attempt token dies with the gateway, so its file goes too,
        // whatever owns the directory it is in.
        let _ = std::fs::remove_file(&self.token_file);
    }
}

/// A random attempt token: 32 bytes from the system's random source, hex,
/// drawn as two of the launch's nonces. In a debug build given
/// `STATECRAFT_TEST_NONCE_SEED` they come from that sequence, so spec 040's
/// differential tests see the same token on both sides; a release build
/// never reads the variable.
fn mint() -> io::Result<String> {
    Ok(format!(
        "{TOKEN_PREFIX}{}{}",
        crate::launch::fresh_nonce()?,
        crate::launch::fresh_nonce()?
    ))
}

/// Where [`Gateway::open`] binds: a fresh `127.0.0.1` port, or in a debug
/// build the port `STATECRAFT_TEST_GATEWAY_PORT` names, so spec 040's
/// differential tests see the same endpoint, and so the same confinement
/// digest, on both sides. A release build never reads the variable.
fn loopback() -> SocketAddr {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("STATECRAFT_TEST_GATEWAY_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
    {
        return SocketAddr::from(([127, 0, 0, 1], port));
    }
    SocketAddr::from(([127, 0, 0, 1], 0))
}

/// A refused bind's text: the error kind and, when a named port was in use,
/// each holder found or why none was (spec 096 section 3.4). Looked up on
/// the bind's own failure, never before it.
fn refused(address: SocketAddr, error: &io::Error) -> String {
    match statecraft_adapter::sockets::refused_bind(address.port(), error) {
        Some(holder) if address.port() != 0 => format!("{}: {holder}", error.kind()),
        _ => error.kind().to_string(),
    }
}

fn write_token_file(path: &Path, token: &str) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    // This call created the file (create_new), so a write that fails removes
    // it: no partial token is left to refuse the next open.
    let written = file
        .write_all(token.as_bytes())
        .and_then(|()| file.sync_all());
    if written.is_err() {
        let _ = std::fs::remove_file(path);
    }
    written
}

/// How long the acceptor waits between polls of a nonblocking listener.
const ACCEPT_POLL: Duration = Duration::from_millis(20);

fn accept(listener: &TcpListener, state: &Arc<State>) {
    while !state.stopping.load(Ordering::SeqCst) {
        let connection = match listener.accept() {
            Ok((connection, _)) => connection,
            // Nothing waiting, or a transient failure such as no free
            // descriptor: wait one interval either way, never spin.
            Err(_) => {
                std::thread::sleep(ACCEPT_POLL);
                continue;
            }
        };
        // An accepted socket can inherit the listener's nonblocking mode;
        // a connection is served blocking.
        if connection.set_nonblocking(false).is_err() {
            continue;
        }
        let serving = Arc::clone(state);
        let _ = std::thread::Builder::new()
            .name("statecraft-provider-gateway-connection".into())
            .spawn(move || {
                let _ = serve(connection, &serving);
            });
    }
}

/// How a request's body is delimited.
#[derive(Debug, PartialEq, Eq)]
enum Framing {
    None,
    Length(u64),
    Chunked,
}

/// A parsed request head. Header names are kept as sent. Deliberately not
/// `Debug`: its headers carry the attempt's token.
struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    framing: Framing,
}

impl Request {
    fn parse(head: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(head).ok()?;
        let mut lines = text.split("\r\n");
        let mut start = lines.next()?.split(' ');
        let (method, target, version) = (start.next()?, start.next()?, start.next()?);
        if start.next().is_some()
            || !matches!(version, "HTTP/1.1" | "HTTP/1.0")
            || method.is_empty()
            || !method.bytes().all(|b| b.is_ascii_uppercase())
            || method == "CONNECT"
            || !target.starts_with('/')
            || target.starts_with("//")
            || !target.bytes().all(|b| b.is_ascii_graphic())
        {
            return None;
        }
        let mut headers = Vec::new();
        for line in lines.filter(|line| !line.is_empty()) {
            if line.starts_with([' ', '\t']) {
                return None;
            }
            let (name, value) = line.split_once(':')?;
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
                return None;
            }
            // A field value is never forwarded with a control byte: a bare CR
            // or LF in it would end the line upstream and add a header the
            // gateway never read (RFC 9110 section 5.5).
            if value.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
                return None;
            }
            headers.push((name.to_string(), value.trim().to_string()));
        }
        let lengths: Vec<&str> = values(&headers, "content-length").collect();
        let encodings: Vec<&str> = values(&headers, "transfer-encoding").collect();
        let framing = match (lengths.as_slice(), encodings.as_slice()) {
            ([], []) => Framing::None,
            ([], [encoding]) if encoding.eq_ignore_ascii_case("chunked") => Framing::Chunked,
            (lengths, []) if lengths.windows(2).all(|w| w[0] == w[1]) => {
                Framing::Length(lengths[0].parse().ok()?)
            }
            _ => return None,
        };
        Some(Self {
            method: method.into(),
            target: target.into(),
            headers,
            framing,
        })
    }

    /// The bearer token presented, if exactly one `Authorization` header
    /// carries one.
    fn bearer(&self) -> Option<&[u8]> {
        let mut found = values(&self.headers, "authorization");
        let value = found.next()?;
        if found.next().is_some() {
            return None;
        }
        let (scheme, token) = value.split_once(' ')?;
        scheme
            .eq_ignore_ascii_case("bearer")
            .then(|| token.trim().as_bytes())
    }

    /// The head sent upstream: the child's headers less [`DROPPED`], the
    /// authority's `Host`, the operator's token and `Connection: close`.
    fn forwarded(&self, host: &str, operator: &Held) -> Vec<u8> {
        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {host}\r\n",
            self.method, self.target
        )
        .into_bytes();
        for (name, value) in &self.headers {
            if !DROPPED.iter().any(|d| name.eq_ignore_ascii_case(d)) {
                head.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
            }
        }
        head.extend_from_slice(b"Authorization: Bearer ");
        head.extend_from_slice(operator.0.expose().as_bytes());
        head.extend_from_slice(b"\r\n");
        head.extend_from_slice(b"Accept-Encoding: identity\r\n");
        match self.framing {
            Framing::None => {}
            Framing::Length(n) => {
                head.extend_from_slice(format!("Content-Length: {n}\r\n").as_bytes())
            }
            Framing::Chunked => head.extend_from_slice(b"Transfer-Encoding: chunked\r\n"),
        }
        head.extend_from_slice(b"Connection: close\r\n\r\n");
        head
    }
}

/// The values of every header named `wanted`, case-insensitively.
fn values<'a>(
    headers: &'a [(String, String)],
    wanted: &'a str,
) -> impl Iterator<Item = &'a str> + 'a {
    headers
        .iter()
        .filter(move |(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(_, value)| value.as_str())
}

/// Read one line, bounded, including its `\n`. Empty at end of stream.
fn read_line(reader: &mut impl BufRead, limit: usize) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    reader.take(limit as u64 + 1).read_until(b'\n', &mut line)?;
    if line.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    Ok(line)
}

/// Read a head through its blank line, without the blank line. `None` when
/// the peer closed before sending a byte, as the self-test's connect does.
fn read_head(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut head = Vec::new();
    loop {
        let line = read_line(reader, MAX_LINE)?;
        if line.is_empty() {
            return if head.is_empty() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        if line == b"\r\n" || line == b"\n" {
            if head.is_empty() {
                continue;
            }
            return Ok(Some(head));
        }
        if head.len() + line.len() > MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "head too large"));
        }
        let trimmed = line.strip_suffix(b"\n").unwrap_or(&line);
        let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
        if !head.is_empty() {
            head.extend_from_slice(b"\r\n");
        }
        head.extend_from_slice(trimmed);
    }
}

fn respond(client: &mut TcpStream, status: &str) -> io::Result<()> {
    client.write_all(
        format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
    )?;
    client.flush()?;
    let _ = client.shutdown(Shutdown::Write);
    Ok(())
}

/// The body of the `403` a request gets when a limit is set and the gateway
/// cannot count it (spec 114 section 3.1), in the Messages API's error form.
pub const UNCOUNTED_BODY: &str = "{\"type\":\"error\",\"error\":{\"type\":\"permission_error\",\"message\":\"statecraft: this attempt has a token or cost limit, and the gateway forwards only requests it can count; this one was not forwarded\"}}";

/// Spec 114 section 3.1: answer a request the limit's gateway cannot count,
/// without forwarding it.
fn refuse_uncounted(client: &mut TcpStream) -> io::Result<()> {
    client.write_all(
        format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{UNCOUNTED_BODY}",
            UNCOUNTED_BODY.len()
        )
        .as_bytes(),
    )?;
    client.flush()?;
    let _ = client.shutdown(Shutdown::Write);
    Ok(())
}

fn copy_exact(from: &mut impl Read, to: &mut impl Write, n: u64) -> io::Result<()> {
    if io::copy(&mut from.take(n), to)? != n {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// What became of a request body.
#[derive(Debug, PartialEq, Eq)]
enum Body {
    /// Relayed whole, through its framing.
    Sent,
    /// Its next chunk would have taken it past [`MAX_BODY`]: that chunk and
    /// the terminating chunk were not sent, so the upstream request is
    /// incomplete (spec 098 section 3.1).
    OverCap,
}

/// Relay a request body as its framing delimits it, and no further. A
/// declared length is checked against [`MAX_BODY`] before this is reached;
/// a chunked body is checked chunk by chunk, before the chunk's size line
/// is sent.
fn relay_body(from: &mut impl BufRead, to: &mut impl Write, framing: &Framing) -> io::Result<Body> {
    match framing {
        Framing::None => Ok(Body::Sent),
        Framing::Length(n) => copy_exact(from, to, *n).map(|()| Body::Sent),
        Framing::Chunked => {
            let mut total: u64 = 0;
            loop {
                let line = read_line(from, MAX_LINE)?;
                if line.is_empty() {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                let size = std::str::from_utf8(&line)
                    .ok()
                    .and_then(|l| l.trim().split(';').next())
                    .and_then(|s| u64::from_str_radix(s.trim(), 16).ok())
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "chunk size"))?;
                if size > MAX_BODY - total {
                    return Ok(Body::OverCap);
                }
                total += size;
                to.write_all(&line)?;
                if size == 0 {
                    // Trailers, through the blank line.
                    loop {
                        let trailer = read_line(from, MAX_LINE)?;
                        if trailer.is_empty() {
                            return Err(io::ErrorKind::UnexpectedEof.into());
                        }
                        to.write_all(&trailer)?;
                        if trailer == b"\r\n" || trailer == b"\n" {
                            return Ok(Body::Sent);
                        }
                    }
                }
                copy_exact(from, to, size)?;
                let end = read_line(from, 2)?;
                if end != b"\r\n" && end != b"\n" {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "chunk end"));
                }
                to.write_all(&end)?;
            }
        }
    }
}

/// Relay the provider's response: its head with `Connection: close` in
/// place of any connection header, then every byte until it closes. When
/// `meter` is given the request carries usage, and a tap reads it from the
/// bytes after each is written to the child (spec 095 section 3.1).
/// `in_flight` counts the request as in flight until its tap is open (spec
/// 114 section 3.3).
fn relay_response(
    upstream: Box<dyn Stream>,
    client: &mut TcpStream,
    meter: Option<&Meter>,
    in_flight: Option<usage::InFlight<'_>>,
) -> io::Result<()> {
    let mut upstream = BufReader::new(upstream);
    let head = match read_head(&mut upstream) {
        Ok(Some(head)) => head,
        failed => {
            // Spec 095 section 3.2: the request was forwarded and may have
            // been spent, so a response with no head to read is counted
            // unreadable, never nowhere.
            if let Some(meter) = meter {
                meter.unreadable();
            }
            return Err(failed
                .err()
                .unwrap_or_else(|| io::ErrorKind::UnexpectedEof.into()));
        }
    };
    let text = String::from_utf8_lossy(&head);
    let mut tap = meter.and_then(|meter| match usage::Head::parse(&text) {
        Some(parsed) => usage::Tap::open(meter, &parsed),
        None => {
            meter.unreadable();
            None
        }
    });
    // The tap, if any, now counts the request in flight.
    drop(in_flight);
    let mut lines = text.split("\r\n");
    let mut rewritten = format!("{}\r\n", lines.next().unwrap_or_default());
    for line in lines {
        let name = line.split(':').next().unwrap_or_default();
        if !name.eq_ignore_ascii_case("connection") && !name.eq_ignore_ascii_case("keep-alive") {
            rewritten.push_str(line);
            rewritten.push_str("\r\n");
        }
    }
    rewritten.push_str("Connection: close\r\n\r\n");
    client.write_all(rewritten.as_bytes())?;
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let n = match upstream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        client.write_all(&buffer[..n])?;
        if let Some(tap) = tap.as_mut() {
            tap.feed(&buffer[..n]);
        }
    }
    // The tap's reading ends here, or where an early return dropped it.
    drop(tap);
    client.flush()?;
    let _ = client.shutdown(Shutdown::Write);
    Ok(())
}

fn serve(mut client: TcpStream, state: &State) -> io::Result<()> {
    client.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    let mut reader = BufReader::new(client.try_clone()?);
    let Some(head) = read_head(&mut reader)? else {
        return Ok(());
    };
    let Some(request) = Request::parse(&head) else {
        return respond(&mut client, "400 Bad Request");
    };
    if !state.admits(request.bearer()) {
        return respond(&mut client, "401 Unauthorized");
    }
    if (request.method.as_str(), request.target.as_str()) == state.preflight {
        // Section 5: the preflight is answered here, and nothing is forwarded.
        return respond(&mut client, "200 OK");
    }
    let carries = state.route.carries_usage(&request.method, &request.target);
    let in_flight = match state.meter.admit(&request.method, &request.target, carries) {
        // Spec 095 section 3.4: a limit is spent, so nothing further of the
        // attempt is forwarded.
        usage::Admission::Spent => return respond(&mut client, "429 Too Many Requests"),
        // Spec 114 section 3.1: under a limit, only what can be counted is
        // forwarded.
        usage::Admission::Uncounted => return refuse_uncounted(&mut client),
        usage::Admission::Forward(in_flight) => in_flight,
    };
    if matches!(request.framing, Framing::Length(n) if n > MAX_BODY) {
        // Spec 098 R-1: refused before a provider connection is opened, and
        // the body is not read.
        return respond(&mut client, "413 Content Too Large");
    }
    let mut upstream = match state.upstream.connect() {
        Ok(upstream) => upstream,
        Err(_) => return respond(&mut client, "502 Bad Gateway"),
    };
    upstream.write_all(&request.forwarded(state.upstream.host(), &state.operator))?;
    if relay_body(&mut reader, &mut upstream, &request.framing)? == Body::OverCap {
        // Closing the provider connection without the rest of the body
        // leaves it an incomplete request; no provider byte has reached the
        // child yet, so the child's answer is the gateway's own.
        drop(upstream);
        return respond(&mut client, "413 Content Too Large");
    }
    upstream.flush()?;
    relay_response(
        upstream,
        &mut client,
        carries.then_some(&*state.meter),
        in_flight,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_adapter_claude_code::gateway::ROUTE;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;

    const OPERATOR: &str = "operator-token-0051";

    #[test]
    fn the_production_upstream_is_tls_to_the_routes_one_authority_with_bundled_roots() {
        let upstream = provider_upstream(&ROUTE);
        assert_eq!(upstream.host(), "api.anthropic.com");
        // The ring provider offers a safe protocol version, so a config is
        // built, from the bundled roots alone.
        assert!(tls_config().is_some());
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
    }

    /// A plain-TCP stand-in for the provider: records each request it
    /// receives and answers with `answer`. Test-only: production forwards
    /// over TLS to the adapter's authority.
    struct Recording {
        address: SocketAddr,
    }

    impl Upstream for Recording {
        fn host(&self) -> &str {
            "provider.invalid"
        }
        fn connect(&self) -> io::Result<Box<dyn Stream>> {
            let stream = TcpStream::connect(self.address)?;
            stream.set_read_timeout(Some(UPSTREAM_TIMEOUT))?;
            Ok(Box::new(stream))
        }
    }

    fn recording(answer: &'static [u8]) -> (Arc<dyn Upstream>, mpsc::Receiver<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, received) = mpsc::channel();
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let mut connection = connection.unwrap();
                connection
                    .set_read_timeout(Some(Duration::from_millis(500)))
                    .unwrap();
                let mut bytes = Vec::new();
                let _ = connection.read_to_end(&mut bytes);
                connection.write_all(answer).unwrap();
                sender.send(bytes).unwrap();
            }
        });
        (Arc::new(Recording { address }), received)
    }

    fn exchange(gateway: &Gateway, request: &str) -> String {
        let mut client = TcpStream::connect(gateway.address()).unwrap();
        client.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer
    }

    fn open(upstream: Arc<dyn Upstream>) -> (tempfile::TempDir, Gateway) {
        let configuration = tempfile::tempdir().unwrap();
        let gateway =
            Gateway::open(&ROUTE, OPERATOR.into(), configuration.path(), upstream).unwrap();
        (configuration, gateway)
    }

    #[test]
    fn an_operator_credential_that_is_not_one_header_value_opens_nothing() {
        for bad in ["", "sk-operator\n", "sk-op\rX-Injected: b", "sk-\u{7f}"] {
            let configuration = tempfile::tempdir().unwrap();
            let (upstream, _) = recording(b"");
            let refused = Gateway::open(&ROUTE, bad.into(), configuration.path(), upstream);
            assert!(matches!(refused, Err(GatewayError::Credential)), "{bad:?}");
            assert!(!configuration.path().join(TOKEN_FILE).exists(), "{bad:?}");
        }
    }

    #[test]
    fn the_attempt_token_is_written_owner_only_once_and_is_not_the_operators() {
        let (upstream, _) = recording(b"");
        let (configuration, gateway) = open(upstream);
        assert!(gateway.address().ip().is_loopback());
        assert_eq!(gateway.base_url(), format!("http://{}", gateway.address()));
        let file = configuration.path().join(TOKEN_FILE);
        assert_eq!(gateway.token_file(), file.as_path());
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            gateway.attempt_token()
        );
        assert!(gateway.attempt_token().starts_with(TOKEN_PREFIX));
        assert!(!gateway.attempt_token().contains(OPERATOR));
        // No-replace: a second gateway in the same directory refuses.
        let (upstream, _) = recording(b"");
        let again = Gateway::open(&ROUTE, OPERATOR.into(), configuration.path(), upstream);
        assert!(matches!(again, Err(GatewayError::Token(_))));
        assert!(!format!("{gateway:?}").contains(gateway.attempt_token()));
    }

    #[test]
    fn a_request_is_forwarded_with_the_operators_token_in_place_of_the_attempts() {
        let (upstream, received) =
            recording(b"HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nContent-Length: 2\r\n\r\nok");
        let (_dir, gateway) = open(upstream);
        let request = format!(
            "POST /v1/messages?beta=true HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nx-api-key: stray\r\nanthropic-beta: oauth-2025-04-20\r\nContent-Length: 4\r\nConnection: keep-alive\r\n\r\nbody",
            gateway.address(),
            gateway.attempt_token()
        );
        let answer = exchange(&gateway, &request);
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
        assert!(answer.contains("Connection: close\r\n"), "{answer}");
        assert!(!answer.contains("keep-alive"), "{answer}");
        assert!(answer.ends_with("\r\n\r\nok"), "{answer}");
        let forwarded = String::from_utf8(received.recv().unwrap()).unwrap();
        assert!(
            forwarded
                .starts_with("POST /v1/messages?beta=true HTTP/1.1\r\nHost: provider.invalid\r\n"),
            "{forwarded}"
        );
        assert!(forwarded.contains(&format!("Authorization: Bearer {OPERATOR}\r\n")));
        assert!(forwarded.contains("anthropic-beta: oauth-2025-04-20\r\n"));
        assert!(!forwarded.contains(gateway.attempt_token()));
        assert!(!forwarded.contains("x-api-key"));
        assert!(forwarded.contains("Connection: close\r\n"));
        assert!(forwarded.ends_with("\r\n\r\nbody"), "{forwarded}");
    }

    #[test]
    fn a_chunked_body_is_relayed_through_its_last_chunk_and_no_further() {
        let (upstream, received) = recording(b"HTTP/1.1 204 No Content\r\n\r\n");
        let (_dir, gateway) = open(upstream);
        let request = format!(
            "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
            gateway.attempt_token()
        );
        let answer = exchange(&gateway, &request);
        assert!(answer.starts_with("HTTP/1.1 204"), "{answer}");
        let forwarded = String::from_utf8(received.recv().unwrap()).unwrap();
        assert!(forwarded.contains("Transfer-Encoding: chunked\r\n"));
        assert!(
            forwarded.ends_with("\r\n\r\n3\r\nabc\r\n0\r\n\r\n"),
            "{forwarded}"
        );
    }

    /// One piece of a streamed request: literal bytes, or that many filler
    /// bytes, written in slices so no test holds a large body twice.
    enum Part<'a> {
        Bytes(&'a [u8]),
        Fill(u64),
    }

    /// Send `parts` in order and read the answer.
    fn stream(gateway: &Gateway, parts: &[Part<'_>]) -> String {
        let mut client = TcpStream::connect(gateway.address()).unwrap();
        let slice = vec![b'a'; 1024 * 1024];
        for part in parts {
            match part {
                Part::Bytes(bytes) => client.write_all(bytes).unwrap(),
                Part::Fill(n) => {
                    let mut left = *n;
                    while left > 0 {
                        let k = left.min(slice.len() as u64);
                        client
                            .write_all(&slice[..usize::try_from(k).unwrap()])
                            .unwrap();
                        left -= k;
                    }
                }
            }
        }
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Spec 098 R-1 and V-1: a declared body over the cap is answered 413
    /// with no provider connection, a declared body at the cap is forwarded
    /// whole, and a chunked body that would pass the cap is answered 413
    /// while the provider receives neither the over-cap chunk nor a
    /// terminating chunk.
    #[test]
    fn a_body_over_the_cap_is_refused_413_and_the_provider_never_receives_it_whole() {
        assert_eq!(MAX_BODY, 128 * 1024 * 1024);
        let (upstream, received) = recording(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let (_dir, gateway) = open(upstream);
        let t = gateway.attempt_token().to_string();

        // Declared over the cap: refused before any connection, unread.
        let over = exchange(
            &gateway,
            &format!(
                "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {t}\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY + 1
            ),
        );
        assert!(over.starts_with("HTTP/1.1 413 "), "{over}");
        assert!(over.contains("Content-Length: 0\r\n"), "{over}");
        assert!(over.contains("Connection: close\r\n"), "{over}");
        assert!(
            received.recv_timeout(Duration::from_millis(200)).is_err(),
            "a declared body over the cap reached the provider"
        );
        // Without the attempt's token it is a 401, as before.
        let anonymous = exchange(
            &gateway,
            &format!(
                "POST /v1/messages HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY + 1
            ),
        );
        assert!(anonymous.starts_with("HTTP/1.1 401 "), "{anonymous}");

        // Declared at the cap: forwarded whole.
        let head = format!(
            "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {t}\r\nContent-Length: {MAX_BODY}\r\n\r\n"
        );
        let at = stream(
            &gateway,
            &[Part::Bytes(head.as_bytes()), Part::Fill(MAX_BODY)],
        );
        assert!(at.starts_with("HTTP/1.1 200 "), "{at}");
        let forwarded = received.recv().unwrap();
        let body = forwarded
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|i| forwarded.len() - i - 4)
            .unwrap();
        assert_eq!(body as u64, MAX_BODY);

        // Chunked: two chunks reaching the cap exactly, then one more byte.
        // The child sends nothing after that chunk's size line, so the
        // gateway's close leaves no unread request bytes behind.
        let half = MAX_BODY / 2;
        let chunked = format!(
            "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {t}\r\nTransfer-Encoding: chunked\r\n\r\n"
        );
        let size = format!("{half:x}\r\n");
        let over = stream(
            &gateway,
            &[
                Part::Bytes(chunked.as_bytes()),
                Part::Bytes(size.as_bytes()),
                Part::Fill(half),
                Part::Bytes(format!("\r\n{size}").as_bytes()),
                Part::Fill(half),
                Part::Bytes(b"\r\n1\r\n"),
            ],
        );
        assert!(over.starts_with("HTTP/1.1 413 "), "{over}");
        assert!(over.contains("Connection: close\r\n"), "{over}");
        let forwarded = received.recv().unwrap();
        assert!(
            forwarded.ends_with(b"aaaa\r\n"),
            "the over-cap chunk or a terminator was sent"
        );
        assert!(!forwarded.ends_with(b"0\r\n\r\n"));
        assert!(!forwarded.ends_with(b"1\r\n"));

        // The same body terminated at the cap: forwarded whole, terminator
        // included.
        let at = stream(
            &gateway,
            &[
                Part::Bytes(chunked.as_bytes()),
                Part::Bytes(size.as_bytes()),
                Part::Fill(half),
                Part::Bytes(format!("\r\n{size}").as_bytes()),
                Part::Fill(half),
                Part::Bytes(b"\r\n0\r\n\r\n"),
            ],
        );
        assert!(at.starts_with("HTTP/1.1 200 "), "{at}");
        let forwarded = received.recv().unwrap();
        assert!(forwarded.ends_with(b"aaaa\r\n0\r\n\r\n"));
        let filler = forwarded.iter().filter(|&&b| b == b'a').count() as u64;
        // Every filler byte arrived; the head carries a handful of its own.
        assert!((MAX_BODY..MAX_BODY + 64).contains(&filler), "{filler}");
    }

    /// Spec 098 I-1 and V-1: a 3xx is relayed to the child as the provider
    /// sent it, `Location` included, and the gateway makes no second
    /// provider request to follow it.
    #[test]
    fn a_redirect_is_relayed_with_its_location_and_never_followed() {
        for answer in [
            &b"HTTP/1.1 301 Moved Permanently\r\nLocation: https://elsewhere.invalid/v1/messages\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /v1/elsewhere\r\nContent-Length: 0\r\n\r\n"[..],
        ] {
            let (upstream, received) = recording(answer);
            let (_dir, gateway) = open(upstream);
            let relayed = exchange(
                &gateway,
                &format!(
                    "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {}\r\nContent-Length: 4\r\n\r\nbody",
                    gateway.attempt_token()
                ),
            );
            let status = String::from_utf8_lossy(&answer[..12]).into_owned();
            assert!(relayed.starts_with(&status), "{relayed}");
            let location = String::from_utf8_lossy(answer)
                .lines()
                .find(|l| l.starts_with("Location: "))
                .unwrap()
                .to_string();
            assert!(relayed.contains(&format!("{location}\r\n")), "{relayed}");
            let first = String::from_utf8(received.recv().unwrap()).unwrap();
            assert!(first.starts_with("POST /v1/messages HTTP/1.1\r\n"), "{first}");
            assert!(
                received.recv_timeout(Duration::from_millis(300)).is_err(),
                "the gateway followed a redirect"
            );
        }
    }

    #[test]
    fn a_missing_wrong_revoked_or_other_attempts_token_is_refused_and_nothing_is_forwarded() {
        let (upstream, received) = recording(b"HTTP/1.1 200 OK\r\n\r\n");
        let (_dir, gateway) = open(upstream);
        let (other_upstream, _) = recording(b"");
        let (_other_dir, other) = open(other_upstream);
        let ask = |token: Option<&str>| {
            let authorization = token
                .map(|t| format!("Authorization: Bearer {t}\r\n"))
                .unwrap_or_default();
            exchange(
                &gateway,
                &format!("POST /v1/messages HTTP/1.1\r\n{authorization}\r\n"),
            )
        };
        for token in [
            None,
            Some("wrong"),
            Some(other.attempt_token()),
            Some(OPERATOR),
        ] {
            assert!(ask(token).starts_with("HTTP/1.1 401 "), "{token:?}");
        }
        // Two authorization headers are not a token.
        let doubled = format!(
            "GET / HTTP/1.1\r\nAuthorization: Bearer {t}\r\nAuthorization: Bearer {t}\r\n\r\n",
            t = gateway.attempt_token()
        );
        assert!(exchange(&gateway, &doubled).starts_with("HTTP/1.1 401 "));
        let token = gateway.attempt_token().to_string();
        gateway.revoke();
        assert!(ask(Some(&token)).starts_with("HTTP/1.1 401 "));
        assert!(
            received.recv_timeout(Duration::from_millis(200)).is_err(),
            "a refused request reached the provider"
        );
        // Dropped, the gateway accepts nothing at all: the acceptor, which owns
        // the listener, holds the state too. Another process may have the port
        // by now, and a connection's thread may take a moment to end.
        let state = Arc::downgrade(&gateway.state);
        drop(gateway);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while state.strong_count() > 0 {
            assert!(std::time::Instant::now() < until, "the acceptor lives on");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_preflight_is_answered_locally_and_a_proxy_request_is_refused() {
        let (upstream, received) = recording(b"HTTP/1.1 200 OK\r\n\r\n");
        let (_dir, gateway) = open(upstream);
        let t = gateway.attempt_token().to_string();
        let preflight = exchange(
            &gateway,
            &format!("HEAD /api/hello HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n"),
        );
        assert!(preflight.starts_with("HTTP/1.1 200 OK"), "{preflight}");
        for refused in [
            format!("CONNECT evil.invalid:443 HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n"),
            format!("GET http://evil.invalid/ HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n"),
            format!("GET //evil.invalid/ HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n"),
            format!(
                "POST / HTTP/1.1\r\nAuthorization: Bearer {t}\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n"
            ),
            // A bare CR in a value or in the target would split a forwarded line.
            format!("GET / HTTP/1.1\r\nAuthorization: Bearer {t}\r\nX-A: a\rX-Injected: b\r\n\r\n"),
            format!("GET /a\rX-Injected:b HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n"),
        ] {
            assert!(
                exchange(&gateway, &refused).starts_with("HTTP/1.1 400 "),
                "{refused}"
            );
        }
        assert!(received.recv_timeout(Duration::from_millis(200)).is_err());
        // A connect that sends nothing, as the self-test's does, is harmless.
        drop(TcpStream::connect(gateway.address()).unwrap());
        assert!(
            exchange(
                &gateway,
                &format!("HEAD /api/hello HTTP/1.1\r\nAuthorization: Bearer {t}\r\n\r\n")
            )
            .starts_with("HTTP/1.1 200")
        );
    }

    /// Spec 096 R-4: a bind to a named port another process holds is
    /// refused naming that process; the refusal is still `Bind`.
    #[test]
    fn holder_r4_a_gateway_bind_to_a_held_port_names_the_holder() {
        let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = occupied.local_addr().unwrap();
        let configuration = tempfile::tempdir().unwrap();
        let refused = Gateway::open_at(
            address,
            &ROUTE,
            OPERATOR.into(),
            configuration.path(),
            provider_upstream(&ROUTE),
        );
        let Err(GatewayError::Bind(why)) = refused else {
            panic!("not refused as a bind: {refused:?}");
        };
        let me = format!("pid {} (", std::process::id());
        assert!(why.contains(&format!("port {}", address.port())), "{why}");
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert!(why.contains(&me), "{why}");
        }
        assert!(!why.contains(OPERATOR));
    }

    #[test]
    fn a_gateway_that_cannot_bind_writes_nothing_and_an_unreachable_upstream_answers_502() {
        // An upstream that cannot be reached, with no network: a 502, and the
        // operator's token in no answer.
        struct Unreachable;
        impl Upstream for Unreachable {
            fn host(&self) -> &str {
                "provider.invalid"
            }
            fn connect(&self) -> io::Result<Box<dyn Stream>> {
                Err(io::Error::other("unreachable"))
            }
        }
        let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
        let configuration = tempfile::tempdir().unwrap();
        for address in [
            occupied.local_addr().unwrap(),
            SocketAddr::from(([0, 0, 0, 0], 0)),
        ] {
            let refused = Gateway::open_at(
                address,
                &ROUTE,
                OPERATOR.into(),
                configuration.path(),
                provider_upstream(&ROUTE),
            );
            assert!(matches!(refused, Err(GatewayError::Bind(_))), "{address}");
        }
        assert_eq!(std::fs::read_dir(configuration.path()).unwrap().count(), 0);
        let gateway = Gateway::open(
            &ROUTE,
            OPERATOR.into(),
            configuration.path(),
            Arc::new(Unreachable),
        )
        .unwrap();
        let answer = exchange(
            &gateway,
            &format!(
                "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n",
                gateway.attempt_token()
            ),
        );
        assert!(answer.starts_with("HTTP/1.1 502 "), "{answer}");
        assert!(!answer.contains(OPERATOR), "{answer}");
        for e in [
            GatewayError::Bind("x".into()).to_string(),
            GatewayError::Token("x".into()).to_string(),
        ] {
            assert!(!e.contains(OPERATOR));
        }
    }
}
