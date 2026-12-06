//! Spec 095 V-1 at the gateway, against a recording stand-in provider:
//! streamed and unstreamed responses fold into per-model totals, a cut
//! stream records what it carried, and a spent limit refuses the next
//! forward.

use super::super::{Gateway, Stream, Upstream};
use super::*;
use statecraft_adapter_claude_code::gateway::ROUTE;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Assembled at run time, so no token-shaped literal is committed.
fn operator() -> String {
    ["operator", "credential", "095"].join("-")
}

const OPUS: &str = "claude-opus-5-5";
const SONNET: &str = "claude-sonnet-5-5";

/// A plain-TCP stand-in provider: reads each request through its declared
/// body, records it, and answers with the next of `answers`.
struct Recording {
    address: SocketAddr,
}

impl Upstream for Recording {
    fn host(&self) -> &str {
        "provider.invalid"
    }
    fn connect(&self) -> io::Result<Box<dyn Stream>> {
        let stream = TcpStream::connect(self.address)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        Ok(Box::new(stream))
    }
}

fn read_request(connection: &mut TcpStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut one = [0u8; 1];
    while !bytes.ends_with(b"\r\n\r\n") {
        if connection.read(&mut one).unwrap_or(0) == 0 {
            return bytes;
        }
        bytes.push(one[0]);
    }
    let head = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    connection.read_exact(&mut body).unwrap();
    bytes.extend_from_slice(&body);
    bytes
}

fn recording(answers: Vec<Vec<u8>>) -> (Arc<dyn Upstream>, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, received) = mpsc::channel();
    std::thread::spawn(move || {
        let mut answers = answers.into_iter();
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let request = read_request(&mut connection);
            let answer = answers.next().unwrap_or_default();
            let _ = connection.write_all(&answer);
            drop(connection);
            if sender.send(request).is_err() {
                return;
            }
        }
    });
    (Arc::new(Recording { address }), received)
}

fn open(upstream: Arc<dyn Upstream>) -> (tempfile::TempDir, Gateway) {
    let configuration = tempfile::tempdir().unwrap();
    let gateway = Gateway::open(
        &ROUTE,
        operator().as_str().into(),
        configuration.path(),
        upstream,
    )
    .unwrap();
    (configuration, gateway)
}

