//! Spec 154 section 3.11 through the built binary: a run whose id is not its
//! spec's id is retried, accepted, decided, completed and delivered as a run
//! for the spec its intent records.
//!
//! Those runs' first intent is written as a delegated launch writes it, without
//! the delegation, and no cell is asked.
//!
//! Sections 3.1 to 3.3, below them: `run --delegation` against a scripted cell
//! that answers a mint with the block the request asks for. Its signatures are
//! no signatures; the host verifies none.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

#[path = "../../statecraft-hosted/tests/support/cell.rs"]
mod cell;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use cell::{Answer, Cell, Request};
use review_fixture::{Fixture, RUN as SPEC, git, two_findings};
use serde_json::{Value, json};
use statecraft_envelope::{cbor, value::Value as Cbor};
use statecraft_run::record::{Entry, Identity, Kind};
use statecraft_run::session::{INTENT_SUBJECT, OUTCOME_SUBJECT};
use std::process::Command;

const DELEGATED: &str = "107-x.0123456789abcdef0123456789abcdef";

const COMPLETION_PRODUCER: &str = r#"case "$*" in
  'registry list --json')
    impl="$(/usr/bin/sed -n 's/^implementation: *//p' specs/107-x/spec.md 2>/dev/null | /usr/bin/head -n 1)"
    printf '{"items":[{"id":"107-x","status":"approved","implementation":"%s","obligations":[{"id":"R-1","kind":"requirement","text":"t","anchor":"a"}]}]}' "${impl:-pending}"
    exit 0 ;;
  'verify '*' --plan --json')
    if [ -f "$here/skipped" ]; then
      printf '{"exitCode":0,"ok":true,"report":{"commands":["true"],"skipped":[{"tag":"verify:browser","count":1}],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2
      exit 0
    fi ;;
  compile)
    [ -f "$here/compile-fails" ] && exit 1
    /bin/mkdir -p .statecraft/derived && /bin/cp specs/107-x/spec.md .statecraft/derived/registry.txt
    [ -f "$here/compile-strays" ] && printf stray > stray.txt
    exit 0 ;;
  index) printf indexed > .statecraft/derived/index.txt; exit 0 ;;
esac
"#;

const COMPLETION_SPEC: &str = "---\nid: \"107-x\"\nstatus: approved\nimplementation: pending\n---\n\n# 107-x\n\nPending implementation.\n";

