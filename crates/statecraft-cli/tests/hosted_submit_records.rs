//! Spec 123 through the binary: `hosted submit-records` against a scripted
//! cell on a loopback port, over a fixture chain written through spec 003's
//! `Chain::append` into a temporary product home. Nothing here reaches a
//! network beyond the loopback port, and every token is a fixture's.
//!
//! `v1_` is the spec's V-1; the other tests are section 3.9's rows, each
//! asserting the exit code and the reason word. `started_again_` is spec 225's.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delegated_fixture.rs"]
mod delegated_fixture;

use cell::{Cell, Request, discovery, json as answer, jwt};
use serde_json::{Value, json};
use statecraft_envelope::host::{HostDomain, HostSignatureLine};
use statecraft_run::record::{Chain, Entry, Identity, Kind, chain_path};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const REPO: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const REFRESH: &str = "refresh-secret-0123";
const DEVICE: &str = "device-secret-0123";
const REMOTE_SECRET: &str = "remote-userinfo-0123";
const SUBMISSIONS: &str = "/api/evidence/submissions";
const RUN: &str = "123-fixture";

/// What the scripted cell does with each submission, in order: a status to
/// answer instead of accepting. An empty script accepts.
#[derive(Clone, Default)]
struct Script {
    statuses: Arc<Mutex<Vec<u16>>>,
    /// While set, a submission is held unanswered.
    hold: Arc<AtomicBool>,
    /// The commit whose registration is answered `503` `store-unavailable`.
    unregistrable: Arc<Mutex<Option<String>>>,
}

impl Script {
    fn answering(statuses: &[u16]) -> Self {
        let script = Script::default();
        script.statuses.lock().unwrap().extend(statuses);
        script
    }
}