fn post(gateway: &Gateway, target: &str) -> String {
    let mut client = TcpStream::connect(gateway.address()).unwrap();
    client
        .write_all(
            format!(
                "POST {target} HTTP/1.1\r\nAuthorization: Bearer {}\r\nAccept-Encoding: gzip, br\r\nContent-Length: 2\r\n\r\n{{}}",
                gateway.attempt_token()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut answer = Vec::new();
    client.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn start(model: &str, input: u64, creation: u64, read: u64, output: u64) -> String {
    format!(
        "event: message_start\ndata: {{\"type\":\"message_start\",\"message\":{{\"id\":\"msg\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"{model}\",\"content\":[],\"usage\":{{\"input_tokens\":{input},\"cache_creation_input_tokens\":{creation},\"cache_read_input_tokens\":{read},\"output_tokens\":{output}}}}}}}\n\n"
    )
}

fn text_delta() -> String {
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"output_tokens 999999\"}}\n\n".to_string()
}

fn delta(output: u64) -> String {
    format!(
        "event: message_delta\ndata: {{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"end_turn\"}},\"usage\":{{\"output_tokens\":{output}}}}}\n\n"
    )
}

fn stop() -> String {
    "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".to_string()
}

/// A streamed response, chunked in pieces of seven bytes so every chunk
/// boundary falls inside a line; `terminate` adds the last chunk.
fn streamed(body: &str, terminate: bool) -> Vec<u8> {
    let mut out =
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nTransfer-Encoding: chunked\r\n\r\n"
            .to_vec();
    for piece in body.as_bytes().chunks(7) {
        out.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
        out.extend_from_slice(piece);
        out.extend_from_slice(b"\r\n");
    }
    if terminate {
        out.extend_from_slice(b"0\r\n\r\n");
    }
    out
}

fn unstreamed(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn json_body(model: &str, input: u64, output: u64) -> String {
    format!(
        "{{\"id\":\"msg\",\"type\":\"message\",\"model\":\"{model}\",\"content\":[{{\"type\":\"text\",\"text\":\"hi\"}}],\"usage\":{{\"input_tokens\":{input},\"output_tokens\":{output}}}}}"
    )
}

#[test]
fn streamed_and_unstreamed_responses_fold_into_per_model_totals() {
    let first = format!(
        "{}{}{}{}{}",
        start(OPUS, 10, 20, 30, 1),
        text_delta(),
        delta(15),
        delta(40),
        stop()
    );
    let answers =
        vec![
        streamed(&first, true),
        unstreamed(&json_body(SONNET, 7, 3)),
        streamed(&format!("{}{}{}", start(OPUS, 1, 0, 2, 1), delta(5), stop()), true),
        // Not usage-bearing: relayed and counted nowhere.
        unstreamed(&json_body(SONNET, 1000, 1000)),
        // Rejected: counted by class, with no model and no usage.
        b"HTTP/1.1 529 Overloaded\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}"
            .to_vec(),
    ];
    let (upstream, received) = recording(answers.clone());
    let (_dir, gateway) = open(upstream);
    let relayed = post(&gateway, "/v1/messages?beta=true");
    // The child receives the provider's bytes unchanged, framing included.
    let body_at = relayed.find("\r\n\r\n").unwrap() + 4;
    let sent_at = answers[0]
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap()
        + 4;
    assert_eq!(&relayed.as_bytes()[body_at..], &answers[0][sent_at..]);
    let forwarded = String::from_utf8(received.recv().unwrap()).unwrap();
    // Section 3.1: the child's encoding preference is replaced.
    assert!(
        forwarded.contains("Accept-Encoding: identity\r\n"),
        "{forwarded}"
    );
    assert!(!forwarded.contains("gzip"), "{forwarded}");
    post(&gateway, "/v1/messages");
    post(&gateway, "/v1/messages");
    post(&gateway, "/v1/messages/count_tokens");
    let rejected = post(&gateway, "/v1/messages");
    assert!(rejected.starts_with("HTTP/1.1 529 "), "{rejected}");

    let usage = gateway.meter().usage();
    assert_eq!(usage.source, "gateway");
    assert_eq!(usage.dialect, "anthropic-messages");
    let opus = &usage.models[OPUS];
    assert_eq!(opus.requests, 2);
    assert_eq!(opus.input_tokens, Some(11));
    assert_eq!(opus.cache_creation_input_tokens, Some(20));
    assert_eq!(opus.cache_read_input_tokens, Some(32));
    // The last cumulative delta replaces the earlier counts.
    assert_eq!(opus.output_tokens, Some(45));
    let sonnet = &usage.models[SONNET];
    assert_eq!(sonnet.requests, 1);
    assert_eq!(sonnet.input_tokens, Some(7));
    assert_eq!(sonnet.output_tokens, Some(3));
    // Section 3.2 and I-1: a class no response reported is absent.
    assert_eq!(sonnet.cache_read_input_tokens, None);
    assert_eq!(usage.models.len(), 2);
    assert_eq!(usage.incomplete_requests, 0);
    assert_eq!(usage.unreadable_requests, 0);
    assert_eq!(usage.refused_requests, 0);
    assert_eq!(usage.rejected_requests.get("5xx"), Some(&1));
    assert_eq!(usage.tokens(), 11 + 20 + 32 + 45 + 10);
    // Cost is derived from the compiled catalog and names it.
    assert_eq!(usage.cost.catalog, statecraft_run::usage::identity());
    assert!(usage.cost.unpriced.is_empty());
    let catalog = statecraft_run::usage::catalog();
    assert_eq!(
        usage.cost.micro_usd,
        catalog.cost("anthropic", &usage.models).micro_usd
    );
    assert!(usage.cost.micro_usd > 0);
}

#[test]
fn a_cut_stream_records_what_it_carried_and_marks_the_request_incomplete() {
    let cut = format!("{}{}", start(OPUS, 10, 0, 5, 1), text_delta());
    let answers = vec![
        // Cut before its message_delta and message_stop, mid-chunk.
        streamed(&cut, false),
        // Cut before message_start was ever seen.
        streamed("event: ping\ndata: {\"type\":\"ping\"}\n\n", false),
        // Ended with every chunk but no message_stop.
        streamed(&format!("{}{}", start(SONNET, 3, 0, 0, 1), delta(9)), true),
    ];
    let (upstream, _received) = recording(answers);
    let (_dir, gateway) = open(upstream);
    for _ in 0..3 {
        post(&gateway, "/v1/messages");
    }
    let usage = gateway.meter().usage();
    let opus = &usage.models[OPUS];
    assert_eq!(opus.requests, 1);
    assert_eq!(opus.input_tokens, Some(10));
    assert_eq!(opus.cache_read_input_tokens, Some(5));
    assert_eq!(opus.output_tokens, Some(1));
    assert_eq!(usage.models[SONNET].output_tokens, Some(9));
    assert_eq!(usage.incomplete_requests, 2);
    // No message_start: unreadable, and no tokens.
    assert_eq!(usage.unreadable_requests, 1);
    assert_eq!(usage.models.len(), 2);
}

#[test]
fn an_encoded_oversized_or_undecodable_response_is_relayed_and_counted_unreadable() {
    let encoded =
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Encoding: gzip\r\nContent-Length: 4\r\n\r\nzzzz"
            .to_vec();
    let long_line = format!(
        "{}event: content_block_delta\ndata: {}\n\n{}{}",
        start(OPUS, 1, 0, 0, 1),
        "a".repeat(MAX_EVENT_LINE + 10),
        delta(5),
        stop()
    );
    let negative = format!(
        "{}{}",
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"m\",\"usage\":{\"input_tokens\":-3}}}\n\n",
        stop()
    );
    let big_json = unstreamed(&format!(
        "{{\"model\":\"{OPUS}\",\"pad\":\"{}\",\"usage\":{{\"input_tokens\":1}}}}",
        "b".repeat(MAX_JSON_BODY)
    ));
    let answers = vec![
        encoded.clone(),
        streamed(&long_line, true),
        streamed(&negative, true),
        big_json.clone(),
    ];
    let (upstream, _received) = recording(answers);
    let (_dir, gateway) = open(upstream);
    let relayed = post(&gateway, "/v1/messages");
    assert!(relayed.ends_with("\r\n\r\nzzzz"), "{relayed}");
    let relayed = post(&gateway, "/v1/messages");
    assert!(
        relayed.len() > MAX_EVENT_LINE,
        "the long line was not relayed"
    );
    assert!(relayed.ends_with("\r\n0\r\n\r\n"));
    post(&gateway, "/v1/messages");
    let relayed = post(&gateway, "/v1/messages");
    let body_at = big_json.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert!(relayed.as_bytes().ends_with(&big_json[body_at..]));
    let usage = gateway.meter().usage();
    assert_eq!(usage.unreadable_requests, 4);
    // The oversized stream had named its model before its long line: what
    // it carried still counts, as a lower bound.
    assert_eq!(usage.models[OPUS].input_tokens, Some(1));
    assert_eq!(usage.models.len(), 1);
}

#[test]
fn a_model_name_is_cut_to_128_bytes_and_nothing_read_is_written_to_a_file() {
    let long = "m".repeat(300);
    let (upstream, _received) = recording(vec![streamed(
        &format!("{}{}", start(&long, 1, 0, 0, 1), stop()),
        true,
    )]);
    let (configuration, gateway) = open(upstream);
    post(&gateway, "/v1/messages");
    let usage = gateway.meter().usage();
    let (model, _) = usage.models.iter().next().unwrap();
    assert_eq!(model.len(), MAX_MODEL);
    assert_eq!(usage.cost.unpriced, vec![model.clone()]);
    // I-1: the configuration directory holds the attempt's token and
    // nothing the gateway read.
    let entries: Vec<_> = std::fs::read_dir(configuration.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        entries,
        vec![std::ffi::OsString::from(super::super::TOKEN_FILE)]
    );
}

#[test]
fn a_spent_token_limit_refuses_the_next_forward_with_429() {
    let answers = vec![
        streamed(
            &format!("{}{}{}", start(OPUS, 60, 0, 0, 1), delta(50), stop()),
            true,
        ),
        streamed(&format!("{}{}", start(OPUS, 1, 0, 0, 1), stop()), true),
    ];
    let (upstream, received) = recording(answers);
    let (_dir, gateway) = open(upstream);
    let meter = gateway.meter();
    meter.set_limits(Limits {
        tokens: Some(100),
        cost_micro_usd: None,
    });
    assert_eq!(meter.spent(), None);
    // The request in flight when the limit is reached is relayed whole.
    let first = post(&gateway, "/v1/messages");
    assert!(first.ends_with("\r\n0\r\n\r\n"), "{first}");
    received.recv().unwrap();
    let spent = meter.spent().expect("the limit is spent");
    assert_eq!(spent.guard, GUARD_TOKENS);
    assert_eq!(spent.tokens, 110);
    assert_eq!(spent.in_flight, 1);
    // From then on nothing of the attempt is forwarded, preflight aside.
    for target in ["/v1/messages", "/v1/messages/count_tokens"] {
        let refused = post(&gateway, target);
        assert!(refused.starts_with("HTTP/1.1 429 "), "{refused}");
    }
    assert!(
        received.recv_timeout(Duration::from_millis(300)).is_err(),
        "a request reached the provider after the limit was spent"
    );
    let usage = meter.usage();
    assert_eq!(usage.refused_requests, 2);
    assert_eq!(usage.tokens(), 110);
}

#[test]
fn a_spent_cost_limit_refuses_and_an_unpriced_model_stops_a_cost_limit() {
    let catalog = statecraft_run::usage::catalog();
    let price = catalog.price("anthropic", OPUS).copied().unwrap();
    // One million input tokens cost exactly the input price.
    let answers = vec![streamed(
        &format!("{}{}", start(OPUS, 1_000_000, 0, 0, 0), stop()),
        true,
    )];
    let (upstream, _received) = recording(answers);
    let (_dir, gateway) = open(upstream);
    gateway.meter().set_limits(Limits {
        tokens: None,
        cost_micro_usd: Some(price.input),
    });
    post(&gateway, "/v1/messages");
    let spent = gateway.meter().spent().unwrap();
    assert_eq!(spent.guard, GUARD_COST);
    assert_eq!(spent.cost_micro_usd, price.input);
    assert!(post(&gateway, "/v1/messages").starts_with("HTTP/1.1 429 "));

    // Section 3.5: under a cost limit an unpriced model stops at its first
    // usage; a token limit alone is unaffected by pricing.
    for (limits, guard) in [
        (
            Limits {
                tokens: None,
                cost_micro_usd: Some(1_000_000_000),
            },
            Some(GUARD_UNPRICED),
        ),
        (
            Limits {
                tokens: Some(1_000),
                cost_micro_usd: None,
            },
            None,
        ),
    ] {
        let (upstream, _received) = recording(vec![streamed(
            &format!("{}{}", start("claude-unlisted-0", 1, 0, 0, 1), stop()),
            true,
        )]);
        let (_dir, gateway) = open(upstream);
        gateway.meter().set_limits(limits);
        post(&gateway, "/v1/messages");
        assert_eq!(gateway.meter().spent().map(|s| s.guard), guard);
    }
}

#[test]
fn a_response_head_and_chunked_framing_read_as_relayed() {
    let head = Head::parse(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked",
    )
    .unwrap();
    assert_eq!(head.status, 200);
    assert_eq!(head.framing, BodyFraming::Chunked);
    assert!(head.streamed && !head.json && !head.encoded);
    let head =
        Head::parse("HTTP/1.1 200 OK\r\nContent-Encoding: identity\r\nContent-Length: 9").unwrap();
    assert_eq!(head.framing, BodyFraming::Length(9));
    assert!(!head.encoded);
    assert!(Head::parse("garbage").is_none());

    let mut body = Vec::new();
    let mut dechunk = Dechunk::Size(Vec::new());
    for byte in b"3\r\nabc\r\n2;ext=1\r\nde\r\n0\r\nTrailer: x\r\n\r\n" {
        dechunk.feed(&[*byte], &mut |b: &[u8]| body.extend_from_slice(b));
    }
    assert_eq!(body, b"abcde");
    assert!(matches!(dechunk, Dechunk::Done));
    let mut broken = Dechunk::Size(Vec::new());
    broken.feed(b"zz\r\n", &mut |_: &[u8]| {});
    assert!(matches!(broken, Dechunk::Broken));
}

/// Spec 095 R-1 and section 3.2: a usage-bearing request that was forwarded,
/// and so may have been spent, but whose response head never arrived is
/// counted unreadable rather than nowhere.
#[test]
fn a_forwarded_request_whose_response_never_arrives_is_counted_unreadable() {
    let answers = vec![
        // The provider closes without a byte.
        Vec::new(),
        // The provider answers a head that never ends.
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n".to_vec(),
    ];
    let (upstream, received) = recording(answers);
    let (_dir, gateway) = open(upstream);
    post(&gateway, "/v1/messages");
    post(&gateway, "/v1/messages");
    // Both were forwarded.
    received.recv().unwrap();
    received.recv().unwrap();
    let usage = gateway.meter().usage();
    assert_eq!(usage.unreadable_requests, 2, "{usage:?}");
    assert!(usage.models.is_empty());
    // A request that carries no usage is still counted nowhere.
    let (upstream, _received) = recording(vec![Vec::new()]);
    let (_dir, gateway) = open(upstream);
    post(&gateway, "/v1/messages/count_tokens");
    assert_eq!(gateway.meter().usage().unreadable_requests, 0);
}