fn origin(f: &Fixture, args: &[&str]) -> String {
    let mut command = hermetic_git::command();
    let out = command
        .args(args)
        .current_dir(f.bin.path().join("origin.git"));
    String::from_utf8(out.output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// A project that lets delivery complete the spec, and a run of it under an
/// id of its own, whose attempt 2 failed; number 1 was left out.
fn recorded() -> Fixture {
    let mut f = Fixture::with_project(Some(json!({
        "landing": {"default_branch": "main"}, "review": {"completion": "delivery"}
    })));
    f.run_id = DELEGATED;
    let t = f.target.path();
    std::fs::create_dir_all(t.join("specs/107-x")).unwrap();
    std::fs::write(t.join("specs/107-x/spec.md"), COMPLETION_SPEC).unwrap();
    let layout = "[layout]\nderived_dir = \".statecraft/derived\"\n";
    std::fs::write(t.join("spec-spine.toml"), layout).unwrap();
    git(t, &["add", "."]);
    git(t, &["commit", "--quiet", "-m", "the spec"]);
    git(f.bin.path(), &["init", "--quiet", "--bare", "origin.git"]);
    let origin = f.bin.path().join("origin.git");
    git(t, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git(t, &["push", "--quiet", "origin", "HEAD:refs/heads/main"]);
    let mut chain = f.chain();
    for (kind, subject, detail) in [
        (Kind::Intent, INTENT_SUBJECT, json!({"spec": SPEC})),
        (Kind::Outcome, OUTCOME_SUBJECT, json!({"outcome": "failed"})),
    ] {
        let entry = Entry {
            kind,
            run_id: DELEGATED.into(),
            attempt: 2,
            subject: subject.into(),
            idempotency_key: None,
            detail,
            effect_id: Identity::Absent,
        };
        let id = format!("fixture/{}", chain.records().len());
        chain.append(&id, "2026-12-31T00:00:00Z", &entry).unwrap();
    }
    f
}

fn retry(f: &Fixture) {
    let (code, lease) = f.verb(&["run", "lease"], &["acquire", "cockpit"]);
    assert_eq!(code, 0, "{lease}");
    let (id, version) = (
        lease["lease"]["id"].to_string(),
        lease["version"].to_string(),
    );
    let (code, answer) = f.verb(&["run", "op"], &["retry", "cockpit", &id, "k1", &version]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["outcome"]["result"], "launched", "{answer}");
}

#[test]
fn run_spec_of_a_retried_run_is_built_accepted_completed_and_delivered() {
    let f = recorded();
    retry(&f);
    let chain = f.chain();
    let runs = statecraft_run::session::runs(&chain);
    assert!(
        runs.iter().all(|r| r.id != SPEC),
        "no run has the spec's id"
    );
    assert_eq!(f.attempt(), 3);
    let intent = chain
        .entries()
        .into_iter()
        .rfind(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT)
        .unwrap();
    assert_eq!((intent.run_id.as_str(), intent.attempt), (DELEGATED, 3));
    assert_eq!(intent.detail["spec"], SPEC);
    drop(chain);

    let (code, accepted) = f.accept("true");
    assert_eq!(code, 0, "{accepted}");
    f.verdict("spec-conformance", two_findings());
    let (code, decided) = f.verb(&["review", "land"], &["bart", "both", "are", "wrong"]);
    assert_eq!(code, 0, "{decided}");
    // The operator's own `git` and `gh` from here on.
    let real = Command::new("which").arg("git").output().unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let wrapper = format!(
        r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  'remote get-url origin') echo git@github.com:o/r.git; exit 0 ;;
  push*) printf 'git %s\n' "$*" >> "$here/calls"
         if [ -f "$here/push-failure" ]; then echo 'fatal: unreachable' >&2; exit 128; fi ;;
esac
exec '{}' "$@"
"#,
        real.trim()
    );
    statecraft_adapter::fixture::install_script(&f.bin.path().join("git"), &wrapper, 0o755)
        .unwrap();
    delivery_gh::install(f.bin.path());
    std::fs::write(f.bin.path().join("producer.sh"), COMPLETION_PRODUCER).unwrap();

    let (code, opened): (i32, Value) = f.verb(&["land", "open"], &[]);
    assert_eq!(code, 0, "{opened}");
    assert_eq!(opened["completion"]["state"], "completed", "{opened}");
    let branch = format!("statecraft/{DELEGATED}/3");
    assert_eq!(opened["branch"], branch);
    let head = opened["head"].as_str().unwrap();
    assert_eq!(
        origin(&f, &["rev-parse", &format!("refs/heads/{branch}")]),
        head
    );
    // The run's own id names the branch; every line on the spec names the spec.
    let delivered = opened["commit"].as_str().unwrap();
    let subject = |commit| origin(&f, &["log", "-1", "--format=%s", commit]);
    assert!(
        subject(delivered).starts_with("107-x: "),
        "{}",
        subject(delivered)
    );
    assert_eq!(subject(head), "statecraft: 107-x implementation complete");
    let spec = origin(&f, &["show", &format!("{head}:specs/107-x/spec.md")]);
    assert!(spec.contains("implementation: complete"), "{spec}");
    let body = std::fs::read_to_string(f.bin.path().join("body")).unwrap();
    assert!(
        body.contains(&format!("Statecraft-Run: {DELEGATED} attempt 3\n")),
        "{body}"
    );
    assert!(body.contains("Statecraft-Spec: 107-x contract "), "{body}");
}

/// A rework names the run and its spec: another spec is refused with the one
/// the run is for, and the run's own is not taken for a revision.
#[test]
fn run_spec_decides_which_spec_a_rework_may_name() {
    let f = recorded();
    retry(&f);
    assert_eq!(f.accept("true").0, 0);
    let root = f.root();
    let detail = |spec: &str| {
        let (code, answer) = f.json(&["run", &root, spec, "--rework", DELEGATED]);
        assert_eq!(code, 2, "{answer}");
        answer["detail"].as_str().unwrap_or_default().to_string()
    };
    let other = detail("108-y");
    assert_eq!(
        other,
        format!("run {DELEGATED} is for spec 107-x, not 108-y")
    );
    let own = detail(SPEC);
    assert!(
        !own.contains("revision") && !own.contains("is for spec"),
        "{own}"
    );
}

const DELEGATION: &str = "3434343434343434343434343434343434343434343434343434343434343434";
const REPOSITORY: &str = "3131313131313131313131313131313131313131313131313131313131313131";
const PERSON: &str = "the-persons-access-token";
const MINT: &str = "/api/executions";
const RENEW: &str = "/api/executions/renew";

/// The chain a cell answers this mint with; `change` edits the block first.
fn chain_for(request: &Request, change: fn(&mut Vec<(&str, Cbor)>)) -> String {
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

fn block(request: &Request) -> Answer {
    cell::json(201, json!({"chain": chain_for(request, |_| ())}))
}

fn word(status: u16, word: &str) -> Answer {
    cell::json(
        status,
        json!({"error": word, "detail": "the cell's own text"}),
    )
}

/// A project that names `origin` as its cell, on a host with a key. `signed_in`
/// leaves the login of the delegation's person.
fn at_cell(origin: &str, signed_in: bool) -> Fixture {
    project_at_cell(None, origin, signed_in)
}

fn project_at_cell(project: Option<Value>, origin: &str, signed_in: bool) -> Fixture {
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

fn delegated(f: &Fixture) -> (i32, Value) {
    f.json(&["run", &f.root(), SPEC, "--delegation", DELEGATION])
}

fn bearer(request: &Request) -> Option<&str> {
    request.header("Authorization")
}

fn sent(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

/// Every attempt of the record, as its run and its number.
fn attempts(f: &Fixture) -> Vec<(String, u32)> {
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

/// Nothing of an attempt is left: no attempt, no workspace, no branch.
fn nothing_began(f: &Fixture) {
    assert_eq!(attempts(f), []);
    let workspaces = f.target.path().join(".statecraft/state/workspaces");
    let left = std::fs::read_dir(workspaces).map_or(0, Iterator::count);
    assert_eq!(left, 0);
    let mut command = hermetic_git::command();
    let out = command
        .args(["branch", "--list", "statecraft/*"])
        .current_dir(f.target.path())
        .output()
        .unwrap();
    assert!(out.stdout.is_empty(), "{out:?}");
}

#[test]
fn hub_required_block_is_asked_for_each_attempt_and_recorded_with_it() {
    let cell = Cell::start(Box::new(|_, request, _| block(request)));
    let f = at_cell(&cell.origin, true);
    for _ in 0..2 {
        let (code, answer) = delegated(&f);
        assert_eq!(code, 0, "{answer}");
    }
    let asked = cell.requests();
    let [first, second] = asked.as_slice() else {
        panic!("{asked:?}")
    };
    // The person's token goes with the first mint of a delegation here alone.
    assert_eq!(bearer(first), Some(format!("Bearer {PERSON}").as_str()));
    assert_eq!(bearer(second), None);
    let run = sent(first)["run"].as_str().unwrap().to_string();
    let (spec, bits) = run.split_once('.').unwrap();
    assert_eq!((spec, bits.len()), (SPEC, 32));
    assert_eq!(
        sent(first),
        json!({"attempt": 1, "delegation": DELEGATION, "repository": REPOSITORY, "run": run,
               "spec": SPEC, "provider": "anthropic", "providerAccount": "default",
               "operations": ["evidence.submit", "repository.revision.register"]})
    );
    assert_eq!(sent(second)["attempt"], 2);
    assert_eq!(attempts(&f), [(run.clone(), 1), (run.clone(), 2)]);

    let chain = f.chain();
    let intents: Vec<Entry> = chain
        .entries()
        .into_iter()
        .filter(|e| e.kind == Kind::Intent && e.subject == INTENT_SUBJECT)
        .collect();
    drop(chain);
    for (intent, request) in intents.iter().zip(&asked) {
        assert_eq!(intent.detail["spec"], SPEC);
        let recorded = &intent.detail["delegation"];
        assert_eq!(recorded["id"], DELEGATION);
        assert_eq!(recorded["block"]["attempt"], intent.attempt);
        assert_eq!(
            recorded["block"]["branchPrefix"],
            format!("statecraft/{run}/")
        );
        let text = chain_for(request, |_| ());
        let digest = statecraft_envelope::hash::Hash::of(text.as_bytes()).to_hex();
        assert_eq!(recorded["chainDigest"], digest);
    }
    // No record holds a chain or the person's token.
    let records = f.home.path().join("records");
    for entry in std::fs::read_dir(records).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            assert!(!text.contains(PERSON), "{}", path.display());
            assert!(!text.contains("root.key.sig."), "{}", path.display());
        }
    }

    // Nothing mints its GitHub token, and the operator's is not used.
    let root = f.root();
    std::fs::write(f.bin.path().join("suite"), "true").unwrap();
    let (code, accepted) = f.json(&["accept", &root, &run]);
    assert_eq!(code, 0, "{accepted}");
    let (code, refused) = f.json(&["land", "open", &root, &run]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["reason"], "github-token-unavailable");
}

#[test]
fn hub_required_refusals_carry_the_cells_word_and_leave_nothing() {
    // The answer, the word it is refused with, and the mints and renewals sent.
    let cases: [(u16, &str, &str, usize, usize); 6] = [
        (409, "delegation-lease-held", "delegation-lease-held", 1, 0),
        (403, "delegation-revoked", "delegation-revoked", 1, 0),
        (
            403,
            "delegation-host-unbound",
            "delegation-host-unbound",
            1,
            0,
        ),
        (403, "delegation-expired", "delegation-expired", 1, 1),
        (403, "a-word-of-no-list", "hub-required", 1, 0),
        (503, "delegation-revoked", "hub-required", 1, 0),
    ];
    for (status, said, refused_with, mints, renewals) in cases {
        let cell = Cell::start(Box::new(move |_, _, _| word(status, said)));
        let f = at_cell(&cell.origin, true);
        let (code, answer) = delegated(&f);
        assert_eq!(code, 2, "{said}: {answer}");
        assert_eq!(answer["reason"], refused_with, "{answer}");
        assert!(!answer.to_string().contains("the cell's own text"));
        if refused_with == "hub-required" {
            assert!(!answer.to_string().contains(said), "{answer}");
        }
        let counted = (cell.count("POST", MINT), cell.count("POST", RENEW));
        assert_eq!(counted, (mints, renewals), "{said}");
        nothing_began(&f);
    }
}

#[test]
fn hub_required_when_no_cell_answers() {
    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", gone.local_addr().unwrap());
    drop(gone);
    let f = at_cell(&origin, true);
    let (code, answer) = delegated(&f);
    assert_eq!(
        (code, &answer["reason"]),
        (2, &json!("hub-required")),
        "{answer}"
    );
    nothing_began(&f);
}

#[test]
fn hub_required_block_for_something_else_is_refused() {
    let cell = Cell::start(Box::new(|_, request, _| {
        let other = chain_for(request, |members| {
            for (name, value) in members {
                if *name == "run" {
                    *value = Cbor::Text("107-x.another".into());
                }
            }
        });
        cell::json(201, json!({"chain": other}))
    }));
    let f = at_cell(&cell.origin, true);
    let (code, answer) = delegated(&f);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "execution-block-mismatch");
    assert_eq!(answer["detail"], "it differs in run");
    nothing_began(&f);
}

/// The word that the cell has not tied this host asks for the person's token
/// once, and with no login nothing is sent.
#[test]
fn hub_required_person_signs_in_for_the_first_mint() {
    let cell = Cell::start(Box::new(|_, request, _| block(request)));
    let f = at_cell(&cell.origin, false);
    let (code, answer) = delegated(&f);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-host-unbound");
    assert!(answer["detail"].as_str().unwrap().contains("hosted login"));
    assert_eq!(cell.requests().len(), 0);
    nothing_began(&f);

    let cell = Cell::start(Box::new(|_, request, before| {
        match (before, bearer(request)) {
            (0, _) | (_, Some(_)) => block(request),
            _ => word(403, "delegation-host-unbound"),
        }
    }));
    let f = at_cell(&cell.origin, true);
    assert_eq!(delegated(&f).0, 0);
    let (code, answer) = delegated(&f);
    assert_eq!(code, 0, "{answer}");
    let asked = cell.requests();
    let with: Vec<bool> = asked.iter().map(|r| bearer(r).is_some()).collect();
    assert_eq!(with, [true, false, true]);
    assert_eq!(sent(&asked[1]), sent(&asked[2]));
}

/// Section 3.1: a number a mint was sent under is not used again, though the
/// write before it was cut off; and the dry run names the number the launch
/// takes. A kept file that does not read stops the run before anything is sent.
#[test]
fn hub_required_number_sent_is_never_used_again() {
    let cell = Cell::start(Box::new(|_, request, before| match before {
        1 => word(409, "delegation-lease-held"),
        _ => block(request),
    }));
    let f = at_cell(&cell.origin, true);
    assert_eq!(delegated(&f).0, 0);
    let kept = f.home.path().join("executions/blocks.jsonl");
    let mut torn = std::fs::read(&kept).unwrap();
    torn.extend(b"{\"event\":\"sent\",\"ho");
    std::fs::write(&kept, torn).unwrap();
    assert_eq!(delegated(&f).1["reason"], "delegation-lease-held");

    let run = attempts(&f)[0].0.clone();
    let root = f.root();
    let dry_run = ["run", &root, SPEC, "--dry-run", "--delegation", DELEGATION];
    let before = std::fs::read(&kept).unwrap();
    let (code, dry) = f.json(&dry_run);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(dry["runId"], run);
    let directory = dry["configuration"]["directory"].as_str().unwrap();
    assert!(directory.ends_with("/3"), "{directory}");
    assert_eq!(std::fs::read(&kept).unwrap(), before);

    assert_eq!(delegated(&f).0, 0);
    let numbers: Vec<Value> = cell
        .requests()
        .iter()
        .map(|r| sent(r)["attempt"].clone())
        .collect();
    assert_eq!(numbers, [1, 2, 3]);
    assert_eq!(attempts(&f), [(run.clone(), 1), (run, 3)]);

    std::fs::remove_file(&kept).unwrap();
    std::fs::create_dir(&kept).unwrap();
    for args in [
        &dry_run[..],
        &["run", &root, SPEC, "--delegation", DELEGATION],
    ] {
        let said = f.cli(&[args, &["--json"]].concat());
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        assert!(said.contains("execution-block-not-kept"), "{said}");
    }
    let refused = f.cli(&["run", &root, SPEC, "--delegation", DELEGATION]);
    assert_eq!(refused.status.code(), Some(4), "{refused:?}");
    assert_eq!(cell.requests().len(), 3);
    assert_eq!(attempts(&f).len(), 2);
}

/// A block issued an hour ago that ends in an hour: its renewal is due.
fn half_gone(members: &mut Vec<(&str, Cbor)>) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let now = i64::try_from(now.as_millis()).unwrap();
    for (name, value) in members {
        match *name {
            "issuedAt" => *value = Cbor::Int(now - 3_600_000),
            "notAfter" => *value = Cbor::Int(now + 3_600_000),
            _ => {}
        }
    }
}

/// The detail of the run's last outcome.
fn outcome(f: &Fixture) -> Value {
    let chain = f.chain();
    let ended = chain.entries().into_iter().rfind(|e| {
        e.kind == Kind::Outcome && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    ended.unwrap().detail
}

/// Sections 3.2 and 3.10: the supervisor renews the lease while the provider
/// runs, with the four members and the host key alone.
#[test]
fn expiry_and_revocation_lease_is_renewed_while_the_attempt_runs() {
    let first = std::sync::Arc::new(std::sync::Mutex::new(None));
    let minted = first.clone();
    let cell = Cell::start(Box::new(move |_, request, _| {
        if request.path == MINT {
            *minted.lock().unwrap() = Some(request.clone());
            return cell::json(201, json!({"chain": chain_for(request, half_gone)}));
        }
        // The renewal's request names less than the block does.
        let mint = minted.lock().unwrap().clone().unwrap();
        cell::json(201, json!({"chain": chain_for(&mint, |_| ())}))
    }));
    let f = at_cell(&cell.origin, true);
    std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 5\n").unwrap();
    let (code, answer) = delegated(&f);
    assert_eq!(code, 0, "{answer}");

    assert_eq!(cell.count("POST", RENEW), 1);
    let asked = cell.requests();
    let renewal = asked.iter().find(|r| r.path == RENEW).unwrap();
    assert_eq!(bearer(renewal), None);
    let run = attempts(&f)[0].0.clone();
    assert_eq!(
        sent(renewal),
        json!({"attempt": 1, "delegation": DELEGATION, "repository": REPOSITORY, "run": run})
    );
    let mint = first.lock().unwrap().clone().unwrap();
    let chain = chain_for(&mint, |_| ());
    let digest = statecraft_envelope::hash::Hash::of(chain.as_bytes()).to_hex();
    let detail = outcome(&f);
    assert_eq!(
        detail["delegation"],
        json!({"ended": null, "renewals": [{
            "chainDigest": digest,
            "issuedAt": 4_000_000_000_000_u64,
            "notAfter": 4_000_014_400_000_u64,
        }]})
    );
    // Its file is the supervisor's own write, beside the first chain's.
    assert!(!detail.to_string().contains("delegation-chain"), "{detail}");
    let places = statecraft_home::launch::Places::of(f.home.path(), f.target.path());
    let records = statecraft_home::launch::AttemptIdentity {
        run_id: run,
        attempt: 1,
    }
    .records_dir(&places);
    let kept = std::fs::read_to_string(records.join("delegation-chain.2")).unwrap();
    assert_eq!(kept, chain);
    assert_ne!(
        std::fs::read_to_string(records.join("delegation-chain")).unwrap(),
        chain
    );
}

/// Section 3.10 rules 2 and 4: the word ends the attempt in flight, under
/// either status, and nothing more is asked.
#[test]
fn expiry_and_revocation_ends_the_attempt_in_flight() {
    for status in [403, 404] {
        let cell = Cell::start(Box::new(move |_, request, _| {
            if request.path == MINT {
                cell::json(201, json!({"chain": chain_for(request, half_gone)}))
            } else {
                word(status, "delegation-revoked")
            }
        }));
        let f = at_cell(&cell.origin, true);
        std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 120\n").unwrap();
        let began = std::time::Instant::now();
        let (code, answer) = delegated(&f);
        assert!(began.elapsed().as_secs() < 100, "the provider was ended");
        assert_ne!(code, 0, "{answer}");
        assert_eq!(cell.count("POST", RENEW), 1);
        let detail = outcome(&f);
        assert_eq!(detail["outcome"], "interrupted", "{detail}");
        let ended = &detail["delegation"]["ended"];
        assert_eq!(ended["reason"], "delegation-revoked");
        assert_eq!(detail["delegation"]["renewals"], json!([]));
        let runs = statecraft_run::session::runs(&f.chain());
        assert!(runs[0].attempts[0].candidate.is_none());
    }
}

/// Without the flag a run is today's: its spec's id, no delegation, no cell. A
/// dry run under a delegation asks no cell either.
#[test]
fn chainless_run_asks_no_cell_and_records_no_delegation() {
    let cell = Cell::start(Box::new(|_, request, _| block(request)));
    let f = at_cell(&cell.origin, true);
    let (code, dry) = f.json(&[
        "run",
        &f.root(),
        SPEC,
        "--dry-run",
        "--delegation",
        DELEGATION,
    ]);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(dry["runId"], "107-x.<assigned>");
    let steps = dry["steps"].as_array().unwrap();
    assert!(steps.iter().any(|s| s["step"] == "executionBlock"), "{dry}");

    f.run();
    assert_eq!(attempts(&f), [(SPEC.to_string(), 1)]);
    let chain = f.chain();
    assert!(
        chain
            .entries()
            .iter()
            .all(|e| e.detail.get("delegation").is_none() && e.detail.get("spec").is_none())
    );
    assert_eq!(cell.requests().len(), 0);

    let usage = f.cli(&["run", &f.root(), SPEC, "--delegation", "short"]);
    assert_eq!(usage.status.code(), Some(3), "{usage:?}");
}

// Sections 3.6 and 3.7: what a finished attempt sends.

const SUBMISSIONS: &str = "/api/evidence/submissions";

/// The id the cell gives a registration: the same for the same body.
fn revision_of(registration: &Request) -> String {
    statecraft_envelope::hash::Hash::of(&registration.body).to_hex()
}

fn revisions() -> String {
    format!("/api/repositories/{REPOSITORY}/revisions")
}

type Change = fn(&mut Vec<(&str, Cbor)>);

/// What a cell that takes every registration and submission answers; a renewal
/// is answered with the mint's block, `renewed`.
fn taking(minted: Change, renewed: Change) -> impl Fn(&Request) -> Answer + Send + Sync {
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

const HOST_REQUEST: &str = "Statecraft-Host-Request";
const CHAIN: &str = "Statecraft-Delegation-Chain";

fn later(members: &mut Vec<(&str, Cbor)>) {
    for (name, value) in members {
        match *name {
            "issuedAt" => *value = Cbor::Int(4_000_000_000_001),
            "notAfter" => *value = Cbor::Int(4_000_014_400_001),
            _ => {}
        }
    }
}

/// One attempt under the delegation, accepted: its run and its receipt's file.
fn accepted(f: &Fixture) -> (String, std::path::PathBuf) {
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

fn submit(f: &Fixture, receipt: &std::path::Path) -> (i32, Value) {
    let receipt = receipt.display().to_string();
    f.json(&["hosted", "submit", &f.root(), "--receipt", &receipt])
}

/// What was asked of the cell after the mints.
fn after_mints(cell: &Cell) -> Vec<Request> {
    let asked = cell.requests().into_iter();
    asked.filter(|r| r.path != MINT).collect()
}

/// The JSON of a submission's first part.
fn submission(request: &Request) -> Value {
    let body = String::from_utf8_lossy(&request.body).into_owned();
    let part = body.split("\r\n\r\n").nth(1).unwrap();
    serde_json::from_str(part.split("\r\n--").next().unwrap()).unwrap()
}

/// The chain a request presents, which its signature names by digest.
fn presented(request: &Request) -> String {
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

fn records_of(f: &Fixture, run: &str, attempt: u32) -> std::path::PathBuf {
    let places = statecraft_home::launch::Places::of(f.home.path(), f.target.path());
    let of = statecraft_home::launch::AttemptIdentity {
        run_id: run.into(),
        attempt,
    };
    of.records_dir(&places)
}

/// The attempt's lease is over: its chain is one that ended long ago.
fn lapse(f: &Fixture, cell: &Cell, run: &str, attempt: u32) {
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

/// The revision and then its receipt, on the host's key alone, with the spec,
/// the branch and the recorded parent. Sent again, it is not registered again.
#[test]
fn via_receipt_is_sent_under_the_attempts_chain() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    let (run, receipt) = accepted(&f);
    let built = outcome(&f)["candidate"].clone();
    let root = f.root();
    let file = receipt.display().to_string();
    let (code, plan) = f.json(&["hosted", "submit", &root, "--receipt", &file, "--plan"]);
    assert_eq!(code, 0, "{plan}");
    assert_eq!(after_mints(&cell).len(), 0);
    let branch = format!("statecraft/{run}/1");
    assert_eq!(plan["plan"]["delegation"]["branch"], branch);

    let (code, answer) = submit(&f, &receipt);
    assert_eq!(code, 0, "{answer}");
    let asked = after_mints(&cell);
    let [registration, intake] = asked.as_slice() else {
        panic!("{asked:?}")
    };
    assert_eq!(registration.path, revisions());
    assert_eq!(intake.path, SUBMISSIONS);
    assert_eq!(presented(registration), presented(intake));
    let oid = |id: &Value| json!({"format": "sha1", "oid": id});
    assert_eq!(
        sent(registration),
        json!({"commit": oid(&built["commit"]), "tree": oid(&built["tree"]),
               "base": oid(&built["parent"]), "spec": SPEC, "branch": branch})
    );
    let field = submission(intake);
    assert_eq!(field["spec"], SPEC);
    assert_eq!(field["revision"], revision_of(registration));
    assert!(field["manifest"].get("spec").is_none() && field.get("via").is_none());
    let digest = statecraft_envelope::hash::Hash::of(presented(intake).as_bytes()).to_hex();
    let under = &answer["submission"]["delegation"];
    assert_eq!(under["chainDigest"], digest);
    for said in [&answer.to_string(), &plan.to_string()] {
        assert!(!said.contains("root.key.sig") && !said.contains(PERSON));
    }

    assert_eq!(submit(&f, &receipt).0, 0);
    assert_eq!(cell.count("POST", &revisions()), 1);
    assert_eq!(cell.count("POST", SUBMISSIONS), 2);
}

/// A lease that has ended, a key that was changed, and the cell's own word each
/// lead to one renewal, and what follows is under the new chain.
#[test]
fn expiry_and_revocation_chain_is_renewed_before_it_is_presented() {
    for case in ["lapsed", "rotated", "told"] {
        let takes = taking(|_| (), later);
        let cell = Cell::start(Box::new(move |_, request, count| {
            if case == "told" && request.path == revisions() && count == 0 {
                return word(404, "delegation-expired");
            }
            takes(request)
        }));
        let f = at_cell(&cell.origin, true);
        let (run, receipt) = accepted(&f);
        match case {
            "lapsed" => lapse(&f, &cell, &run, 1),
            "rotated" => assert_eq!(f.json(&["host", "key", "rotate"]).0, 0),
            _ => {}
        }
        let (code, answer) = submit(&f, &receipt);
        assert_eq!(code, 0, "{case}: {answer}");
        let asked = after_mints(&cell);
        let renewals: Vec<&Request> = asked.iter().filter(|r| r.path == RENEW).collect();
        assert_eq!(renewals.len(), 1, "{case}");
        assert_eq!(
            sent(renewals[0]),
            json!({"attempt": 1, "delegation": DELEGATION, "repository": REPOSITORY, "run": run})
        );
        assert!(renewals[0].header(CHAIN).is_none(), "{case}");
        let [.., registration, intake] = asked.as_slice() else {
            panic!("{case}: {asked:?}")
        };
        let kept = records_of(&f, &run, 1).join("delegation-chain.2");
        let kept = std::fs::read_to_string(kept).unwrap();
        assert_eq!(presented(registration), kept, "{case}");
        assert_eq!(presented(intake), kept, "{case}");
    }
}

/// Section 3.10 rule 2: the word stops the verb under either status.
#[test]
fn expiry_and_revocation_word_stops_a_submission() {
    for status in [403, 404, 503] {
        let takes = taking(|_| (), |_| ());
        let cell = Cell::start(Box::new(move |_, request, _| {
            if request.path == revisions() {
                return word(status, "delegation-revoked");
            }
            takes(request)
        }));
        let f = at_cell(&cell.origin, true);
        let (_, receipt) = accepted(&f);
        let (code, answer) = submit(&f, &receipt);
        assert_eq!(code, 2, "{status}: {answer}");
        assert_eq!(answer["reason"], "delegation-revoked");
        assert!(!answer.to_string().contains("own text"), "{answer}");
        assert_eq!(after_mints(&cell).len(), 1);
    }
}

/// Section 3.7: an earlier attempt registers its own candidate while its block
/// lives, and never by a renewal. A later attempt's commit is not its own.
#[test]
fn via_earlier_attempt_registers_its_own_work_or_none() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    let (run, first) = accepted(&f);
    std::fs::write(f.bin.path().join("session.sh"), "echo more > more.txt\n").unwrap();
    let (again, second) = accepted(&f);
    assert_eq!(again, run);

    let text = std::fs::read_to_string(&second).unwrap();
    let forged = f.bin.path().join("forged.json");
    std::fs::write(
        &forged,
        text.replace(&format!("{run}/2"), &format!("{run}/1")),
    )
    .unwrap();
    let (code, answer) = submit(&f, &forged);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "not-this-attempts-commit");
    assert_eq!(after_mints(&cell).len(), 0);

    assert_eq!(submit(&f, &first).0, 0);
    let registered = after_mints(&cell);
    assert_eq!(
        sent(&registered[0])["branch"],
        format!("statecraft/{run}/1")
    );

    // Sent before, and its lease is over: nothing goes out.
    lapse(&f, &cell, &run, 1);
    let (code, answer) = submit(&f, &first);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-scope");
    assert_eq!(after_mints(&cell).len(), registered.len());
}

/// Section 3.6: a branch the block does not cover is neither pushed nor named.
#[test]
fn branch_outside_prefix_covers_what_is_pushed_and_named() {
    fn prefix(members: &mut Vec<(&str, Cbor)>, text: &str) {
        for (name, value) in members {
            if *name == "branchPrefix" {
                *value = Cbor::Text(text.into());
            }
        }
    }
    let elsewhere: Change = |members| prefix(members, "statecraft/other/");
    let empty: Change = |members| prefix(members, "");
    for (named, said) in [
        (elsewhere, "the block's prefix `statecraft/other/`"),
        (empty, "the block names no branch prefix"),
    ] {
        let takes = taking(named, named);
        let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
        let f = at_cell(&cell.origin, true);
        let (run, receipt) = accepted(&f);
        let root = f.root();
        for (code, answer) in [submit(&f, &receipt), f.json(&["land", "open", &root, &run])] {
            assert_eq!(code, 2, "{answer}");
            assert_eq!(answer["reason"], "branch-outside-prefix");
            assert!(
                answer["detail"].as_str().unwrap().contains(said),
                "{answer}"
            );
        }
        assert_eq!(after_mints(&cell).len(), 0);
    }
}

/// Section 3.7: the base is the recorded parent, whatever the receipt says, and
/// a commit registered before keeps its id under a renewed chain. The plan says
/// both, and what it would refuse.
#[test]
fn via_plan_says_what_is_renewed_and_what_is_registered() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    let (run, receipt) = accepted(&f);
    let parent = outcome(&f)["candidate"]["parent"].clone();
    let text = std::fs::read_to_string(&receipt).unwrap();
    let mut without: Value = serde_json::from_str(&text).unwrap();
    let named = without.pointer_mut("/report/receipt/base").unwrap();
    assert_eq!(*named, parent);
    *named = json!("");
    std::fs::write(&receipt, without.to_string()).unwrap();
    let plan = |receipt: &std::path::Path| {
        let (root, file) = (f.root(), receipt.display().to_string());
        f.json(&["hosted", "submit", &root, "--receipt", &file, "--plan"])
    };
    let said = |answer: &Value| {
        let of = &answer["plan"]["delegation"];
        (of["renewed"].clone(), of["registeredAs"].clone())
    };
    let (code, answer) = plan(&receipt);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(said(&answer), (json!(false), Value::Null));

    // Another verb is at the kept ids.
    let ids = f.home.path().join("executions/revisions.jsonl.lock");
    let held = statecraft_run::lock::try_acquire_file(&ids).unwrap();
    let (code, answer) = submit(&f, &receipt);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "submission-in-progress");
    assert_eq!(after_mints(&cell).len(), 0);
    drop(held);

    let (code, first) = submit(&f, &receipt);
    assert_eq!(code, 0, "{first}");
    let revision = first["submission"]["revision"].clone();
    assert_eq!(sent(&after_mints(&cell)[0])["base"]["oid"], parent);
    lapse(&f, &cell, &run, 1);
    let (code, answer) = plan(&receipt);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(said(&answer), (json!(true), revision));
    assert_eq!(cell.count("POST", RENEW), 0);
    assert_eq!(submit(&f, &receipt).0, 0);
    assert_eq!(cell.count("POST", RENEW), 1);
    assert_eq!(cell.count("POST", &revisions()), 1);
    assert_eq!(cell.count("POST", SUBMISSIONS), 2);

    // A later attempt, and the key is changed: the plan refuses as the verb
    // does, and names the cause.
    std::fs::write(f.bin.path().join("session.sh"), "echo more > more.txt\n").unwrap();
    accepted(&f);
    assert_eq!(f.json(&["host", "key", "rotate"]).0, 0);
    let asked = after_mints(&cell).len();
    for (code, answer) in [plan(&receipt), submit(&f, &receipt)] {
        assert_eq!(code, 2, "{answer}");
        assert_eq!(answer["reason"], "delegation-scope");
        assert!(answer.to_string().contains("key was changed"), "{answer}");
    }
    assert_eq!(after_mints(&cell).len(), asked);
}

/// A delegated run's work is never sent as a person's: not when its record
/// does not read, and not to another cell.
#[test]
fn via_is_not_dropped_for_the_persons_sign_in() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    let (run, receipt) = accepted(&f);
    let (root, file) = (f.root(), receipt.display().to_string());
    let (code, answer) = f.json(&[
        "hosted",
        "submit",
        &root,
        "--receipt",
        &file,
        "--cell",
        "http://127.0.0.1:9",
    ]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-scope");
    // A run this host has no record of.
    let text = std::fs::read_to_string(&receipt).unwrap();
    let other = f.bin.path().join("other.json");
    let bits = "0123456789abcdef".repeat(2);
    std::fs::write(&other, text.replace(&run, &format!("{SPEC}.{bits}"))).unwrap();
    let (code, answer) = submit(&f, &other);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-invalid");
    let records = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    std::fs::write(records, "not a record\n").unwrap();
    let (code, answer) = submit(&f, &receipt);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "chain-unreadable");
    // The directory has two registrations, so its record is not known.
    let link = f.bin.path().join("link");
    std::os::unix::fs::symlink(f.target.path(), &link).unwrap();
    let link = link.display().to_string();
    f.cli(&["project", "register", &link]);
    let out = f.cli(&["hosted", "submit", &root, "--receipt", &file]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("more than one path"), "{out:?}");
    assert_eq!(after_mints(&cell).len(), 0);
}

/// A record of an attempt's own that holds no local path, and the remote every
/// declared record names.
fn answered(f: &Fixture, run: &str, attempt: u32) {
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

fn with_origin(f: &Fixture) {
    let url = "https://github.com/o/r.git";
    git(f.target.path(), &["remote", "add", "origin", url]);
}

fn submit_records(f: &Fixture, more: &[&str]) -> (i32, Value) {
    let root = f.root();
    let mut args = vec!["hosted", "submit-records", &root];
    args.extend(more);
    f.json(&args)
}

/// How many records an answer withholds for `reason`.
fn withheld(answer: &Value, reason: &str) -> u64 {
    let counts = answer["withheld"].as_array().unwrap();
    let of = counts.iter().find(|c| c["reason"] == reason);
    of.map_or(0, |c| c["count"].as_u64().unwrap())
}

/// What each submission carries: its attempts, as the records it declares say.
fn attempts_in(request: &Request) -> Vec<u32> {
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

fn of_path<'a>(asked: &'a [Request], path: &str) -> Vec<&'a Request> {
    asked.iter().filter(|r| r.path == path).collect()
}

/// Two attempts on one base: the base is registered once and names no base,
/// each revision names its own, and each submission holds one attempt's records
/// under that attempt's chain.
#[test]
fn via_records_of_each_attempt_go_under_its_own_chain() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    let (run, _) = accepted(&f);
    answered(&f, &run, 1);
    std::fs::write(f.bin.path().join("session.sh"), "echo more > more.txt\n").unwrap();
    accepted(&f);
    answered(&f, &run, 2);

    // Without the run's name none of it is sent.
    let (code, answer) = submit_records(&f, &[]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["outcome"], "nothing-to-submit");
    assert!(withheld(&answer, "delegated-run") > 3, "{answer}");
    assert_eq!(after_mints(&cell).len(), 0);

    // Two attempts share a base, which is one revision of the three.
    let (code, plan) = submit_records(&f, &["--run", &run, "--plan"]);
    assert_eq!(code, 0, "{plan}");
    assert_eq!(plan["plan"]["revisions"].as_array().unwrap().len(), 3);
    let submissions = plan["plan"]["submissions"].as_array().unwrap();
    assert_eq!(submissions.len(), 4, "{plan}");
    let under = |s: &Value| s["under"]["attempt"] == s["attempt"];
    assert!(submissions.iter().all(under), "{plan}");
    assert_eq!(after_mints(&cell).len(), 0);

    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    let asked = after_mints(&cell);
    let registered = of_path(&asked, &revisions());
    let bodies: Vec<Value> = registered.iter().map(|r| sent(r)).collect();
    let based = |body: &&Value| body.get("base").is_some();
    assert_eq!(bodies.len(), 3, "{bodies:?}");
    assert_eq!(bodies.iter().filter(based).count(), 2);
    // The revisions first.
    assert!(bodies[2].get("base").is_none());
    assert_eq!(bodies[2]["commit"], bodies[0]["base"]);

    let mints: Vec<Request> = cell.requests();
    let mints = of_path(&mints, MINT);
    let submissions = of_path(&asked, SUBMISSIONS);
    assert_eq!(submissions.len(), 4);
    for request in &submissions {
        let [n] = attempts_in(request)[..] else {
            panic!("{:?}", attempts_in(request))
        };
        let own = chain_for(mints[n as usize - 1], |_| ());
        assert_eq!(presented(request), own, "attempt {n}");
        assert_eq!(submission(request)["spec"], SPEC);
    }
    for body in &bodies {
        assert_eq!(body["spec"], SPEC);
        let branch = body["branch"].as_str().unwrap();
        assert!(
            branch.starts_with(&format!("statecraft/{run}/")),
            "{branch}"
        );
    }
    let digests = answer["groups"].as_array().unwrap().iter();
    assert!(
        digests.clone().all(|g| g["chainDigest"].is_string()),
        "{answer}"
    );

    // All of it is at the cell.
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!((code, &answer["outcome"]), (0, &json!("nothing-to-submit")));
    assert_eq!(after_mints(&cell).len(), asked.len());
}

