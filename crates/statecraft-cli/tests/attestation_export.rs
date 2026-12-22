//! Spec 165: record-only projection and the command that writes it.
#![cfg(unix)]
#[path = "support/hermetic_git.rs"]
mod hermetic_git;
#[path = "support/json_naming.rs"]
mod json_naming;
#[path = "support/provider_token.rs"]
mod provider_token;
#[path = "support/review_fixture.rs"]
mod review_fixture;

use review_fixture::*;
use serde_json::{Value, json};
use statecraft_cli::attestation::{Options, PREDICATE_DOMAIN, project};
use statecraft_run::review;
use std::path::Path;

fn options() -> Options<'static> {
    Options {
        domain: "example.invalid",
        include_unaccepted: false,
        name_repository: false,
    }
}

fn fixture() -> Fixture {
    let f = Fixture::accepted(None);
    let mut verdict = two_findings();
    verdict.findings[0].path = f
        .target
        .path()
        .join("private-finding.rs")
        .display()
        .to_string();
    verdict.findings[0].summary = "private finding explanation".into();
    f.verdict("spec-conformance", verdict);
    f.verdict("code-quality", no_findings());
    let (code, answer) = f.verb(
        &["review", "land"],
        &["private-operator-name", "private operator reason"],
    );
    assert_eq!(code, 0, "{answer}");
    f
}

fn export(f: &Fixture, out: &Path, extra: &[&str]) -> (i32, Value) {
    let root = f.root();
    let out = out.display().to_string();
    let mut args = vec![
        "run",
        "export",
        "--attestation",
        &root,
        RUN,
        "--attempt",
        "1",
        "--out",
        &out,
    ];
    args.extend(extra);
    f.json(&args)
}

fn lines(bytes: &[u8]) -> Vec<Value> {
    assert!(bytes.ends_with(b"\n"));
    bytes
        .split(|b| *b == b'\n')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let value: Value = serde_json::from_slice(s).unwrap();
            let canonical = statecraft_adapter::trajectory::canonical(&value);
            assert_eq!(
                &canonical[..canonical.len() - 1],
                s,
                "keys must be sorted recursively"
            );
            value
        })
        .collect()
}

