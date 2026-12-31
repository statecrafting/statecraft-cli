//! Spec 121 section 3.2 through the binary: `host login`, `host logout` and
//! `host status` against a scripted cell on a loopback port, with the host
//! directory under a temporary `HOME`. Section 3.13's negative cases for the
//! login are here.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/launchd.rs"]
mod launchd;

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
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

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
            .envs(cell::DEAD_PROXY)
            .env("STATECRAFT_HOME", self.home.path().join("product"))
            .env("HOME", self.home.path())
            .env("PATH", launchd::path(self.home.path()))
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
        // A running worker replaces its files, so one listed can be gone when
        // it is read. Its content may stand under another name by then: the
        // pass is made again, never the file passed over.
        assert!(
            (0..100).any(|_| self.files_hold_no_secret()),
            "no pass read every file it listed"
        );
    }

    /// Whether one pass read every file it listed.
    fn files_hold_no_secret(&self) -> bool {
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
                    // The panes' socket holds no bytes to read.
                    if e.file_type().is_ok_and(|t| t.is_socket()) {
                        continue;
                    }
                    let bytes = match std::fs::read(&path) {
                        Ok(bytes) => bytes,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
                        Err(e) => panic!("{}: {e}", path.display()),
                    };
                    let text = String::from_utf8_lossy(&bytes);
                    for secret in [REFRESH, DEVICE, "c2lnbmF0dXJl"] {
                        assert!(!text.contains(secret), "{} carries a token", path.display());
                    }
                }
            }
        }
        true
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
    assert_eq!(r["lastStop"], "none");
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
            "lastStop",
            "person",
            "publisher",
            "pushMode",
            "update",
            "workerPid",
            "workerRunning"
        ]
    );
    assert_eq!(r["update"], json!({ "staged": "none", "last": "none" }));
    assert_eq!(r["publisher"], "none");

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
        json!({ "enrolled": false, "hub": "none", "hostId": "none", "pushMode": "auto" })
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
fn host_run_last_input_is_read_on_macos_and_unsupported_elsewhere() {
    let c = cell(|_, _, _| answer(401, json!({})));
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    h.report(&["host", "run", "--json"]);
    let beat = c
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/heartbeat"))
        .unwrap();
    let body: Value = serde_json::from_slice(&beat.body).unwrap();
    let said = &body["hostState"]["lastInputAt"];
    if cfg!(target_os = "macos") {
        // Whether anybody is at this machine is not the test's to say, and a
        // check runner may have no such service.
        let time = |t: &str| t.len() == 20 && t.ends_with('Z') && t.as_bytes()[10] == b'T';
        assert!(
            body["hostState"].get("lastInputAt") == Some(&Value::Null)
                || said.as_str().is_some_and(time)
                || *said == json!({ "absent": "unreadable" }),
            "{said}"
        );
    } else {
        assert_eq!(*said, json!({ "absent": "unsupported" }));
    }
}

