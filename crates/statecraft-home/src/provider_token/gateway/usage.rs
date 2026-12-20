//! The gateway's usage tap and the attempt's limits (spec 095).
//!
//! As the gateway relays a response to a usage-bearing request, a [`Tap`]
//! reads the usage fields the provider reported (section 3.1) without
//! delaying a byte, and the attempt's [`Meter`] keeps the totals per model.
//! Nothing read is written anywhere but the integers and the model name, cut
//! to 128 bytes (I-1); at most one event line of up to 1 MiB, or the first
//! 4 MiB of an unstreamed body, is held at a time (section 3.2).
//!
//! When the running total reaches a limit of the work order (section 3.4),
//! the meter is spent: the gateway forwards nothing further and answers
//! `429`, and the supervisor's poll stops the attempt.

use serde::Deserialize;
use statecraft_run::usage::{self as run_usage, Cost, GATEWAY_SOURCE, ModelTotals, Usage};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The longest event line held while reading a stream (section 3.2).
pub const MAX_EVENT_LINE: usize = 1024 * 1024;
/// The most of an unstreamed body held while reading it.
pub const MAX_JSON_BODY: usize = 4 * 1024 * 1024;
/// The longest model name recorded, in bytes.
pub const MAX_MODEL: usize = 128;

/// The guard a spent token limit stops the attempt under.
pub const GUARD_TOKENS: &str = "budget-tokens";
/// The guard a spent cost limit stops the attempt under.
pub const GUARD_COST: &str = "budget-cost";
/// The guard a cost limit stops the attempt under when a model is unpriced
/// (section 3.5).
pub const GUARD_UNPRICED: &str = "budget-cost-unpriced";
/// The guard a limit stops the attempt under when a usage-bearing response
/// cannot be read, so the limit cannot be counted (spec 114 section 3.2).
pub const GUARD_UNREADABLE: &str = "budget-unreadable";

/// The most distinct `uncountedRequests` keys kept; a further key is counted
/// under [`UNCOUNTED_OTHER`] (spec 114 section 3.1).
pub const MAX_UNCOUNTED_KEYS: usize = 16;
/// The key of an uncounted request past [`MAX_UNCOUNTED_KEYS`].
pub const UNCOUNTED_OTHER: &str = "other";

/// The work order's limits, as the gateway counts them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Every token class of every model.
    pub tokens: Option<u64>,
    /// The derived cost, in micro-USD.
    pub cost_micro_usd: Option<u64>,
}

impl Limits {
    /// Whether either limit is set.
    #[must_use]
    pub fn any(&self) -> bool {
        self.tokens.is_some() || self.cost_micro_usd.is_some()
    }
}

/// A limit reached, as it stood at that moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spent {
    /// [`GUARD_TOKENS`], [`GUARD_COST`] or [`GUARD_UNPRICED`].
    pub guard: &'static str,
    /// One sentence an operator reads.
    pub detail: String,
    /// Every token counted when the limit was reached.
    pub tokens: u64,
    /// The cost counted when the limit was reached, in micro-USD.
    pub cost_micro_usd: u64,
    /// Requests whose responses were still being relayed.
    pub in_flight: u64,
}

/// The four usage classes one response reported so far; a class not seen is
/// `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
struct Fields {
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
    #[serde(default)]
    cache_creation_input_tokens: Option<u64>,
    #[serde(default)]
    cache_read_input_tokens: Option<u64>,
}

impl Fields {
    /// Each class `later` carries replaces this one's: a later
    /// `message_delta` states cumulative counts (section 3.1).
    fn replace(&mut self, later: Fields) {
        let take = |mine: &mut Option<u64>, theirs: Option<u64>| {
            if theirs.is_some() {
                *mine = theirs;
            }
        };
        take(&mut self.input_tokens, later.input_tokens);
        take(&mut self.output_tokens, later.output_tokens);
        take(
            &mut self.cache_creation_input_tokens,
            later.cache_creation_input_tokens,
        );
        take(
            &mut self.cache_read_input_tokens,
            later.cache_read_input_tokens,
        );
    }

