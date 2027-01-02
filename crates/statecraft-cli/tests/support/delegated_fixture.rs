//! A delegated run against a scripted cell, shared by the suites that send its
//! work (specs 154 and 225). Each suite declares `cell`, `hermetic_git` and what
//! `review_fixture` needs beside it.
//!
//! The cell answers a mint with the block the request asks for. Its signatures
//! are no signatures; the host verifies none.

#![allow(dead_code)]

use super::cell::{self, Answer, Cell, Request};
use super::review_fixture::{Fixture, RUN as SPEC, git};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::{Value, json};
use statecraft_envelope::{cbor, value::Value as Cbor};
use statecraft_run::record::{Entry, Identity, Kind};

pub const DELEGATION: &str = "3434343434343434343434343434343434343434343434343434343434343434";
pub const REPOSITORY: &str = "3131313131313131313131313131313131313131313131313131313131313131";
pub const PERSON: &str = "the-persons-access-token";
pub const MINT: &str = "/api/executions";
pub const RENEW: &str = "/api/executions/renew";

/// The chain a cell answers this mint with; `change` edits the block first.
pub fn chain_for(request: &Request, change: fn(&mut Vec<(&str, Cbor)>)) -> String {
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    let signed = request.header("Statecraft-Host-Request").unwrap();
    let signed = B64.decode(signed.split('.').next().unwrap()).unwrap();
    let signed = cbor::decode(&signed).unwrap();
    let signed = signed.as_map().unwrap();
    let text = |name: &str| Cbor::Text(body[name].as_str().unwrap_or_default().into());
    let operations = body["operations"].as_array().cloned().unwrap_or_default();
    let run = body["run"].as_str().unwrap();
    let mut members = vec![
        ("v", Cbor::Int(1)),
        ("kind", Cbor::Text("delegation.execution".into())),
        ("repository", text("repository")),
        ("spec", text("spec")),
        ("run", text("run")),
        ("attempt", Cbor::Int(body["attempt"].as_i64().unwrap())),
        ("branchPrefix", Cbor::Text(format!("statecraft/{run}/"))),
        ("host", signed["host_id"].clone()),
        ("hostKey", signed["key_id"].clone()),
        ("provider", text("provider")),
        ("providerAccount", text("providerAccount")),
        (
            "operations",
            Cbor::Array(
                operations
                    .iter()
                    .map(|o| Cbor::Text(o.as_str().unwrap().into()))
                    .collect(),
            ),
        ),
        // Late enough that no renewal is due, whenever this runs.
        ("issuedAt", Cbor::Int(4_000_000_000_000)),
        ("notAfter", Cbor::Int(4_000_014_400_000)),
    ];
    change(&mut members);
    let block = Cbor::Map(
        members
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    );
    format!("root.key.sig.{}.key.sig", B64.encode(cbor::encode(&block)))
}

pub fn block(request: &Request) -> Answer {
    cell::json(201, json!({"chain": chain_for(request, |_| ())}))
}

pub fn word(status: u16, word: &str) -> Answer {
    cell::json(
        status,
        json!({"error": word, "detail": "the cell's own text"}),
    )
}

/// A project that names `origin` as its cell, on a host with a key. `signed_in`
/// leaves the login of the delegation's person.
pub fn at_cell(origin: &str, signed_in: bool) -> Fixture {
    project_at_cell(None, origin, signed_in)
}