/// "The revision first": an attempt's own records wait for it, and a revision
/// that `hosted submit` registered is not registered again.
#[test]
fn via_own_records_wait_for_the_revision() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    assert_eq!(delegated(&f).0, 0);
    let run = attempts(&f)[0].0.clone();
    answered(&f, &run, 1);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["outcome"], "nothing-to-submit");
    // The answer, and the attempt's record of its session.
    assert_eq!(withheld(&answer, "candidate-not-registered"), 2, "{answer}");
    assert_eq!(after_mints(&cell).len(), 0);

    std::fs::write(f.bin.path().join("suite"), "true").unwrap();
    let out = f.cli(&["accept", &f.root(), &run, "--json"]);
    let receipt = f.bin.path().join("receipt.json");
    std::fs::write(&receipt, &out.stdout).unwrap();
    assert_eq!(submit(&f, &receipt).0, 0);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    let asked = after_mints(&cell);
    // The revision by `hosted submit`, and the base by this verb.
    let bodies: Vec<Value> = of_path(&asked, &revisions())
        .iter()
        .map(|r| sent(r))
        .collect();
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies[0].get("base").is_some() && bodies[1].get("base").is_none());
    let submissions = of_path(&asked, SUBMISSIONS);
    assert_eq!(submissions.len(), 3);

    // Spec 216 section 3.3: the record of the session is sent once, as the
    // launch wrote it, beside the line by which the host's key signed it.
    let lines: Vec<String> = submissions
        .iter()
        .flat_map(|r| {
            let body = String::from_utf8_lossy(&r.body).into_owned();
            body.lines().map(str::to_string).collect::<Vec<_>>()
        })
        .collect();
    let read = |l: &String| serde_json::from_str::<Value>(l).ok();
    let own: Vec<&String> = lines
        .iter()
        .filter(|l| read(l).is_some_and(|v| v["payload"]["subject"] == "attempt-session"))
        .collect();
    let [own] = own[..] else { panic!("{own:?}") };
    let digest = statecraft_hosted::sha256_hex(own.as_bytes());
    let signed = |l: &String| read(l).is_some_and(|v| v["payload_digest"] == json!(digest));
    assert!(lines.iter().any(signed), "{digest}");
}