/// Spec 181 section 3.3: the choice needs no enrolment, and what is stored is
/// answered or said to be unreadable, never read as another choice.
#[test]
fn push_mode_is_what_host_notify_stored() {
    let h = Host::new();
    let status = || h.report(&["host", "status", "--json"]);
    let said = || {
        let (code, v) = status();
        assert_eq!(code, Some(0), "{v}");
        v["report"]["pushMode"].clone()
    };
    assert_eq!(said(), "auto");
    assert!(!h.dir().exists(), "a read makes nothing");
    let file = h.dir().join("notify");
    for word in ["never", "always", "auto"] {
        let (code, v) = h.report(&["host", "notify", word, "--json"]);
        assert_eq!(
            (code, &v["report"]),
            (Some(0), &json!({ "pushMode": word }))
        );
        assert_eq!(said(), word);
        assert_eq!((mode(&file), mode(&h.dir())), (0o600, 0o700));
    }
    // A word that is no choice changes nothing.
    h.report(&["host", "notify", "never", "--json"]);
    for wrong in [&["Never"][..], &["loud"], &[], &["never", "auto"]] {
        let out = h.run(&[&["host", "notify"], wrong].concat());
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        assert_eq!(said(), "never");
    }
    let unreadable = json!({ "absent": "unreadable" });
    for stored in [
        "loud\n",
        "Never\n",
        "",
        "never\nnever\n",
        &"never".repeat(20),
    ] {
        std::fs::write(&file, stored).unwrap();
        assert_eq!(said(), unreadable, "{stored:?}");
    }
    let text = h.run(&["host", "status"]).stdout;
    assert!(String::from_utf8_lossy(&text).ends_with("\npush mode unreadable\n"));
    // A choice others could have written is not taken as the person's.
    std::fs::write(&file, "never\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o620)).unwrap();
    assert_eq!(said(), unreadable);
    h.report(&["host", "notify", "always", "--json"]);
    assert_eq!((said(), mode(&file)), (json!("always"), 0o600));
}

/// Through the worker's own child: a choice made before the login is in the
/// heartbeat.
#[test]
fn push_mode_reaches_the_heartbeat() {
    let c = cell(|_, _, _| answer(401, json!({})));
    let h = Host::new();
    h.report(&["host", "notify", "never", "--json"]);
    let (code, v) = h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(code, Some(0), "{v}");
    h.report(&["host", "run", "--json"]);
    let beat = c
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/heartbeat"))
        .unwrap();
    let body: Value = serde_json::from_slice(&beat.body).unwrap();
    assert_eq!(body["hostState"]["pushMode"], "never");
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
        .envs(cell::DEAD_PROXY)
        .env("STATECRAFT_HOME", h.home.path().join("product"))
        .env("HOME", h.home.path())
        .env("PATH", launchd::path(h.home.path()))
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

// Spec 176: `host run` stops on request.

const DELIVERY: &str = "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f";

/// A heartbeat acknowledgement carrying `deliveries`.
fn beat(deliveries: Value) -> Answer {
    answer(
        200,
        json!({
            "serverTime": 1, "storeEpoch": "0123456789abcdef0123456789abcdef",
            "directives": { "paused": false, "laneLimit": null, "quotaLimits": {} },
            "generation": 1, "setBy": null, "deliveries": deliveries,
        }),
    )
}

/// Wait until `ready`, or fail naming `what`.
fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn beats(c: &Cell) -> usize {
    let hub = |r: &cell::Request| r.path.ends_with("/heartbeat");
    c.requests().into_iter().filter(hub).count()
}

/// A `host run --json` of `program` in its own process group.
struct Running(Child);

impl Running {
    fn start(h: &Host, program: &Path) -> Running {
        use std::os::unix::process::CommandExt;
        Running(
            Command::new(program)
                .args(["host", "run", "--json"])
                .env_clear()
                .envs(cell::DEAD_PROXY)
                .env("STATECRAFT_HOME", h.home.path().join("product"))
                .env("HOME", h.home.path())
                .env("PATH", launchd::path(h.home.path()))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .unwrap(),
        )
    }

    /// Send `signal` to the worker, or to its whole group as a terminal does.
    fn signal(&self, signal: &str, group: bool) {
        let target = format!("{}{}", if group { "-" } else { "" }, self.0.id());
        let sent = Command::new("/bin/kill")
            .args(["-s", signal, "--", &target])
            .status()
            .unwrap();
        assert!(sent.success(), "kill {signal} {target}");
    }

    /// Its exit code and what it wrote.
    fn ended(mut self) -> (Option<i32>, Vec<u8>) {
        until("host run ends", || self.0.try_wait().unwrap().is_some());
        let out = self.0.wait_with_output().unwrap();
        (out.status.code(), out.stdout)
    }

    /// Its exit code and its envelope's report.
    fn report(self) -> (Option<i32>, Value) {
        let (code, out) = self.ended();
        let v = json_naming::from_output(&out).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        (code, v["report"].clone())
    }
}

/// Spec 194 section 3.4: the worker makes the panes' socket and takes it away.
#[test]
fn a_pane_can_ask_while_the_worker_runs() {
    use std::io::{Read, Write};
    let c = cell(|_, _, _| beat(json!([])));
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let socket = h.dir().join("panes.sock");
    let worker = Running::start(&h, Path::new(env!("CARGO_BIN_EXE_statecraft-cli")));
    until("the worker reports", || beats(&c) > 0);
    assert_eq!(mode(&socket), 0o600);
    let mut hook = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    let ask = json!({ "ask": {
        "pane": "01234567-89ab-4def-8123-456789abcdef", "tool": "Bash", "input": "ab".repeat(32),
    } });
    writeln!(hook, "{ask}").unwrap();
    worker.signal("TERM", false);
    assert_eq!(worker.ended().0, Some(0));
    let mut said = String::new();
    // A close with bytes unread is a reset, which says as little.
    let _ = hook.read_to_string(&mut said);
    assert_eq!(said, "", "a worker that stops decides nothing");
    assert!(!socket.exists());
}

fn last_stop(h: &Host) -> (Value, Value) {
    let (_, v) = h.report(&["host", "status", "--json"]);
    let r = &v["report"];
    (r["workerRunning"].clone(), r["lastStop"].clone())
}

/// A host whose first heartbeat brings one relayed `deny`, and whose verbs
/// are, from that heartbeat on, a stand-in that holds `run answer` until
/// `release` exists and notes a SIGTERM in `terminated`.
struct Held {
    h: Host,
    c: Cell,
    worker: Running,
}

/// The delivery of a `call.deny` for the project the stand-in lists.
fn deny(cell: &str) -> Value {
    use base64::Engine;
    use statecraft_envelope::hash::Hash;
    use statecraft_envelope::value::Value as Cbor;
    let map = |members: &[(&str, Cbor)]| {
        members
            .iter()
            .fold(Cbor::map(), |m, (k, v)| m.with(k, v.clone()).unwrap())
    };
    let t = |s: &str| Cbor::text(s);
    let bytes = statecraft_envelope::cbor::encode(&map(&[
        ("v", Cbor::int(1).unwrap()),
        ("kind", t("call.deny")),
        ("cell", t(cell)),
        ("tenant", t("t-1")),
        (
            "actor",
            map(&[
                ("sub", t("s-1")),
                ("principal", t("p-1")),
                ("operator", t("rae@example.test")),
            ]),
        ),
        (
            "subject",
            map(&[
                ("repository", t(&"11".repeat(32))),
                ("run", t("run-1")),
                ("question", t("question-000001")),
            ]),
        ),
        ("decision", t("deny")),
        ("issued_at", Cbor::int(1).unwrap()),
        ("not_after", Cbor::int(2).unwrap()),
    ]));
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    json!([{
        "deliveryId": DELIVERY,
        "kind": "statecraft/relayed-act/v1",
        "body": {
            "act": b64.encode(&bytes),
            "actId": Hash::of(&bytes).to_hex(),
            "record": { "attestation": "11".repeat(32), "entry": "", "objects": {} },
            "expect": {},
        },
        "created": 1,
        "expires": 2,
    }])
}

impl Held {
    /// Start the worker and wait until its act's verb is running; the ack
    /// route answers `ack`.
    fn start(ack: u16) -> Held {
        let h = Host::new();
        let home = h.home.path().canonicalize().unwrap();
        // The worker's verbs are the program it was started as, so the
        // stand-in takes that program's path while the worker runs.
        let program = home.join("statecraft-cli");
        let stand_in = home.join("stand-in");
        let script = r#"#!/bin/sh
at=$(dirname "$0")
say() { printf '{"exitCode":0,"report":%s}' "$1"; }
case "$1 $2" in
  "project list") say "[{\"path\":\"$at/alpha\"}]" ;;
  "run answer")
    trap 'touch "$at/terminated"; exit 143' TERM
    touch "$at/started"
    while [ ! -e "$at/release" ]; do sleep 0.05; done
    say '{}' ;;
  *) say '{}' ;;
esac
"#;
        // Both files are written by a child, so no write descriptor of this
        // process is inherited by another test's child while one of them is
        // executed (the Linux ETXTBSY race).
        let wrote = Command::new("/bin/sh")
            .args([
                "-c",
                r#"cp "$3" "$4" && printf '%s' "$1" > "$2" && chmod 755 "$2""#,
                "sh",
                script,
                stand_in.to_str().unwrap(),
                env!("CARGO_BIN_EXE_statecraft-cli"),
                program.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(wrote.success());

        let swap = (stand_in, program.clone());
        let c = cell(move |origin, req, n| {
            if req.path.ends_with("/ack") {
                return answer(ack, json!({}));
            }
            if !req.path.ends_with("/heartbeat") {
                return answer(404, json!({}));
            }
            if n > 0 {
                return beat(json!([]));
            }
            std::fs::rename(&swap.0, &swap.1).unwrap();
            beat(deny(origin))
        });
        let alpha = home.join("alpha");
        std::fs::create_dir_all(alpha.join(".statecraft")).unwrap();
        let declaration = json!({
            "schemaVersion": 1, "cell": c.origin, "repository": "11".repeat(32),
            "clientId": "statecraft-cli", "scopes": ["hub:host"],
        });
        std::fs::write(
            alpha.join(".statecraft/hosted.json"),
            declaration.to_string(),
        )
        .unwrap();
        for args in [
            &["init", "-q"][..],
            &["add", "-A"],
            &["commit", "-q", "-m", "declare"],
        ] {
            let done = hermetic_git::command()
                .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(&alpha)
                .status()
                .unwrap();
            assert!(done.success(), "git {args:?}");
        }
        h.report(&["host", "login", "--hub", &c.origin, "--json"]);
        let worker = Running::start(&h, &program);
        let held = Held { h, c, worker };
        until("the act's verb starts", || held.at("started").exists());
        held
    }

    fn at(&self, name: &str) -> PathBuf {
        self.h.home.path().join(name)
    }

    fn acks(&self) -> Vec<Value> {
        self.c
            .requests()
            .iter()
            .filter(|r| r.path.ends_with("/ack"))
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }
}

#[test]
fn host_run_stop_by_either_signal_is_requested_and_exits_0() {
    let c = cell(|_, req, _| match req.path.ends_with("/heartbeat") {
        true => beat(json!([])),
        false => answer(404, json!({})),
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    for (signal, name) in [("TERM", "SIGTERM"), ("INT", "SIGINT")] {
        let before = beats(&c);
        let worker = Running::start(&h, Path::new(env!("CARGO_BIN_EXE_statecraft-cli")));
        until("a heartbeat", || beats(&c) > before);
        assert_eq!(last_stop(&h), (json!("yes"), json!("running")));
        let started = Instant::now();
        worker.signal(signal, false);
        let (code, report) = worker.report();
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(code, Some(0), "{report}");
        assert_eq!(
            report,
            json!({ "hub": c.origin, "stopped": "requested", "signal": name, "unacked": 0 })
        );
        assert_eq!(beats(&c), before + 1);
        assert_eq!(last_stop(&h), (json!("no"), json!("requested")));
    }
    let text = String::from_utf8_lossy(&h.run(&["host", "status"]).stdout).to_string();
    assert!(text.contains("\nlast stop requested\n"), "{text}");
}

/// Spec 129 section 3.8: `host status` answers what the worker's last publish
/// cycle left, here with no project registered: the hub's list read, then
/// refused.
#[test]
fn host_status_reports_the_workers_publish_cycle() {
    for (status, stopped) in [(200, "none"), (403, "refused-403")] {
        let c = cell(move |_, req, _| {
            if req.path.ends_with("/heartbeat") {
                beat(json!([]))
            } else if req.path.starts_with("/api/hub/items/published?") {
                answer(status, json!({ "items": [], "next": null }))
            } else {
                answer(404, json!({}))
            }
        });
        let h = Host::new();
        h.report(&["host", "login", "--hub", &c.origin, "--json"]);
        let worker = Running::start(&h, Path::new(env!("CARGO_BIN_EXE_statecraft-cli")));
        let published = || h.report(&["host", "status", "--json"]).1["report"]["publisher"].clone();
        until("a publish cycle", || published() != "none");
        worker.signal("TERM", false);
        assert_eq!(worker.report().0, Some(0));
        let mut v = published();
        assert!(v["at"].take().as_u64().is_some());
        assert_eq!(
            v,
            json!({ "at": null, "stopped": stopped, "projects": [], "unregistered": [] })
        );
        let text = String::from_utf8_lossy(&h.run(&["host", "status"]).stdout).to_string();
        let line = format!(", stopped {stopped}, open 0, unacknowledged 0, refusals 0\n");
        assert!(text.contains(&line), "{text}");
    }
}

#[test]
fn host_run_stop_abandons_a_heartbeat_on_the_wire() {
    let c = cell(|_, req, _| {
        if req.path.ends_with("/heartbeat") {
            std::thread::sleep(Duration::from_secs(40));
        }
        answer(404, json!({}))
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let worker = Running::start(&h, Path::new(env!("CARGO_BIN_EXE_statecraft-cli")));
    until("a heartbeat", || beats(&c) == 1);
    let started = Instant::now();
    worker.signal("TERM", false);
    let (code, report) = worker.report();
    assert_eq!((code, &report["stopped"]), (Some(0), &json!("requested")));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn host_run_stop_lets_the_act_in_flight_finish_and_offers_its_answer_once() {
    // A terminal's interrupt goes to the whole group, and still ends no act.
    for (ack, unacked) in [(200, 0), (503, 1)] {
        let mut held = Held::start(ack);
        held.worker.signal("INT", true);
        std::thread::sleep(Duration::from_millis(500));
        assert!(held.worker.0.try_wait().unwrap().is_none(), "ended early");
        std::fs::write(held.at("release"), "").unwrap();
        until("host run ends", || {
            held.worker.0.try_wait().unwrap().is_some()
        });
        assert_eq!(held.acks(), [json!({ "outcome": "ok" })]);
        assert_eq!(beats(&held.c), 1);
        assert!(!held.at("terminated").exists());
        assert_eq!(last_stop(&held.h), (json!("no"), json!("requested")));
        let (code, report) = held.worker.report();
        assert_eq!(code, Some(0), "{report}");
        assert_eq!(report["stopped"], "requested");
        assert_eq!(report["signal"], "SIGINT");
        assert_eq!(report["unacked"], unacked);
    }
}

#[test]
fn host_run_stop_is_forced_by_a_second_signal() {
    let held = Held::start(200);
    held.worker.signal("TERM", false);
    std::thread::sleep(Duration::from_millis(500));
    held.worker.signal("INT", false);
    let (c, h) = (held.c, held.h);
    let (code, report) = held.worker.report();
    assert_eq!(code, Some(1), "{report}");
    assert_eq!(
        report,
        json!({ "hub": c.origin, "stopped": "forced", "signal": "SIGTERM", "unacked": 0 })
    );
    // The act's verb received SIGTERM and was reaped before the envelope.
    assert!(h.home.path().join("terminated").exists());
    assert_eq!(
        c.requests()
            .iter()
            .filter(|r| r.path.ends_with("/ack"))
            .count(),
        0
    );
    assert_eq!(beats(&c), 1);
    assert_eq!(last_stop(&h), (json!("no"), json!("forced")));
}

#[test]
fn host_run_stop_is_forced_when_its_ten_seconds_run_out() {
    let held = Held::start(200);
    let started = Instant::now();
    held.worker.signal("TERM", false);
    let (code, report) = held.worker.report();
    let took = started.elapsed();
    assert_eq!((code, &report["stopped"]), (Some(1), &json!("forced")));
    assert!(took >= Duration::from_secs(10), "{took:?}");
    assert!(took < Duration::from_secs(20), "{took:?}");
    assert!(held.h.home.path().join("terminated").exists());
}

#[test]
fn host_run_stop_by_sigkill_stays_a_crash() {
    let c = cell(|_, req, _| match req.path.ends_with("/heartbeat") {
        true => beat(json!([])),
        false => answer(404, json!({})),
    });
    let h = Host::new();
    h.report(&["host", "login", "--hub", &c.origin, "--json"]);
    let program = Path::new(env!("CARGO_BIN_EXE_statecraft-cli"));
    let worker = Running::start(&h, program);
    until("a heartbeat", || beats(&c) == 1);
    worker.signal("KILL", false);
    let (code, out) = worker.ended();
    assert_eq!((code, out), (None, vec![]));
    assert_eq!(last_stop(&h), (json!("no"), json!("running")));
    // The lock went with the process: a new worker is not refused.
    let worker = Running::start(&h, program);
    until("a second worker's heartbeat", || beats(&c) == 2);
    worker.signal("TERM", false);
    assert_eq!(worker.report().0, Some(0));
}

/// Spec 182 section 3.7: a host keeps no sign-in for session events. It is
/// revoked at its own origin and deleted before the host's own grant starts.
#[test]
fn login_first_deletes_the_sign_in_for_session_events() {
    let h = Host::new();
    let c = cell(|_, _, _| answer(500, json!({})));
    let product = h.home.path().join("product");
    let origin = statecraft_hosted::Origin::parse(&c.origin).unwrap();
    let held = serde_json::from_value(json!({
        "origin": c.origin,
        "accessToken": "access-secret-0182",
        "refreshToken": "refresh-secret-0182",
        "expiresIn": 600,
        "issuedAt": 1,
        "scope": "memory.write",
    }))
    .unwrap();
    statecraft_hosted::session_events::store(&product)
        .save(&origin, &held)
        .unwrap();
    let out = h.run(&["host", "login", "--hub", &c.origin, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    let lines = said.lines().filter(|l| l.contains("session events"));
    assert_eq!(lines.count(), 1, "{said}");
    assert!(
        said.contains("keeps none; its revocation: confirmed\n"),
        "{said}"
    );
    assert!(!said.contains("secret-0182"));
    assert!(!product.join("session-events/credential").exists());
    let paths: Vec<String> = c.requests().into_iter().map(|r| r.path).collect();
    let at = |path: &str| paths.iter().position(|p| p == path).unwrap();
    assert!(at("/session/token/revoke") < at("/auth/v1/oidc/device"));
    let (code, v) = h.report(&["events", "login", "--json"]);
    assert_eq!(code, Some(2), "{v}");
}