    fn totals(self, requests: u64) -> ModelTotals {
        ModelTotals {
            requests,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            cache_creation_input_tokens: self.cache_creation_input_tokens,
            cache_read_input_tokens: self.cache_read_input_tokens,
        }
    }
}

/// A request whose response is still being read.
#[derive(Debug, Default)]
struct Open {
    model: Option<String>,
    fields: Fields,
}

/// How a request's reading ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finish {
    Complete,
    Incomplete,
    Unreadable,
}

#[derive(Debug, Default)]
struct Ledger {
    limits: Limits,
    done: BTreeMap<String, ModelTotals>,
    open: BTreeMap<u64, Open>,
    next: u64,
    incomplete: u64,
    unreadable: u64,
    refused: u64,
    rejected: BTreeMap<String, u64>,
    rate_limited: u64,
    first_rate_limited_at: Option<String>,
    /// Spec 114 section 3.1: refused because a limit is set and they cannot
    /// be counted, by key.
    uncounted: BTreeMap<String, u64>,
    /// Spec 114 section 3.3: admitted for forwarding, response head not yet
    /// read.
    awaiting: u64,
    spent: Option<Spent>,
}

impl Ledger {
    /// The totals per model: every finished request, and what each open one
    /// has reported so far.
    /// Spec 114 section 3.3: every request admitted and not yet finished.
    fn in_flight(&self) -> u64 {
        self.open.len() as u64 + self.awaiting
    }

    fn models(&self) -> BTreeMap<String, ModelTotals> {
        let mut models = self.done.clone();
        for open in self.open.values() {
            if let Some(model) = &open.model {
                models
                    .entry(model.clone())
                    .or_default()
                    .add(&open.fields.totals(0));
            }
        }
        models
    }
}

/// One attempt's usage and limits, shared by the gateway's connections and
/// the supervisor.
#[derive(Debug)]
pub struct Meter {
    dialect: &'static str,
    ledger: Mutex<Ledger>,
}