#[test]
fn attestation_export_subjects_are_the_acceptance_candidate() {
    let f = fixture();
    let chain = f.chain();
    let fold = review::fold(&chain, RUN);
    let acceptance = &fold.acceptance(1).unwrap().detail;
    let documents = lines(&project(&chain, RUN, 1, &options(), &[]).unwrap());
    assert_eq!(documents.len(), 5);
    for (document, kind) in documents.iter().zip([
        "https://slsa.dev/provenance/v1",
        "https://example.invalid/attestation/acceptance/v1",
        "https://example.invalid/attestation/review-verdict/v1",
        "https://example.invalid/attestation/review-verdict/v1",
        "https://example.invalid/attestation/decision/v1",
    ]) {
        assert_eq!(document["_type"], "https://in-toto.io/Statement/v1");
        assert_eq!(document["predicateType"], kind);
        assert_eq!(
            document["subject"],
            json!([
                {"name": "candidate", "digest": {"gitCommit": acceptance.candidate}},
                {"name": "candidate-tree", "digest": {"gitTree": acceptance.tree}},
            ])
        );
        let positions: Vec<_> = document["predicate"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hash| {
                chain
                    .records()
                    .iter()
                    .position(|record| hash == &record.record_hash)
                    .unwrap()
            })
            .collect();
        assert!(!positions.is_empty());
        assert!(positions.windows(2).all(|w| w[0] < w[1]));
    }
    let provenance = &documents[0]["predicate"];
    assert_eq!(
        provenance["buildDefinition"]["externalParameters"]["specId"],
        RUN
    );
    assert!(provenance["buildDefinition"]["externalParameters"]["contractDigest"].is_string());
    assert!(provenance["buildDefinition"]["externalParameters"]["workOrderDigest"].is_string());
    assert_eq!(
        provenance["buildDefinition"]["resolvedDependencies"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(provenance["runDetails"]["metadata"]["startedOn"].is_string());
    assert!(provenance["runDetails"]["metadata"]["finishedOn"].is_string());
    assert_eq!(documents[4]["predicate"]["by"], "operator");
    for hash in documents[4]["predicate"]["verdictsConsidered"]
        .as_array()
        .unwrap()
    {
        assert!(chain.records().iter().any(|r| hash == &r.record_hash));
    }
}

#[test]
fn attestation_export_is_byte_identical_twice() {
    let f = fixture();
    let chain = f.chain();
    assert_eq!(
        project(&chain, RUN, 1, &options(), &[]).unwrap(),
        project(&chain, RUN, 1, &options(), &[]).unwrap()
    );
}

#[test]
fn never_carries_secrets_names_reasons_summaries_or_paths() {
    let f = fixture();
    let bytes = project(
        &f.chain(),
        RUN,
        1,
        &options(),
        &[("provider-token", provider_token::FIXTURE_TOKEN)],
    )
    .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    for forbidden in [
        "private-operator-name",
        "private operator reason",
        "private finding explanation",
        "private-finding.rs",
        provider_token::FIXTURE_TOKEN,
        "judge-session",
        "builder-session",
        "fixture-model",
        "sigstore",
        "dsse",
        "signature",
    ] {
        assert!(!text.to_lowercase().contains(forbidden), "{forbidden}");
    }
    for path in [
        f.home.path(),
        f.target.path(),
        f.operator_home.path(),
        &f.workspace(),
    ] {
        assert!(!text.contains(&path.display().to_string()));
    }
}

#[test]
fn never_carries_a_known_secret_value() {
    let f = fixture();
    let out = f.bin.path().join("never.jsonl");
    let error = project(&f.chain(), RUN, 1, &options(), &[("test-secret-name", RUN)]).unwrap_err();
    assert_eq!(error.reason, "secret-in-export");
    assert!(error.detail.contains("test-secret-name"));
    assert!(!error.detail.contains(RUN));
    assert!(!out.exists());
}

#[test]
fn attestation_export_refuses_unaccepted_without_the_flag() {
    let f = Fixture::new(None);
    f.run();
    let out = f.bin.path().join("out.jsonl");
    let (code, answer) = export(&f, &out, &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "not-accepted");
    let (code, answer) = export(&f, &out, &["--include-unaccepted"]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "no-candidate");
    assert!(!out.exists());
}

#[test]
fn attestation_export_refuses_an_edited_record_naming_its_hash() {
    let f = Fixture::accepted(None);
    let chain = f.chain();
    let hash = chain.records()[0].record_hash.clone();
    let path = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let bytes = std::fs::read(&path).unwrap();
    let mut records: Vec<Value> = bytes
        .split(|b| *b == b'\n')
        .filter(|s| !s.is_empty())
        .map(|s| serde_json::from_slice(s).unwrap())
        .collect();
    records[0]["payload"]["subject"] = json!("edited");
    let mut changed = Vec::new();
    for record in records {
        serde_json::to_writer(&mut changed, &record).unwrap();
        changed.push(b'\n');
    }
    std::fs::write(path, changed).unwrap();
    let out = f.bin.path().join("out.jsonl");
    let (code, answer) = export(&f, &out, &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "chain-does-not-verify");
    assert!(answer["detail"].as_str().unwrap().contains(&hash));
    assert!(!out.exists());
}

#[test]
fn attestation_export_refuses_an_existing_out_and_leaves_it() {
    let f = Fixture::accepted(None);
    let out = f.bin.path().join("out.jsonl");
    std::fs::write(&out, b"keep").unwrap();
    let (code, answer) = export(&f, &out, &[]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "out-exists");
    assert_eq!(std::fs::read(out).unwrap(), b"keep");
    for (path, reason) in [
        (f.bin.path().join("missing/out"), "out-parent-missing"),
        (f.workspace().join("out"), "out-in-workspace"),
    ] {
        let (code, answer) = export(&f, &path, &[]);
        assert_eq!(code, 2, "{answer}");
        assert_eq!(answer["reason"], reason);
        assert!(!path.exists());
    }
}

#[test]
fn attestation_export_verb_writes_unsigned_statements_under_the_named_domain() {
    assert_eq!(PREDICATE_DOMAIN, "statecraft.ing");
    let f = fixture();
    let out = f.bin.path().join("out.jsonl");
    let (code, answer) = export(&f, &out, &[]);
    assert_eq!(code, 0, "{answer}");
    let bytes = std::fs::read(&out).unwrap();
    let mut opts = options();
    opts.domain = PREDICATE_DOMAIN;
    assert_eq!(bytes, project(&f.chain(), RUN, 1, &opts, &[]).unwrap());
    let documents = lines(&bytes);
    let types = [
        "https://slsa.dev/provenance/v1",
        "https://statecraft.ing/attestation/acceptance/v1",
        "https://statecraft.ing/attestation/review-verdict/v1",
        "https://statecraft.ing/attestation/review-verdict/v1",
        "https://statecraft.ing/attestation/decision/v1",
    ];
    assert_eq!(
        documents
            .iter()
            .map(|d| d["predicateType"].as_str().unwrap())
            .collect::<Vec<_>>(),
        types
    );
    let provenance = &documents[0]["predicate"];
    assert_eq!(
        provenance["buildDefinition"]["buildType"],
        "https://statecraft.ing/attestation/build/v1"
    );
    assert_eq!(
        provenance["runDetails"]["builder"]["id"],
        format!(
            "https://statecraft.ing/attestation/builder/statecraft-cli/{}",
            env!("CARGO_PKG_VERSION")
        )
    );
    // Bare Statements: no DSSE envelope and no signature (section 3.4).
    for document in &documents {
        assert_eq!(
            document.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["_type", "predicate", "predicateType", "subject"]
        );
    }
    let exported = &answer["exported"];
    assert_eq!(
        exported["sha256"],
        statecraft_environment::digest::digest_bytes(&bytes)
    );
    assert_eq!(
        exported["statements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["predicateType"].as_str().unwrap())
            .collect::<Vec<_>>(),
        types
    );
}

/// Hold a value to the subset of JSON Schema the published schemas use.
fn conforms(schema: &Value, value: &Value, at: &str) {
    if let Some(words) = schema["enum"].as_array() {
        assert!(words.contains(value), "{at}: {value}");
        return;
    }
    match schema["type"].as_str().unwrap() {
        "string" => assert!(value.is_string(), "{at}: {value}"),
        "integer" => assert!(value.is_u64(), "{at}: {value}"),
        "array" => {
            for item in value.as_array().unwrap() {
                conforms(&schema["items"], item, at);
            }
        }
        "object" => {
            assert_eq!(schema["additionalProperties"], false, "{at}");
            let members = value.as_object().unwrap();
            for name in schema["required"].as_array().into_iter().flatten() {
                assert!(members.contains_key(name.as_str().unwrap()), "{at}: {name}");
            }
            for (name, member) in members {
                let property = &schema["properties"][name];
                assert!(property.is_object(), "{at}: {name} is not in the schema");
                conforms(property, member, &format!("{at}.{name}"));
            }
        }
        other => panic!("{at}: unread schema type {other}"),
    }
}

#[test]
fn attestation_export_predicates_conform_to_their_published_schemas() {
    let schemas = [
        include_str!("../schemas/attestation/acceptance-v1.json"),
        include_str!("../schemas/attestation/review-verdict-v1.json"),
        include_str!("../schemas/attestation/decision-v1.json"),
    ]
    .map(|text| serde_json::from_str::<Value>(text).unwrap());
    let f = fixture();
    let mut chain = f.chain();
    let candidate = review::fold(&chain, RUN)
        .acceptance(1)
        .unwrap()
        .detail
        .candidate
        .clone()
        .unwrap();
    let facts = serde_json::from_value(json!({"number": 23, "head": candidate, "mergeCommit": "merge-id", "repository": "owner/project"})).unwrap();
    review::append(
        &mut chain,
        RUN,
        1,
        review::DELIVERY_SUBJECT,
        "delivery",
        &review::Delivery {
            effect: review::Effect::End,
            state: "merged".into(),
            candidate,
            facts,
        },
        "t",
    )
    .unwrap();
    let mut opts = options();
    opts.domain = PREDICATE_DOMAIN;
    opts.name_repository = true;
    let documents = lines(&project(&chain, RUN, 1, &opts, &[]).unwrap());
    let mut held = std::collections::BTreeSet::new();
    for document in &documents[1..] {
        let id = document["predicateType"].as_str().unwrap();
        let schema = schemas
            .iter()
            .find(|s| s["$id"] == id)
            .unwrap_or_else(|| panic!("no schema for {id}"));
        conforms(schema, &document["predicate"], id);
        held.insert(id);
    }
    assert_eq!(held.len(), schemas.len(), "every schema is exercised");
}

#[test]
fn attestation_export_appends_nothing() {
    let f = fixture();
    let before = f.records();
    let path = statecraft_run::record::chain_path(f.home.path(), f.target.path());
    let original = std::fs::read(&path).unwrap();
    project(&f.chain(), RUN, 1, &options(), &[]).unwrap();
    let out = f.bin.path().join("out.jsonl");
    let (code, answer) = export(&f, &out, &[]);
    assert_eq!(code, 0, "{answer}");
    let unwritten = f.bin.path().join("unwritten.jsonl");
    let (code, answer) = export(&f, &unwritten, &["--name-repository"]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "repository-not-recorded");
    assert!(!unwritten.exists());
    assert_eq!(f.records(), before);
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn attestation_export_names_only_a_recorded_repository_and_delivery() {
    let f = fixture();
    let mut chain = f.chain();
    let mut opts = options();
    opts.name_repository = true;
    assert_eq!(
        project(&chain, RUN, 1, &opts, &[]).unwrap_err().reason,
        "repository-not-recorded"
    );
    let candidate = review::fold(&chain, RUN)
        .acceptance(1)
        .unwrap()
        .detail
        .candidate
        .clone()
        .unwrap();
    let facts = serde_json::from_value(json!({"number": 23, "head": candidate, "mergeCommit": "merge-id", "repository": "owner/project", "url": "https://private.invalid"})).unwrap();
    review::append(
        &mut chain,
        RUN,
        1,
        review::DELIVERY_SUBJECT,
        "delivery",
        &review::Delivery {
            effect: review::Effect::End,
            state: "merged".into(),
            candidate,
            facts,
        },
        "t",
    )
    .unwrap();
    let documents = lines(&project(&chain, RUN, 1, &opts, &[]).unwrap());
    let decision = &documents.last().unwrap()["predicate"];
    assert_eq!(decision["repository"], "owner/project");
    assert_eq!(decision["merge"]["pullRequest"], 23);
    assert_eq!(decision["merge"]["mergeCommit"], "merge-id");
    let bytes = project(&chain, RUN, 1, &options(), &[]).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("owner/project"));
    assert!(!text.contains("private.invalid"));
}

#[test]
fn attestation_export_repository_is_run_scoped_and_merge_is_attempt_scoped() {
    let f = fixture();
    let mut chain = f.chain();
    let facts =
        serde_json::from_value(json!({"repository": "owner/project", "number": 99})).unwrap();
    review::append(
        &mut chain,
        RUN,
        2,
        review::DELIVERY_SUBJECT,
        "delivery",
        &review::Delivery {
            effect: review::Effect::PullRequest,
            state: "done".into(),
            candidate: "other-candidate".into(),
            facts,
        },
        "t",
    )
    .unwrap();
    let mut opts = options();
    opts.name_repository = true;
    let documents = lines(&project(&chain, RUN, 1, &opts, &[]).unwrap());
    let decision = &documents.last().unwrap()["predicate"];
    assert_eq!(decision["repository"], "owner/project");
    assert!(decision.get("merge").is_none());
    assert!(
        decision["records"]
            .as_array()
            .unwrap()
            .contains(&json!(chain.records().last().unwrap().record_hash))
    );
}

#[test]
fn attestation_export_uses_the_acceptance_word_and_current_standings() {
    let f = fixture();
    let mut chain = f.chain();
    let mut acceptance = review::fold(&chain, RUN)
        .acceptance(1)
        .unwrap()
        .detail
        .clone();
    assert!(acceptance.receipt_digest.is_some());
    acceptance.word = "failed".into();
    review::append(
        &mut chain,
        RUN,
        1,
        review::ACCEPTANCE_SUBJECT,
        "acceptance",
        &acceptance,
        "t",
    )
    .unwrap();
    assert_eq!(
        project(&chain, RUN, 1, &options(), &[]).unwrap_err().reason,
        "not-accepted"
    );
    let mut opts = options();
    opts.include_unaccepted = true;
    let documents = lines(&project(&chain, RUN, 1, &opts, &[]).unwrap());
    assert_eq!(documents.len(), 4, "the old decision is no longer in force");
    assert_eq!(documents[1]["predicate"]["word"], "failed");
    for verdict in &documents[2..] {
        assert_eq!(verdict["predicate"]["standing"], "superseded");
    }
}
