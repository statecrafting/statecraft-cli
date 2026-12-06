//! Spec 097: a local OTLP/HTTP receiver and readers of what it was sent.
#![allow(dead_code)]

use std::path::Path;

/// A caller's trace id, for a `TRACEPARENT` a test supplies.
pub const CALLER_TRACE: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
/// A caller's span id, for a `TRACEPARENT` a test supplies.
pub const CALLER_SPAN: &str = "00f067aa0ba902b7";

/// A local OTLP/HTTP receiver that answers every request with `status` and
/// hands back each request's body.
pub fn receiver(status: u16) -> (String, std::sync::mpsc::Receiver<Vec<u8>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let mut reader = BufReader::new(stream);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let mut stream = reader.into_inner();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            if tx.send(body).is_err() {
                return;
            }
        }
    });
    (url, rx)
}

/// Spec 097 section 3.1: the operator's layer, `home.json` in `home`, names
/// the endpoint.
pub fn configure(home: &Path, endpoint: &str) {
    let file = home.join("home.json");
    let mut personal: serde_json::Value = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| serde_json::json!({ "version": 1 }));
    personal["telemetry"] = serde_json::json!({
        "otlp": { "endpoint": endpoint, "encoding": "json", "timeoutMs": 5000 }
    });
    std::fs::write(&file, serde_json::to_vec(&personal).unwrap()).unwrap();
}

/// The spans of one request body.
pub fn spans(body: &[u8]) -> Vec<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap();
    v["resourceSpans"][0]["scopeSpans"][0]["spans"]
        .as_array()
        .unwrap()
        .clone()
}

/// A span's string attribute `key`.
pub fn attribute<'a>(span: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    span["attributes"]
        .as_array()?
        .iter()
        .find(|a| a["key"] == key)?["value"]["stringValue"]
        .as_str()
}