/// What can no longer go under its chain goes by the person's own sign-in, and
/// carries no chain: an attempt that lapsed and was followed, and every one
/// once the cell has said that the delegation is revoked.
#[test]
fn expiry_and_revocation_leave_the_persons_own_sign_in() {
    for case in ["followed", "revoked", "root-ended", "never-renewed"] {
        let takes = taking(|_| (), |_| ());
        let cell = Cell::start(Box::new(move |_, request, _| {
            if case == "revoked" && request.header(CHAIN).is_some() {
                return word(404, "delegation-revoked");
            }
            // The Root has ended, or the cell has a later attempt whose launch
            // failed on this host.
            if request.path == RENEW && case == "root-ended" {
                return word(403, "delegation-expired");
            }
            if request.path == RENEW && case == "never-renewed" {
                return word(403, "delegation-scope");
            }
            takes(request)
        }));
        let f = at_cell(&cell.origin, true);
        with_origin(&f);
        let (run, _) = accepted(&f);
        if case == "followed" {
            std::fs::write(f.bin.path().join("session.sh"), "echo more > more.txt\n").unwrap();
            accepted(&f);
            lapse(&f, &cell, &run, 1);
        } else {
            let expected = match case {
                "revoked" => "delegation-revoked",
                "root-ended" => "delegation-expired",
                _ => "delegation-scope",
            };
            if case != "revoked" {
                lapse(&f, &cell, &run, 1);
            }
            let (code, answer) = submit_records(&f, &["--run", &run]);
            assert_eq!(code, 2, "{answer}");
            assert_eq!(answer["reason"], expected);
            assert_eq!(after_mints(&cell).len(), 1);
        }
        let before = after_mints(&cell).len();
        let (code, answer) = submit_records(&f, &["--run", &run]);
        assert_eq!(code, 0, "{case}: {answer}");
        let asked = after_mints(&cell)[before..].to_vec();
        let submissions = of_path(&asked, SUBMISSIONS);
        let by_person = |r: &&&Request| r.header(CHAIN).is_none();
        // The acceptance for the candidate, and the session for the base.
        assert_eq!(submissions.iter().filter(by_person).count(), 2, "{case}");
        for request in &asked {
            if request.header(CHAIN).is_some() {
                presented(request);
                continue;
            }
            assert_eq!(bearer(request), Some(format!("Bearer {PERSON}").as_str()));
            assert!(request.header(HOST_REQUEST).is_none());
            if request.path == SUBMISSIONS {
                assert_eq!(attempts_in(request), [1], "{case}");
                assert!(submission(request).get("spec").is_none());
            } else {
                assert!(sent(request).get("branch").is_none());
            }
        }
        assert_eq!(asked.iter().filter(|r| r.path == RENEW).count(), 0);
        // A revision of two attempts is registered once.
        let mut subjects: Vec<String> = of_path(&asked, &revisions())
            .iter()
            .map(|r| format!("{} {}", sent(r)["commit"], sent(r)["base"]))
            .collect();
        let registered = subjects.len();
        subjects.sort();
        subjects.dedup();
        assert_eq!(subjects.len(), registered, "{case}");
        // For each attempt, its candidate's records and its own.
        let expected = if case == "followed" { 4 } else { 2 };
        assert_eq!(submissions.len(), expected, "{case}");
    }
}