pub fn project_at_cell(project: Option<Value>, origin: &str, signed_in: bool) -> Fixture {
    let f = Fixture::with_project(project);
    let t = f.target.path();
    std::fs::create_dir_all(t.join(".statecraft")).unwrap();
    let declared = json!({"schemaVersion": 1, "cell": origin, "repository": REPOSITORY,
                          "clientId": "cli", "scopes": ["statecraft:submit"]});
    std::fs::write(t.join(".statecraft/hosted.json"), declared.to_string()).unwrap();
    git(t, &["add", "--force", ".statecraft/hosted.json"]);
    git(t, &["commit", "--quiet", "-m", "the cell"]);
    let (code, made) = f.json(&["host", "key", "init"]);
    assert_eq!(code, 0, "{made}");
    if signed_in {
        let origin = statecraft_hosted::Origin::parse(origin).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        let held = json!({"origin": origin.as_str(), "accessToken": PERSON, "expiresIn": 86400,
                          "issuedAt": now.as_secs()});
        let held = serde_json::from_value(held).unwrap();
        statecraft_hosted::credential::Store::new(f.home.path())
            .save(&origin, &held)
            .unwrap();
    }
    f
}

pub fn delegated(f: &Fixture) -> (i32, Value) {
    f.json(&["run", &f.root(), SPEC, "--delegation", DELEGATION])
}

pub fn bearer(request: &Request) -> Option<&str> {
    request.header("Authorization")
}

