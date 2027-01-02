//! Spec 038 through the binary: `hosted login`, `logout`, `submit` and
//! `decision` against a scripted cell on a loopback port, with a committed
//! `.statecraft/hosted.json` in a fixture project. Section 3.7's negative
//! cases that need the binary are here; the crate's own suites hold the rest.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

#[path = "../../statecraft-envelope/tests/support/delegated_bundle.rs"]
mod delegated_bundle;

use cell::{Answer, Cell, discovery, json as answer, jwt};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Output};

const REPO: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const REV: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const REFRESH: &str = "refresh-secret-0038";
const DEVICE: &str = "device-secret-0038";

struct Project {
    root: tempfile::TempDir,
    home: tempfile::TempDir,
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = hermetic_git::command()
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl Project {
    fn new(origin: &str) -> Project {
        let p = Project {
            root: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        let root = p.root.path();
        git(root, &["init", "--quiet"]);
        git(root, &["config", "user.name", "fixture"]);
        git(root, &["config", "user.email", "fixture@example.com"]);
        std::fs::write(root.join("a.txt"), "a").unwrap();
        git(root, &["add", "a.txt"]);
        git(root, &["commit", "--quiet", "-m", "base"]);
        std::fs::create_dir_all(root.join(".statecraft")).unwrap();
        std::fs::write(
            root.join(".statecraft/hosted.json"),
            serde_json::to_vec_pretty(&json!({
                "schemaVersion": 1,
                "cell": origin,
                "repository": REPO,
                "clientId": "statecraft-cli",
                "scopes": ["statecraft:submit", "statecraft:read"],
            }))
            .unwrap(),
        )
        .unwrap();
        p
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

    fn path(&self) -> &str {
        self.root.path().to_str().unwrap()
    }

    fn head(&self) -> String {
        git(self.root.path(), &["rev-parse", "HEAD"])
    }

    /// A saved `accept --json` answer carrying a receipt for HEAD.
    fn accept_answer(&self) -> std::path::PathBuf {
        let receipt = statecraft_acceptance::receipt::Receipt {
            repository: self.path().into(),
            base: self.head(),
            candidate: self.head(),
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
        let file = self.home.path().join("accept.json");
        std::fs::write(
            &file,
            serde_json::to_vec(&json!({
                "verb": "accept",
                "exitCode": 0,
                "report": {"acceptance": "accepted", "receipt": receipt},
            }))
            .unwrap(),
        )
        .unwrap();
        file
    }
}

fn token_response(origin: &str) -> Value {
    json!({
        "access_token": jwt("RS256", json!([origin])),
        "token_type": "Bearer",
        "expires_in": 3600,
        "refresh_token": REFRESH,
    })
}

/// A cell that discovers, grants at once and answers the API from `api`.
fn cell(api: impl Fn(&str, &cell::Request, usize) -> Answer + Send + Sync + 'static) -> Cell {
    Cell::start(Box::new(move |origin, req, n| {
        if let Some(a) = discovery(origin, &req.path) {
            return a;
        }
        match req.path.as_str() {
            "/auth/v1/oidc/device" => answer(
                200,
                json!({
                    "device_code": DEVICE,
                    "user_code": "ABCD-0038",
                    "verification_uri": format!("{origin}/auth/v1/device"),
                    "expires_in": 60,
                    "interval": 1,
                }),
            ),
            "/auth/v1/oidc/token" => answer(200, token_response(origin)),
            _ => api(origin, req, n),
        }
    }))
}

fn secrets_absent(p: &Project, out: &Output) {
    let access =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    for secret in [REFRESH, DEVICE, "c2lnbmF0dXJl"] {
        assert!(!access.contains(secret), "{secret} in the output");
    }
    // Nothing in the repository carries a token.
    let mut stack = vec![p.root.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = e.path();
            if path.ends_with(".git") {
                continue;
            }
            if path.is_dir() {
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

#[test]
fn login_stores_the_credential_owner_only_and_prints_no_token() {
    let c = cell(|_, _, _| answer(404, json!({})));
    let p = Project::new(&c.origin);
    let out = p.run(&["hosted", "login", p.path(), "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(v["report"]["cell"], c.origin);
    assert!(String::from_utf8_lossy(&out.stderr).contains("ABCD-0038"));
    let store = statecraft_hosted::credential::Store::new(p.home.path());
    let origin = statecraft_hosted::Origin::parse(&c.origin).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(store.path(&origin))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    secrets_absent(&p, &out);
}

#[test]
fn without_a_declaration_or_a_credential_the_verbs_refuse() {
    let c = cell(|_, _, _| answer(500, json!({})));
    let p = Project::new(&c.origin);
    std::fs::remove_file(p.root.path().join(".statecraft/hosted.json")).unwrap();
    let out = p.run(&["hosted", "login", p.path()]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let p = Project::new(&c.origin);
    let receipt = p.accept_answer();
    let out = p.run(&[
        "hosted",
        "submit",
        p.path(),
        "--receipt",
        receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("log in to {}", c.origin)));
    assert_eq!(
        c.count("POST", &format!("/api/repositories/{REPO}/revisions")),
        0
    );
}

#[test]
fn submit_plans_without_a_request_and_refuses_without_a_receipt() {
    let c = cell(|_, _, _| answer(500, json!({})));
    let p = Project::new(&c.origin);
    let receipt = p.accept_answer();
    let out = p.run(&[
        "hosted",
        "submit",
        p.path(),
        "--receipt",
        receipt.to_str().unwrap(),
        "--plan",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(v["report"]["plan"]["register"]["commit"], p.head());
    assert_eq!(v["report"]["plan"]["repository"], REPO);
    assert!(c.requests().is_empty(), "the plan sent a request");
    // A person's submission needs no run record, so a directory registered
    // twice does not stop it.
    let link = p.home.path().join("link");
    std::os::unix::fs::symlink(p.root.path(), &link).unwrap();
    for path in [p.path(), link.to_str().unwrap()] {
        p.run(&["project", "register", path]);
    }
    let accept = p.run(&["accept", p.path(), "000-x.1"]);
    let said = String::from_utf8_lossy(&accept.stdout);
    assert!(said.contains("more than one path"), "{accept:?}");
    let file = receipt.to_str().unwrap();
    let out = p.run(&["hosted", "submit", p.path(), "--receipt", file, "--plan"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    // An accept answer with no receipt.
    let failed = p.home.path().join("failed.json");
    std::fs::write(
        &failed,
        br#"{"verb":"accept","report":{"acceptance":"failed"}}"#,
    )
    .unwrap();
    let out = p.run(&[
        "hosted",
        "submit",
        p.path(),
        "--receipt",
        failed.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(c.requests().is_empty());
}

/// What a cell answered to one submitted receipt, with its digests replaced.
fn cell_answer() -> Value {
    serde_json::from_str(include_str!("fixtures/cell-submission-answer.json")).unwrap()
}

#[test]
fn submit_registers_submits_and_records_runtime_state_only() {
    let c = cell(|_, req, n| {
        if req.path == format!("/api/repositories/{REPO}/revisions") {
            answer(
                if n == 0 { 201 } else { 200 },
                json!({"revision": REV, "repository": REPO}),
            )
        } else if req.path == "/api/evidence/submissions" {
            answer(200, cell_answer())
        } else {
            answer(404, json!({}))
        }
    });
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let receipt = p.accept_answer();
    let first = p.run(&[
        "hosted",
        "submit",
        p.path(),
        "--receipt",
        receipt.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    let again = p.run(&[
        "hosted",
        "submit",
        p.path(),
        "--receipt",
        receipt.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(again.status.code(), Some(0), "{again:?}");
    let a = json_naming::from_output(&first.stdout).unwrap();
    let b = json_naming::from_output(&again.stdout).unwrap();
    assert_eq!(a["report"]["answer"], cell_answer());
    assert_eq!(a["report"]["submission"]["registered"], "new");
    assert_eq!(b["report"]["submission"]["registered"], "existing");
    assert_eq!(
        a["report"]["submission"]["idempotencyKey"],
        b["report"]["submission"]["idempotencyKey"]
    );
    let registered = c
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/revisions"))
        .unwrap();
    let body: Value = serde_json::from_slice(&registered.body).unwrap();
    assert_eq!(body["commit"]["oid"], p.head());
    assert_eq!(body["commit"]["format"], "sha1");
    let log = std::fs::read_to_string(
        p.root
            .path()
            .join(".statecraft/state/hosted/submissions.jsonl"),
    )
    .unwrap();
    assert_eq!(log.lines().count(), 2);
    secrets_absent(&p, &first);
}

fn pinned_root_set(dir: &Path) -> (std::path::PathBuf, String) {
    use statecraft_envelope::issuer::{
        Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2,
        identity_created_fact,
    };
    use statecraft_envelope::sign::Signer;
    let owner = Signer::from_seed(blake3_seed(
        "statecraft TEST-ONLY hosted owner: public, never production",
    ));
    let issuer = Signer::from_seed(blake3_seed(
        "statecraft TEST-ONLY hosted issuer: public, never production",
    ));
    let at = statecraft_envelope::hlc::Hlc::new(1_790_000_000_000, 0);
    let identity =
        IssuerIdentity::decode(&identity_created_fact(&issuer.public(), at).canonical_bytes())
            .unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(at),
        not_after: None,
    });
    let signature = owner.sign(payload.kind().domain(), &payload.canonical_bytes());
    let set = RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner.public(),
            status: statecraft_envelope::roots::RootStatus::Active,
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
    };
    let digest = set.verify().unwrap().digest.to_hex();
    let file = dir.join("pinned-v2.json");
    std::fs::write(&file, set.to_bytes()).unwrap();
    (file, digest)
}

fn blake3_seed(label: &str) -> &'static [u8; 32] {
    use statecraft_envelope::hash::Hash;
    Box::leak(Box::new(Hash::of(label.as_bytes()).0))
}

#[test]
fn decision_reports_not_registered_none_and_a_root_set_mismatch() {
    let none_bundle = |root_set: &str| {
        json!({
            "revision": REV, "entries": [], "objects": {}, "tombstones": [],
            "root_set": root_set, "admission": null, "decisions": [], "admissionWord": "none",
        })
    };
    let c = cell(move |_, req, _| {
        if req.path.ends_with(&format!("{REV}/decision")) {
            answer(200, none_bundle("33".repeat(32).as_str()))
        } else {
            answer(404, json!({}))
        }
    });
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let (set, digest) = pinned_root_set(p.home.path());
    let decide = |revision: &str| {
        p.run(&[
            "hosted",
            "decision",
            p.path(),
            "--revision",
            revision,
            "--root-set",
            set.to_str().unwrap(),
            "--pin-version",
            "1",
            "--pin-digest",
            &digest,
            "--json",
        ])
    };
    let unregistered = decide(&"44".repeat(32));
    assert_eq!(unregistered.status.code(), Some(2), "{unregistered:?}");
    assert!(String::from_utf8_lossy(&unregistered.stdout).contains("is not registered"));
    let out = decide(REV);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(v["report"]["rootSet"]["matches"], false);
    assert_eq!(v["report"]["rootSet"]["pinned"], digest);
    assert_eq!(v["report"]["rootSet"]["bundle"], "33".repeat(32));
    assert!(v["report"]["divergence"].is_string());
    // A wrong pin refuses before any request.
    let before = c.requests().len();
    let wrong = p.run(&[
        "hosted",
        "decision",
        p.path(),
        "--revision",
        REV,
        "--root-set",
        set.to_str().unwrap(),
        "--pin-version",
        "2",
        "--pin-digest",
        &digest,
    ]);
    assert_eq!(wrong.status.code(), Some(2), "{wrong:?}");
    assert_eq!(c.requests().len(), before);
    secrets_absent(&p, &out);
}

#[test]
fn logout_revokes_then_deletes_and_there_is_no_approval_verb() {
    let c = cell(|_, req, _| match req.path.as_str() {
        "/session/token/revoke" => answer(200, json!({})),
        _ => answer(404, json!({})),
    });
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let out = p.run(&["hosted", "logout", p.path(), "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    assert_eq!(v["report"]["revocation"], "confirmed");
    assert_eq!(c.count("POST", "/session/token/revoke"), 1);
    let store = statecraft_hosted::credential::Store::new(p.home.path());
    assert!(
        !store
            .path(&statecraft_hosted::Origin::parse(&c.origin).unwrap())
            .exists()
    );
    for verb in ["approve", "merge", "dispatch"] {
        let out = p.run(&["hosted", verb, p.path()]);
        assert_eq!(out.status.code(), Some(3), "{verb}");
    }
}

/// Spec 153 through the binary: a bundle whose registration and evidence
/// carry `via`, served by the cell and read with the operator's pin. Each
/// entry is reported as recorded, the host's statements only under
/// `claimed`, the verified revocation beside each, and what the reader does
/// not establish; with no admission recorded, the answer is a finding.
#[test]
fn hosted_decision_via_reports_the_delegation_as_recorded_and_claimed() {
    let d = delegated_bundle::Delegated::new();
    let bundle = d.bundle();
    let revision = bundle.revision.to_hex();
    let served = delegated_bundle::to_json(&bundle);
    let path = format!("{revision}/decision");
    let c = cell(move |_, req, _| {
        if req.path.ends_with(&path) {
            answer(200, served.clone())
        } else {
            answer(404, json!({}))
        }
    });
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let set = p.home.path().join("pinned-153.json");
    std::fs::write(&set, d.set.to_bytes()).unwrap();
    let digest = d.set.verify().unwrap().digest.to_hex();
    let decide = |json: bool| {
        let mut args = vec![
            "hosted",
            "decision",
            p.path(),
            "--revision",
            &revision,
            "--root-set",
            set.to_str().unwrap(),
            "--pin-version",
            "1",
            "--pin-digest",
            &digest,
        ];
        if json {
            args.push("--json");
        }
        p.run(&args)
    };
    let out = decide(true);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    let report = &v["report"];
    assert_eq!(report["divergence"], Value::Null, "{report}");
    assert_eq!(report["admission"]["state"], "none");
    let entries = report["delegated"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["entry"], "entry 0 (revision.registered)");
    for e in entries {
        assert_eq!(e["actor"], json!({"kind": "human", "id": "sam"}));
        assert_eq!(e["delegation"], d.via.delegation);
        assert_eq!(e["chain"], d.via.chain);
        assert_eq!(
            e["execution"],
            json!({
                "repository": "acme/widgets", "spec": "042-widgets", "run": "run-7",
                "attempt": "1", "branchPrefix": "agent/042/r1", "host": delegated_bundle::HOST,
                "hostKey": d.via.execution.host_key,
            })
        );
        assert_eq!(e["claimed"]["provider"], "openai");
        assert_eq!(e["claimed"]["account"], "acct-2");
        assert_eq!(e["claimed"]["model"], "gpt-test");
        // Never outside `claimed`.
        for k in ["provider", "account", "model"] {
            assert!(e.get(k).is_none(), "{k} outside claimed");
        }
        assert_eq!(
            e["revoked"],
            json!({"by": {"kind": "human", "id": "sam"}, "reason": "the laptop was lost"})
        );
    }
    assert_eq!(entries[0]["claimed"]["branch"], "agent/042/r1/x");
    assert_eq!(entries[1]["claimed"]["branch"], Value::Null);
    let not = report["notEstablished"].as_array().unwrap();
    assert_eq!(not.len(), 2);
    assert!(not[0].as_str().unwrap().contains("unrevoked"));
    assert!(not[1].as_str().unwrap().contains("checked no chain"));

    let text = decide(false);
    assert_eq!(text.status.code(), Some(1), "{text:?}");
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains(&format!(
            "entry 0 (revision.registered): sam, via delegation {}, on host {}, using account acct-2 (claimed)",
            d.via.delegation,
            delegated_bundle::HOST
        )),
        "{text}"
    );
    assert!(
        text.contains("claimed, not verified: provider openai, account acct-2, model gpt-test")
    );
    assert!(text.contains("was revoked by sam: the laptop was lost"));
    assert!(text.contains("not established:"));
    secrets_absent(&p, &out);
}

/// Spec 153 through the binary: a bundle carrying a `platform` fact no `via`
/// names is a divergence naming the fact, and nothing is reported as
/// delegated.
#[test]
fn hosted_decision_via_an_unreferenced_platform_fact_diverges() {
    let d = delegated_bundle::Delegated::new();
    let mut bundle = d.bundle();
    let unrelated = delegated_bundle::granted(&delegated_bundle::delegation("unrelated"), "kim");
    bundle
        .delegations
        .as_mut()
        .unwrap()
        .facts
        .insert(unrelated.cid().to_string_key(), unrelated.canonical_bytes());
    let revision = bundle.revision.to_hex();
    let served = delegated_bundle::to_json(&bundle);
    let c = cell(move |_, _, _| answer(200, served.clone()));
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let set = p.home.path().join("pinned-153.json");
    std::fs::write(&set, d.set.to_bytes()).unwrap();
    let digest = d.set.verify().unwrap().digest.to_hex();
    let out = p.run(&[
        "hosted",
        "decision",
        p.path(),
        "--revision",
        &revision,
        "--root-set",
        set.to_str().unwrap(),
        "--pin-version",
        "1",
        "--pin-digest",
        &digest,
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v = json_naming::from_output(&out.stdout).unwrap();
    let why = v["report"]["divergence"].as_str().unwrap();
    assert!(
        why.contains(&unrelated.cid().to_string_key())
            && why.contains("no via in the bundle names"),
        "{why}"
    );
    assert_eq!(v["report"]["delegated"], json!([]));
}

/// Spec 199 section 3.4 through the binary, on the platform's recorded answer:
/// an approval that rests on erased evidence stays in the report, marked, and
/// the refusal is reproduced.
#[test]
fn hosted_decision_marks_an_approval_on_an_erased_basis() {
    let file: Value = serde_json::from_str(include_str!(
        "../../statecraft-envelope/tests/vectors/erased-evidence-bundles-v1.json"
    ))
    .unwrap();
    let bytes = |hash: &str| {
        let hex = file["bytes"][hash].as_str().unwrap();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<u8>>()
    };
    let case = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "approval-on-an-erased-verdict")
        .unwrap();
    let mut served = case["bundle"].clone();
    for list in ["entries", "tombstones"] {
        for item in served[list].as_array_mut().unwrap() {
            *item = json!(bytes(item.as_str().unwrap()));
        }
    }
    let objects: serde_json::Map<String, Value> = served["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            let key = k.as_str().unwrap();
            let hash = key.split_once(':').unwrap().1;
            (key.to_string(), json!(bytes(hash)))
        })
        .collect();
    served["objects"] = json!(objects);
    let revision = served["revision"].as_str().unwrap().to_string();
    let path = format!("{revision}/decision");
    let c = cell(move |_, req, _| {
        if req.path.ends_with(&path) {
            answer(200, served.clone())
        } else {
            answer(404, json!({}))
        }
    });
    let p = Project::new(&c.origin);
    assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
    let set = p.home.path().join("pinned-199.json");
    let root = serde_json::to_vec(&file["root_set"]).unwrap();
    std::fs::write(&set, &root).unwrap();
    let digest = statecraft_envelope::issuer::RootSetV2::parse(&root)
        .unwrap()
        .verify()
        .unwrap()
        .digest
        .to_hex();
    let policy = p.home.path().join("policy-199.json");
    std::fs::write(&policy, serde_json::to_vec(&file["policy"]).unwrap()).unwrap();
    let decide = |last: &[&str]| {
        let mut args = vec!["hosted", "decision", p.path(), "--revision", &revision];
        args.extend(["--root-set", set.to_str().unwrap(), "--pin-version", "1"]);
        args.extend(["--pin-digest", &digest]);
        args.extend(["--policy", policy.to_str().unwrap()]);
        args.extend(last);
        p.run(&args)
    };
    let out = decide(&["--json"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report = json_naming::from_output(&out.stdout).unwrap()["report"].clone();
    assert_eq!(report["divergence"], Value::Null, "{report}");
    assert_eq!(report["admission"]["state"], "reproduced", "{report}");
    let decisions = report["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 1, "{report}");
    assert_eq!(decisions[0]["basisErased"], true);
    let text = decide(&[]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("approve, on an erased basis; it counts for nothing"));
}

/// Spec 203 section 3.1: the entries decide what is erased, and not the bytes a
/// bundle carries.
#[test]
fn hosted_decision_reads_no_erased_object_a_bundle_carries() {
    let file: Value = serde_json::from_str(include_str!(
        "../../statecraft-envelope/tests/vectors/erased-bytes-carried-v1.json"
    ))
    .unwrap();
    let read = |name: &str| {
        let served = file[name].clone();
        let revision = served["revision"].as_str().unwrap().to_string();
        let path = format!("{revision}/decision");
        let c = cell(move |_, req, _| {
            if req.path.ends_with(&path) {
                answer(200, served.clone())
            } else {
                answer(404, json!({}))
            }
        });
        let p = Project::new(&c.origin);
        assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
        let set = p.home.path().join("pinned.json");
        let root = serde_json::to_vec(&file["root_set"]).unwrap();
        std::fs::write(&set, &root).unwrap();
        let digest = statecraft_envelope::issuer::RootSetV2::parse(&root)
            .unwrap()
            .verify()
            .unwrap()
            .digest
            .to_hex();
        let policy = p.home.path().join("policy.json");
        std::fs::write(&policy, serde_json::to_vec(&file["policy"]).unwrap()).unwrap();
        let mut args = vec!["hosted", "decision", p.path(), "--revision", &revision];
        args.extend(["--root-set", set.to_str().unwrap(), "--pin-version", "1"]);
        args.extend(["--pin-digest", &digest]);
        args.extend(["--policy", policy.to_str().unwrap(), "--json"]);
        let out = p.run(&args);
        assert_eq!(out.status.code(), Some(1), "{name}: {out:?}");
        let mut report = json_naming::from_output(&out.stdout).unwrap()["report"].clone();
        assert_eq!(report["divergence"], Value::Null, "{name}: {report}");
        // The test's own cell listens on another port each time.
        report["cell"] = Value::Null;
        assert_eq!(report["admission"]["state"], "diverged", "{name}: {report}");
        report
    };
    assert_eq!(read("erased"), read("carried"));
}

/// Spec 204 section 3.6 through the binary, on the platform's bundle whose
/// record a host key enrolled by an act signed.
#[test]
fn hosted_decision_reports_the_host_records_under_an_enrolment_by_act() {
    use statecraft_envelope::issuer::{Authorization, Enrolment, IssuerPayload};
    let file: Value = serde_json::from_str(include_str!(
        "../../statecraft-envelope/tests/vectors/host-keys-bundles-v1.json"
    ))
    .unwrap();
    let case = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "delegated-decision")
        .unwrap();
    let mut whole = file["valid"].clone();
    merge(&mut whole, &case["patch"]);
    // The same revision in a bundle that carries no record bytes.
    let plain = file["valid"].clone();
    // The root set that enrols the file's issuer: its identity opens the run.
    let first: Vec<u8> = serde_json::from_value(whole["host_keys"]["entries"][0].clone()).unwrap();
    let first = statecraft_envelope::entry::Entry::decode(&first).unwrap();
    let key = file["root_set"]["roots"][0]["public_key"].as_str().unwrap();
    let owner = delegated_bundle::owner();
    let mut set = delegated_bundle::root_set(&owner, &delegated_bundle::issuer());
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: first.body.payload.hash,
        public_key: statecraft_envelope::sign::PublicKey::from_hex(key).unwrap(),
        scope: "platform".into(),
        not_before: Some(first.body.hlc),
        not_after: None,
    });
    set.enrolments = vec![Authorization {
        root_key_id: owner.public().id(),
        signature: owner.sign(payload.kind().domain(), &payload.canonical_bytes()),
        payload,
    }];
    // As version 3, which could also enrol a host.
    let set = statecraft_envelope::host::RootSetV3 {
        base: set,
        host_enrolments: vec![],
        host_revocations: vec![],
        commit_key_enrolments: None,
        commit_key_revocations: None,
    };
    let policy = json!({
        "policy_version": 3, "require_integrity": true, "require_signature": false,
        "require_issuer_trust": false, "require_claim": false, "min_approvals": 1,
        "approver_may_not_be_submitter": true, "count_delegated_decisions": true,
    });
    let digest = set.verify().unwrap().digest.to_hex();
    let decide = |served: &Value, last: &[&str]| {
        let revision = served["revision"].as_str().unwrap().to_string();
        let served = served.clone();
        let c = cell(move |_, _, _| answer(200, served.clone()));
        let p = Project::new(&c.origin);
        assert_eq!(p.run(&["hosted", "login", p.path()]).status.code(), Some(0));
        let pinned = p.home.path().join("pinned-204.json");
        std::fs::write(&pinned, set.to_bytes()).unwrap();
        let file = p.home.path().join("policy-204.json");
        std::fs::write(&file, policy.to_string()).unwrap();
        let mut args = vec!["hosted", "decision", p.path(), "--revision", &revision];
        args.extend(["--root-set", pinned.to_str().unwrap(), "--pin-version", "1"]);
        args.extend(["--pin-digest", &digest, "--policy", file.to_str().unwrap()]);
        args.extend(last);
        let out = p.run(&args);
        // No admission is recorded: a finding, whatever the records read.
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        out.stdout
    };
    let report = |served: &Value, last: &[&str]| {
        let args = [last, &["--json"]].concat();
        let report = json_naming::from_output(&decide(served, &args)).unwrap()["report"].clone();
        assert_eq!(report["divergence"], Value::Null, "{report}");
        assert_eq!(
            report["hostRecords"].as_array().unwrap().len(),
            1,
            "{report}"
        );
        report
    };
    let says = |report: &Value, what: &str| {
        let lines = report["notEstablished"].as_array().unwrap();
        lines.iter().any(|l| l.as_str().unwrap().contains(what))
    };

    let tenant = file["tenant"].as_str().unwrap();
    let r = report(&whole, &["--tenant", tenant]);
    let item = &r["hostRecords"][0];
    assert_eq!(item["evidenceType"], "statecraft-cli/run-record");
    assert_eq!(
        (&item["signature"], &item["issuerTrust"]),
        (&json!("pass"), &json!("pass"))
    );
    assert_eq!(item["reason"], Value::Null);
    let anchor = &case["reading"]["anchor"];
    assert_eq!(
        item["anchor"],
        json!({"kind": "tenant-act", "fact": anchor["fact"], "assurance": "passkey"})
    );
    assert_eq!(item["forDelegate"], "counts");
    assert!(
        says(&r, "left out of the bundle") && !says(&r, "--tenant"),
        "{r}"
    );

    let r = report(&whole, &[]);
    let item = &r["hostRecords"][0];
    assert_eq!(
        (&item["issuerTrust"], &item["reason"]),
        (&json!("unknown"), &json!("self-anchored"))
    );
    assert_eq!(
        (&item["anchor"], &item["forDelegate"]),
        (&Value::Null, &Value::Null)
    );
    assert!(
        says(&r, "--tenant") && !says(&r, "left out of the bundle"),
        "{r}"
    );

    let r = report(&plain, &["--tenant", tenant]);
    let item = &r["hostRecords"][0];
    assert_eq!(
        (&item["signature"], &item["reason"]),
        (&json!("unknown"), &json!("bytes-not-carried"))
    );

    let text = decide(&whole, &["--tenant", tenant]);
    let text = String::from_utf8_lossy(&text);
    assert!(
        text.contains("signature pass, issuer trust pass; key enrolled by an act (passkey)"),
        "{text}"
    );
    assert!(
        text.contains("may be evidence for a delegated decision"),
        "{text}"
    );
}

/// RFC 7396.
fn merge(target: &mut Value, patch: &Value) {
    let Some(patch) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let target = target.as_object_mut().unwrap();
    for (k, v) in patch {
        if v.is_null() {
            target.remove(k);
        } else {
            merge(target.entry(k.clone()).or_insert(Value::Null), v);
        }
    }
}