/// Spec 123 section 3.6 rule 6 holds under a chain too: a refused submission
/// is a line of the ledger, whichever word refused it.
#[test]
fn via_refused_submission_is_recorded() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| {
        if request.path == SUBMISSIONS {
            return word(403, "delegation-scope");
        }
        takes(request)
    }));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    let (run, _) = accepted(&f);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-scope");
    let groups = answer["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{answer}");
    assert_eq!(groups[0]["outcome"], "refused");
    assert!(groups[0]["responseDigest"].is_string());
    assert!(answer.get("notRecorded").is_none(), "{answer}");
    let ledgers = f.home.path().join("hosted/run-records");
    let kept = std::fs::read_dir(ledgers).unwrap().next().unwrap().unwrap();
    let kept = std::fs::read_to_string(kept.path()).unwrap();
    assert_eq!(kept.lines().count(), 1, "{kept}");
}

/// An attempt that an operator closed has no outcome and never a revision: its
/// own records go under its chain and do not wait for one.
#[test]
fn via_reconciled_attempt_sends_its_own_records() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    assert_eq!(delegated(&f).0, 0);
    let run = attempts(&f)[0].0.clone();
    // The supervisor died before it wrote the outcome.
    let path = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let text = std::fs::read_to_string(&path).unwrap();
    let ended = |e: &Entry| e.kind == Kind::Outcome && e.subject == OUTCOME_SUBJECT;
    let at = f.chain().entries().iter().position(ended).unwrap();
    let before: Vec<&str> = text.lines().take(at).collect();
    std::fs::write(&path, before.join("\n") + "\n").unwrap();
    answered(&f, &run, 1);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    assert!(
        withheld(&answer, "candidate-not-registered") > 0,
        "{answer}"
    );
    assert_eq!(after_mints(&cell).len(), 0);

    let root = f.root();
    let out = f.cli(&[
        "run",
        "reconcile",
        &root,
        &run,
        "1",
        "absent",
        "unrecorded",
        "alice",
        "inspected",
        "it",
    ]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(withheld(&answer, "candidate-not-registered"), 0, "{answer}");
    let asked = after_mints(&cell);
    let submissions = of_path(&asked, SUBMISSIONS);
    assert_eq!(submissions.len(), 1, "{answer}");
    presented(submissions[0]);
}