pub fn sent(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

/// Every attempt of the record, as its run and its number.
pub fn attempts(f: &Fixture) -> Vec<(String, u32)> {
    statecraft_run::session::runs(&f.chain())
        .into_iter()
        .flat_map(|r| {
            r.attempts
                .iter()
                .map(|a| (r.id.clone(), a.number))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The id the cell gives a registration: the same for the same body.
pub fn revision_of(registration: &Request) -> String {
    statecraft_envelope::hash::Hash::of(&registration.body).to_hex()
}

pub fn revisions() -> String {
    format!("/api/repositories/{REPOSITORY}/revisions")
}

pub type Change = fn(&mut Vec<(&str, Cbor)>);

/// What a cell that takes every registration and submission answers; a renewal
/// is answered with the mint's block, `renewed`.
pub fn taking(minted: Change, renewed: Change) -> impl Fn(&Request) -> Answer + Send + Sync {
    let mints = std::sync::Mutex::new(Vec::<Request>::new());
    move |request| {
        if request.path == MINT {
            mints.lock().unwrap().push(request.clone());
            return cell::json(201, json!({"chain": chain_for(request, minted)}));
        }
        if request.path == RENEW {
            let mints = mints.lock().unwrap();
            let asked = sent(request)["attempt"].clone();
            let mint = mints.iter().find(|m| sent(m)["attempt"] == asked).unwrap();
            // Signed by the key the host has now.
            let mut mint = mint.clone();
            let header = |(k, _): &&mut (String, String)| k.eq_ignore_ascii_case(HOST_REQUEST);
            let now = request.header(HOST_REQUEST).unwrap().to_string();
            mint.headers.iter_mut().find(header).unwrap().1 = now;
            return cell::json(200, json!({"chain": chain_for(&mint, renewed)}));
        }
        cell::json(201, json!({"revision": revision_of(request)}))
    }
}

pub const HOST_REQUEST: &str = "Statecraft-Host-Request";
pub const CHAIN: &str = "Statecraft-Delegation-Chain";

/// One attempt under the delegation, accepted: its run and its receipt's file.
pub fn accepted(f: &Fixture) -> (String, std::path::PathBuf) {
    let (code, answer) = delegated(f);
    assert_eq!(code, 0, "{answer}");
    let (run, attempt) = attempts(f).pop().unwrap();
    std::fs::write(f.bin.path().join("suite"), "true").unwrap();
    let out = f.cli(&["accept", &f.root(), &run, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    // The next launch plans no suite.
    std::fs::remove_file(f.bin.path().join("suite")).unwrap();
    let file = f.bin.path().join(format!("receipt-{attempt}.json"));
    std::fs::write(&file, &out.stdout).unwrap();
    (run, file)
}

/// What was asked of the cell after the mints.
pub fn after_mints(cell: &Cell) -> Vec<Request> {
    let asked = cell.requests().into_iter();
    asked.filter(|r| r.path != MINT).collect()
}

/// The JSON of a submission's first part.
pub fn submission(request: &Request) -> Value {
    let body = String::from_utf8_lossy(&request.body).into_owned();
    let part = body.split("\r\n\r\n").nth(1).unwrap();
    serde_json::from_str(part.split("\r\n--").next().unwrap()).unwrap()
}

/// The chain a request presents, which its signature names by digest.
pub fn presented(request: &Request) -> String {
    assert_eq!(bearer(request), None, "{}", request.path);
    let chain = request.header(CHAIN).unwrap().to_string();
    let signed = request.header(HOST_REQUEST).unwrap();
    let signed = B64.decode(signed.split('.').next().unwrap()).unwrap();
    let signed = cbor::decode(&signed).unwrap();
    let members = signed.as_map().unwrap();
    assert_eq!(members["path"], Cbor::Text(request.path.clone()));
    let digest = statecraft_envelope::hash::Hash::of(chain.as_bytes());
    assert_eq!(members["chain_digest"], Cbor::Bytes(digest.0.to_vec()));
    chain
}

/// A record of an attempt's own that holds no local path, and the remote every
/// declared record names.
pub fn answered(f: &Fixture, run: &str, attempt: u32) {
    let mut chain = f.chain();
    let entry = Entry {
        kind: Kind::Evidence,
        run_id: run.into(),
        attempt,
        subject: "question-answer".into(),
        idempotency_key: None,
        detail: json!({"question": "q1", "behavior": "allow"}),
        effect_id: Identity::Absent,
    };
    let id = format!("fixture/{}", chain.records().len());
    chain.append(&id, "2027-01-01T00:00:00Z", &entry).unwrap();
}

pub fn with_origin(f: &Fixture) {
    let url = "https://github.com/o/r.git";
    git(f.target.path(), &["remote", "add", "origin", url]);
}

pub fn submit_records(f: &Fixture, more: &[&str]) -> (i32, Value) {
    let root = f.root();
    let mut args = vec!["hosted", "submit-records", &root];
    args.extend(more);
    f.json(&args)
}

/// How many records an answer withholds for `reason`.
pub fn withheld(answer: &Value, reason: &str) -> u64 {
    let counts = answer["withheld"].as_array().unwrap();
    let of = counts.iter().find(|c| c["reason"] == reason);
    of.map_or(0, |c| c["count"].as_u64().unwrap())
}

/// What each submission carries: its attempts, as the records it declares say.
pub fn attempts_in(request: &Request) -> Vec<u32> {
    let body = String::from_utf8_lossy(&request.body).into_owned();
    let mut found: Vec<u32> = body
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|record| record["payload"]["attempt"].as_u64())
        .map(|n| u32::try_from(n).unwrap())
        .collect();
    found.dedup();
    found
}

pub fn of_path<'a>(asked: &'a [Request], path: &str) -> Vec<&'a Request> {
    asked.iter().filter(|r| r.path == path).collect()
}

pub fn records_of(f: &Fixture, run: &str, attempt: u32) -> std::path::PathBuf {
    let places = statecraft_home::launch::Places::of(f.home.path(), f.target.path());
    let of = statecraft_home::launch::AttemptIdentity {
        run_id: run.into(),
        attempt,
    };
    of.records_dir(&places)
}

/// The attempt's lease is over: its chain is one that ended long ago.
pub fn lapse(f: &Fixture, cell: &Cell, run: &str, attempt: u32) {
    let asked = cell.requests();
    let mint = asked
        .iter()
        .find(|r| r.path == MINT && sent(r)["attempt"] == attempt)
        .unwrap();
    let chain = chain_for(mint, |members| {
        for (name, value) in members {
            match *name {
                "issuedAt" => *value = Cbor::Int(1_000),
                "notAfter" => *value = Cbor::Int(2_000),
                _ => {}
            }
        }
    });
    let file = records_of(f, run, attempt).join("delegation-chain");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(file, chain).unwrap();
}
