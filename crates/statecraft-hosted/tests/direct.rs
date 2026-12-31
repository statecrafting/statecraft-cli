//! A plain `http` cell is reached on this computer directly: no proxy the
//! environment names receives anything, `localhost` is not looked up, and an
//! answer cannot send the client elsewhere.
//!
//! The library reads its proxy from the environment of the process, so each
//! case runs this test binary again as [`requests_in_child`] with that
//! environment.

mod support;

use statecraft_hosted::http::{Body, Http, Route};
use std::net::TcpListener;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::cell::{Answer, Cell, json};

const URL: &str = "STATECRAFT_TEST_DIRECT_URL";
const PROXIES: [&str; 6] = [
    "ALL_PROXY",
    "all_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
];

/// Every way the product makes a client, each asking and sending.
#[test]
fn requests_in_child() {
    let Ok(url) = std::env::var(URL) else { return };
    let limit = Duration::from_secs(20);
    for http in [Http::new(), Http::within(limit), Http::until(limit)] {
        for (method, body) in [
            ("GET", Body::None),
            ("POST", Body::None),
            ("POST", Body::Form(&[("a", "b")])),
            (
                "POST",
                Body::Bytes {
                    content_type: "application/json",
                    bytes: b"{}",
                },
            ),
        ] {
            let route = Route {
                method,
                template: "/x",
            };
            match http.send(route, &url, Some("token"), &[], body) {
                Ok(reply) => println!("answered {}", reply.status),
                Err(e) => println!("failed {e}"),
            }
        }
    }
}

fn child(url: &str, env: &[(&str, &str)]) -> Vec<String> {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "requests_in_child", "--nocapture"]);
    command.env_clear().env(URL, url).envs(env.iter().copied());
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    let of_client = |l: &&str| l.starts_with("answered ") || l.starts_with("failed ");
    said.lines().filter(of_client).map(str::to_string).collect()
}

/// A listener that counts what connects to it and answers nothing.
fn counting() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    std::thread::spawn(move || {
        for _ in listener.incoming() {
            seen.fetch_add(1, Ordering::SeqCst);
        }
    });
    (at, count)
}

/// The port an origin names.
fn port(origin: &str) -> &str {
    origin.rsplit_once(':').unwrap().1
}

#[test]
fn no_proxy_the_environment_names_receives_a_request_for_this_computer() {
    let v4 = Cell::start(Box::new(|_, _, _| json(200, serde_json::json!({}))));
    let v6 = Cell::start_on(
        "[::1]",
        Box::new(|_, _, _| json(200, serde_json::json!({}))),
    );
    let (proxy, reached) = counting();
    for name in PROXIES {
        for url in [
            format!("http://localhost:{}/x", port(&v4.origin)),
            format!("http://127.0.0.1:{}/x", port(&v4.origin)),
            format!("http://[::1]:{}/x", port(&v6.origin)),
        ] {
            let said = child(&url, &[(name, &proxy)]);
            assert_eq!(said, vec!["answered 200"; 12], "{name} {url}");
        }
    }
    assert_eq!(reached.load(Ordering::SeqCst), 0);
    let hosts: Vec<_> = v4
        .requests()
        .iter()
        .map(|r| r.header("Host").unwrap().to_string())
        .collect();
    assert!(hosts.contains(&format!("localhost:{}", port(&v4.origin))));
}

/// An `https` cell is reached through the proxy, which shows that the count
/// of the test above sees one.
#[test]
fn an_https_cell_uses_the_proxy() {
    let (proxy, reached) = counting();
    let said = child("https://localhost:9/x", &[("ALL_PROXY", &proxy)]);
    assert!(said.iter().all(|l| l.starts_with("failed ")), "{said:?}");
    assert!(reached.load(Ordering::SeqCst) > 0);
}

#[test]
fn localhost_is_tried_on_both_loopback_addresses_and_nowhere_else() {
    let v6 = Cell::start_on(
        "[::1]",
        Box::new(|_, _, _| json(200, serde_json::json!({}))),
    );
    let url = format!("http://localhost:{}/x", port(&v6.origin));
    assert_eq!(child(&url, &[]), vec!["answered 200"; 12]);

    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://localhost:{}/x", closed.local_addr().unwrap().port());
    drop(closed);
    for line in child(&url, &[]) {
        assert!(line.contains("connection refused"), "{line}");
    }
}

/// The client itself refuses a plain `http` host that is not this computer,
/// though the origin rule already does.
#[test]
fn the_client_sends_no_plain_http_to_another_name() {
    for host in ["cell.invalid", "localhost.", "a.localhost", "127.0.0.2"] {
        for line in child(&format!("http://{host}:9/x"), &[]) {
            assert!(line.contains("host not found"), "{host}: {line}");
        }
    }
}

#[test]
fn an_answer_cannot_send_the_client_elsewhere() {
    let (elsewhere, reached) = counting();
    let target = Arc::new(Mutex::new(String::new()));
    let to = Arc::clone(&target);
    let cell = Cell::start(Box::new(move |_, _, n| Answer {
        status: [301, 302, 303, 307, 308][n % 5],
        headers: vec![("Location".into(), to.lock().unwrap().clone())],
        body: Vec::new(),
    }));
    for at in [
        format!("{elsewhere}/x"),
        elsewhere.replace("http://127.0.0.1", "https://localhost"),
    ] {
        *target.lock().unwrap() = at;
        let said = child(&format!("http://localhost:{}/x", port(&cell.origin)), &[]);
        assert_eq!(said.len(), 12);
        assert!(
            said.iter().all(|l| l.starts_with("answered 30")),
            "{said:?}"
        );
    }
    assert_eq!(reached.load(Ordering::SeqCst), 0);
}