impl Meter {
    /// A meter for responses in `dialect`, with no limit.
    #[must_use]
    pub fn new(dialect: &'static str) -> Self {
        Self {
            dialect,
            ledger: Mutex::new(Ledger::default()),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Ledger) -> T) -> T {
        let mut ledger = self
            .ledger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut ledger)
    }

    /// Set the work order's limits, before the child starts.
    pub fn set_limits(&self, limits: Limits) {
        self.with(|l| {
            l.limits = limits;
            self.evaluate(l);
        });
    }

    /// The limits set.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.with(|l| l.limits)
    }

    /// The limit reached, if one is.
    #[must_use]
    pub fn spent(&self) -> Option<Spent> {
        self.with(|l| l.spent.clone())
    }

    /// Requests whose responses are still being relayed.
    #[must_use]
    pub fn in_flight(&self) -> u64 {
        self.with(|l| l.in_flight())
    }

    /// The attempt's usage as observed so far; a request still being read
    /// counts as incomplete.
    #[must_use]
    pub fn usage(&self) -> Usage {
        self.with(|l| {
            let models = l.models();
            Usage {
                source: GATEWAY_SOURCE.to_string(),
                dialect: self.dialect.to_string(),
                cost: Some(self.cost_of(&models)),
                rate_limited_requests: l.rate_limited,
                incomplete_requests: l.incomplete + l.open.len() as u64,
                unreadable_requests: l.unreadable,
                refused_requests: l.refused,
                rejected_requests: l.rejected.clone(),
                uncounted_requests: l.uncounted.clone(),
                models,
            }
        })
    }

    /// Wall-clock time of the first provider 429, for account parking.
    #[must_use]
    pub fn first_rate_limited_at(&self) -> Option<String> {
        self.with(|l| l.first_rate_limited_at.clone())
    }

    fn cost_of(&self, models: &BTreeMap<String, ModelTotals>) -> Cost {
        let catalog = run_usage::catalog();
        match run_usage::provider_of(self.dialect) {
            Some(provider) => catalog.cost(provider, models),
            None => Cost {
                catalog: catalog.identity.clone(),
                micro_usd: 0,
                unpriced: models.keys().cloned().collect(),
            },
        }
    }

    /// Decide an admitted request that is not the preflight (spec 114
    /// section 3.1): refused while a limit is spent, refused when a limit is
    /// set and `carries` is false, and otherwise forwarded; a forwarded
    /// request that carries usage is in flight until its guard is dropped.
    pub(super) fn admit(&self, method: &str, target: &str, carries: bool) -> Admission<'_> {
        self.with(|l| {
            if l.spent.is_some() {
                l.refused += 1;
                Admission::Spent
            } else if l.limits.any() && !carries {
                let mut key = uncounted_key(method, target);
                if l.uncounted.len() >= MAX_UNCOUNTED_KEYS && !l.uncounted.contains_key(&key) {
                    key = UNCOUNTED_OTHER.to_string();
                }
                *l.uncounted.entry(key).or_default() += 1;
                Admission::Uncounted
            } else if carries {
                l.awaiting += 1;
                Admission::Forward(Some(InFlight { meter: self }))
            } else {
                Admission::Forward(None)
            }
        })
    }

    /// A usage-bearing request the provider answered outside `2xx`.
    pub(super) fn rejected(&self, status: u16) {
        let class = format!("{}xx", status / 100);
        self.with(|l| {
            *l.rejected.entry(class).or_default() += 1;
            if status == 429 {
                l.rate_limited += 1;
                l.first_rate_limited_at.get_or_insert_with(|| {
                    use statecraft_environment::time::{Clock, SystemClock, rfc3339_utc};
                    rfc3339_utc(SystemClock.now_unix())
                });
            }
        });
    }

    /// A usage-bearing response that cannot be read at all. It is counted
    /// and adds no tokens (spec 095 section 3.2). With no limit that is all;
    /// under a limit it spends the limit, because a limit that cannot be
    /// counted refuses (spec 114 section 3.2).
    pub(super) fn unreadable(&self) {
        self.with(|l| {
            l.unreadable += 1;
            self.evaluate(l);
        });
    }

    fn begin(&self) -> u64 {
        self.with(|l| {
            let id = l.next;
            l.next += 1;
            l.open.insert(id, Open::default());
            id
        })
    }

    fn observe(&self, id: u64, model: Option<&str>, fields: Fields) {
        self.with(|l| {
            if let Some(open) = l.open.get_mut(&id) {
                if let Some(model) = model
                    && open.model.is_none()
                {
                    open.model = Some(cut(model));
                }
                open.fields.replace(fields);
            }
            self.evaluate(l);
        });
    }

    fn finish(&self, id: u64, how: Finish) {
        self.with(|l| {
            let Some(open) = l.open.remove(&id) else {
                return;
            };
            match (&open.model, how) {
                // Section 3.2: no model, no tokens.
                (None, _) => l.unreadable += 1,
                (Some(model), how) => {
                    l.done
                        .entry(model.clone())
                        .or_default()
                        .add(&open.fields.totals(1));
                    match how {
                        Finish::Complete => {}
                        Finish::Incomplete => l.incomplete += 1,
                        Finish::Unreadable => l.unreadable += 1,
                    }
                }
            }
            self.evaluate(l);
        });
    }

    /// Mark the limit spent the first time a running total reaches it.
    /// Section 3.4: a response already being relayed is never cut, so the
    /// total can pass the limit by what the requests in flight still report.
    /// With concurrent requests the excess can be more than one request's
    /// usage: spec 114 section 3.3 states the bound as the requests in
    /// flight, counted from admission, and the record states them and the
    /// excess.
    fn evaluate(&self, l: &mut Ledger) {
        if l.spent.is_some() || !l.limits.any() {
            return;
        }
        let models = l.models();
        let tokens = models
            .values()
            .map(ModelTotals::tokens)
            .fold(0u64, u64::saturating_add);
        let cost = self.cost_of(&models);
        let in_flight = l.in_flight();
        let spent = |guard, detail| Spent {
            guard,
            detail,
            tokens,
            cost_micro_usd: cost.micro_usd,
            in_flight,
        };
        if let Some(limit) = l.limits.tokens
            && tokens >= limit
        {
            l.spent = Some(spent(
                GUARD_TOKENS,
                format!("the token limit of {limit} is spent: {tokens} tokens counted"),
            ));
        } else if let Some(limit) = l.limits.cost_micro_usd {
            if let Some(model) = cost.unpriced.first() {
                l.spent = Some(spent(
                    GUARD_UNPRICED,
                    format!(
                        "the cost limit cannot be counted: the model `{model}` is not in the \
                         price catalog {}",
                        cost.catalog
                    ),
                ));
            } else if cost.micro_usd >= limit {
                l.spent = Some(spent(
                    GUARD_COST,
                    format!(
                        "the cost limit of {limit} micro-USD is spent: {} micro-USD counted",
                        cost.micro_usd
                    ),
                ));
            }
        }
        // Spec 114 section 3.2: a limit that cannot be counted refuses.
        if l.spent.is_none() && l.unreadable > 0 {
            l.spent = Some(spent(
                GUARD_UNREADABLE,
                "a usage-bearing response could not be read, so the limit cannot be counted"
                    .to_string(),
            ));
        }
    }
}