/// A cell that discovers, grants at once, registers any revision (a `201`
/// the first time it sees a commit, a `200` after) and answers submissions
/// from `script`.
fn cell(script: &Script) -> Cell {
    let script = script.clone();
    let seen: Mutex<BTreeSet<String>> = Mutex::default();
    Cell::start(Box::new(move |origin, req, n| {
        if let Some(a) = discovery(origin, &req.path) {
            return a;
        }
        match req.path.as_str() {
            "/auth/v1/oidc/device" => answer(
                200,
                json!({
                    "device_code": DEVICE,
                    "user_code": "ABCD-0123",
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
            SUBMISSIONS => {
                while script.hold.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let mut statuses = script.statuses.lock().unwrap();
                match (!statuses.is_empty()).then(|| statuses.remove(0)) {
                    Some(200) | None => {
                        answer(200, json!({"attestations": [format!("attestation-{n}")]}))
                    }
                    Some(status) => answer(status, json!({"error": format!("scripted {status}")})),
                }
            }
            path if path == format!("/api/repositories/{REPO}/revisions") => {
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                let commit = body["commit"]["oid"].as_str().unwrap().to_string();
                if script.unregistrable.lock().unwrap().as_ref() == Some(&commit) {
                    return answer(503, json!({"error": "store-unavailable"}));
                }
                let new = seen.lock().unwrap().insert(commit.clone());
                answer(
                    if new { 201 } else { 200 },
                    json!({"revision": statecraft_hosted::sha256_hex(commit.as_bytes())}),
                )
            }
            _ => answer(404, json!({})),
        }
    }))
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

struct Probe;
impl statecraft_environment::qualify::TargetProbe for Probe {
    fn is_git_work_tree(&self, _: &Path) -> bool {
        true
    }
    fn has_base_revision(&self, _: &Path) -> bool {
        true
    }
    fn corpus(&self, _: &Path) -> statecraft_environment::qualify::CorpusState {
        statecraft_environment::qualify::CorpusState::Compiles
    }
}

/// A registered repository with three commits and an `origin` remote that
/// carries userinfo, a user's home with the product home inside it, and a
/// credential for the cell.
struct Fixture {
    root: tempfile::TempDir,
    user: tempfile::TempDir,
    cell: Cell,
    base: String,
    first: String,
    second: String,
}

impl Fixture {
    fn new(script: &Script) -> Self {
        let f = Self::unregistered(script);
        let mut registry = statecraft_environment::registry::Registry::read(&f.home()).unwrap();
        registry.register(f.root.path(), &Probe).unwrap();
        registry.write(&f.home()).unwrap();
        assert_eq!(f.run(&["hosted", "login", f.path()]).status.code(), Some(0));
        f
    }

    fn unregistered(script: &Script) -> Self {
        let cell = cell(script);
        let root = tempfile::tempdir().unwrap();
        let user = tempfile::tempdir().unwrap();
        let at = root.path();
        git(at, &["init", "--quiet"]);
        git(at, &["config", "user.name", "fixture"]);
        git(at, &["config", "user.email", "fixture@example.com"]);
        let commit = |name: &str| {
            std::fs::write(at.join("a.txt"), name).unwrap();
            git(at, &["add", "a.txt"]);
            git(at, &["commit", "--quiet", "-m", name]);
            git(at, &["rev-parse", "HEAD"])
        };
        let (base, first, second) = (commit("base"), commit("first"), commit("second"));
        git(
            at,
            &[
                "remote",
                "add",
                "origin",
                &format!("https://operator:{REMOTE_SECRET}@example.com/org/repository.git"),
            ],
        );
        std::fs::create_dir_all(at.join(".statecraft")).unwrap();
        std::fs::write(
            at.join(".statecraft/hosted.json"),
            serde_json::to_vec_pretty(&json!({
                "schemaVersion": 1,
                "cell": cell.origin,
                "repository": REPO,
                "clientId": "statecraft-cli",
                "scopes": ["statecraft:submit", "statecraft:read"],
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::create_dir_all(user.path().join("product-home")).unwrap();
        Fixture {
            root,
            user,
            cell,
            base,
            first,
            second,
        }
    }

    fn home(&self) -> PathBuf {
        self.user.path().join("product-home")
    }

    fn path(&self) -> &str {
        self.root.path().to_str().unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .envs(cell::DEAD_PROXY)
            .env("STATECRAFT_HOME", self.home())
            .env("HOME", self.user.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    }

    /// `hosted submit-records <path> <extra...> --json`: the exit code, the
    /// report (or the error's details) and the whole output.
    fn submit(&self, extra: &[&str]) -> (i32, Value, Output) {
        let mut args = vec!["hosted", "submit-records", self.path()];
        args.extend(extra);
        args.push("--json");
        let out = self.run(&args);
        let v = json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (
            out.status.code().unwrap(),
            json_naming::payload(&v).clone(),
            out,
        )
    }

    fn chain(&self) -> Chain {
        let (mut chain, _) = Chain::open(&self.home(), self.root.path()).unwrap();
        chain.sign_with(None);
        chain
    }

    /// Append one record through spec 003's `Chain::append`; its hash.
    fn append(
        &self,
        chain: &mut Chain,
        kind: Kind,
        attempt: u32,
        subject: &str,
        key: Option<String>,
        detail: Value,
    ) -> String {
        let n = chain.records().len();
        chain
            .append(
                &format!("{RUN}/{attempt}/{subject}/{n}"),
                "2026-12-10T00:00:00Z",
                &Entry {
                    kind,
                    run_id: RUN.into(),
                    attempt,
                    subject: subject.into(),
                    idempotency_key: key,
                    detail,
                    effect_id: Identity::Absent,
                },
            )
            .unwrap();
        chain.records()[n].record_hash.clone()
    }

    /// An attempt's intent as `session.rs` writes one today: the workspace's
    /// absolute path as its idempotency key, the contract and the work order.
    fn intent(&self, chain: &mut Chain, attempt: u32, with_path: bool) -> String {
        let workspace = self
            .root
            .path()
            .join(".statecraft/state/workspaces")
            .join(RUN);
        self.append(
            chain,
            Kind::Intent,
            attempt,
            "prepare-workspace",
            with_path.then(|| workspace.display().to_string()),
            json!({
                "baseRevision": "main",
                "baseCommit": self.base,
                "contract": {"request": {"specs": ["123-run-record-submission"]}},
                "workOrder": {"adapter": "claude-code", "host": "fixture-host"},
            }),
        )
    }

    fn evidence(&self, chain: &mut Chain, attempt: u32, subject: &str, detail: Value) -> String {
        self.append(chain, Kind::Evidence, attempt, subject, None, detail)
    }

    fn chain_file(&self) -> Vec<u8> {
        std::fs::read(chain_path(&self.home(), self.root.path())).unwrap()
    }

    /// The chain file's lines, each without its newline.
    fn lines(&self) -> Vec<Vec<u8>> {
        self.chain_file()
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .map(<[u8]>::to_vec)
            .collect()
    }

    fn ledger_path(&self) -> PathBuf {
        statecraft_cli::hosted::run_record_ledger(&self.home(), self.root.path())
    }

    fn ledger(&self) -> Vec<Value> {
        std::fs::read_to_string(self.ledger_path())
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn requests(&self, path: &str) -> Vec<Request> {
        self.cell
            .requests()
            .into_iter()
            .filter(|r| r.path == path)
            .collect()
    }

    fn registrations(&self) -> Vec<Value> {
        self.requests(&format!("/api/repositories/{REPO}/revisions"))
            .iter()
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }
}

/// The parts of a multipart submission, in order: the `submission` field
/// first, then each artifact's exact bytes.
fn parts(request: &Request) -> Vec<Vec<u8>> {
    let boundary = request
        .header("content-type")
        .unwrap()
        .split("boundary=")
        .nth(1)
        .unwrap()
        .to_string();
    let delimiter = format!("--{boundary}");
    let body = &request.body;
    let starts: Vec<usize> = (0..body.len().saturating_sub(delimiter.len()))
        .filter(|&i| body[i..].starts_with(delimiter.as_bytes()))
        .collect();
    starts
        .windows(2)
        .map(|w| {
            let part = &body[w[0]..w[1]];
            let head = part.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
            part[head..part.len() - 2].to_vec()
        })
        .collect()
}

fn manifest(request: &Request) -> Value {
    serde_json::from_slice(&parts(request)[0]).unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    statecraft_hosted::sha256_hex(bytes)
}

fn counts(report: &Value) -> Vec<(String, u64)> {
    report["withheld"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["reason"].as_str().unwrap().to_string(),
                c["count"].as_u64().unwrap(),
            )
        })
        .collect()
}

/// No output and no file the verb wrote holds a token, a withheld reason
/// reaches no request, and nothing was recorded in the repository.
fn nothing_leaked(f: &Fixture, outputs: &[&Output]) {
    let tokens = [REFRESH, DEVICE, "c2lnbmF0dXJl", REMOTE_SECRET];
    for out in outputs {
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        for token in tokens {
            assert!(!text.contains(token), "{token} in the output");
        }
    }
    let ledger = std::fs::read_to_string(f.ledger_path()).unwrap_or_default();
    for token in tokens {
        assert!(!ledger.contains(token), "{token} in the ledger");
    }
    for word in ["secret-value", "local-path", "no-revision", "operator-text"] {
        assert!(!ledger.contains(word), "{word} in the ledger");
    }
    for request in f.requests(SUBMISSIONS) {
        let body = String::from_utf8_lossy(&request.body).to_string();
        for needle in [
            REFRESH,
            REMOTE_SECRET,
            "secret-value",
            "local-path",
            "no-revision",
            "operator-text",
            "line-changed",
            f.home().to_str().unwrap(),
        ] {
            assert!(!body.contains(needle), "{needle} reached the cell");
        }
    }
    assert!(
        !f.root.path().join(".statecraft/state").exists(),
        "the verb wrote runtime state in the repository"
    );
}

/// The fixture chain of V-1, and each record's hash by position.
fn v1_chain(f: &Fixture) -> (Vec<String>, String) {
    let mut chain = f.chain();
    let mut hashes = vec![f.intent(&mut chain, 1, true)];
    hashes.push(f.append(
        &mut chain,
        Kind::Outcome,
        1,
        "attempt",
        None,
        json!({"outcome": "completed"}),
    ));
    // An acceptance as `accept` appends one, through `review::append`, whose
    // answer carries the record digest a verdict cites.
    let acceptance = statecraft_run::review::append(
        &mut chain,
        RUN,
        1,
        "acceptance",
        "acceptance",
        &json!({"word": "accepted", "candidate": f.first, "base": f.base}),
        "2026-12-10T00:00:01Z",
    )
    .unwrap();
    hashes.push(chain.records()[2].record_hash.clone());
    hashes.push(f.evidence(&mut chain, 1, "question", json!({"call": "session text"})));
    hashes.push(f.evidence(&mut chain, 1, "operator-input", json!({"text": "steer"})));
    hashes.push(f.evidence(
        &mut chain,
        1,
        "review-verdict",
        json!({"candidate": f.first, "reason": format!("the log printed {REFRESH}")}),
    ));
    hashes.push(f.evidence(
        &mut chain,
        1,
        "review-verdict",
        json!({"candidate": f.first, "reason": format!("read {}/records", f.home().display())}),
    ));
    hashes.push(f.evidence(
        &mut chain,
        1,
        "review-decision",
        json!({"value": "land", "candidate": f.first, "reason": "typed by the operator",
               "by": {"kind": "operator", "name": "fixture-operator"}}),
    ));
    hashes.push(f.evidence(&mut chain, 1, "loop-step", json!({"step": "accept"})));
    (hashes, acceptance.digest)
}

/// V-1, in the order its text gives.
#[test]
fn v1_a_fixture_chain_submits_exact_bytes_against_registered_revisions_and_resumes() {
    let f = Fixture::new(&Script::default());
    let (hashes, acceptance_digest) = v1_chain(&f);
    let chain_before = f.chain_file();
    let lines = f.lines();
    let before_requests = f.cell.requests().len();

    // The property section 5 asks the platform to rely on: the `payload`
    // member's bytes in a line hash to the record digest `review.rs` computes.
    let line = &lines[2];
    let at = line
        .windows(11)
        .position(|w| w == b",\"payload\":")
        .unwrap()
        + 11;
    assert_eq!(
        statecraft_environment::digest::digest_bytes(&line[at..line.len() - 1]),
        acceptance_digest
    );

    // R-1: `--plan` prints every request it would make and sends nothing.
    let (code, planned, plan_out) = f.submit(&["--plan"]);
    assert_eq!(code, 0, "{planned}");
    assert_eq!(
        f.cell.requests().len(),
        before_requests,
        "the plan sent a request"
    );
    assert!(!f.ledger_path().exists(), "the plan wrote a ledger");
    let plan = &planned["plan"];
    assert_eq!(plan["repository"], REPO);
    assert_eq!(plan["origin"], "https://example.com/org/repository.git");
    assert_eq!(
        plan["revisions"],
        json!([
            {"format": "sha1", "commit": f.base, "tree": git(f.root.path(), &["rev-parse", &format!("{}^{{tree}}", f.base)]), "base": null},
            {"format": "sha1", "commit": f.first, "tree": git(f.root.path(), &["rev-parse", &format!("{}^{{tree}}", f.first)]), "base": f.base},
        ])
    );
    let planned_records: Vec<(&str, &str, &str)> = plan["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["hash"].as_str().unwrap(),
                r["subject"].as_str().unwrap(),
                r["revision"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        planned_records,
        [
            (hashes[1].as_str(), "attempt", f.base.as_str()),
            (hashes[2].as_str(), "acceptance", f.first.as_str()),
            (hashes[7].as_str(), "review-decision", f.first.as_str()),
        ]
    );
    assert_eq!(plan["records"][0]["digest"], sha256(&lines[1]));
    assert_eq!(plan["records"][0]["length"], lines[1].len());
    assert_eq!(plan["records"][0]["run"], RUN);
    assert_eq!(plan["records"][0]["attempt"], 1);
    let reasons: Vec<(&str, &str)> = plan["withheld"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| (w["hash"].as_str().unwrap(), w["reason"].as_str().unwrap()))
        .collect();
    assert_eq!(
        reasons,
        [
            (hashes[0].as_str(), "local-path"),
            (hashes[3].as_str(), "subject"),
            (hashes[4].as_str(), "subject"),
            (hashes[5].as_str(), "secret-value"),
            (hashes[6].as_str(), "local-path"),
            (hashes[8].as_str(), "subject"),
        ]
    );
    assert_eq!(plan["operatorText"], 1);
    assert_eq!(plan["segment"]["signed"], false);
    assert!(plan["residual"].as_str().unwrap().contains("not detected"));
    // The plan is a function of its inputs.
    assert_eq!(f.submit(&["--plan"]).2.stdout, plan_out.stdout);

    // Without --include-repository-paths the intent is withheld `local-path`.
    let (code, report, first_out) = f.submit(&[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["outcome"], "accepted");
    assert_eq!(
        counts(&report),
        [
            ("local-path".to_string(), 2),
            ("secret-value".to_string(), 1),
            ("subject".to_string(), 3)
        ]
    );
    // R-6: both revisions are registered before any artifact is submitted.
    let order: Vec<String> = f.cell.requests()[before_requests..]
        .iter()
        .map(|r| r.path.clone())
        .collect();
    let revisions = format!("/api/repositories/{REPO}/revisions");
    assert_eq!(order, [&revisions, &revisions, SUBMISSIONS, SUBMISSIONS]);
    assert_eq!(
        f.registrations(),
        [
            json!({"commit": {"format": "sha1", "oid": f.base},
                   "tree": {"format": "sha1", "oid": plan["revisions"][0]["tree"]}}),
            json!({"commit": {"format": "sha1", "oid": f.first},
                   "tree": {"format": "sha1", "oid": plan["revisions"][1]["tree"]},
                   "base": {"format": "sha1", "oid": f.base}}),
        ]
    );
    // R-5: each record is one artifact of its exact line bytes, declared
    // with section 3.5's reference, against the base or the candidate.
    let sent = f.requests(SUBMISSIONS);
    let (base_parts, candidate_parts) = (parts(&sent[0]), parts(&sent[1]));
    assert_eq!(base_parts[1..], [lines[1].clone()]);
    let base_manifest = manifest(&sent[0]);
    assert_eq!(base_manifest["repository"], REPO);
    assert_eq!(base_manifest["revision"], sha256(f.base.as_bytes()));
    assert_eq!(
        base_manifest["manifest"]["artifacts"],
        json!([{
            "evidence_type": "statecraft-cli/run-record",
            "schema_version": "1",
            "digest": sha256(&lines[1]),
            "bytes": lines[1].len(),
            "construction": "file-bytes-sha256",
            "producer_digest": {
                "construction": {"canonical-record-sha256":
                    {"canonicalization_version": "attest-ledger-link/0.2.0"}},
                "value": hashes[1].strip_prefix("sha256:").unwrap(),
            },
            "subject": {
                "repository": "https://example.com/org/repository.git",
                "commit": {"format": "sha1", "oid": f.base},
                "tree": {"format": "sha1", "oid": plan["revisions"][0]["tree"]},
            },
        }])
    );
    // The segment rides in the last submission, after the records, and marks
    // each withheld hash without its reason.
    let segment = format!(
        "{{\"chain\":\"{}\",\"records\":[{}],\"segmentVersion\":1}}",
        hashes[0],
        [
            (1, "submitted"),
            (2, "submitted"),
            (3, "withheld"),
            (4, "withheld"),
            (5, "withheld"),
            (6, "withheld"),
            (7, "submitted")
        ]
        .map(|(i, mark)| format!("{{\"hash\":\"{}\",\"mark\":\"{mark}\"}}", hashes[i]))
        .join(",")
    );
    assert_eq!(
        candidate_parts[1..],
        [
            lines[2].clone(),
            lines[7].clone(),
            segment.clone().into_bytes()
        ]
    );
    let candidate_manifest = manifest(&sent[1]);
    assert_eq!(candidate_manifest["revision"], sha256(f.first.as_bytes()));
    let declared = candidate_manifest["manifest"]["artifacts"]
        .as_array()
        .unwrap();
    assert_eq!(declared.len(), 3);
    assert_eq!(declared[0]["subject"]["commit"]["oid"], f.first);
    assert_eq!(
        declared[2]["evidence_type"],
        "statecraft-cli/run-record-segment"
    );
    assert_eq!(declared[2]["schema_version"], "1");
    assert_eq!(declared[2]["construction"], "file-bytes-sha256");
    assert_eq!(declared[2]["digest"], sha256(segment.as_bytes()));
    assert!(!String::from_utf8_lossy(&sent[0].body).contains("segmentVersion"));
    // R-8: one ledger line per accepted submission, in the product home.
    let ledger = f.ledger();
    assert_eq!(ledger.len(), 2);
    assert_eq!(
        ledger[0],
        json!({
            "cell": f.cell.origin,
            "repository": REPO,
            "revision": sha256(f.base.as_bytes()),
            "registered": "new",
            "idempotencyKey": sent[0].header("idempotency-key").unwrap(),
            "responseDigest": sha256(br#"{"attestations":["attestation-0"]}"#),
            "outcome": "accepted",
            "records": [hashes[1]],
            "attestations": ["attestation-0"],
        })
    );
    assert_eq!(ledger[1]["records"], json!([hashes[2], hashes[7]]));
    assert_eq!(ledger[1]["segment"], sha256(segment.as_bytes()));
    assert!(
        f.ledger_path()
            .starts_with(f.home().join("hosted/run-records"))
    );
    assert_eq!(
        report["groups"][1]["idempotencyKey"],
        ledger[1]["idempotencyKey"]
    );
    assert_eq!(report["groups"][1]["commit"], f.first);

    // R-7: a repeat over the unchanged chain sends nothing.
    let after_first = f.cell.requests().len();
    let (code, again, again_out) = f.submit(&[]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["outcome"], "nothing-to-submit");
    assert!(String::from_utf8_lossy(&again_out.stdout).contains("nothing to submit"));
    assert_eq!(
        f.cell.requests().len(),
        after_first,
        "the repeat sent a request"
    );
    assert_eq!(f.ledger().len(), 2);

    // With --include-repository-paths the intent carrying `detail.contract`
    // is submitted, against the attempt's base.
    let (code, included, included_out) = f.submit(&["--include-repository-paths"]);
    assert_eq!(code, 0, "{included}");
    let sent = f.requests(SUBMISSIONS);
    assert_eq!(sent.len(), 3);
    let intent_parts = parts(&sent[2]);
    assert_eq!(intent_parts[1], lines[0]);
    let intent: Value = serde_json::from_slice(&intent_parts[1]).unwrap();
    assert_eq!(
        intent["payload"]["detail"]["contract"]["request"]["specs"],
        json!(["123-run-record-submission"])
    );
    assert_eq!(manifest(&sent[2])["revision"], sha256(f.base.as_bytes()));
    assert_eq!(included["groups"][0]["registered"], "existing");
    assert_eq!(
        String::from_utf8(intent_parts[2].clone()).unwrap(),
        format!(
            "{{\"chain\":\"{0}\",\"records\":[{{\"hash\":\"{0}\",\"mark\":\"submitted\"}}],\"segmentVersion\":1}}",
            hashes[0]
        )
    );
    assert_eq!(
        counts(&included),
        [
            ("local-path".to_string(), 1),
            ("secret-value".to_string(), 1),
            ("subject".to_string(), 3)
        ]
    );

    // I-1 and R-2: the chain file is byte-identical afterwards.
    assert_eq!(f.chain_file(), chain_before);
    nothing_leaked(&f, &[&plan_out, &first_out, &again_out, &included_out]);
}

/// Three groups: the attempts' base, and two candidates.
fn three_groups(f: &Fixture) -> Vec<String> {
    let mut chain = f.chain();
    vec![
        f.intent(&mut chain, 1, false),
        f.evidence(&mut chain, 1, "acceptance", json!({"candidate": f.first})),
        f.intent(&mut chain, 2, false),
        f.evidence(&mut chain, 2, "acceptance", json!({"candidate": f.second})),
    ]
}

/// V-1 and section 3.6 rule 5: a 5xx on the second of three groups is exit
/// 4, the first group is recorded, no segment was sent, and the rerun sends
/// the failed group with the same key and body.
#[test]
fn v1_a_5xx_mid_invocation_resumes_with_the_same_key() {
    let f = Fixture::new(&Script::answering(&[200, 503]));
    let hashes = three_groups(&f);
    let chain_before = f.chain_file();
    let (code, failed, failed_out) = f.submit(&[]);
    assert_eq!(code, 4, "{failed}");
    assert_eq!(failed["reason"], "submission-failed");
    assert_eq!(failed["notRecorded"]["group"], 2);
    assert_eq!(failed["notRecorded"]["records"], json!([hashes[1]]));
    assert_eq!(failed["groups"].as_array().unwrap().len(), 1);
    let sent = f.requests(SUBMISSIONS);
    assert_eq!(sent.len(), 2, "the third group was sent after a failure");
    assert_eq!(f.registrations().len(), 3);
    for request in &sent {
        assert!(!String::from_utf8_lossy(&request.body).contains("segmentVersion"));
    }
    let ledger = f.ledger();
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0]["records"], json!([hashes[0], hashes[2]]));

    let (code, resumed, resumed_out) = f.submit(&[]);
    assert_eq!(code, 0, "{resumed}");
    let all = f.requests(SUBMISSIONS);
    assert_eq!(all.len(), 4);
    assert_eq!(
        all[2].header("idempotency-key"),
        sent[1].header("idempotency-key")
    );
    assert_eq!(all[2].body, sent[1].body, "the resumed body differs");
    assert!(String::from_utf8_lossy(&all[3].body).contains("segmentVersion"));
    let ledger = f.ledger();
    assert_eq!(ledger.len(), 3);
    assert!(ledger.iter().all(|l| l["outcome"] == "accepted"));
    assert_eq!(f.chain_file(), chain_before);
    nothing_leaked(&f, &[&failed_out, &resumed_out]);
}

/// V-1 and section 3.6 rule 6: a 4xx is exit 2, recorded as refused with the
/// response digest; no later group and no segment is sent.
#[test]
fn v1_a_4xx_stops_before_the_segment_and_is_recorded_refused() {
    let f = Fixture::new(&Script::answering(&[200, 422]));
    let hashes = three_groups(&f);
    let (code, refused, out) = f.submit(&[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "cell-refused");
    let sent = f.requests(SUBMISSIONS);
    assert_eq!(sent.len(), 2, "a group was sent after the refusal");
    for request in &sent {
        assert!(!String::from_utf8_lossy(&request.body).contains("segmentVersion"));
    }
    let ledger = f.ledger();
    assert_eq!(ledger.len(), 2);
    assert_eq!(ledger[0]["outcome"], "accepted");
    assert_eq!(ledger[1]["outcome"], "refused");
    assert_eq!(ledger[1]["records"], json!([hashes[1]]));
    assert_eq!(
        ledger[1]["responseDigest"],
        sha256(br#"{"error":"scripted 422"}"#)
    );
    assert_eq!(
        ledger[1]["idempotencyKey"],
        sent[1].header("idempotency-key").unwrap()
    );
    assert!(ledger[1].get("segment").is_none());
    // A refused record is not accepted: it is considered again.
    let (code, planned, _) = f.submit(&["--plan"]);
    assert_eq!(code, 0);
    assert_eq!(planned["plan"]["records"].as_array().unwrap().len(), 2);
    nothing_leaked(&f, &[&out]);
}

/// Section 3.6 rule 2 and spec 155: a registration that fails after another
/// succeeded names the cell's word; nothing is submitted or recorded.
#[test]
fn a_failed_registration_names_the_cells_word_and_nothing_is_submitted() {
    let script = Script::default();
    let f = Fixture::new(&script);
    three_groups(&f);
    let (_, planned, _) = f.submit(&["--plan"]);
    assert!(!planned["plan"]["records"].as_array().unwrap().is_empty());
    *script.unregistrable.lock().unwrap() = Some(f.second.clone());
    let (code, failed, out) = f.submit(&[]);
    assert_eq!(code, 4, "{failed}");
    assert_eq!(
        failed,
        json!({"status": 503, "reason": "store-unavailable", "class": "unavailable"})
    );
    assert!(!f.registrations().is_empty());
    assert!(f.requests(SUBMISSIONS).is_empty());
    assert!(f.ledger().is_empty());
    nothing_leaked(&f, &[&out]);
}

/// Section 3.9 row 1: a 401 asks for a login, exit 2.
#[test]
fn a_401_asks_for_a_login_and_sends_no_later_group() {
    let f = Fixture::new(&Script::answering(&[401]));
    three_groups(&f);
    let (code, refused, out) = f.submit(&[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "login-required");
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("log in to {}", f.cell.origin)));
    assert_eq!(f.requests(SUBMISSIONS).len(), 1);
}

/// Section 3.9 row 1: no declaration, and no credential, are each exit 2
/// with nothing sent.
#[test]
fn without_a_declaration_or_a_credential_nothing_is_sent() {
    let f = Fixture::new(&Script::default());
    three_groups(&f);
    let declaration = f.root.path().join(".statecraft/hosted.json");
    let kept = std::fs::read(&declaration).unwrap();
    std::fs::remove_file(&declaration).unwrap();
    let out = f.run(&["hosted", "submit-records", f.path()]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    std::fs::write(&declaration, kept).unwrap();

    assert_eq!(
        f.run(&["hosted", "logout", f.path()]).status.code(),
        Some(0)
    );
    let before = f.cell.requests().len();
    let out = f.run(&["hosted", "submit-records", f.path()]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("log in to {}", f.cell.origin)));
    assert_eq!(f.cell.requests().len(), before);
    assert!(f.ledger().is_empty());
}

/// Section 3.1 item 1: an unregistered path is refused, and `--cell`
/// replaces the origin only.
#[test]
fn the_path_must_be_registered_and_cell_overrides_the_origin_only() {
    let f = Fixture::unregistered(&Script::default());
    let out = f.run(&["hosted", "submit-records", f.path(), "--plan"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("is not registered"));

    let f = Fixture::new(&Script::default());
    three_groups(&f);
    let (code, planned, _) = f.submit(&["--plan", "--cell", "https://other.example"]);
    assert_eq!(code, 0, "{planned}");
    assert_eq!(planned["plan"]["cell"], "https://other.example");
    assert_eq!(planned["plan"]["repository"], REPO);
}

/// Section 3.9 row 2 (R-2): a chain filed under another spelling, and a
/// chain whose links do not verify, are each exit 2 with nothing sent.
#[test]
fn a_chain_filed_elsewhere_or_that_does_not_verify_is_refused() {
    let f = Fixture::new(&Script::default());
    three_groups(&f);
    let before = f.cell.requests().len();
    let chain = chain_path(&f.home(), f.root.path());
    let good = std::fs::read(&chain).unwrap();
    let text = String::from_utf8(good.clone()).unwrap();
    std::fs::write(&chain, text.replacen("fixture-host", "another-host", 1)).unwrap();
    let (code, refused, _) = f.submit(&[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "chain-does-not-verify");
    std::fs::write(&chain, &good).unwrap();

    // The same history, filed under the path typed with a trailing separator.
    let other = format!("{}/", f.path());
    std::fs::write(chain_path(&f.home(), Path::new(&other)), &good).unwrap();
    for extra in [&[][..], &["--plan"][..]] {
        let (code, refused, _) = f.submit(extra);
        assert_eq!(code, 2, "{refused}");
        assert_eq!(refused["reason"], "chain-filed-elsewhere");
    }
    assert_eq!(
        f.cell.requests().len(),
        before,
        "a refused chain sent a request"
    );
    assert!(f.ledger().is_empty());
}

/// Section 3.9 rows 3 to 5: a run the chain does not carry, nothing new to
/// submit, and no `origin` remote.
#[test]
fn an_unknown_run_an_empty_chain_and_a_missing_origin() {
    let f = Fixture::new(&Script::default());
    let before = f.cell.requests().len();
    let (code, nothing, out) = f.submit(&[]);
    assert_eq!(code, 0, "{nothing}");
    assert_eq!(nothing["outcome"], "nothing-to-submit");
    assert!(String::from_utf8_lossy(&out.stdout).contains("nothing to submit"));

    three_groups(&f);
    let (code, refused, _) = f.submit(&["--run", "no-such-run"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "no-such-run");
    let (code, planned, _) = f.submit(&["--run", RUN, "--plan"]);
    assert_eq!(code, 0, "{planned}");
    assert_eq!(planned["plan"]["records"].as_array().unwrap().len(), 4);

    git(f.root.path(), &["remote", "remove", "origin"]);
    for extra in [&[][..], &["--plan"][..]] {
        let (code, refused, _) = f.submit(extra);
        assert_eq!(code, 2, "{refused}");
        assert_eq!(refused["reason"], "no-origin-remote");
    }
    assert_eq!(f.cell.requests().len(), before);
    assert!(f.ledger().is_empty());
}

/// Section 3.9 row 8 and section 3.5 rule 3: a candidate commit missing from
/// the repository is `no-revision`; the others proceed; exit 1.
#[test]
fn a_candidate_commit_missing_from_the_repository_is_no_revision_and_exit_1() {
    let f = Fixture::new(&Script::default());
    let mut chain = f.chain();
    let intent = f.intent(&mut chain, 1, false);
    let missing = f.evidence(
        &mut chain,
        1,
        "acceptance",
        json!({"candidate": "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef"}),
    );
    let outcome = f.append(&mut chain, Kind::Outcome, 1, "attempt", None, json!({}));
    drop(chain);
    let (code, report, out) = f.submit(&[]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(report["outcome"], "accepted");
    assert_eq!(counts(&report), [("no-revision".to_string(), 1)]);
    let sent = f.requests(SUBMISSIONS);
    assert_eq!(sent.len(), 1);
    assert_eq!(f.ledger()[0]["records"], json!([intent, outcome]));
    let segment = String::from_utf8(parts(&sent[0]).pop().unwrap()).unwrap();
    assert!(segment.contains(&format!("{{\"hash\":\"{missing}\",\"mark\":\"withheld\"}}")));
    nothing_leaked(&f, &[&out]);
}

/// Spec 178 V-1: a record that names an account's label is withheld whole and
/// reported `account-label`, `default` is submitted as before, and no request
/// holds a byte of the label.
#[test]
fn a_record_naming_an_account_label_is_withheld_and_no_byte_of_it_is_sent() {
    const LABEL: &str = "subscription-private";
    let f = Fixture::new(&Script::default());
    let mut chain = f.chain();
    let mut intent = |attempt, account: Value| {
        f.append(
            &mut chain,
            Kind::Intent,
            attempt,
            "prepare-workspace",
            None,
            json!({ "baseCommit": f.base, "providerAccount": account }),
        )
    };
    let default = json!({ "label": "default", "reference": "default" });
    let first = intent(1, default.clone());
    let named = intent(2, json!({ "label": LABEL, "reference": "ref-1" }));
    let last = intent(3, default);
    drop(chain);
    let (_, report, out) = f.submit(&[]);
    assert_eq!(report["outcome"], "accepted", "{report}");
    assert_eq!(counts(&report), [("account-label".to_string(), 1)]);
    assert_eq!(f.ledger()[0]["records"], json!([first, last]));
    let sent = f.requests(SUBMISSIONS);
    assert_eq!(sent.len(), 1);
    let segment = String::from_utf8(parts(&sent[0]).pop().unwrap()).unwrap();
    assert!(segment.contains(&format!("{{\"hash\":\"{named}\",\"mark\":\"withheld\"}}")));
    for request in f.cell.requests() {
        let body = String::from_utf8_lossy(&request.body);
        for never in [LABEL, "account-label"] {
            assert!(!body.contains(never), "{never} reached {}", request.path);
        }
    }
    nothing_leaked(&f, &[&out]);
}

/// Section 3.3: `--withhold-operator-text` withholds an operator's decision.
#[test]
fn operator_typed_text_is_withheld_only_when_asked() {
    let f = Fixture::new(&Script::default());
    let (hashes, _) = v1_chain(&f);
    let (code, planned, _) = f.submit(&["--plan", "--withhold-operator-text"]);
    assert_eq!(code, 0, "{planned}");
    let withheld = planned["plan"]["withheld"].as_array().unwrap();
    assert!(withheld.contains(&json!({"hash": hashes[7], "reason": "operator-text"})));
    assert_eq!(planned["plan"]["operatorText"], 0);
    assert_eq!(planned["plan"]["records"].as_array().unwrap().len(), 2);
}

/// Section 3.6 rule 7: a second invocation at once refuses
/// `submission-in-progress`, exit 2, before it reads the chain or sends.
#[test]
fn a_second_invocation_at_once_refuses_submission_in_progress() {
    let script = Script::default();
    script.hold.store(true, Ordering::SeqCst);
    let f = Arc::new(Fixture::new(&script));
    three_groups(&f);
    let first = {
        let f = f.clone();
        std::thread::spawn(move || f.submit(&[]))
    };
    // The first invocation holds the ledger while its submission waits.
    while f.requests(SUBMISSIONS).is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (code, refused, _) = f.submit(&[]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "submission-in-progress");
    assert_eq!(
        f.requests(SUBMISSIONS).len(),
        1,
        "the second invocation sent"
    );
    // A plan takes no lock and sends nothing.
    assert_eq!(f.submit(&["--plan"]).0, 0);
    script.hold.store(false, Ordering::SeqCst);
    let (code, report, _) = first.join().unwrap();
    assert_eq!(code, 0, "{report}");
    assert_eq!(f.ledger().len(), 3);
}

/// R-9 and section 3.5, host signatures: with a usable host key each
/// record's matching signature line rides beside it and the segment is
/// signed under `host.run-record-segment`; a malformed line fails nothing.
#[test]
fn host_signature_lines_ride_beside_their_records_and_the_segment_is_signed() {
    let f = Fixture::new(&Script::default());
    assert_eq!(f.run(&["host", "key", "init"]).status.code(), Some(0));
    let signer = Arc::new(statecraft_cli::host_key::HostSigner::new(Some(
        f.user.path().join(".statecraft-host"),
    )));
    let (mut chain, _) = Chain::open(&f.home(), f.root.path()).unwrap();
    chain.sign_with(Some(signer));
    f.intent(&mut chain, 1, false);
    chain.sign_with(None);
    f.append(&mut chain, Kind::Outcome, 1, "attempt", None, json!({}));
    drop(chain);
    let signatures = statecraft_run::host_signature::signature_path(&f.home(), f.root.path());
    let mut file = std::fs::read(&signatures).unwrap();
    file.extend_from_slice(b"{\"domain\":\"host.run-record\"}\n");
    std::fs::write(&signatures, file).unwrap();

    let (code, planned, _) = f.submit(&["--plan"]);
    assert_eq!(code, 0, "{planned}");
    assert_eq!(planned["plan"]["records"][0]["signatures"], 1);
    assert_eq!(planned["plan"]["records"][1]["signatures"], 0);
    assert_eq!(planned["plan"]["segment"]["signed"], true);

    let (code, report, out) = f.submit(&[]);
    assert_eq!(code, 0, "{report}");
    let sent = f.requests(SUBMISSIONS);
    let sent_parts = parts(&sent[0]);
    let lines = f.lines();
    // The intent, its signature, the unsigned outcome, the segment and the
    // segment's signature, in manifest order.
    assert_eq!(sent_parts.len(), 6);
    assert_eq!(sent_parts[1], lines[0]);
    assert_eq!(sent_parts[3], lines[1]);
    let record_signature = HostSignatureLine::parse(&sent_parts[2]).unwrap();
    assert_eq!(record_signature.domain, HostDomain::RunRecord);
    assert_eq!(hex(&record_signature.payload_digest), sha256(&lines[0]));
    let segment_signature = HostSignatureLine::parse(&sent_parts[5]).unwrap();
    assert_eq!(segment_signature.domain, HostDomain::RunRecordSegment);
    assert_eq!(
        hex(&segment_signature.payload_digest),
        sha256(&sent_parts[4])
    );
    assert_eq!(segment_signature.public_key, record_signature.public_key);
    let types: Vec<String> = manifest(&sent[0])["manifest"]["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["evidence_type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        types,
        [
            "statecraft-cli/run-record",
            "statecraft-cli/host-signature",
            "statecraft-cli/run-record",
            "statecraft-cli/run-record-segment",
            "statecraft-cli/host-signature",
        ]
    );
    nothing_leaked(&f, &[&out]);
}

/// Spec 216 section 3.3: an attempt's record of its session goes to the cell,
/// signed, for the attempt's base. The outcome that names the same session
/// holds a local path and stays here.
#[test]
fn the_record_of_a_session_is_sent_where_the_outcome_stays() {
    let f = Fixture::new(&Script::default());
    assert_eq!(f.run(&["host", "key", "init"]).status.code(), Some(0));
    let signer = Arc::new(statecraft_cli::host_key::HostSigner::new(Some(
        f.user.path().join(".statecraft-host"),
    )));
    let (mut chain, _) = Chain::open(&f.home(), f.root.path()).unwrap();
    chain.sign_with(Some(signer));
    f.intent(&mut chain, 1, false);
    let session = json!({"adapter": "claude-code", "model": "m", "session": "s-1"});
    let at = "2026-12-10T00:00:00Z";
    assert!(statecraft_cli::launch::record_session(
        &mut chain, RUN, 1, &session, at
    ));
    let detail = json!({
        "providerSession": session,
        "settings": f.home().join("settings.json").display().to_string(),
    });
    f.append(&mut chain, Kind::Outcome, 1, "attempt", None, detail);
    drop(chain);

    let (code, planned, _) = f.submit(&["--plan"]);
    assert_eq!(code, 0, "{planned}");
    assert_eq!(
        planned["plan"]["withheldCounts"],
        json!([{"count": 1, "reason": "local-path"}])
    );
    let (code, report, out) = f.submit(&[]);
    assert_eq!(code, 0, "{report}");
    let sent = f.requests(SUBMISSIONS);
    let sent = parts(&sent[0]);
    let own = &f.lines()[1];
    let at = sent.iter().position(|p| p == own).unwrap();
    let signature = HostSignatureLine::parse(&sent[at + 1]).unwrap();
    assert_eq!(hex(&signature.payload_digest), sha256(own));
    let record: Value = serde_json::from_slice(own).unwrap();
    assert_eq!(record["payload"]["subject"], "attempt-session");
    assert_eq!(record["payload"]["detail"], session);
    nothing_leaked(&f, &[&out]);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// R-1: an unknown option is usage, and nothing but the binary's dispatch
/// calls the verb: no other verb, no loop step and no worker (spec 225 R-1
/// says the same of a delegated run).
#[test]
fn only_the_operators_invocation_reaches_the_verb() {
    let f = Fixture::new(&Script::default());
    for args in [
        &["hosted", "submit-records"][..],
        &["hosted", "submit-records", f.path(), "--automatic"][..],
        &["hosted", "submit-records", f.path(), "--run"][..],
        &[
            "hosted",
            "submit-records",
            f.path(),
            "--delegated",
            "--run",
            RUN,
        ][..],
    ] {
        assert_eq!(f.run(args).status.code(), Some(3), "{args:?}");
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut callers = Vec::new();
    let mut stack = vec![crates.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path
                    .file_name()
                    .is_some_and(|n| n != "tests" && n != "target")
                {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("submit_records(") || text.contains("HostedSubmitRecords") {
                    callers.push(path.strip_prefix(crates).unwrap().display().to_string());
                }
            }
        }
    }
    callers.sort();
    assert_eq!(
        callers,
        [
            "statecraft-cli/src/commands.rs",
            "statecraft-cli/src/hosted.rs",
            "statecraft-cli/src/main.rs",
        ]
    );
}

/// Spec 225: what a timer that a person set up starts, again and again. No verb
/// here has a terminal.
mod timer {
    use super::cell::{self, Cell, Request};
    use super::delegated_fixture::*;
    use super::review_fixture::{Fixture, RUN as SPEC};
    use super::{SUBMISSIONS, sha256};
    use serde_json::{Value, json};
    use statecraft_run::record::{Entry, Identity, Kind};
    use statecraft_run::session::INTENT_SUBJECT;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};

    /// A cell that takes everything, and answers the next submission with the
    /// status in the number, once.
    fn taking_cell() -> (Cell, Arc<AtomicU16>) {
        let next = Arc::new(AtomicU16::new(0));
        let (takes, answers) = (taking(|_| (), |_| ()), next.clone());
        let cell = Cell::start(Box::new(move |_, request, _| {
            if request.path == SUBMISSIONS {
                match answers.swap(0, Ordering::SeqCst) {
                    0 => {}
                    503 => return cell::json(503, json!({})),
                    status => return word(status, "delegation-scope"),
                }
            }
            takes(request)
        }));
        (cell, next)
    }

    /// The fixture at the cell, with the remote every record names.
    fn at(cell: &Cell) -> Fixture {
        let f = at_cell(&cell.origin, true);
        with_origin(&f);
        f
    }

    fn timer(f: &Fixture) -> (i32, Value) {
        submit_records(f, &["--delegated"])
    }

    fn submissions(cell: &Cell) -> Vec<Request> {
        let asked = after_mints(cell).into_iter();
        asked.filter(|r| r.path == SUBMISSIONS).collect()
    }

    fn outcomes(answer: &Value) -> Vec<(&str, i64)> {
        let runs = answer["runs"].as_array().unwrap().iter();
        runs.map(|r| {
            let word = r["reason"].as_str().or(r["outcome"].as_str());
            (word.unwrap_or_default(), r["exit"].as_i64().unwrap())
        })
        .collect()
    }

    /// A run like the delegated one, whose intent `change` edits.
    fn run_beside(f: &Fixture, run: &str, change: fn(&mut Value)) {
        let mut chain = f.chain();
        let entries = chain.entries().into_iter();
        let mut intents = entries.filter(|e| e.subject == INTENT_SUBJECT);
        let mut intent = intents.next().unwrap();
        intent.run_id = run.into();
        intent.idempotency_key = None;
        change(&mut intent.detail);
        let answer = Entry {
            kind: Kind::Evidence,
            run_id: run.into(),
            attempt: 1,
            subject: "question-answer".into(),
            idempotency_key: None,
            detail: json!({"question": "q1", "behavior": "allow", "note": run}),
            effect_id: Identity::Absent,
        };
        for entry in [intent, answer] {
            let id = format!("fixture/{}", chain.records().len());
            chain.append(&id, "2027-01-02T00:00:00Z", &entry).unwrap();
        }
    }

    fn chainless(detail: &mut Value) {
        detail.as_object_mut().unwrap().remove("delegation");
    }

    fn unread() -> String {
        format!("{SPEC}.{}", "0123456789abcdef".repeat(2))
    }

    /// R-1, R-2: it sends the delegated run under its chain and leaves the
    /// person's own run out; with all of it at the cell it asks nothing; and
    /// what was not there at one start goes at the next.
    #[test]
    fn started_again_sends_what_is_new_and_no_chainless_run() {
        let (cell, _) = taking_cell();
        let f = at(&cell);
        let (run, _) = accepted(&f);
        run_beside(&f, "my-own-run", chainless);

        let (code, answer) = timer(&f);
        assert_eq!(code, 0, "{answer}");
        assert_eq!(outcomes(&answer), [("accepted", 0)], "{answer}");
        assert_eq!(answer["runs"][0]["run"], json!(run));
        let sent = after_mints(&cell);
        for request in &sent {
            presented(request);
            let body = String::from_utf8_lossy(&request.body).into_owned();
            assert!(!body.contains("my-own-run"), "{body}");
        }
        assert!(!submissions(&cell).is_empty());

        for _ in 0..2 {
            let (code, answer) = timer(&f);
            assert_eq!(code, 0, "{answer}");
            assert_eq!(outcomes(&answer), [("nothing-to-submit", 0)]);
        }
        assert_eq!(after_mints(&cell).len(), sent.len());

        answered(&f, &run, 1);
        let before = submissions(&cell).len();
        let (code, answer) = timer(&f);
        assert_eq!((code, outcomes(&answer)), (0, vec![("accepted", 0)]));
        let new = &submissions(&cell)[before..];
        assert_eq!(new.len(), 1);
        presented(&new[0]);
        let body = String::from_utf8_lossy(&new[0].body).into_owned();
        assert_eq!(body.matches("question-answer").count(), 1, "{body}");

        // The chainless run is still the person's to send.
        let (code, answer) = submit_records(&f, &["--run", "my-own-run"]);
        assert_eq!(code, 0, "{answer}");
        assert_eq!(answer["outcome"], "accepted");
    }

    /// R-2: a group whose answer was lost is the same request again, and no
    /// later run is tried before.
    #[test]
    fn started_again_after_a_lost_answer_is_the_same_request() {
        let (cell, next) = taking_cell();
        let f = at(&cell);
        accepted(&f);
        run_beside(&f, &unread(), |detail| {
            detail["delegation"] = json!({"id": 7});
        });
        next.store(503, Ordering::SeqCst);
        let (code, answer) = timer(&f);
        assert_eq!(code, 4, "{answer}");
        assert_eq!(outcomes(&answer), [("submission-failed", 4)]);
        assert_eq!(answer["reason"], "submission-failed");
        assert_eq!(answer["notTried"], json!([unread()]));
        let lost = submissions(&cell);
        assert_eq!(lost.len(), 1);

        timer(&f);
        let again = submissions(&cell)[1].clone();
        assert!(lost[0].header("Idempotency-Key").is_some());
        let key = |r: &Request| r.header("Idempotency-Key").map(str::to_string);
        assert_eq!(key(&again), key(&lost[0]));
        assert_eq!(sha256(&again.body), sha256(&lost[0].body));
    }

    /// A run that is refused answers so at each start, and the next one is sent
    /// all the same.
    #[test]
    fn started_again_a_refused_run_does_not_hold_the_next() {
        let (cell, next) = taking_cell();
        let f = at(&cell);
        let (run, _) = accepted(&f);
        run_beside(&f, &unread(), |detail| {
            detail["delegation"] = json!({"id": 7});
        });
        next.store(403, Ordering::SeqCst);
        let (code, answer) = timer(&f);
        assert_eq!(code, 2, "{answer}");
        let refused = ("delegation-invalid", 2);
        assert_eq!(
            outcomes(&answer),
            [("delegation-scope", 2), refused],
            "{answer}"
        );
        assert_eq!(answer["reason"], "delegation-scope");
        assert_eq!(answer["runs"][0]["run"], json!(run));
        for first in ["accepted", "nothing-to-submit"] {
            let (code, answer) = timer(&f);
            assert_eq!(code, 2, "{answer}");
            assert_eq!(outcomes(&answer), [(first, 0), refused], "{answer}");
        }
    }

    /// What needs a person ends with its word, and nothing is asked.
    #[test]
    fn started_again_without_a_sign_in_says_so() {
        let (cell, _) = taking_cell();
        let f = at(&cell);
        let (run, _) = accepted(&f);
        lapse(&f, &cell, &run, 1);
        std::fs::write(f.bin.path().join("session.sh"), "echo more > more.txt\n").unwrap();
        accepted(&f);
        let origin = statecraft_hosted::Origin::parse(&cell.origin).unwrap();
        let store = statecraft_hosted::credential::Store::new(f.home.path());
        assert!(store.delete(&origin).unwrap());
        let (code, answer) = timer(&f);
        assert_eq!(code, 2, "{answer}");
        let said = answer["runs"][0]["summary"].as_str().unwrap();
        assert!(said.contains("log in to"), "{answer}");
        assert_eq!(after_mints(&cell).len(), 0);
    }

    /// A run of another cell has nothing that may be sent to this one.
    #[test]
    fn started_again_leaves_a_run_of_another_cell_out() {
        let (cell, _) = taking_cell();
        let f = at(&cell);
        let (run, _) = accepted(&f);
        let other = ["--delegated", "--cell", "http://127.0.0.1:9"];
        let (code, answer) = submit_records(&f, &other);
        assert_eq!(code, 0, "{answer}");
        assert_eq!(answer["runs"], json!([]));
        assert_eq!(answer["otherCell"], json!([run]));
        assert_eq!(after_mints(&cell).len(), 0);
        // A plan asks nothing either.
        let (code, answer) = submit_records(&f, &["--delegated", "--plan"]);
        assert_eq!(code, 0, "{answer}");
        assert!(answer["runs"][0]["plan"]["submissions"].is_array());
        assert_eq!(after_mints(&cell).len(), 0);
    }
}