/// A run with a delegated run's id is never a person's, though its intent names
/// no delegation that reads.
#[test]
fn via_unread_delegation_is_no_persons_run() {
    let cell = Cell::start(Box::new(|_, _, _| cell::json(500, json!({}))));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    f.run();
    let mut chain = f.chain();
    let intent = chain
        .entries()
        .into_iter()
        .find(|e| e.subject == INTENT_SUBJECT);
    let mut entry = intent.unwrap();
    entry.run_id = format!("{SPEC}.{}", "0123456789abcdef".repeat(2));
    entry.detail["delegation"] = json!({"id": 7});
    chain
        .append("fixture/unread", "2027-01-01T00:00:00Z", &entry)
        .unwrap();
    let (code, answer) = submit_records(&f, &["--run", &entry.run_id]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-invalid");
    let (_, plan) = submit_records(&f, &["--plan"]);
    let withheld = plan["plan"]["withheld"].as_array().unwrap();
    let unread = withheld.iter().filter(|w| w["reason"] == "delegated-run");
    assert_eq!(unread.count(), 1, "{plan}");
    assert_eq!(cell.requests().len(), 0);
}

/// A project a loop may take, its default branch pushed to a bare `origin`.
fn looping(origin: &str) -> Fixture {
    let project = json!({
        "commands": ["true", "false"],
        "landing": {"default_branch": "main"},
        "loop": {"max_runs": 5, "wait_seconds": 60, "work_order": {}},
    });
    let f = project_at_cell(Some(project), origin, true);
    let t = f.target.path();
    git(t, &["branch", "-M", "main"]);
    let bare = f.bin.path().join("origin.git");
    git(f.bin.path(), &["init", "--quiet", "--bare", "origin.git"]);
    git(t, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(t, &["push", "--quiet", "origin", "HEAD:refs/heads/main"]);
    f
}

fn loop_run(f: &Fixture, more: &[&str]) -> (i32, Value) {
    let root = f.root();
    let mut args = vec!["loop", "run", &root, "ana"];
    args.extend(more);
    f.json(&args)
}

const UNDER: [&str; 2] = ["--delegation", DELEGATION];

/// Section 3.12: the loop passes its delegation to the run it starts, and its
/// next invocation continues that run.
#[test]
fn delegated_loop_starts_and_continues_its_own_run() {
    let cell = Cell::start(Box::new(|_, request, _| block(request)));
    let f = looping(&cell.origin);
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    let (code, answer) = loop_run(&f, &UNDER);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["stop"]["word"], "operator-required", "{answer}");
    assert_eq!(answer["stop"]["reason"], "not-accepted", "{answer}");
    let delegation = &answer["configuration"]["delegation"];
    assert_eq!(
        *delegation,
        json!({"value": DELEGATION, "layer": "run-choice"})
    );
    let [(run, 1)] = &attempts(&f)[..] else {
        panic!("{:?}", attempts(&f))
    };
    assert_eq!(answer["stop"]["run"], **run);
    assert_eq!(answer["stop"]["spec"], SPEC);
    assert!(run.starts_with(&format!("{SPEC}.")), "{run}");

    let (code, answer) = loop_run(&f, &UNDER);
    assert_eq!((code, &answer["stop"]["run"]), (1, &json!(run)), "{answer}");
    assert_eq!(cell.count("POST", MINT), 1);
    assert_eq!(attempts(&f).len(), 1);

    for wrong in [&["--delegation", "x"][..], &["--delegation"]] {
        let root = f.root();
        let mut args = vec!["loop", "run", &root, "ana"];
        args.extend(wrong);
        assert_eq!(f.cli(&args).status.code(), Some(3));
    }
}

/// Section 3.12 items 2 and 3, at a mint: nothing begins.
#[test]
fn delegated_loop_waits_for_the_lease_or_asks_a_person() {
    for (status, said, stop) in [
        (409, "delegation-lease-held", "waiting"),
        (429, "rate-limited", "waiting"),
        (403, "delegation-revoked", "operator-required"),
    ] {
        let cell = Cell::start(Box::new(move |_, _, _| word(status, said)));
        let f = looping(&cell.origin);
        let (code, answer) = loop_run(&f, &UNDER);
        assert_eq!(code, 1, "{answer}");
        assert_eq!(answer["stop"]["word"], stop, "{answer}");
        assert_eq!(answer["stop"]["reason"], said);
        assert!(!answer.to_string().contains("the cell's own text"));
        assert_eq!(cell.count("POST", MINT), 1);
        nothing_began(&f);
    }
}

/// Item 3: a renewal's word is the reason, now and at the next invocation.
#[test]
fn delegated_loop_names_the_word_that_ended_an_attempt() {
    let cell = Cell::start(Box::new(move |_, request, _| {
        if request.path == MINT {
            cell::json(201, json!({"chain": chain_for(request, half_gone)}))
        } else {
            word(403, "delegation-revoked")
        }
    }));
    let f = looping(&cell.origin);
    std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 120\n").unwrap();
    for _ in 0..2 {
        let (code, answer) = loop_run(&f, &UNDER);
        assert_eq!(code, 1, "{answer}");
        assert_eq!(answer["stop"]["word"], "operator-required", "{answer}");
        assert_eq!(answer["stop"]["reason"], "delegation-revoked");
        assert!(answer.get("nextVerb").is_none(), "{answer}");
    }
    assert_eq!(cell.count("POST", MINT), 1);
    assert_eq!(cell.count("POST", RENEW), 1);
}

/// Item 3 is about the cell's word. A lease that only ran out leaves the
/// delegation, and the stop says how the run goes on.
#[test]
fn delegated_loop_does_not_take_a_lapse_for_an_ended_delegation() {
    // The renewal gives the same block: it is the last.
    let minted = std::sync::Mutex::new(String::new());
    let cell = Cell::start(Box::new(move |_, request, _| {
        let mut chain = minted.lock().unwrap();
        if request.path == MINT {
            *chain = chain_for(request, |members| for_secs(members, 6));
        }
        let status = if request.path == MINT { 201 } else { 200 };
        cell::json(status, json!({"chain": *chain}))
    }));
    let f = looping(&cell.origin);
    std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 120\n").unwrap();
    let (code, answer) = loop_run(&f, &UNDER);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(
        answer["stop"]["reason"], "attempt-not-completed",
        "{answer}"
    );
    assert_eq!(answer["stop"]["detail"], "delegation-expired");
    assert!(
        answer["nextVerb"].is_string() || answer["nextVerb"].is_array(),
        "{answer}"
    );
}

/// Section 5 item 9: an open run of another kind stops the loop, whichever
/// kind the loop is, until that run's Root has ended.
#[test]
fn delegated_loop_stops_on_an_open_run_of_another_kind() {
    let other = "56".repeat(32);
    for (first, then) in [
        (vec![], UNDER.to_vec()),
        (UNDER.to_vec(), vec![]),
        (UNDER.to_vec(), vec!["--delegation", other.as_str()]),
    ] {
        let cell = Cell::start(Box::new(|_, request, _| block(request)));
        let f = looping(&cell.origin);
        let root = f.root();
        let mut args = vec!["run", &root, SPEC];
        args.extend(&first);
        let (code, answer) = f.json(&args);
        assert_eq!(code, 0, "{answer}");
        let open = attempts(&f)[0].0.clone();
        let (code, answer) = loop_run(&f, &then);
        assert_eq!(code, 1, "{answer}");
        assert_eq!(answer["stop"]["word"], "operator-required", "{answer}");
        assert_eq!(answer["stop"]["reason"], "other-run-open");
        assert_eq!(answer["stop"]["detail"], open);
        assert_eq!(attempts(&f).len(), 1);

        // The Root has ended, so the run has: the cell said so, or the chain
        // does by this host's clock.
        if then.is_empty() {
            let kept = f.home.path().join("executions/ended.jsonl");
            let line = json!({"cell": cell.origin, "delegation": DELEGATION,
                              "word": "delegation-expired"});
            std::fs::write(kept, format!("{line}\n")).unwrap();
        } else if !first.is_empty() {
            let file = records_of(&f, &open, 1).join("delegation-chain");
            let chain = std::fs::read_to_string(&file).unwrap();
            let root = Cbor::Map([("notAfter".to_string(), Cbor::Int(1_000))].into());
            let root = B64.encode(cbor::encode(&root));
            std::fs::remove_file(&file).unwrap();
            std::fs::write(file, chain.replacen("root", &root, 1)).unwrap();
        }
        std::fs::write(f.bin.path().join("suite"), "false").unwrap();
        let (_, answer) = loop_run(&f, &then);
        let started = attempts(&f).len() == 2;
        assert_eq!(started, !first.is_empty(), "{answer}");
    }
}

/// A block issued now that ends in `secs` seconds.
fn for_secs(members: &mut Vec<(&str, Cbor)>, secs: i64) {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
    let now = i64::try_from(now).unwrap();
    for (name, value) in members {
        match *name {
            "issuedAt" => *value = Cbor::Int(now),
            "notAfter" => *value = Cbor::Int(now + secs * 1_000),
            _ => {}
        }
    }
}

/// Spec 217 section 3.1: a renewal refused for its rate is asked for again a
/// minute later, and the attempt goes on under the block that comes then.
#[test]
fn rate_limited_renewal_is_asked_for_again_and_the_attempt_completes() {
    let minted = std::sync::Mutex::new(None);
    let renewals = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let times = renewals.clone();
    let cell = Cell::start(Box::new(move |_, request, _| {
        if request.path == MINT {
            *minted.lock().unwrap() = Some(request.clone());
            return cell::json(201, json!({"chain": chain_for(request, half_gone)}));
        }
        let mut times = times.lock().unwrap();
        times.push(std::time::Instant::now());
        if times.len() == 1 {
            return word(429, "rate-limited");
        }
        let mint = minted.lock().unwrap().clone().unwrap();
        cell::json(201, json!({"chain": chain_for(&mint, |_| ())}))
    }));
    let f = at_cell(&cell.origin, true);
    std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 70\n").unwrap();
    let (code, answer) = delegated(&f);
    assert_eq!(code, 0, "{answer}");
    let times = renewals.lock().unwrap();
    assert_eq!(times.len(), 2);
    assert!((times[1] - times[0]).as_secs() >= 59, "{times:?}");
    let detail = outcome(&f);
    assert_eq!(detail["delegation"]["ended"], json!(null), "{detail}");
    let renewed = detail["delegation"]["renewals"].as_array().unwrap();
    assert_eq!(renewed.len(), 1, "{detail}");
}

/// Section 3.1: where the lease ends first, the attempt ends with the last
/// word. That word says nothing of the delegation, so none is kept.
#[test]
fn rate_limited_until_the_lease_ends_is_the_attempts_reason() {
    let cell = Cell::start(Box::new(|_, request, _| {
        if request.path == MINT {
            let chain = chain_for(request, |members| for_secs(members, 6));
            return cell::json(201, json!({"chain": chain}));
        }
        word(429, "rate-limited")
    }));
    let f = at_cell(&cell.origin, true);
    std::fs::write(f.bin.path().join("session.sh"), "/bin/sleep 120\n").unwrap();
    let (code, answer) = delegated(&f);
    assert_ne!(code, 0, "{answer}");
    assert_eq!(cell.count("POST", RENEW), 1);
    let detail = outcome(&f);
    assert_eq!(detail["outcome"], "interrupted", "{detail}");
    assert_eq!(detail["delegation"]["ended"]["reason"], "rate-limited");
    assert!(!ended_file(&f).exists());
}

fn ended_file(f: &Fixture) -> std::path::PathBuf {
    f.home.path().join("executions/ended.jsonl")
}

/// The words kept of delegations, each as its delegation and itself.
fn ended_words(f: &Fixture) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(ended_file(f)).unwrap_or_default();
    text.lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            assert!(line["of"].is_null(), "{line}");
            let text = |key: &str| line[key].as_str().unwrap().to_string();
            (text("delegation"), text("word"))
        })
        .collect()
}