/// What the gateway does with a request (spec 114 section 3.1).
#[derive(Debug)]
pub(super) enum Admission<'m> {
    /// A limit is spent: answered `429`, counted under `refusedRequests`.
    Spent,
    /// A limit is set and the request cannot be counted: answered `403`,
    /// counted under `uncountedRequests`.
    Uncounted,
    /// Forwarded; a usage-bearing request is in flight while its guard lives.
    Forward(Option<InFlight<'m>>),
}

/// A usage-bearing request admitted and awaiting its response head (spec 114
/// section 3.3). Dropping it ends that wait.
#[derive(Debug)]
pub(super) struct InFlight<'m> {
    meter: &'m Meter,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.meter
            .with(|l| l.awaiting = l.awaiting.saturating_sub(1));
    }
}

/// The `uncountedRequests` key of a request (spec 114 section 3.1, I-2):
/// its method and its path's shape when every segment is lowercase letters
/// and underscores or a version, and `other` in place of anything else, so
/// no query, hex run or unbounded text is recorded.
fn uncounted_key(method: &str, target: &str) -> String {
    let method = if method.len() <= 16 { method } else { "OTHER" };
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    let segment = |s: &str| {
        let version = s.len() <= 3
            && s.strip_prefix('v')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let word = s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
        !s.is_empty() && s.len() <= 32 && (version || word)
    };
    let shaped = path.len() <= 128
        && path.strip_prefix('/').is_some_and(|rest| {
            let segments: Vec<&str> = rest.split('/').collect();
            segments.len() <= 5 && segments.iter().all(|s| segment(s))
        });
    format!("{method} {}", if shaped { path } else { UNCOUNTED_OTHER })
}

/// A model name, cut to [`MAX_MODEL`] bytes on a character boundary.
fn cut(model: &str) -> String {
    let mut end = model.len().min(MAX_MODEL);
    while !model.is_char_boundary(end) {
        end -= 1;
    }
    model[..end].to_string()
}

/// How a response's body is delimited, as its head says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BodyFraming {
    Length(u64),
    Chunked,
    Close,
}

/// What the response's head says about reading it.
#[derive(Debug)]
pub(super) struct Head {
    pub status: u16,
    pub framing: BodyFraming,
    pub streamed: bool,
    pub json: bool,
    pub encoded: bool,
}

