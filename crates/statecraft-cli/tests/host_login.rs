//! Spec 121 section 3.2 through the binary: `host login`, `host logout` and
//! `host status` against a scripted cell on a loopback port, with the host
//! directory under a temporary `HOME`. Section 3.13's negative cases for the
//! login are here.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use cell::{Answer, Cell, discovery, json as answer, jwt};
use serde_json::{Value, json};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REFRESH: &str = "refresh-secret-0121";
const DEVICE: &str = "device-secret-0121";

struct Host {
    home: tempfile::TempDir,
}

impl Host {
    fn new() -> Host {
        Host {
            home: tempfile::tempdir().unwrap(),
        }
    }

    fn dir(&self) -> PathBuf {
        self.home.path().join(".statecraft-host")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", self.home.path().join("product"))
            .env("HOME", self.home.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    }

    fn report(&self, args: &[&str]) -> (Option<i32>, Value) {
        let out = self.run(args);
        let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        self.secrets_absent(&out);
        (out.status.code(), v)
    }

    /// No token in the output, and none outside the credential file.
    fn secrets_absent(&self, out: &Output) {
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        for secret in [REFRESH, DEVICE, "c2lnbmF0dXJl"] {
            assert!(!text.contains(secret), "{secret} in the output");
        }
        let mut stack = vec![self.dir()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    if path.ends_with("hub") {
                        continue;
                    }
                    stack.push(path);
                } else {
                    let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).to_string();
                    for secret in [REFRESH, DEVICE, "c2lnbmF0dXJl"] {
                        assert!(!text.contains(secret), "{} carries a token", path.display());
                    }
                }
            }
        }
    }
}

fn mode(p: &Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

/// A cell that discovers, grants at once, and answers the hub from `hub`.
fn cell(hub: impl Fn(&str, &cell::Request, usize) -> Answer + Send + Sync + 'static) -> Cell {
    Cell::start(Box::new(move |origin, req, n| {
        if let Some(a) = discovery(origin, &req.path) {
            return a;
        }
        match req.path.as_str() {
            "/auth/v1/oidc/device" => answer(
                200,
                json!({
                    "device_code": DEVICE,
                    "user_code": "ABCD-0121",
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
                    "scope": "hub:host",
                }),
            ),
            "/session/token/revoke" => answer(200, json!({})),
            _ => hub(origin, req, n),
        }
    }))
}

/// A version 2 root set enrolling one issuer, as its public file.
fn root_set_file(at: &Path) -> PathBuf {
    let owner = Signer::from_seed(&[7; 32]);
    let issuer = Signer::from_seed(&[9; 32]);
    let t = Hlc::new(1_790_000_000_000, 0);
    let fact = identity_created_fact(&issuer.public(), t);
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(t),
        not_after: None,
    });
    let signature = owner.sign(payload.kind().domain(), &payload.canonical_bytes());
    let bytes = RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner.public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner.public().id(),
            payload,
            signature,
        }],
        rotations: vec![],
        revocations: vec![],
    }
    .to_bytes();
    let path = at.join("issuer-root.public.json");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn login_requests_the_host_scope_and_keeps_the_credential_in_the_host_directory() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    let (code, v) = h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(code, Some(0), "{v}");
    let r = &v["report"];
    assert_eq!(r["hub"], c.origin);
    assert_eq!(r["issuerRoot"], "none");
    assert_eq!(r["person"], "person");
    let host_id = r["hostId"].as_str().unwrap().to_string();
    assert_eq!(
        std::fs::read_to_string(h.dir().join("host-id")).unwrap(),
        format!("{host_id}\n")
    );

    // The grant asked for exactly the host client and scope.
    let device = c
        .requests()
        .into_iter()
        .find(|r| r.path == "/auth/v1/oidc/device")
        .unwrap();
    assert_eq!(device.form("client_id").as_deref(), Some("statecraft-cli"));
    assert_eq!(device.form("scope").as_deref(), Some("hub:host"));
    // Login sends the hub nothing beyond the grant (section 3.2 rule 4).
    assert!(
        c.requests()
            .iter()
            .all(|r| !r.path.starts_with("/api/hub/"))
    );

    // The credential is the host's, owner-only, apart from any project's.
    assert_eq!(mode(&h.dir()), 0o700);
    assert_eq!(mode(&h.dir().join("credentials")), 0o700);
    let hub = h.dir().join("credentials").join("hub");
    let files: Vec<_> = std::fs::read_dir(&hub).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    assert_eq!(mode(&files[0].path()), 0o600);
    assert!(!h.home.path().join("product/hosted").exists());
}

