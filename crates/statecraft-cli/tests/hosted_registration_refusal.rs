//! Spec 155's V-1 through the binary: what `hosted submit` answers when the
//! cell does not register the revision, against a scripted cell on a loopback
//! port. `hosted submit-records` has its case in its own suite.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, discovery, json as answer, jwt};
use serde_json::{Value, json};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

const REPO: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const ROUTE: &str = "POST /api/repositories/{id}/revisions";
const REFRESH: &str = "refresh-secret-0155";
/// Text a cell may put in a body that must never be shown.
const INNER: &str = "s3://bucket/internal-key";

/// A logged-in project whose cell answers every registration with the
/// scripted status and body.
struct Fixture {
    root: tempfile::TempDir,
    home: tempfile::TempDir,
    cell: Cell,
    script: Arc<Mutex<(u16, Vec<u8>)>>,
}

impl Fixture {
    fn new() -> Fixture {
        let script = Arc::new(Mutex::new((500, Vec::new())));
        let next = script.clone();
        let cell = Cell::start(Box::new(move |origin, req, _| {
            if let Some(a) = discovery(origin, &req.path) {
                return a;
            }
            match req.path.as_str() {
                "/auth/v1/oidc/device" => answer(
                    200,
                    json!({
                        "device_code": "device-secret-0155",
                        "user_code": "ABCD-0155",
                        "verification_uri": format!("{origin}/auth/v1/device"),
                        "expires_in": 60,
                        "interval": 1,
                    }),
                ),
                "/auth/v1/oidc/token" => answer(
                    200,
                    json!({
                        "access_token": jwt("RS256", json!([origin])),
                        "token_type": "Bearer",
                        "expires_in": 3600,
                        "refresh_token": REFRESH,
                    }),
                ),
                _ => {
                    let (status, body) = next.lock().unwrap().clone();
                    Answer {
                        status,
                        headers: vec![],
                        body,
                    }
                }
            }
        }));
        let f = Fixture {
            root: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
            cell,
            script,
        };
        f.git(&["init", "--quiet"]);
        f.git(&["config", "user.name", "fixture"]);
        f.git(&["config", "user.email", "fixture@example.com"]);
        f.git(&["commit", "--quiet", "--allow-empty", "-m", "base"]);
        std::fs::create_dir_all(f.root.path().join(".statecraft")).unwrap();
        let declared = json!({
            "schemaVersion": 1,
            "cell": f.cell.origin,
            "repository": REPO,
            "clientId": "statecraft-cli",
            "scopes": ["statecraft:submit", "statecraft:read"],
        });
        std::fs::write(
            f.root.path().join(".statecraft/hosted.json"),
            declared.to_string(),
        )
        .unwrap();
        let head = f.git(&["rev-parse", "HEAD"]);
        let receipt = statecraft_acceptance::receipt::Receipt {
            repository: f.path().into(),
            base: head.clone(),
            candidate: head,
            suite: vec![],
            confinement: None,
            policy_digest: "policy".into(),
            product_version: "0.0.0".into(),
            spec_spine_version: "0.29.0".into(),
            adapter_version: "0.0.0".into(),
            harness_revision: statecraft_acceptance::absence::Recorded::Present("h-1".into()),
            attempt: "replay/1".into(),
            authority_paths_touched: vec![],
            judge: None,
        };
        std::fs::write(
            f.receipt(),
            json!({
                "verb": "accept",
                "exitCode": 0,
                "report": {"acceptance": "accepted", "receipt": receipt},
            })
            .to_string(),
        )
        .unwrap();
        let login = f.run(&["hosted", "login", f.path()]);
        assert_eq!(login.status.code(), Some(0), "{login:?}");
        f
    }