impl Head {
    /// Read the head's status line and the headers the tap needs. `None`
    /// when the status line does not read.
    pub(super) fn parse(head: &str) -> Option<Self> {
        let mut lines = head.split("\r\n");
        let status = lines.next()?.split(' ').nth(1)?.parse::<u16>().ok()?;
        let mut framing = BodyFraming::Close;
        let (mut streamed, mut json, mut encoded) = (false, false, false);
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim().to_ascii_lowercase();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-type" => {
                    streamed = value.starts_with("text/event-stream");
                    json = value.starts_with("application/json");
                }
                "content-encoding" => encoded = value != "identity",
                "transfer-encoding" if value.ends_with("chunked") => {
                    framing = BodyFraming::Chunked;
                }
                "content-length" if framing != BodyFraming::Chunked => {
                    framing = value
                        .parse()
                        .map_or(BodyFraming::Close, BodyFraming::Length);
                }
                _ => {}
            }
        }
        Some(Self {
            status,
            framing,
            streamed,
            json,
            encoded,
        })
    }
}

/// Removes chunked framing from the bytes as they pass.
#[derive(Debug)]
enum Dechunk {
    Size(Vec<u8>),
    Data(u64),
    DataEnd(u8),
    Trailers(Vec<u8>),
    Done,
    Broken,
}

impl Dechunk {
    fn feed(&mut self, mut bytes: &[u8], out: &mut impl FnMut(&[u8])) {
        while !bytes.is_empty() {
            match self {
                Dechunk::Done | Dechunk::Broken => return,
                Dechunk::Size(line) => {
                    let (taken, ended) = take_line(bytes);
                    line.extend_from_slice(taken);
                    bytes = &bytes[taken.len()..];
                    if line.len() > 1024 {
                        *self = Dechunk::Broken;
                    } else if ended {
                        let size = std::str::from_utf8(line)
                            .ok()
                            .and_then(|l| l.trim().split(';').next())
                            .and_then(|s| u64::from_str_radix(s.trim(), 16).ok());
                        *self = match size {
                            Some(0) => Dechunk::Trailers(Vec::new()),
                            Some(n) => Dechunk::Data(n),
                            None => Dechunk::Broken,
                        };
                    }
                }
                Dechunk::Data(left) => {
                    let n = usize::try_from(*left)
                        .unwrap_or(usize::MAX)
                        .min(bytes.len());
                    out(&bytes[..n]);
                    bytes = &bytes[n..];
                    *left -= n as u64;
                    if *left == 0 {
                        *self = Dechunk::DataEnd(0);
                    }
                }
                Dechunk::DataEnd(seen) => {
                    let byte = bytes[0];
                    bytes = &bytes[1..];
                    *self = match (*seen, byte) {
                        (0, b'\r') => Dechunk::DataEnd(1),
                        (_, b'\n') => Dechunk::Size(Vec::new()),
                        _ => Dechunk::Broken,
                    };
                }
                Dechunk::Trailers(line) => {
                    let (taken, ended) = take_line(bytes);
                    line.extend_from_slice(taken);
                    bytes = &bytes[taken.len()..];
                    if line.len() > 8 * 1024 {
                        *self = Dechunk::Broken;
                    } else if ended {
                        *self = if line == b"\r\n" || line == b"\n" {
                            Dechunk::Done
                        } else {
                            Dechunk::Trailers(Vec::new())
                        };
                    }
                }
            }
        }
    }
}

/// The bytes up to and including the first `\n`, and whether one was found.
fn take_line(bytes: &[u8]) -> (&[u8], bool) {
    match bytes.iter().position(|&b| b == b'\n') {
        Some(i) => (&bytes[..=i], true),
        None => (bytes, false),
    }
}

/// One server-sent event's data, decoded only for the named fields.
#[derive(Debug, Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    message: Option<Message>,
    #[serde(default)]
    usage: Option<Fields>,
}

/// A `message_start` event's message, or an unstreamed body.
#[derive(Debug, Deserialize)]
struct Message {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<Fields>,
}

/// What the tap does with the body bytes.
#[derive(Debug)]
enum Reader {
    Stream {
        line: Vec<u8>,
        event: Option<String>,
        stopped: bool,
    },
    Json(Vec<u8>),
}