#[test]
fn status_reads_the_host_directory_and_sends_nothing() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    let (code, _) = h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(code, Some(0));
    let before = c.requests().len();
    let (code, v) = h.report(&["host", "status", "--json"]);
    assert_eq!(code, Some(0), "{v}");
    let r = &v["report"];
    assert_eq!(r["hub"], c.origin);
    assert_eq!(r["enrolled"], true);
    assert_eq!(r["issuerRoot"], "none");
    assert_eq!(r["workerRunning"], "no");
    assert_eq!(r["lastContact"], "none");
    assert_eq!(r["appliedGeneration"], "none");
    assert_eq!(c.requests().len(), before);
    // Section 5, 2026-12-19: the member set is the verb's output contract,
    // and an absent value is "none", never an omitted member.
    let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "appliedGeneration",
            "enrolled",
            "hostId",
            "hub",
            "issuerRoot",
            "lastContact",
            "person",
            "update",
            "workerRunning"
        ]
    );
    assert_eq!(r["update"], json!({ "staged": "none", "last": "none" }));

    // Section 3.8: a staged update and the last apply, as the host
    // directory holds them.
    let staged = json!({ "version": "0.3.0", "release": "0f0e", "sha256": "ab", "verifiedAt": 5 });
    let last =
        json!({ "from": "0.1.0", "to": "0.2.0", "release": "0e0f", "sha256": "cd", "at": 4 });
    let updates = h.dir().join("updates");
    std::fs::create_dir_all(updates.join("staged")).unwrap();
    for (path, v) in [
        (updates.join("staged/state.json"), &staged),
        (updates.join("last.json"), &last),
    ] {
        std::fs::write(&path, v.to_string()).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (_, v) = h.report(&["host", "status", "--json"]);
    assert_eq!(
        v["report"]["update"],
        json!({ "staged": staged, "last": last })
    );
    let text = String::from_utf8_lossy(&h.run(&["host", "status"]).stdout).to_string();
    assert!(
        text.contains("staged update 0.3.0 release 0f0e\n"),
        "{text}"
    );
    assert!(text.contains("last update 0.1.0 to 0.2.0 at 4\n"), "{text}");
    std::fs::write(
        updates.join("staged/state.json"),
        r#"{"refused":"wrong-team"}"#,
    )
    .unwrap();
    let (_, v) = h.report(&["host", "status", "--json"]);
    assert_eq!(
        v["report"]["update"]["staged"],
        json!({ "refused": "wrong-team" })
    );
}