/// A cell whose delegation is revoked once `told` says so: every later request
/// under it has the word, and another delegation is minted as before.
fn revoking(told: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Cell {
    let told = told.clone();
    Cell::start(Box::new(move |_, request, _| {
        let under = || sent(request)["delegation"] == DELEGATION;
        let revoked = told.load(std::sync::atomic::Ordering::SeqCst);
        if request.path == MINT && !(revoked && under()) {
            return block(request);
        }
        if revoked {
            word(403, "delegation-revoked")
        } else {
            cell::json(201, json!({"revision": revision_of(request)}))
        }
    }))
}

fn flag() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    std::sync::Arc::default()
}

fn set(told: &std::sync::atomic::AtomicBool) {
    told.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// The loop, under `more`, stops at `run`, or with `None` starts one.
fn loop_meets(f: &Fixture, more: &[&str], run: Option<&str>) {
    let before = attempts(f).len();
    let (code, answer) = loop_run(f, more);
    if let Some(run) = run {
        assert_eq!(code, 1, "{answer}");
        assert_eq!(answer["stop"]["word"], "operator-required", "{answer}");
        assert_eq!(answer["stop"]["reason"], "other-run-open", "{answer}");
        assert_eq!(answer["stop"]["detail"], run);
    }
    let started = attempts(f).len() - before;
    assert_eq!(started, usize::from(run.is_none()), "{answer}");
}

/// Spec 217 section 3.2, a renewal's word: the supervisor keeps it, and a loop
/// under a new delegation or under none starts a run of its own. The loop under
/// the revoked one stops as before.
#[test]
fn revoked_at_a_renewal_ends_the_run_for_every_other_loop() {
    let other = "56".repeat(32);
    for then in [vec!["--delegation", other.as_str()], vec![]] {
        let cell = Cell::start(Box::new(|_, request, _| {
            if request.path == RENEW {
                return word(404, "delegation-revoked");
            }
            let of_the_first = sent(request)["delegation"] == DELEGATION;
            let change: Change = if of_the_first { half_gone } else { |_| () };
            cell::json(201, json!({"chain": chain_for(request, change)}))
        }));
        let f = looping(&cell.origin);
        let slow = f.bin.path().join("session.sh");
        std::fs::write(&slow, "/bin/sleep 120\n").unwrap();
        assert_ne!(delegated(&f).0, 0);
        assert_eq!(
            ended_words(&f),
            [(DELEGATION.to_string(), "delegation-revoked".to_string())]
        );
        let (_, answer) = loop_run(&f, &UNDER);
        assert_eq!(answer["stop"]["reason"], "delegation-revoked", "{answer}");
        std::fs::remove_file(&slow).unwrap();
        std::fs::write(f.bin.path().join("suite"), "false").unwrap();
        loop_meets(&f, &then, None);
    }
}

/// The same word at a mint: until this host has it the run is open, and after
/// it the run has ended, kept once however often the cell says it.
#[test]
fn revoked_at_a_mint_ends_the_run_once_this_host_has_the_word() {
    let told = flag();
    let cell = revoking(&told);
    let f = looping(&cell.origin);
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    assert_eq!(delegated(&f).0, 0);
    let run = attempts(&f)[0].0.clone();
    set(&told);
    loop_meets(&f, &[], Some(&run));
    for _ in 0..2 {
        let (code, answer) = delegated(&f);
        assert_eq!(code, 2, "{answer}");
        assert_eq!(answer["reason"], "delegation-revoked", "{answer}");
        assert!(!answer.to_string().contains("not kept"), "{answer}");
    }
    assert_eq!(attempts(&f).len(), 1);
    assert_eq!(ended_words(&f).len(), 1);
    loop_meets(&f, &[], None);
}

/// The same word at a registration, for the run's own delegation only.
#[test]
fn revoked_at_a_submission_ends_the_run_of_that_delegation_alone() {
    let told = flag();
    let cell = revoking(&told);
    let f = looping(&cell.origin);
    let (run, receipt) = accepted(&f);
    set(&told);
    let (code, answer) = submit(&f, &receipt);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-revoked", "{answer}");
    assert_eq!(ended_words(&f).len(), 1);

    // The word is another delegation's: this run is open.
    let kept = std::fs::read_to_string(ended_file(&f)).unwrap();
    let others = kept.replace(DELEGATION, &"56".repeat(32));
    std::fs::write(ended_file(&f), others).unwrap();
    loop_meets(&f, &[], Some(&run));
    std::fs::write(ended_file(&f), kept).unwrap();
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    loop_meets(&f, &[], None);
}

/// Section 3.2: a word that cannot be written is reported beside the verb's own
/// answer, and the run stays open. Kept words that do not read start nothing.
#[test]
fn revoked_word_that_is_not_kept_is_reported_and_ends_no_run() {
    use std::os::unix::fs::PermissionsExt;
    let told = flag();
    let cell = revoking(&told);
    let f = looping(&cell.origin);
    assert_eq!(delegated(&f).0, 0);
    let run = attempts(&f)[0].0.clone();
    std::fs::write(ended_file(&f), "").unwrap();
    let sealed = std::fs::Permissions::from_mode(0o400);
    std::fs::set_permissions(ended_file(&f), sealed).unwrap();
    set(&told);
    let (code, answer) = delegated(&f);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "delegation-revoked", "{answer}");
    assert!(
        answer.to_string().contains("is not kept on this host"),
        "{answer}"
    );
    loop_meets(&f, &[], Some(&run));

    std::fs::remove_file(ended_file(&f)).unwrap();
    std::fs::create_dir(ended_file(&f)).unwrap();
    let (code, answer) = loop_run(&f, &[]);
    assert_ne!(code, 0, "{answer}");
    assert_ne!(answer["stop"]["reason"], "other-run-open", "{answer}");
    assert_eq!(attempts(&f).len(), 1);
}