/// The tap on one usage-bearing `2xx` response. Dropping it ends the
/// request's reading, however the relay ended.
#[derive(Debug)]
pub(super) struct Tap<'m> {
    meter: &'m Meter,
    id: u64,
    framing: BodyFraming,
    received: u64,
    dechunk: Dechunk,
    reader: Reader,
    unreadable: bool,
    model_seen: bool,
}

impl<'m> Tap<'m> {
    /// A tap for a response whose head reads as `head`. `None` when the
    /// response is not read at all: then it is counted here, as a rejected
    /// request or an unreadable one.
    pub(super) fn open(meter: &'m Meter, head: &Head) -> Option<Self> {
        if !(200..300).contains(&head.status) {
            meter.rejected(head.status);
            return None;
        }
        // Section 3.1: a content-encoded body, or one in neither dialect
        // form, is relayed unchanged and counted unreadable.
        if head.encoded || !(head.streamed || head.json) {
            meter.unreadable();
            return None;
        }
        let reader = if head.streamed {
            Reader::Stream {
                line: Vec::new(),
                event: None,
                stopped: false,
            }
        } else {
            Reader::Json(Vec::new())
        };
        Some(Self {
            meter,
            id: meter.begin(),
            framing: head.framing,
            received: 0,
            dechunk: Dechunk::Size(Vec::new()),
            reader,
            unreadable: false,
            model_seen: false,
        })
    }

    /// Bytes of the body as they were relayed, framing included.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        if self.unreadable {
            return;
        }
        match self.framing {
            BodyFraming::Chunked => {
                let mut dechunk = std::mem::replace(&mut self.dechunk, Dechunk::Done);
                dechunk.feed(bytes, &mut |body| self.body(body));
                if matches!(dechunk, Dechunk::Broken) {
                    self.unreadable = true;
                }
                self.dechunk = dechunk;
            }
            BodyFraming::Length(n) => {
                let left = n.saturating_sub(self.received);
                let take = usize::try_from(left).unwrap_or(usize::MAX).min(bytes.len());
                self.received += take as u64;
                self.body(&bytes[..take]);
            }
            BodyFraming::Close => {
                self.received += bytes.len() as u64;
                self.body(bytes);
            }
        }
    }

    fn body(&mut self, bytes: &[u8]) {
        if self.unreadable {
            return;
        }
        match &mut self.reader {
            Reader::Json(held) => {
                if held.len() + bytes.len() > MAX_JSON_BODY {
                    held.clear();
                    self.unreadable = true;
                } else {
                    held.extend_from_slice(bytes);
                }
            }
            Reader::Stream { .. } => {
                let mut rest = bytes;
                while !rest.is_empty() && !self.unreadable {
                    let (taken, ended) = take_line(rest);
                    rest = &rest[taken.len()..];
                    let Reader::Stream { line, .. } = &mut self.reader else {
                        return;
                    };
                    if line.len() + taken.len() > MAX_EVENT_LINE + 2 {
                        line.clear();
                        self.unreadable = true;
                        return;
                    }
                    line.extend_from_slice(taken);
                    if ended {
                        let whole = std::mem::take(line);
                        self.line(&whole);
                    }
                }
            }
        }
    }

    /// One complete line of the event stream.
    fn line(&mut self, raw: &[u8]) {
        let line = raw.strip_suffix(b"\n").unwrap_or(raw);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let Reader::Stream { event, .. } = &mut self.reader else {
            return;
        };
        if line.is_empty() {
            *event = None;
            return;
        }
        if let Some(name) = line.strip_prefix(b"event:") {
            *event = std::str::from_utf8(name).ok().map(|n| n.trim().to_string());
            return;
        }
        let Some(data) = line.strip_prefix(b"data:") else {
            return;
        };
        // Only the three events that carry usage or end the message are
        // decoded; an unnamed event is decoded to learn its type.
        if event
            .as_deref()
            .is_some_and(|name| !matches!(name, "message_start" | "message_delta" | "message_stop"))
        {
            return;
        }
        let Ok(decoded) = serde_json::from_slice::<Event>(data) else {
            if event.is_some() {
                self.unreadable = true;
            }
            return;
        };
        match decoded.kind.as_str() {
            "message_start" => {
                let message = decoded.message.unwrap_or(Message {
                    model: None,
                    usage: None,
                });
                self.model_seen |= message.model.is_some();
                self.meter.observe(
                    self.id,
                    message.model.as_deref(),
                    message.usage.unwrap_or_default(),
                );
            }
            "message_delta" => {
                self.meter
                    .observe(self.id, None, decoded.usage.unwrap_or_default());
            }
            "message_stop" => {
                if let Reader::Stream { stopped, .. } = &mut self.reader {
                    *stopped = true;
                }
            }
            _ => {}
        }
    }

    fn how(&mut self) -> Finish {
        if self.unreadable {
            return Finish::Unreadable;
        }
        let cut = match self.framing {
            BodyFraming::Chunked => !matches!(self.dechunk, Dechunk::Done),
            BodyFraming::Length(n) => self.received < n,
            BodyFraming::Close => false,
        };
        match &mut self.reader {
            Reader::Stream { stopped, .. } => {
                if *stopped && !cut {
                    Finish::Complete
                } else {
                    Finish::Incomplete
                }
            }
            Reader::Json(held) => {
                let held = std::mem::take(held);
                match serde_json::from_slice::<Message>(&held) {
                    Ok(message) if message.model.is_some() && !cut => {
                        self.meter.observe(
                            self.id,
                            message.model.as_deref(),
                            message.usage.unwrap_or_default(),
                        );
                        Finish::Complete
                    }
                    _ => Finish::Unreadable,
                }
            }
        }
    }
}