#[test]
fn status_on_a_host_never_logged_in_says_so() {
    let h = Host::new();
    let (code, v) = h.report(&["host", "status", "--json"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        v["report"],
        json!({ "enrolled": false, "hub": "none", "hostId": "none" })
    );
}

#[test]
fn a_hub_with_a_path_userinfo_or_plain_http_is_a_usage_refusal_and_nothing_is_sent() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    let with_path = format!("{}/x", c.origin);
    let with_user = c.origin.replace("http://", "http://u@");
    for hub in [
        with_path.as_str(),
        with_user.as_str(),
        "http://cell.example",
    ] {
        let out = h.run(&["host", "login", "--hub", hub, "--json"]);
        assert_eq!(out.status.code(), Some(3), "{hub}: {out:?}");
    }
    let out = h.run(&["host", "login", "--json"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(c.requests().is_empty());
    assert!(!h.dir().exists());
}

#[test]
fn an_issuer_root_that_is_a_link_or_not_a_root_set_is_refused_before_anything_is_sent() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    let real = root_set_file(h.home.path());
    let link = h.home.path().join("link.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let junk = h.home.path().join("junk.json");
    std::fs::write(&junk, b"{}").unwrap();
    for file in [&link, &junk, &h.home.path().to_path_buf()] {
        let out = h.run(&[
            "host",
            "login",
            "--hub",
            &c.origin,
            "--issuer-root",
            file.to_str().unwrap(),
            "--json",
        ]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("issuer-root-invalid"));
    }
    assert!(c.requests().is_empty());
    assert!(!h.dir().exists());
}

#[test]
fn a_valid_issuer_root_is_kept_and_reported_by_its_digest() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    let file = root_set_file(h.home.path());
    let (code, v) = h.report(&[
        "host",
        "login",
        "--hub",
        &c.origin,
        "--issuer-root",
        file.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, Some(0), "{v}");
    let digest = v["report"]["issuerRoot"].as_str().unwrap().to_string();
    assert_eq!(digest.len(), 64);
    let kept = h.dir().join("issuer-root.json");
    assert_eq!(std::fs::read(&kept).unwrap(), std::fs::read(&file).unwrap());
    assert_eq!(mode(&kept), 0o600);
    let (_, s) = h.report(&["host", "status", "--json"]);
    assert_eq!(s["report"]["issuerRoot"], digest);

    // A later login that names no pin keeps none.
    let (code, v) = h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(code, Some(0));
    assert_eq!(v["report"]["issuerRoot"], "none");
    assert!(!kept.exists());
}

#[test]
fn logout_retires_the_host_then_revokes_and_deletes_everything() {
    let c = cell(|_, _, _| answer(200, json!({})));
    let h = Host::new();
    let file = root_set_file(h.home.path());
    let (_, v) = h.report(&[
        "host",
        "login",
        "--hub",
        &c.origin,
        "--issuer-root",
        file.to_str().unwrap(),
        "--json",
    ]);
    let host_id = v["report"]["hostId"].as_str().unwrap().to_string();
    let (code, v) = h.report(&["host", "logout", "--json"]);
    assert_eq!(code, Some(0), "{v}");
    assert_eq!(v["report"]["retire"], "retired");
    assert_eq!(v["report"]["revocation"], "confirmed");
    let paths: Vec<String> = c.requests().into_iter().map(|r| r.path).collect();
    let retire = paths
        .iter()
        .position(|p| *p == format!("/api/hub/hosts/{host_id}/retire"))
        .unwrap();
    let revoke = paths
        .iter()
        .position(|p| p == "/session/token/revoke")
        .unwrap();
    assert!(retire < revoke);
    assert!(!h.dir().join("issuer-root.json").exists());
    assert!(!h.dir().join("enrolment.json").exists());
    assert_eq!(
        std::fs::read_dir(h.dir().join("credentials/hub"))
            .unwrap()
            .count(),
        0
    );
    // The host id is kept: it is the host's, not the enrolment's.
    assert!(h.dir().join("host-id").exists());
    let (_, s) = h.report(&["host", "status", "--json"]);
    assert_eq!(s["report"]["enrolled"], false);
}

#[test]
fn a_retire_the_hub_does_not_answer_is_reported_and_the_credential_still_goes() {
    let c = cell(|_, req, _| {
        if req.path.ends_with("/retire") {
            answer(503, json!({}))
        } else {
            answer(404, json!({}))
        }
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let (code, v) = h.report(&["host", "logout", "--json"]);
    assert_eq!(code, Some(0), "{v}");
    assert_eq!(v["report"]["retire"], "not-retired");
    assert_eq!(v["report"]["retireReason"], "failed");
    assert!(!h.dir().join("enrolment.json").exists());
}

#[test]
fn a_login_to_another_hub_while_enrolled_is_refused() {
    let a = cell(|_, _, _| answer(404, json!({})));
    let b = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    h.report(&["host", "login", "--hub", &a.origin, "--json"]);
    let out = h.run(&["host", "login", "--hub", &b.origin, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(b.requests().is_empty());
}

#[test]
fn a_host_directory_readable_by_others_is_refused() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    std::fs::set_permissions(h.dir(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = h.run(&["host", "status", "--json"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn a_login_whose_records_cannot_be_written_revokes_and_deletes_the_new_credential() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let h = Host::new();
    std::fs::create_dir(h.dir()).unwrap();
    std::fs::set_permissions(h.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    // A directory where the pin would be removed: the step after the grant
    // fails.
    std::fs::create_dir(h.dir().join("issuer-root.json")).unwrap();
    let out = h.run(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    h.secrets_absent(&out);
    assert_eq!(c.count("POST", "/session/token/revoke"), 1);
    let hub = h.dir().join("credentials").join("hub");
    assert_eq!(std::fs::read_dir(&hub).map(|d| d.count()).unwrap_or(0), 0);
    assert!(!h.dir().join("enrolment.json").exists());
}

#[test]
fn host_run_refuses_a_host_that_is_not_enrolled() {
    let h = Host::new();
    let out = h.run(&["host", "run", "--json"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("not-enrolled"));
}

#[test]
fn host_run_reports_through_the_verbs_and_stops_when_the_hub_asks_for_a_login() {
    let c = cell(|_, req, _| {
        if req.path.ends_with("/heartbeat") {
            answer(401, json!({}))
        } else {
            answer(404, json!({}))
        }
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let (code, v) = h.report(&["host", "run", "--json"]);
    assert_eq!(code, Some(0), "{v}");
    assert_eq!(v["report"]["stopped"], "logged-out");
    let beat = c
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/heartbeat"))
        .unwrap();
    let body: Value = serde_json::from_slice(&beat.body).unwrap();
    assert_eq!(body["hostState"]["schema"], "statecraft-cli/host-state/v1");
    assert_eq!(body["hostState"]["projects"], json!([]));
    assert_eq!(body["heartbeatSecs"], 15);
    assert!(!String::from_utf8_lossy(&beat.body).contains(h.home.path().to_str().unwrap()));
}

#[test]
fn a_second_host_run_is_refused_worker_running() {
    let c = cell(|_, req, _| {
        if req.path.ends_with("/heartbeat") {
            answer(
                200,
                json!({
                    "serverTime": 1, "storeEpoch": "0123456789abcdef0123456789abcdef",
                    "directives": { "paused": false, "laneLimit": null, "quotaLimits": {} },
                    "generation": 1, "setBy": null, "deliveries": [],
                }),
            )
        } else {
            answer(404, json!({}))
        }
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let mut first = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["host", "run", "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", h.home.path().join("product"))
        .env("HOME", h.home.path())
        .env("PATH", "/usr/bin:/bin")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // The first worker holds the lock once it has sent a heartbeat.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while c.requests().iter().all(|r| !r.path.ends_with("/heartbeat")) {
        assert!(std::time::Instant::now() < deadline, "no heartbeat");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = h.run(&["host", "run", "--json"]);
    let _ = first.kill();
    let _ = first.wait();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("worker-running"));
}