/// Section 3.2, condition 2: an attempt with no outcome may still run, until a
/// person has settled it.
#[test]
fn revoked_run_with_an_attempt_that_has_no_outcome_is_open() {
    let cell = Cell::start(Box::new(|_, request, _| block(request)));
    let f = looping(&cell.origin);
    assert_eq!(delegated(&f).0, 0);
    let run = attempts(&f)[0].0.clone();
    let path = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let text = std::fs::read_to_string(&path).unwrap();
    let ended = |e: &Entry| e.kind == Kind::Outcome && e.subject == OUTCOME_SUBJECT;
    let at = f.chain().entries().iter().position(ended).unwrap();
    let before: Vec<&str> = text.lines().take(at).collect();
    std::fs::write(&path, before.join("\n") + "\n").unwrap();
    let line = json!({"cell": cell.origin, "delegation": DELEGATION, "of": null,
                      "word": "delegation-revoked"});
    std::fs::write(ended_file(&f), format!("{line}\n")).unwrap();
    // The loop is refused before it looks for a spec, and would not pass over
    // the run where such an attempt came up after that.
    let (code, answer) = loop_run(&f, &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["stop"]["reason"], "live-attempt", "{answer}");
    let over = || statecraft_cli::attempt_chain::revoked(f.home.path(), &f.chain(), &run);
    assert_eq!(over(), Ok(false));

    let root = f.root();
    let settle = ["absent", "unverified", "alice", "inspected", "it"];
    let mut args = vec!["run", "reconcile", &root, &run, "1"];
    args.extend(settle);
    let out = f.cli(&args);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(over(), Ok(true));
    std::fs::write(f.bin.path().join("suite"), "false").unwrap();
    loop_meets(&f, &[], None);
}

/// What the cell reads of one request under a chain.
const BODY_MAX: usize = 1 << 20;

/// A record of `bytes` bytes and a little more, of the attempt's own.
fn answered_at_length(f: &Fixture, run: &str, bytes: usize) {
    let mut chain = f.chain();
    let entry = Entry {
        kind: Kind::Evidence,
        run_id: run.into(),
        attempt: 1,
        subject: "question-answer".into(),
        idempotency_key: None,
        detail: json!({"question": "q", "behavior": "x".repeat(bytes)}),
        effect_id: Identity::Absent,
    };
    let id = format!("fixture/{}", chain.records().len());
    chain.append(&id, "2027-01-01T00:00:00Z", &entry).unwrap();
}

/// How many times a request's body holds `what`.
fn holds(request: &Request, what: &str) -> usize {
    String::from_utf8_lossy(&request.body).matches(what).count()
}

/// What one request under a chain cannot carry goes in several, each whole for
/// the cell and under a key of its own, with the segment in the last. A record
/// that no request can carry stays here, and keeps nothing else back.
#[test]
fn via_records_over_the_cells_limit_go_in_several_submissions() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| {
        if request.body.len() > BODY_MAX {
            return word(413, "body-too-large");
        }
        takes(request)
    }));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    let (run, _) = accepted(&f);
    for bytes in [400_000, 400_000, 1_100_000, 400_000, 1_000_000] {
        answered_at_length(&f, &run, bytes);
    }
    let (code, answer) = submit_records(&f, &["--run", &run, "--plan"]);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["plan"]["revisions"].as_array().unwrap().len(), 2);
    assert_eq!(after_mints(&cell).len(), 0);

    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(withheld(&answer, "body-too-large"), 1, "{answer}");
    let asked = after_mints(&cell);
    // Each revision once, however many submissions name it.
    assert_eq!(of_path(&asked, &revisions()).len(), 2);
    let submissions = of_path(&asked, SUBMISSIONS);
    assert!(submissions.len() >= 4, "{}", submissions.len());
    let long = "x".repeat(400_000);
    let mut keys = std::collections::BTreeSet::new();
    let mut sent = 0;
    for (i, request) in submissions.iter().enumerate() {
        assert!(request.body.len() <= BODY_MAX);
        presented(request);
        assert!(keys.insert(request.header("Idempotency-Key").unwrap().to_string()));
        assert!(holds(request, "\"recordHash\"") > 0 || !attempts_in(request).is_empty());
        let segments = holds(request, "\"segmentVersion\"");
        assert_eq!(segments, usize::from(i == submissions.len() - 1));
        sent += holds(request, &long);
    }
    // Three of 400,000 bytes, and two such runs in the one of 1,000,000.
    assert_eq!(sent, 5);

    // Only the one that no request carries is left.
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["outcome"], "nothing-to-submit");
    assert_eq!(after_mints(&cell).len(), asked.len());

    // By the person's own sign-in it goes as any large record does.
    let kept = f.home.path().join("executions/ended.jsonl");
    let line = json!({"cell": cell.origin, "delegation": DELEGATION,
                      "word": "delegation-expired"});
    std::fs::write(kept, format!("{line}\n")).unwrap();
    let (code, answer) = submit_records(&f, &["--run", &run, "--plan"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["plan"]["records"].as_array().unwrap().len(), 1);
}

/// Spec 123 section 3.6 rule 5: a part with no answer, and no segment in it, is
/// the same request at the next invocation, key included, and the parts accepted
/// stay accepted.
#[test]
fn via_part_that_failed_is_sent_again_as_it_was() {
    let takes = taking(|_| (), |_| ());
    let submitted = std::sync::atomic::AtomicUsize::new(0);
    let cell = Cell::start(Box::new(move |_, request, _| {
        let add = usize::from(request.path == SUBMISSIONS);
        let before = submitted.fetch_add(add, std::sync::atomic::Ordering::SeqCst);
        if add == 1 && before == 1 {
            return cell::json(503, json!({}));
        }
        takes(request)
    }));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    let (run, _) = accepted(&f);
    for _ in 0..4 {
        answered_at_length(&f, &run, 600_000);
    }
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 4, "{answer}");
    assert_eq!(answer["groups"].as_array().unwrap().len(), 1, "{answer}");
    let asked = after_mints(&cell);
    let failed = of_path(&asked, SUBMISSIONS)[1].clone();

    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    let again = after_mints(&cell)[asked.len()..].to_vec();
    let key = |r: &Request| r.header("Idempotency-Key").unwrap().to_string();
    // The groups go in the order of their first record still to be sent, so
    // the candidate's may now come before it.
    let same = |r: &&&Request| key(r) == key(&failed) && r.body == failed.body;
    assert_eq!(of_path(&again, SUBMISSIONS).iter().filter(same).count(), 1);
    assert_eq!(of_path(&after_mints(&cell), &revisions()).len(), 2);
}

/// A record that fits by itself, and not beside the segment, when it is the
/// only one left: nothing is sent, and the word says why.
#[test]
fn via_segment_that_fits_beside_no_record_is_refused() {
    let takes = taking(|_| (), |_| ());
    let cell = Cell::start(Box::new(move |_, request, _| takes(request)));
    let f = at_cell(&cell.origin, true);
    with_origin(&f);
    let (run, _) = accepted(&f);
    assert_eq!(submit_records(&f, &["--run", &run]).0, 0);
    // The size of one such record's request with its segment.
    answered_at_length(&f, &run, 1_000_000);
    assert_eq!(submit_records(&f, &["--run", &run]).0, 0);
    let asked = after_mints(&cell);
    let with_segment = of_path(&asked, SUBMISSIONS).last().unwrap().body.len();
    answered_at_length(&f, &run, 1_000_000 + BODY_MAX - with_segment + 200);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "body-too-large");
    assert_eq!(after_mints(&cell).len(), asked.len());

    // Another record carries it.
    answered(&f, &run, 1);
    let (code, answer) = submit_records(&f, &["--run", &run]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["groups"].as_array().unwrap().len(), 2, "{answer}");
}