impl Drop for Tap<'_> {
    fn drop(&mut self) {
        let how = self.how();
        self.meter.finish(self.id, how);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod account_429_tests {
    use super::*;

    #[test]
    fn provider_429_counts_both_classes_and_keeps_the_first_time() {
        let meter = Meter::new(run_usage::ANTHROPIC_MESSAGES);
        assert!(meter.first_rate_limited_at().is_none());
        assert!(
            serde_json::to_value(meter.usage())
                .unwrap()
                .get("rateLimitedRequests")
                .is_none()
        );
        let head =
            Head::parse("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n").unwrap();
        assert!(Tap::open(&meter, &head).is_none());
        assert_eq!(meter.usage().rate_limited_requests, 1);
        assert_eq!(meter.usage().rejected_requests["4xx"], 1);
        let first = meter.first_rate_limited_at().unwrap();
        // A known earlier value proves the later answer does not overwrite it.
        meter.with(|l| l.first_rate_limited_at = Some("2000-01-01T00:00:00Z".into()));
        assert!(Tap::open(&meter, &head).is_none());
        assert_eq!(
            meter.first_rate_limited_at().as_deref(),
            Some("2000-01-01T00:00:00Z")
        );
        assert!(first.ends_with('Z'));
        assert_eq!(meter.usage().rate_limited_requests, 2);
        assert_eq!(meter.usage().rejected_requests["4xx"], 2);
    }

    #[test]
    fn gateway_spent_limit_429_is_not_a_provider_rate_limit() {
        let meter = Meter::new(run_usage::ANTHROPIC_MESSAGES);
        meter.set_limits(Limits {
            tokens: Some(1),
            cost_micro_usd: None,
        });
        let id = meter.begin();
        meter.observe(
            id,
            Some("fixture-model"),
            Fields {
                input_tokens: Some(1),
                ..Fields::default()
            },
        );
        assert!(matches!(
            meter.admit("POST", "/v1/messages", true),
            Admission::Spent
        ));
        assert_eq!(meter.usage().refused_requests, 1);
        assert_eq!(meter.usage().rate_limited_requests, 0);
        assert!(meter.usage().rejected_requests.is_empty());
        assert!(meter.first_rate_limited_at().is_none());
        assert!(
            serde_json::to_value(meter.usage())
                .unwrap()
                .get("rateLimitedRequests")
                .is_none()
        );
    }
}