    fn git(&self, args: &[&str]) -> String {
        let out = hermetic_git::command()
            .current_dir(self.root.path())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn path(&self) -> &str {
        self.root.path().to_str().unwrap()
    }

    fn receipt(&self) -> std::path::PathBuf {
        self.home.path().join("accept.json")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .envs(cell::DEAD_PROXY)
            .env("STATECRAFT_HOME", self.home.path())
            .env("HOME", self.home.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    }

    /// `hosted submit` against a registration answered `status` and `body`:
    /// the exit, the JSON error, and the JSON and human outputs as text.
    fn submit(&self, status: u16, body: &str) -> (i32, Value, String, String) {
        *self.script.lock().unwrap() = (status, body.as_bytes().to_vec());
        let receipt = self.receipt();
        let args = [
            "hosted",
            "submit",
            self.path(),
            "--receipt",
            receipt.to_str().unwrap(),
        ];
        let before = self.registrations();
        let machine = self.run(&[&args[..], &["--json"]].concat());
        let person = self.run(&args);
        assert_eq!(self.registrations(), before + 2, "retried");
        assert_eq!(machine.status.code(), person.status.code());
        let v = json_naming::from_output(&machine.stdout).unwrap();
        let text = |out: &Output| {
            let text = String::from_utf8_lossy(&out.stdout).to_string()
                + &String::from_utf8_lossy(&out.stderr);
            assert!(!text.contains(INNER), "{text}");
            assert!(!text.contains(REFRESH), "{text}");
            assert!(!text.contains("c2lnbmF0dXJl"), "{text}");
            text
        };
        (
            machine.status.code().unwrap(),
            v["error"].clone(),
            text(&machine),
            text(&person),
        )
    }

    fn registrations(&self) -> usize {
        self.cell
            .count("POST", &format!("/api/repositories/{REPO}/revisions"))
    }

    /// Nothing was submitted and nothing was recorded.
    fn nothing_done(&self) {
        assert_eq!(self.cell.count("POST", "/api/evidence/submissions"), 0);
        assert!(
            !self
                .root
                .path()
                .join(".statecraft/state/hosted/submissions.jsonl")
                .exists()
        );
    }
}

#[test]
fn registration_refusal_words_reach_the_envelope_with_class_and_exit() {
    let f = Fixture::new();
    for (status, word, class, exit, kind) in [
        (
            422,
            "object-format-unsupported",
            "caller-input",
            2,
            "refused",
        ),
        (422, "origin-required", "caller-input", 2, "refused"),
        (422, "commit-required", "caller-input", 2, "refused"),
        (422, "registration-invalid", "caller-input", 2, "refused"),
        (404, "not found", "not-found", 2, "refused"),
        (503, "no-cell", "unavailable", 4, "io"),
        (503, "signing-unavailable", "unavailable", 4, "io"),
        (503, "issuer-not-enrolled", "unavailable", 4, "io"),
        (503, "issuer-refused", "unavailable", 4, "io"),
        (503, "object-store-not-ready", "unavailable", 4, "io"),
        (503, "object-store-unavailable", "unavailable", 4, "io"),
        (503, "store-unavailable", "unavailable", 4, "io"),
        (500, "internal", "internal", 4, "io"),
    ] {
        let (code, error, _, person) = f.submit(status, &json!({ "error": word }).to_string());
        assert_eq!(code, exit, "{word}");
        assert_eq!(error["kind"], kind, "{word}");
        assert_eq!(
            error["details"],
            json!({"status": status, "reason": word, "class": class})
        );
        for said in [ROUTE, word, &status.to_string()] {
            assert!(person.contains(said), "{person}");
        }
    }
    f.nothing_done();
}

#[test]
fn registration_refusal_carries_a_fit_detail_as_data() {
    let f = Fixture::new();
    let body = |word: &str, detail: &str| json!({"error": word, "detail": detail}).to_string();
    let judged = "expired at 2026-12-01";
    let (_, error, _, person) = f.submit(503, &body("issuer-refused", judged));
    assert_eq!(error["details"]["detail"], judged);
    assert!(person.contains(judged), "{person}");
    for (status, body) in [
        // Not a word whose detail is read.
        (503, body("store-unavailable", INNER)),
        // Too long, and one with a control character.
        (422, body("registration-invalid", &INNER.repeat(30))),
        (422, body("registration-invalid", &format!("{INNER}\n"))),
    ] {
        let (_, error, ..) = f.submit(status, &body);
        assert!(error["details"]["reason"].is_string(), "{error}");
        assert!(error["details"].get("detail").is_none(), "{error}");
    }
    f.nothing_done();
}

#[test]
fn registration_refusal_without_a_listed_word_carries_the_status_only() {
    let f = Fixture::new();
    let quoted = |word: &str| json!({"error": word, "detail": INNER}).to_string();
    for (status, body, exit, kind) in [
        (503, String::new(), 4, "io"),
        (503, quoted("object store not ready"), 4, "io"),
        (503, quoted(INNER), 4, "io"),
        (503, quoted("internal"), 4, "io"),
        (422, INNER.to_string(), 2, "refused"),
        (403, quoted("delegation-not-admitted"), 2, "refused"),
        (404, quoted("principal-suspended"), 2, "refused"),
        (401, quoted("not found"), 2, "refused"),
    ] {
        let (code, error, ..) = f.submit(status, &body);
        assert_eq!(code, exit, "{status} {body}");
        assert_eq!(error["kind"], kind, "{status} {body}");
        assert_eq!(error["details"], json!({ "status": status }), "{body}");
    }
    f.nothing_done();
}
