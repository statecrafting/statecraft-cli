//! Spec 012: the remote desired-state document a setup profile renders, and
//! the read-only per-field comparison `doctor --remote` makes of it.
//!
//! The host is a fake that answers by path and records every path asked, so
//! no test reaches GitHub. Each negative case of section 3.6 that the library
//! decides has a test here; the usage refusal and the binary's exit are in
//! `statecraft-cli`'s `setup_profile` suite.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_environment::digest::digest_bytes;
use statecraft_environment::manifest::{Manifest, Pins};
use statecraft_home::remote_state::{
    self, Comparison, DesiredState, FieldState, ProfileClaim, RemoteParameters, Rendering,
};
use statecraft_home::setup::{self, Host, HostError, Inputs, Profile, Role};
use statecraft_home::setup_input;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

const TOML: &str = "[meta]\nrequired_version = \"=0.26.0\"\n";
const SLUG: &str = "owner/fixture";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in [
        ("spec-spine.toml", TOML),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.96.0\"\n"),
        ("Cargo.lock", "version = 4\n"),
        // Revision 22 (spec 044): the committed dependency policy.
        ("deny.toml", "[advisories]\n"),
    ] {
        std::fs::write(dir.path().join(rel), text).unwrap();
    }
    for args in [
        &["init", "--quiet"][..],
        &["add", "rust-toolchain.toml", "Cargo.lock", "deny.toml"],
    ] {
        let out = hermetic_git::command()
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
    dir
}

fn manifest() -> Manifest {
    Manifest::new(Pins {
        product: "test".into(),
        spec_spine: "unpinned".into(),
        adapters: Default::default(),
        producer: None,
    })
}

fn plan_with(
    root: &Path,
    manifest: &Manifest,
    block: &BTreeMap<String, serde_json::Value>,
) -> Result<setup::Plan, String> {
    // Revision 41 (spec 141): a pinned owner signer is a prerequisite.
    let mut block = block.clone();
    block
        .entry("governance.owner_signers".to_string())
        .or_insert_with(|| {
            serde_json::json!(["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixtureOwnerKey"])
        });
    let block = &block;
    setup::plan(&Inputs {
        root,
        profile: &Profile::registered(),
        block,
        manifest,
        spec_spine_toml: Some(TOML),
        bound: &setup_input::Bound::with_producer("0.26.0"),
    })
}

fn apply(root: &Path, plan: &setup::Plan, manifest: &mut Manifest) {
    setup::apply(root, plan, manifest, "2026-10-10T00:00:00Z", &mut |p, b| {
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(p, b)
    })
    .unwrap();
    setup::finish(root).unwrap();
}

fn declared() -> BTreeMap<String, serde_json::Value> {
    BTreeMap::from([
        (
            "remote.merge_queue".to_string(),
            serde_json::json!({"required": true, "merge_method": "merge", "build_concurrency": 5, "all_entries_must_pass": true}),
        ),
        (
            "remote.exception_reviewers".to_string(),
            serde_json::json!(["@owner", "@owner/release"]),
        ),
        (
            "remote.custom_properties".to_string(),
            serde_json::json!({"team": "platform"}),
        ),
        (
            "review.code_owners".to_string(),
            serde_json::json!(["@owner"]),
        ),
    ])
}

// ------------------------------------------------------------- the document

#[test]
fn http_status_classification_skips_non_status_prefixes_and_keeps_only_the_status() {
    use statecraft_home::setup::HostError;
    for code in ["401", "403", "502"] {
        let error = setup::classify_gh_failure(&format!(
            "Sending HTTP request with private context\ngh: private response (HTTP {code})"
        ));
        let expected = format!("HTTP {code}");
        match error {
            HostError::Unauthorized(reason) if code != "502" => assert_eq!(reason, expected),
            HostError::Unreachable(reason) if code == "502" => assert_eq!(reason, expected),
            other => panic!("unexpected classification: {other:?}"),
        }
    }
    assert_eq!(
        setup::classify_gh_failure("Sending HTTP request\ngh: missing (HTTP 404)"),
        HostError::NotFound
    );
}

#[test]
fn the_profile_renders_one_canonical_document_the_manifest_records() {
    let dir = project();
    let root = dir.path();
    let mut m = manifest();
    let plan = plan_with(root, &m, &BTreeMap::new()).unwrap();
    // Revision 16 (spec 012) introduced the document; later revisions keep it.
    assert!(plan.revision >= 16, "{}", plan.revision);
    let file = plan
        .files
        .iter()
        .find(|f| f.path == remote_state::PATH)
        .expect("the document is planned");
    assert_eq!(file.role, Role::RemoteState);
    assert!(file.authority_set, "the document is in the authority set");
    apply(root, &plan, &mut m);

    let bytes = std::fs::read(root.join(remote_state::PATH)).unwrap();
    let doc = DesiredState::parse(&bytes).unwrap();
    assert_eq!(doc.canonical(), bytes, "the committed bytes are canonical");
    // Check the emitted ordering independently of canonical() itself.
    let text = std::str::from_utf8(&bytes).unwrap();
    let keys: Vec<_> = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix("  \"")
                .and_then(|rest| rest.split('"').next())
        })
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(
        keys, sorted,
        "the emitted root keys are lexicographically sorted"
    );
    assert!(text.contains("\"profile\": {\n    \"id\":"));
    let obligations = setup::remote_obligations();
    let revision = |n| {
        obligations
            .iter()
            .position(|note| note.starts_with(&format!("revision {n}:")))
            .unwrap()
    };
    for (earlier, later) in [(13, 14), (14, 15), (15, 16)] {
        assert!(
            revision(earlier) < revision(later),
            "revision notes stay chronological"
        );
    }
    assert_eq!(doc.schema, remote_state::SCHEMA);
    assert_eq!(
        doc.profile,
        ProfileClaim {
            id: setup::PROFILE_ID.into(),
            revision: setup::REVISION,
            identity: Profile::registered().identity(),
        }
    );
    // The manifest records its path, digest, profile id, revision and schema.
    let selection = m.project.setup.as_ref().unwrap();
    let record = selection.remote_state.as_ref().unwrap();
    assert_eq!(record.path, remote_state::PATH);
    assert_eq!(record.digest, digest_bytes(&bytes));
    assert_eq!(record.schema, remote_state::SCHEMA);
    assert_eq!(
        (selection.profile.as_str(), selection.revision),
        (setup::PROFILE_ID, setup::REVISION)
    );
    let entry = m.entry(remote_state::PATH).unwrap();
    assert_eq!(entry.digest, digest_bytes(&bytes));
    assert!(
        entry
            .source
            .identity
            .ends_with(&format!("github-actions-rust@{}", setup::REVISION))
    );

    // The policy lists it, and CODEOWNERS coverage includes it.
    let policy: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join(setup::POLICY_PATH)).unwrap()).unwrap();
    assert!(
        policy["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == remote_state::PATH && f["role"] == "remote-state")
    );
    assert!(
        doc.code_owner_review
            .paths
            .contains(&format!("/{}", remote_state::PATH))
    );
    assert!(
        doc.code_owner_review
            .paths
            .contains(&format!("/{}", setup::POLICY_PATH))
    );

    // A repeat plan of the same inputs renders the same bytes.
    let again = plan_with(root, &m, &BTreeMap::new()).unwrap();
    let f = again
        .files
        .iter()
        .find(|f| f.path == remote_state::PATH)
        .unwrap();
    assert_eq!(f.action.word(), "unchanged");
}

#[test]
fn every_field_of_section_3_1_is_present_and_an_omission_is_no_claim() {
    let dir = project();
    let plan = plan_with(dir.path(), &manifest(), &BTreeMap::new()).unwrap();
    let mut m = manifest();
    apply(dir.path(), &plan, &mut m);
    let text = std::fs::read_to_string(dir.path().join(remote_state::PATH)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    for key in [
        "profile",
        "defaultBranch",
        "requiredChecks",
        "extraRequiredJobs",
        "codeOwnerReview",
        "reviewException",
        "workflowToken",
        "secrets",
    ] {
        assert!(v.get(key).is_some(), "{key} is declared");
    }
    // Undeclared, these three are omitted, never defaulted.
    for key in ["mergeQueue", "customProperties"] {
        assert!(v.get(key).is_none(), "{key} is omitted: {text}");
    }
    assert!(v["reviewException"].get("reviewers").is_none());
    assert_eq!(
        v["requiredChecks"],
        serde_json::json!([{"name": "ci-gate", "appId": setup::GATE_APP_ID}])
    );
    assert_eq!(v["workflowToken"]["defaultPermissions"], "read");
    assert_eq!(
        v["secrets"][0]["anyOf"],
        serde_json::json!([setup::PREFERRED_CREDENTIAL, setup::CREDENTIAL])
    );
    assert!(
        !text.contains("value\""),
        "no secret value is ever declared"
    );

    // Declared, they are rendered exactly.
    let dir = project();
    let plan = plan_with(dir.path(), &manifest(), &declared()).unwrap();
    let mut m = manifest();
    apply(dir.path(), &plan, &mut m);
    let doc =
        DesiredState::parse(&std::fs::read(dir.path().join(remote_state::PATH)).unwrap()).unwrap();
    let q = doc.merge_queue.unwrap();
    assert!(q.required);
    assert_eq!(q.merge_method.as_deref(), Some("merge"));
    assert_eq!(q.build_concurrency, Some(5));
    assert_eq!(q.all_entries_must_pass, Some(true));
    assert_eq!(
        doc.review_exception.reviewers.unwrap(),
        vec!["@owner".to_string(), "@owner/release".to_string()]
    );
    assert_eq!(doc.custom_properties.unwrap().values["team"], "platform");
    assert_eq!(
        doc.code_owner_review.owners.unwrap(),
        vec!["@owner".to_string()]
    );
}

#[test]
fn an_invalid_remote_parameter_refuses_the_plan() {
    let dir = project();
    for (key, value, says) in [
        (
            "remote.merge_queue",
            serde_json::json!({"required": true}),
            "merge_method",
        ),
        (
            "remote.merge_queue",
            serde_json::json!({"required": false, "merge_method": "merge"}),
            "only when the queue is required",
        ),
        (
            "remote.merge_queue",
            serde_json::json!({"required": true, "merge_method": "merge", "build_concurrency": 5, "all_entries_must_pass": true, "x": 1}),
            "unknown key `x`",
        ),
        (
            "remote.exception_reviewers",
            serde_json::json!([]),
            "nonempty",
        ),
        (
            "remote.exception_reviewers",
            serde_json::json!(["owner"]),
            "handle",
        ),
        (
            "remote.exception_reviewers",
            serde_json::json!(["@a", "@A"]),
            "twice",
        ),
        (
            "remote.custom_properties",
            serde_json::json!({"team": 1}),
            "string",
        ),
        (
            "remote.custom_properties",
            serde_json::json!({"a b": "x"}),
            "property name",
        ),
        (
            "remote.apply",
            serde_json::json!(true),
            "unknown setup parameter",
        ),
    ] {
        let block = BTreeMap::from([(key.to_string(), value)]);
        let err = plan_with(dir.path(), &manifest(), &block).unwrap_err();
        assert!(err.contains(says), "{key}: {err}");
    }
}

#[test]
fn an_unknown_document_field_or_schema_refuses_the_parse() {
    let doc = render(&RemoteParameters::default());
    let mut v = serde_json::to_value(&doc).unwrap();
    v["applyWith"] = serde_json::json!("terraform");
    let err = DesiredState::parse(v.to_string().as_bytes()).unwrap_err();
    assert!(err.contains("applyWith"), "{err}");
    let mut v = serde_json::to_value(&doc).unwrap();
    v["workflowToken"]["extra"] = serde_json::json!(1);
    assert!(DesiredState::parse(v.to_string().as_bytes()).is_err());
    let mut v = serde_json::to_value(&doc).unwrap();
    v["schema"] = serde_json::json!("statecraft/remote-desired-state/2");
    assert!(
        DesiredState::parse(v.to_string().as_bytes())
            .unwrap_err()
            .contains("schema")
    );
}

// ------------------------------------------------------------ a fake host

/// Answers by exact path; anything unanswered is unreachable. Records each
/// path asked.
struct Fake {
    answers: BTreeMap<String, Result<serde_json::Value, HostError>>,
    asked: RefCell<Vec<String>>,
}

impl Host for Fake {
    fn get(&self, path: &str) -> Result<serde_json::Value, HostError> {
        self.asked.borrow_mut().push(path.to_string());
        self.answers
            .get(path)
            .cloned()
            .unwrap_or_else(|| Err(HostError::Unreachable(format!("no answer for {path}"))))
    }
}

fn b64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.len();
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= n {
                out.push(A[((v >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
        // GitHub wraps its base64 at 60 columns.
        if out.len() % 61 == 60 {
            out.push('\n');
        }
    }
    out
}

fn contents(text: &str) -> serde_json::Value {
    serde_json::json!({"encoding": "base64", "content": b64(text.as_bytes())})
}

fn render(remote: &RemoteParameters) -> DesiredState {
    remote_state::render(&Rendering {
        profile: ProfileClaim {
            id: setup::PROFILE_ID.into(),
            revision: setup::REVISION,
            identity: "f".repeat(64),
        },
        default_branch: "main",
        gate_app_id: setup::GATE_APP_ID,
        approval_app: None,
        extra_jobs: vec![("platform".into(), ".github/workflows/platform.yml".into())],
        governed_paths: vec![
            "/.github/workflows/statecraft-ci.yml".into(),
            format!("/{}", setup::POLICY_PATH),
        ],
        code_owners: &["@owner".to_string()],
        exception_environment: setup::EXCEPTION_ENVIRONMENT,
        credentials: setup::credentials(),
        remote,
    })
}

fn full_remote() -> RemoteParameters {
    RemoteParameters {
        authoring_apps: Some(vec![42]),
        merge_queue: Some(
            remote_state::merge_queue(&serde_json::json!({"required": true, "merge_method": "squash", "build_concurrency": 5, "all_entries_must_pass": true}))
                .unwrap(),
        ),
        exception_reviewers: Some(vec!["@owner".into(), "@owner/release".into()]),
        custom_properties: Some(BTreeMap::from([("team".into(), "platform".into())])),
    }
}

fn r(suffix: &str) -> String {
    format!("repos/{SLUG}{suffix}")
}

/// A host on which every declared field matches, for an organization-owned
/// repository.
fn matching(doc: &DesiredState) -> Fake {
    use serde_json::json;
    let policy = json!({
        "id": doc.profile.id, "revision": doc.profile.revision, "identity": doc.profile.identity,
        "jobs": {"platform": {"required": true, "workflow": ".github/workflows/platform.yml"}},
    });
    let workflow = "jobs:\n  platform:\n    uses: ./.github/workflows/platform.yml\n  ci-gate:\n    needs: [governance, code, platform]\n";
    let codeowners =
        "# governed\n/.github/workflows/statecraft-ci.yml @owner\n/.statecraft/setup/ @owner\n";
    let mut answers = BTreeMap::from([
        (
            r(""),
            Ok(
                json!({"default_branch": "main", "private": false, "owner": {"login": "owner", "type": "Organization"}}),
            ),
        ),
        (
            r(&format!("/contents/{}?ref=main", setup::POLICY_PATH)),
            Ok(contents(&policy.to_string())),
        ),
        (
            r("/contents/.github/workflows/statecraft-ci.yml?ref=main"),
            Ok(contents(workflow)),
        ),
        (
            r("/contents/.github/CODEOWNERS?ref=main"),
            Ok(contents(codeowners)),
        ),
        // No declaration on the default branch: the owner completes a spec.
        (declaration(), Err(HostError::NotFound)),
        (
            r("/branches/main/protection"),
            Ok(json!({
                "required_status_checks": {"contexts": ["ci-gate"], "checks": [{"context": "ci-gate", "app_id": setup::GATE_APP_ID}]},
                "required_pull_request_reviews": {"require_code_owner_reviews": true},
            })),
        ),
        (
            r("/rules/branches/main"),
            Ok(
                json!([{"ruleset_id": 7, "type": "merge_queue", "parameters": {"merge_method": "SQUASH", "max_entries_to_build": 5, "grouping_strategy": "ALLGREEN"}}]),
            ),
        ),
        (
            r(&format!("/environments/{}", setup::EXCEPTION_ENVIRONMENT)),
            Ok(
                json!({"protection_rules": [{"type": "required_reviewers", "prevent_self_review": true, "reviewers": [
                    {"type": "User", "reviewer": {"login": "owner"}},
                    {"type": "Team", "reviewer": {"slug": "release"}},
                ]}]}),
            ),
        ),
        (
            r("/actions/permissions/workflow"),
            Ok(
                json!({"default_workflow_permissions": "read", "can_approve_pull_request_reviews": false}),
            ),
        ),
        (
            "orgs/owner/actions/permissions/workflow".to_string(),
            Ok(
                json!({"default_workflow_permissions": "read", "can_approve_pull_request_reviews": false}),
            ),
        ),
        (
            r(&format!("/actions/secrets/{}", setup::PREFERRED_CREDENTIAL)),
            Err(HostError::NotFound),
        ),
        (
            r(&format!("/actions/secrets/{}", setup::CREDENTIAL)),
            Ok(json!({"name": setup::CREDENTIAL, "created_at": "2026-10-10T00:00:00Z"})),
        ),
        (
            r("/actions/organization-secrets?per_page=100"),
            Ok(json!({"total_count": 0, "secrets": []})),
        ),
        (
            r("/properties/values"),
            Ok(json!([{"property_name": "team", "value": "platform"}])),
        ),
        (
            "orgs/owner/properties/schema".to_string(),
            Ok(json!([{"property_name": "team", "value_type": "string"}])),
        ),
    ]);
    // Spec 169 section 3.5: every ruleset exposes its bypass list by default.
    let ids: Vec<_> = answers[&r("/rules/branches/main")]
        .as_ref()
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|rule| rule["ruleset_id"].as_u64())
        .collect();
    for id in ids {
        answers.insert(
            r(&format!("/rulesets/{id}")),
            Ok(json!({"name": "fixture", "bypass_actors": []})),
        );
    }
    Fake {
        answers,
        asked: RefCell::new(Vec::new()),
    }
}

fn state(c: &Comparison, field: &str) -> FieldState {
    c.fields
        .iter()
        .find(|f| f.field == field)
        .unwrap_or_else(|| panic!("no leaf {field}: {c:#?}"))
        .state
}

fn reason<'a>(c: &'a Comparison, field: &str) -> &'a str {
    &c.fields.iter().find(|f| f.field == field).unwrap().reason
}

// ------------------------------------------------------------ the comparison

#[test]
fn every_declared_leaf_matches_on_a_conforming_host_and_every_call_is_a_read() {
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    for f in &c.fields {
        assert_eq!(f.state, FieldState::Matching, "{}: {}", f.field, f.reason);
        assert!(f.declared);
    }
    assert!(!c.has_findings());
    assert_eq!(c.summary["matching"], c.fields.len());
    for leaf in [
        "profile",
        "defaultBranch",
        "requiredChecks.ci-gate",
        "extraRequiredJobs.platform",
        "codeOwnerReview.required",
        "codeOwnerReview.paths",
        "mergeQueue.required",
        "mergeQueue.mergeMethod",
        "mergeQueue.buildConcurrency",
        "mergeQueue.allEntriesMustPass",
        "reviewException.environment",
        "reviewException.reviewers.@owner",
        "reviewException.reviewers.@owner/release",
        "reviewException.preventSelfReview",
        "reviewException.ownerAct",
        "review.completion",
        "workflowToken.defaultPermissions",
        "workflowToken.canApprovePullRequestReviews",
        "secrets.ANTHROPIC_API_KEY|CLAUDE_CODE_OAUTH_TOKEN",
        "customProperties.team",
    ] {
        assert_eq!(state(&c, leaf), FieldState::Matching, "{leaf}");
    }
    assert!(reason(&c, "workflowToken.defaultPermissions").contains("organization policy"));
    // Read-only: the only reads are of this repository and its organization,
    // and no secret's value is ever asked for: a secret is read by name.
    for path in host.asked.borrow().iter() {
        assert!(
            path.starts_with(&format!("repos/{SLUG}")) || path.starts_with("orgs/owner/"),
            "{path}"
        );
        if path.contains("secrets") {
            assert!(
                path.ends_with(setup::CREDENTIAL)
                    || path.ends_with(setup::PREFERRED_CREDENTIAL)
                    || path.ends_with("organization-secrets?per_page=100"),
                "{path}"
            );
        }
    }
}

#[test]
fn an_omitted_field_is_unverified_and_not_a_finding() {
    let doc = render(&RemoteParameters::default());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    for leaf in [
        "mergeQueue",
        "reviewException.reviewers",
        "customProperties",
        "authoringApps",
    ] {
        let f = c.fields.iter().find(|f| f.field == leaf).unwrap();
        assert_eq!(f.state, FieldState::Unverified, "{leaf}");
        assert!(!f.declared, "{leaf}");
        assert!(f.reason.contains("no claim"), "{leaf}: {}", f.reason);
    }
    assert!(!c.has_findings(), "{c:#?}");
    assert!(!host.asked.borrow().iter().any(|p| p.contains("/rulesets/")));
    // The undeclared reviewers and property are reported as observed extra
    // state, never added to the desired state.
    assert!(
        c.extras
            .iter()
            .any(|e| e.field == "reviewException.reviewers" && e.observed == "@owner")
    );
    assert!(c.extras.iter().any(|e| e.field == "customProperties.team"));
}

#[test]
fn an_unreachable_host_makes_every_field_unavailable() {
    let doc = render(&full_remote());
    let host = Fake {
        answers: BTreeMap::new(),
        asked: RefCell::new(Vec::new()),
    };
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert!(!c.fields.is_empty());
    for f in &c.fields {
        assert_eq!(
            f.state,
            FieldState::Unavailable,
            "{}: {}",
            f.field,
            f.reason
        );
    }
    assert!(c.has_findings());
}

#[test]
fn one_unauthorized_read_leaves_the_others_compared() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/actions/permissions/workflow"),
        Err(HostError::Unauthorized("HTTP 403".into())),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    for leaf in [
        "workflowToken.defaultPermissions",
        "workflowToken.canApprovePullRequestReviews",
    ] {
        assert_eq!(state(&c, leaf), FieldState::Unauthorized, "{leaf}");
    }
    let others = c
        .fields
        .iter()
        .filter(|f| !f.field.starts_with("workflowToken"));
    for f in others {
        assert_eq!(f.state, FieldState::Matching, "{}: {}", f.field, f.reason);
    }
}

#[test]
fn an_absent_secret_name_is_drifted_and_no_value_is_requested() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r(&format!("/actions/secrets/{}", setup::CREDENTIAL)),
        Err(HostError::NotFound),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    let leaf = "secrets.ANTHROPIC_API_KEY|CLAUDE_CODE_OAUTH_TOKEN";
    assert_eq!(state(&c, leaf), FieldState::Drifted);
    assert!(reason(&c, leaf).contains("visible"));

    // An organization secret of an allowed name satisfies it.
    host.answers.insert(
        r("/actions/organization-secrets?per_page=100"),
        Ok(serde_json::json!({"secrets": [{"name": setup::PREFERRED_CREDENTIAL}]})),
    );
    let c = remote_state::compare(Ok(Some(render(&full_remote()))), Some(SLUG), &host);
    assert_eq!(state(&c, leaf), FieldState::Matching);
}

#[test]
fn organization_secret_names_are_compared_across_pages_and_partial_reads_are_unverified() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r(&format!("/actions/secrets/{}", setup::CREDENTIAL)),
        Err(HostError::NotFound),
    );
    let names: Vec<_> = (0..100)
        .map(|i| serde_json::json!({"name": format!("OTHER_{i}")}))
        .collect();
    host.answers.insert(
        r("/actions/organization-secrets?per_page=100"),
        Ok(serde_json::json!({"total_count": 101, "secrets": names})),
    );
    let next = r("/actions/organization-secrets?per_page=100&page=2");
    host.answers.insert(
        next.clone(),
        Ok(serde_json::json!({
            "total_count": 101, "secrets": [{"name": setup::PREFERRED_CREDENTIAL}]
        })),
    );
    let leaf = "secrets.ANTHROPIC_API_KEY|CLAUDE_CODE_OAUTH_TOKEN";
    let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
    assert_eq!(state(&c, leaf), FieldState::Matching);
    assert!(host.asked.borrow().contains(&next));

    host.answers
        .insert(next, Err(HostError::Unauthorized("HTTP 403".into())));
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, leaf), FieldState::Unauthorized);
}

#[test]
fn malformed_unicode_identities_are_findings_instead_of_panics() {
    let dir = project();
    let mut m = manifest();
    let plan = plan_with(dir.path(), &m, &BTreeMap::new()).unwrap();
    apply(dir.path(), &plan, &mut m);
    let path = dir.path().join(remote_state::PATH);
    let mut doc = DesiredState::parse(&std::fs::read(&path).unwrap()).unwrap();
    doc.profile.identity = "a".repeat(11) + "é";
    std::fs::write(&path, doc.canonical()).unwrap();
    assert!(
        remote_state::read_local(dir.path(), &m)
            .unwrap_err()
            .contains("selected profile")
    );
}

#[test]
fn team_reviewers_preserve_an_unreadable_owner_without_hiding_independent_fields() {
    for (answer, expected) in [
        (
            Err(HostError::Unreachable("HTTP 502".into())),
            FieldState::Unavailable,
        ),
        (
            Err(HostError::Unauthorized("HTTP 403".into())),
            FieldState::Unauthorized,
        ),
        (
            Ok(serde_json::json!({"private": false, "owner": {"type": "Organization"}})),
            FieldState::Unverified,
        ),
    ] {
        let doc = render(&full_remote());
        let mut host = matching(&doc);
        host.answers.insert(r(""), answer);
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(
            state(&c, "reviewException.reviewers.@owner/release"),
            expected
        );
        assert_eq!(
            state(&c, "reviewException.reviewers.@owner"),
            FieldState::Matching
        );
        assert_eq!(
            state(&c, "reviewException.preventSelfReview"),
            FieldState::Matching
        );
        assert!(
            !c.extras
                .iter()
                .any(|extra| extra.observed == serde_json::json!("@/release"))
        );
    }
}

#[test]
fn the_contents_fixture_wraps_every_base64_line_at_sixty_columns() {
    let encoded = b64(&[0; 180]);
    assert_eq!(
        encoded.lines().map(str::len).collect::<Vec<_>>(),
        vec![60; 4]
    );
}

#[test]
fn a_feature_absent_from_the_plan_is_unsupported_and_names_the_limitation() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    // A personal private repository: no merge queue, no Environment
    // reviewers, no custom properties.
    host.answers.insert(
        r(""),
        Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": "User"}})),
    );
    host.answers.insert(
        r(&format!("/environments/{}", setup::EXCEPTION_ENVIRONMENT)),
        Ok(serde_json::json!({"protection_rules": []})),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    for leaf in [
        "mergeQueue.required",
        "mergeQueue.mergeMethod",
        "reviewException.reviewers.@owner",
        "reviewException.preventSelfReview",
        "customProperties.team",
    ] {
        assert_eq!(state(&c, leaf), FieldState::Unsupported, "{leaf}");
    }
    assert!(reason(&c, "mergeQueue.required").contains("organization repositories"));
    assert!(reason(&c, "reviewException.reviewers.@owner").contains("public repositories"));
    // Unsupported is neither matching nor drifted, and is still a finding
    // for a declared field.
    assert!(c.has_findings());

    // A ruleset API the plan refuses is unsupported too, not drifted.
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/rules/branches/main"),
        Err(HostError::Unsupported("HTTP 403, a plan limitation".into())),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, "mergeQueue.required"), FieldState::Unsupported);
}

#[test]
fn a_check_of_the_right_name_from_the_wrong_app_is_drifted() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/branches/main/protection"),
        Ok(serde_json::json!({
            "required_status_checks": {"contexts": ["ci-gate", "lint"], "checks": [{"context": "ci-gate", "app_id": 1}, {"context": "lint", "app_id": null}]},
            "required_pull_request_reviews": {"require_code_owner_reviews": true},
        })),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, "requiredChecks.ci-gate"), FieldState::Drifted);
    assert!(reason(&c, "requiredChecks.ci-gate").contains("not bound to app id"));
    // The undeclared required check is observed extra state.
    assert!(
        c.extras
            .iter()
            .any(|e| e.field == "requiredChecks" && e.observed["name"] == "lint")
    );
}

#[test]
fn an_extra_job_needs_both_its_declaration_and_its_aggregation() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/contents/.github/workflows/statecraft-ci.yml?ref=main"),
        Ok(contents(
            "jobs:\n  platform:\n    uses: ./.github/workflows/platform.yml\n  ci-gate:\n    needs: [governance, code]\n",
        )),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, "extraRequiredJobs.platform"), FieldState::Drifted);
    assert!(reason(&c, "extraRequiredJobs.platform").contains("needed by ci-gate: false"));
}

#[test]
fn each_declared_reviewer_is_compared_separately() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r(&format!("/environments/{}", setup::EXCEPTION_ENVIRONMENT)),
        Ok(serde_json::json!({"protection_rules": [{"type": "required_reviewers", "prevent_self_review": false, "reviewers": [
            {"type": "User", "reviewer": {"login": "owner"}},
        ]}]})),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(
        state(&c, "reviewException.reviewers.@owner"),
        FieldState::Matching
    );
    assert_eq!(
        state(&c, "reviewException.reviewers.@owner/release"),
        FieldState::Drifted
    );
    assert_eq!(
        state(&c, "reviewException.preventSelfReview"),
        FieldState::Drifted
    );
    assert_eq!(
        state(&c, "reviewException.environment"),
        FieldState::Matching
    );
}

#[test]
fn a_missing_property_schema_is_distinct_from_a_missing_value() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers
        .insert(r("/properties/values"), Ok(serde_json::json!([])));
    let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
    assert_eq!(state(&c, "customProperties.team"), FieldState::Drifted);
    assert!(reason(&c, "customProperties.team").contains("repository has no value"));

    host.answers.insert(
        "orgs/owner/properties/schema".into(),
        Ok(serde_json::json!([])),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert!(
        reason(&c, "customProperties.team").contains("organization schema defines no property")
    );
}

#[test]
fn codeowners_literals_respect_root_relative_paths_and_nested_directory_names() {
    for (pattern, path, expected) in [
        ("src/docs", "src/docs/file.md", FieldState::Matching),
        ("src/docs/", "src/docs/file.md", FieldState::Matching),
        ("src/docs", "nested/src/docs/file.md", FieldState::Drifted),
        ("apps/", "nested/apps/src/file.rs", FieldState::Matching),
        ("apps", "nested/apps/src/file.rs", FieldState::Matching),
        ("/apps/", "nested/apps/src/file.rs", FieldState::Drifted),
        ("apps/", "apps", FieldState::Drifted),
        ("apps", "apps", FieldState::Matching),
        ("apps/", "myapps/file.rs", FieldState::Drifted),
        ("/docs/*", "docs/nested/file.md", FieldState::Drifted),
        ("/docs/**", "docs/nested/file.md", FieldState::Matching),
    ] {
        let mut doc = render(&full_remote());
        doc.code_owner_review.paths = vec![path.into()];
        let mut host = matching(&doc);
        host.answers.insert(
            r("/contents/.github/CODEOWNERS?ref=main"),
            Ok(contents(&format!("{pattern} @owner\n"))),
        );
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(
            state(&c, "codeOwnerReview.paths"),
            expected,
            "{pattern}: {path}"
        );
    }
}

#[test]
fn codeowners_must_give_every_governed_path_the_declared_owners() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/contents/.github/CODEOWNERS?ref=main"),
        Ok(contents("* @owner\n/.statecraft/ @someone\n")),
    );
    let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
    assert_eq!(state(&c, "codeOwnerReview.paths"), FieldState::Drifted);
    assert!(reason(&c, "codeOwnerReview.paths").contains(setup::POLICY_PATH));

    // A pattern this reader does not evaluate is unverified, not a guess.
    let host = {
        let mut h = matching(&doc);
        h.answers.insert(
            r("/contents/.github/CODEOWNERS?ref=main"),
            Ok(contents("* @owner\n**/*.json @owner\n")),
        );
        h
    };
    let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
    assert_eq!(state(&c, "codeOwnerReview.paths"), FieldState::Unverified);

    // No CODEOWNERS anywhere is drifted; the protection setting is compared
    // independently.
    let mut host = matching(&doc);
    host.answers.insert(
        r("/contents/.github/CODEOWNERS?ref=main"),
        Err(HostError::NotFound),
    );
    for loc in ["CODEOWNERS", "docs/CODEOWNERS"] {
        host.answers.insert(
            r(&format!("/contents/{loc}?ref=main")),
            Err(HostError::NotFound),
        );
    }
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, "codeOwnerReview.paths"), FieldState::Drifted);
    assert_eq!(state(&c, "codeOwnerReview.required"), FieldState::Matching);
}

#[test]
fn a_merge_queue_configured_otherwise_is_drifted_per_leaf() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r("/rules/branches/main"),
        Ok(serde_json::json!([{"type": "merge_queue", "parameters": {"merge_method": "MERGE", "max_entries_to_build": 5, "grouping_strategy": "HEADGREEN"}}])),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, "mergeQueue.required"), FieldState::Matching);
    assert_eq!(
        state(&c, "mergeQueue.buildConcurrency"),
        FieldState::Matching
    );
    assert_eq!(state(&c, "mergeQueue.mergeMethod"), FieldState::Drifted);
    assert_eq!(
        state(&c, "mergeQueue.allEntriesMustPass"),
        FieldState::Drifted
    );
}

#[test]
fn a_document_that_disagrees_with_the_selection_is_a_local_finding_before_any_host() {
    let dir = project();
    let root = dir.path();
    let mut m = manifest();
    let plan = plan_with(root, &m, &BTreeMap::new()).unwrap();
    apply(root, &plan, &mut m);
    assert!(remote_state::read_local(root, &m).unwrap().is_some());

    // The document now claims another profile identity.
    let path = root.join(remote_state::PATH);
    let mut doc = DesiredState::parse(&std::fs::read(&path).unwrap()).unwrap();
    doc.profile.identity = "0".repeat(64);
    std::fs::write(&path, doc.canonical()).unwrap();
    let host = matching(&doc);
    let (results, c) = setup::remote_report(root, &m, &host, None);
    let finding = c.finding.as_deref().expect("a local finding");
    assert!(finding.contains("selected profile"), "{finding}");
    assert!(c.fields.is_empty());
    assert!(c.has_findings());
    assert!(host.asked.borrow().is_empty(), "no host was asked");
    assert_eq!(
        results.required_checks.state,
        setup::ResultState::Unverified
    );

    // Edited bytes the selection did not render are a finding too.
    let mut doc = DesiredState::parse(&std::fs::read(&path).unwrap()).unwrap();
    doc.profile.identity = Profile::registered().identity();
    doc.workflow_token.default_permissions = "write".into();
    std::fs::write(&path, doc.canonical()).unwrap();
    let err = remote_state::read_local(root, &m).unwrap_err();
    assert!(
        err.contains("not the document the selection rendered"),
        "{err}"
    );

    // Absent after the selection rendered it.
    std::fs::remove_file(&path).unwrap();
    assert!(
        remote_state::read_local(root, &m)
            .unwrap_err()
            .contains("absent")
    );
}

#[test]
fn a_selection_from_before_revision_16_has_nothing_to_compare() {
    let dir = project();
    let root = dir.path();
    let mut m = manifest();
    let plan = plan_with(root, &m, &BTreeMap::new()).unwrap();
    apply(root, &plan, &mut m);
    let selection = m.project.setup.as_mut().unwrap();
    selection.revision = 15;
    selection.remote_state = None;
    std::fs::remove_file(root.join(remote_state::PATH)).unwrap();
    assert!(remote_state::read_local(root, &m).unwrap().is_none());
    let host = Fake {
        answers: BTreeMap::new(),
        asked: RefCell::new(Vec::new()),
    };
    let c = remote_state::compare(Ok(None), Some(SLUG), &host);
    assert!(c.note.as_deref().unwrap().contains("revision 16"));
    assert!(!c.has_findings());
    assert!(host.asked.borrow().is_empty());
}

#[test]
fn a_gh_failure_is_classified_from_its_status_and_never_echoes_a_body() {
    use setup::classify_gh_failure as c;
    assert_eq!(c("gh: Not Found (HTTP 404)"), HostError::NotFound);
    assert_eq!(
        c("gh: Resource not accessible by integration (HTTP 403)\n{\"token\":\"ghp_secret\"}"),
        HostError::Unauthorized("HTTP 403".into())
    );
    assert_eq!(
        c(
            "gh: Upgrade to GitHub Pro or make this repository public to enable this feature. (HTTP 403)"
        ),
        HostError::Unsupported("HTTP 403, a plan limitation".into())
    );
    assert_eq!(
        c("gh: Bad credentials (HTTP 401)"),
        HostError::Unauthorized("HTTP 401".into())
    );
    assert_eq!(
        c("gh: Server Error (HTTP 502)"),
        HostError::Unreachable("HTTP 502".into())
    );
    let e = c("error connecting to api.github.com\nAuthorization: token ghp_x");
    assert!(!e.reason().contains("ghp_"), "{e:?}");
}

#[test]
fn without_a_github_origin_every_leaf_is_unverified_and_no_host_is_asked() {
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), None, &host);
    assert!(c.fields.iter().all(|f| f.state == FieldState::Unverified));
    assert!(host.asked.borrow().is_empty());
}
#[test]
fn legacy_remote_results_distinguish_denied_unsupported_and_unanswered_reads() {
    use statecraft_home::setup::{Host, HostError, ResultState};
    struct FailedHost(HostError);
    impl Host for FailedHost {
        fn get(&self, _: &str) -> Result<serde_json::Value, HostError> {
            Err(self.0.clone())
        }
    }
    let dir = project();
    let out = hermetic_git::command()
        .args([
            "remote",
            "add",
            "origin",
            "https://github.com/owner/repo.git",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    for (error, expected) in [
        (
            HostError::Unauthorized("HTTP 403".into()),
            "refused the credential's read authority",
        ),
        (
            HostError::Unsupported("plan limitation".into()),
            "does not support the read",
        ),
        (HostError::Unreachable("HTTP 502".into()), "did not answer"),
    ] {
        let results =
            setup::remote_results(dir.path(), &manifest(), &FailedHost(error), Some("head"));
        for outcome in [
            results.remote_prerequisites,
            results.required_checks,
            results.ci_executed,
            results.ai_review_produced,
        ] {
            assert_eq!(outcome.state, ResultState::Unverified);
            assert!(outcome.detail.contains(expected), "{}", outcome.detail);
        }
    }
}

// ------------------------------------------------ the owner act (spec 141)

const OWNER_ACT: &str = "reviewException.ownerAct";

fn environment() -> String {
    r(&format!("/environments/{}", setup::EXCEPTION_ENVIRONMENT))
}

/// The default branch's policy as [`matching`] answers it, pinning `signers`.
fn pin(host: &mut Fake, doc: &DesiredState, signers: serde_json::Value) {
    let policy = serde_json::json!({
        "id": doc.profile.id, "revision": doc.profile.revision, "identity": doc.profile.identity,
        "jobs": {"platform": {"required": true, "workflow": ".github/workflows/platform.yml"}},
        "parameters": {"ownerSigners": signers},
    });
    host.answers.insert(
        r(&format!("/contents/{}?ref=main", setup::POLICY_PATH)),
        Ok(contents(&policy.to_string())),
    );
}

/// Every exception Environment that asks no one, or lets the author approve.
fn open_environments() -> Vec<(
    &'static str,
    Result<serde_json::Value, HostError>,
    &'static str,
)> {
    use serde_json::json;
    let reviewer = json!([{"type": "User", "reviewer": {"login": "owner"}}]);
    vec![
        ("absent", Err(HostError::NotFound), "does not exist"),
        (
            "no rule at all",
            Ok(json!({"protection_rules": []})),
            "has no required reviewers",
        ),
        (
            "another rule only",
            Ok(json!({"protection_rules": [{"type": "wait_timer", "wait_timer": 5}]})),
            "has no required reviewers",
        ),
        (
            "a rule naming no reviewer",
            Ok(
                json!({"protection_rules": [{"type": "required_reviewers", "prevent_self_review": true, "reviewers": []}]}),
            ),
            "naming no reviewer",
        ),
        (
            "self-review allowed",
            Ok(
                json!({"protection_rules": [{"type": "required_reviewers", "prevent_self_review": false, "reviewers": reviewer}]}),
            ),
            "lets the author approve",
        ),
        (
            "self-review unstated",
            Ok(
                json!({"protection_rules": [{"type": "required_reviewers", "reviewers": reviewer}]}),
            ),
            "lets the author approve",
        ),
    ]
}

/// Spec 141 R-1 and V-1: with no signer pinned in the default branch's
/// policy, an exception Environment that is absent, has no reviewers rule,
/// names no reviewer or lets the author approve is `drifted`, a finding whose
/// reason names the remedy; on every plan, one where required reviewers are
/// `unsupported` included. The existing fields say what they said.
#[test]
fn the_owner_act_fails_open_where_no_signer_is_pinned_and_the_environment_asks_no_one() {
    for (what, answer, why) in open_environments() {
        for signers in [None, Some(serde_json::json!([]))] {
            let doc = render(&full_remote());
            let mut host = matching(&doc);
            if let Some(signers) = signers {
                pin(&mut host, &doc, signers);
            }
            host.answers.insert(environment(), answer.clone());
            let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
            assert_eq!(state(&c, OWNER_ACT), FieldState::Drifted, "{what}");
            let said = reason(&c, OWNER_ACT);
            assert!(said.contains("the owner exception fails open"), "{said}");
            assert!(said.contains("pins no owner signer"), "{what}: {said}");
            assert!(said.contains(why), "{what}: {said}");
            assert!(
                said.ends_with("pin governance.owner_signers"),
                "{what}: {said}"
            );
            assert!(c.has_findings(), "{what}");
            // One read of the Environment serves the old fields and the new.
            assert_eq!(
                host.asked
                    .borrow()
                    .iter()
                    .filter(|p| **p == environment())
                    .count(),
                1,
                "{what}"
            );
        }
    }

    // A private personal repository cannot have required reviewers at all:
    // the reviewers are `unsupported`, and the gate still fails open.
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r(""),
        Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": "User"}})),
    );
    host.answers.insert(
        environment(),
        Ok(serde_json::json!({"protection_rules": []})),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(
        state(&c, "reviewException.preventSelfReview"),
        FieldState::Unsupported
    );
    assert_eq!(state(&c, OWNER_ACT), FieldState::Drifted);

    // A policy absent from the default branch pins no signer.
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers.insert(
        r(&format!("/contents/{}?ref=main", setup::POLICY_PATH)),
        Err(HostError::NotFound),
    );
    host.answers.insert(environment(), Err(HostError::NotFound));
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, OWNER_ACT), FieldState::Drifted);
}

/// Spec 141 R-1 and V-1: with a signer pinned the field is `matching`
/// whatever the Environment asks, because the gate requires the signature;
/// and with none pinned it is `matching` only where the Environment names a
/// reviewer and refuses the author.
#[test]
fn the_owner_act_fails_open_nowhere_a_signer_is_pinned_or_the_environment_asks_another() {
    let key = serde_json::json!(["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixtureOwnerKey"]);
    for (what, answer, _) in open_environments() {
        let doc = render(&full_remote());
        let mut host = matching(&doc);
        pin(&mut host, &doc, key.clone());
        host.answers.insert(environment(), answer);
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(state(&c, OWNER_ACT), FieldState::Matching, "{what}");
        assert!(
            reason(&c, OWNER_ACT).contains("pins an owner signer"),
            "{what}"
        );
    }
    // Pinned, and the Environment cannot even be read: still the signature.
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    pin(&mut host, &doc, key);
    host.answers.insert(
        environment(),
        Err(HostError::Unreachable("HTTP 502".into())),
    );
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, OWNER_ACT), FieldState::Matching);

    // None pinned, and the Environment asks someone who is not the author.
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, OWNER_ACT), FieldState::Matching);
    assert!(reason(&c, OWNER_ACT).contains("asks a reviewer who is not the author"));
    assert!(!c.has_findings());
}

/// Spec 141 R-1 and V-1: a failed read is not a claim. With no signer pinned
/// and an Environment that cannot be read the field is `unavailable` or
/// `unauthorized`, as the existing fields report the same failure; so is a
/// default-branch policy that cannot be read; and with no host to ask it is
/// `unverified` like every other field.
#[test]
fn the_owner_act_fails_open_is_not_said_of_a_failed_read() {
    for (error, expected) in [
        (
            HostError::Unreachable("HTTP 502".into()),
            FieldState::Unavailable,
        ),
        (
            HostError::Unauthorized("HTTP 403".into()),
            FieldState::Unauthorized,
        ),
    ] {
        let doc = render(&full_remote());
        let mut host = matching(&doc);
        host.answers.insert(environment(), Err(error.clone()));
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(state(&c, OWNER_ACT), expected);
        assert_eq!(state(&c, "reviewException.environment"), expected);
        assert!(c.has_findings());

        let doc = render(&full_remote());
        let mut host = matching(&doc);
        host.answers.insert(
            r(&format!("/contents/{}?ref=main", setup::POLICY_PATH)),
            Err(error),
        );
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(state(&c, OWNER_ACT), expected);
        assert_eq!(state(&c, "profile"), expected);
    }
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), None, &host);
    assert_eq!(state(&c, OWNER_ACT), FieldState::Unverified);
    assert!(host.asked.borrow().is_empty());
}

// ------------------------------------- the completion value (spec 166)

const REVIEW_COMPLETION: &str = "review.completion";

fn declaration() -> String {
    r("/contents/.statecraft/environment.json?ref=main")
}

/// A declaration on the default branch whose project block's review is `review`.
fn declare(host: &mut Fake, review: serde_json::Value) {
    let body = serde_json::json!({"project": {"review": review}});
    host.answers
        .insert(declaration(), Ok(contents(&body.to_string())));
}

/// Spec 166 R-6, R-9 and V-1: a declaration of `review` on the default
/// branch is `drifted`, a finding, whose reason says a model's verdict admits
/// a move to complete with no person and repeats section 3.9's list.
#[test]
fn the_review_completion_policy_is_named_drifted() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    declare(&mut host, serde_json::json!({"completion": "review"}));
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, REVIEW_COMPLETION), FieldState::Drifted);
    let said = reason(&c, REVIEW_COMPLETION);
    assert!(
        said.starts_with(
            "a move to complete is admitted by the AI review's verdict with no person asked"
        ),
        "{said}"
    );
    assert!(said.ends_with(remote_state::REVIEW_GIVES_UP), "{said}");
    for item in [
        "**A person.**",
        "**The suite.**",
        "**A deterministic answer.**",
        "**A signed record.**",
        "**What it keeps.**",
    ] {
        assert!(said.contains(item), "{item}: {said}");
    }
    assert!(!said.contains('\u{2014}'));
    assert!(c.has_findings());
    // The other fields are not moved by it.
    for f in c.fields.iter().filter(|f| f.field != REVIEW_COMPLETION) {
        assert_eq!(f.state, FieldState::Matching, "{}: {}", f.field, f.reason);
    }
    assert_eq!(c.summary["drifted"], 1);
    assert_eq!(c.summary["matching"], c.fields.len() - 1);
}

/// Spec 166 R-6: `owner`, `delivery`, no member and no file are `matching`,
/// and none is a finding.
#[test]
fn the_review_completion_policy_is_named_matching_for_owner_delivery_or_none() {
    use serde_json::json;
    for (what, review, observed) in [
        ("owner", Some(json!({"completion": "owner"})), "owner"),
        (
            "delivery",
            Some(json!({"completion": "delivery"})),
            "delivery",
        ),
        ("no member", Some(json!({})), "owner"),
        ("no review block", None, "owner"),
    ] {
        let doc = render(&full_remote());
        let mut host = matching(&doc);
        match review {
            Some(review) => declare(&mut host, review),
            None => {
                host.answers.insert(
                    declaration(),
                    Ok(contents(&json!({"project": {}}).to_string())),
                );
            }
        }
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(state(&c, REVIEW_COMPLETION), FieldState::Matching, "{what}");
        let f = c
            .fields
            .iter()
            .find(|f| f.field == REVIEW_COMPLETION)
            .unwrap();
        assert_eq!(f.observed, Some(json!(observed)), "{what}");
        assert!(!c.has_findings(), "{what}: {c:#?}");
    }
    // No file at all, as the conforming host answers.
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
    assert_eq!(state(&c, REVIEW_COMPLETION), FieldState::Matching);
    assert!(reason(&c, REVIEW_COMPLETION).contains("has no .statecraft/environment.json"));
    assert!(
        host.asked.borrow().contains(&declaration()),
        "the declaration is read on the default branch"
    );
}

/// Spec 166 R-6: a failed read of the declaration is `unavailable` or
/// `unauthorized`, as the existing fields report the same failure, and with
/// no host to ask it is `unverified` like every other field.
#[test]
fn the_review_completion_policy_is_named_unavailable_or_unauthorized() {
    for (error, expected) in [
        (
            HostError::Unreachable("HTTP 502".into()),
            FieldState::Unavailable,
        ),
        (
            HostError::Unauthorized("HTTP 403".into()),
            FieldState::Unauthorized,
        ),
    ] {
        let doc = render(&full_remote());
        let mut host = matching(&doc);
        host.answers.insert(declaration(), Err(error));
        let c = remote_state::compare(Ok(Some(doc)), Some(SLUG), &host);
        assert_eq!(state(&c, REVIEW_COMPLETION), expected);
        assert!(
            reason(&c, REVIEW_COMPLETION).contains("the default branch's declaration"),
            "{}",
            reason(&c, REVIEW_COMPLETION)
        );
        assert!(c.has_findings());
    }
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), None, &host);
    assert_eq!(state(&c, REVIEW_COMPLETION), FieldState::Unverified);
    let at = |name: &str| c.fields.iter().position(|f| f.field == name).unwrap();
    assert_eq!(at(REVIEW_COMPLETION), at(OWNER_ACT) + 1);
    assert!(host.asked.borrow().is_empty());
}

// ------------------------------------------------------------- spec 167

/// The plan names these tests measure against. The product lists none yet
/// (spec 167 section 3.3), so these are the recorded host's.
const PLANS: &[(&str, remote_state::PlanClass)] = &[
    ("free", remote_state::PlanClass::Free),
    ("team", remote_state::PlanClass::Team),
    ("enterprise", remote_state::PlanClass::EnterpriseCloud),
];

/// [`matching`], made a private repository of an organization whose plan
/// reads as `plan` (`None`: the plan member is absent).
fn private_org(doc: &DesiredState, plan: Option<&str>) -> Fake {
    let mut host = matching(doc);
    host.answers.insert(
        r(""),
        Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": "Organization"}})),
    );
    host.answers.insert(
        "orgs/owner".to_string(),
        Ok(match plan {
            Some(name) => serde_json::json!({"login": "owner", "plan": {"name": name}}),
            None => serde_json::json!({"login": "owner"}),
        }),
    );
    host
}

/// Both rule reads refused naming an upgrade, as GitHub Free answers them
/// for a private repository.
fn below_the_floor(host: &mut Fake) {
    for path in ["/branches/main/protection", "/rules/branches/main"] {
        host.answers.insert(
            r(path),
            Err(HostError::Unsupported("HTTP 403, a plan limitation".into())),
        );
    }
}

fn guard(c: &Comparison) -> &remote_state::Guard {
    c.guard
        .as_ref()
        .unwrap_or_else(|| panic!("no guard: {c:#?}"))
}

fn feature(c: &Comparison, name: &str) -> remote_state::Availability {
    guard(c)
        .features
        .iter()
        .find(|f| f.feature == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .state
}

const FEATURES: [&str; 7] = [
    "required-status-checks",
    "pinned-check-source",
    "code-owner-review",
    "exception-environment",
    "environment-required-reviewers",
    "prevent-self-review",
    "merge-queue",
];

/// Spec 167 R-1 and V-1: a public organization repository is `enforced`
/// from the repository read alone, with no plan read; a private one is
/// `enforced` only on a measured Enterprise Cloud plan. Every feature row is
/// reported with its page, and neither is a finding or a note.
#[test]
fn the_guard_tier_is_enforced_for_a_public_repository_and_a_measured_enterprise_plan() {
    use remote_state::{Availability, LearnedFrom, Tier};
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    let g = guard(&c);
    assert_eq!(
        (g.tier, g.learned_from),
        (Tier::Enforced, LearnedFrom::Answers)
    );
    assert!(g.finding.is_none() && g.note.is_none(), "{g:?}");
    assert_eq!(
        g.features
            .iter()
            .map(|f| f.feature.as_str())
            .collect::<Vec<_>>(),
        FEATURES
    );
    for f in &g.features {
        assert_eq!(f.state, Availability::Available, "{}", f.feature);
        assert!(f.documentation.starts_with("/en/"), "{}", f.documentation);
        assert!(!f.consequence.is_empty());
    }
    assert!(!c.has_findings(), "{}", c.render());
    assert!(
        !host
            .asked
            .borrow()
            .iter()
            .any(|p| p == "orgs/owner" || p == "user"),
        "a public repository needs no plan read"
    );
    let json = serde_json::to_value(&c).unwrap();
    assert_eq!(json["guard"]["tier"], "enforced");
    assert_eq!(json["guard"]["learnedFrom"], "answers");
    assert_eq!(json["guard"]["features"][0]["state"], "available");
    // The leaves are spec 012's, unchanged by the block.
    assert_eq!(c.summary["matching"], c.fields.len());

    let host = private_org(&doc, Some("enterprise"));
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    let g = guard(&c);
    assert_eq!(
        (g.tier, g.learned_from),
        (Tier::Enforced, LearnedFrom::Plan)
    );
    assert_eq!(feature(&c, "merge-queue"), Availability::Available);
    assert_eq!(state(&c, "mergeQueue.required"), FieldState::Matching);
    assert!(
        c.render()
            .contains("guard tier enforced (learned from plan)")
    );
}

/// Spec 167 R-1 and V-1: a private organization repository with readable
/// rulesets, no reviewers rule and a measured Team plan is `signature`: a
/// note naming the vacuous Environment, the absent queue and the strictness
/// risk, never a finding of its own.
#[test]
fn the_guard_tier_is_signature_for_a_private_team_repository() {
    use remote_state::{Availability, LearnedFrom, Tier};
    let doc = render(&full_remote());
    let mut host = private_org(&doc, Some("team"));
    host.answers.insert(
        environment(),
        Ok(serde_json::json!({"protection_rules": []})),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    let g = guard(&c);
    assert_eq!(
        (g.tier, g.learned_from),
        (Tier::Signature, LearnedFrom::Plan)
    );
    assert!(g.finding.is_none());
    let note = g.note.as_deref().unwrap();
    for word in ["asks no one", "no merge queue", "strict"] {
        assert!(note.contains(word), "{word}: {note}");
    }
    for (name, want) in FEATURES.iter().zip([
        Availability::Available,
        Availability::Available,
        Availability::Available,
        Availability::Available,
        Availability::Unsupported,
        Availability::Unsupported,
        Availability::Unsupported,
    ]) {
        assert_eq!(feature(&c, name), want, "{name}");
    }
    assert!(c.render().contains("remote     guard note: signature:"));
}

/// Spec 167 R-1 and V-1: a private repository whose ruleset and protection
/// reads are refused naming an upgrade is `report-only`, a finding naming
/// the floor and the remedy, whatever a plan name says and with no plan
/// read; for an organization and for a user alike.
#[test]
fn the_guard_tier_is_report_only_where_the_rule_reads_are_refused_naming_an_upgrade() {
    use remote_state::{Availability, LearnedFrom, Tier};
    for owner in ["Organization", "User"] {
        let doc = render(&full_remote());
        let mut host = private_org(&doc, Some("enterprise"));
        host.answers.insert(
            r(""),
            Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": owner}})),
        );
        below_the_floor(&mut host);
        let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
        let g = guard(&c);
        assert_eq!(
            (g.tier, g.learned_from),
            (Tier::ReportOnly, LearnedFrom::Answers),
            "{owner}"
        );
        let finding = g.finding.as_deref().unwrap();
        assert!(
            finding.contains("floor") && finding.contains("public repository"),
            "{finding}"
        );
        assert!(g.note.is_none());
        for name in FEATURES {
            assert_eq!(
                feature(&c, name),
                Availability::Unsupported,
                "{owner} {name}"
            );
        }
        assert!(c.has_findings());
        assert!(
            c.render()
                .contains("remote     guard finding: report-only:")
        );
        assert!(
            !host
                .asked
                .borrow()
                .iter()
                .any(|p| p == "orgs/owner" || p == "user"),
            "{owner}: the refusal decides before any plan read"
        );
    }
    // One refused read is enough.
    let doc = render(&full_remote());
    let mut host = private_org(&doc, None);
    host.answers.insert(
        r("/branches/main/protection"),
        Err(HostError::Unsupported("HTTP 403, a plan limitation".into())),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    assert_eq!(guard(&c).tier, Tier::ReportOnly);
}

/// Spec 167 R-1, I-1 and V-1: with no answer that decides, the tier is
/// `unknown`, a note naming what could not be read: a plan the credential
/// may not read, a plan member the host does not show, a plan name the
/// product does not list (the product lists none yet), and an unread
/// repository. A required-reviewers rule on a private repository decides
/// nothing.
#[test]
fn the_guard_tier_is_unknown_when_the_plan_cannot_be_read() {
    use remote_state::{Availability, LearnedFrom, Tier};
    let doc = render(&full_remote());
    let unknown = |c: &Comparison, why: &str| {
        let g = guard(c);
        assert_eq!((g.tier, g.learned_from), (Tier::Unknown, LearnedFrom::None));
        assert!(g.finding.is_none());
        let note = g.note.as_deref().unwrap();
        assert!(
            note.starts_with("unknown: ") && note.contains(why),
            "{why}: {note}"
        );
        for name in FEATURES {
            assert_eq!(feature(c, name), Availability::Unverified, "{name}");
        }
    };

    let mut host = private_org(&doc, None);
    host.answers.insert(
        "orgs/owner".to_string(),
        Err(HostError::Unauthorized("HTTP 403".into())),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    unknown(&c, "could not be read");

    let host = private_org(&doc, None);
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    unknown(&c, "not shown");

    // The matching host's Environment has a required-reviewers rule; on a
    // private repository it decides nothing. The product's own table is
    // empty, so a real plan name decides nothing either.
    let host = private_org(&doc, Some("team"));
    let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
    unknown(&c, "not one this product has measured");
    assert!(remote_state::MEASURED_PLANS.is_empty());

    let mut host = private_org(&doc, Some("team"));
    host.answers
        .insert(r(""), Err(HostError::Unreachable("HTTP 502".into())));
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    unknown(&c, "repository could not be read");

    // A personal repository's plan is the authenticated user's, and only
    // when that user owns it.
    let mut host = private_org(&doc, None);
    host.answers.insert(
        r(""),
        Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": "User"}})),
    );
    host.answers.insert(
        "user".to_string(),
        Ok(serde_json::json!({"login": "someone-else", "plan": {"name": "team"}})),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    assert_eq!(guard(&c).tier, Tier::Unknown);
    assert!(
        guard(&c)
            .note
            .as_deref()
            .unwrap()
            .contains("another user's")
    );
    assert_eq!(feature(&c, "merge-queue"), Availability::Unsupported);
    host.answers.insert(
        "user".to_string(),
        Ok(serde_json::json!({"login": "owner", "plan": {"name": "free"}})),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    assert_eq!(
        (guard(&c).tier, guard(&c).learned_from),
        (Tier::ReportOnly, LearnedFrom::Plan)
    );

    // No GitHub origin: no host is asked, and there is no guard block.
    let doc = render(&full_remote());
    let host = matching(&doc);
    let c = remote_state::compare(Ok(Some(doc)), None, &host);
    assert!(c.guard.is_none());
}

const FIXTURE_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixtureOwnerKey";

const QUEUE_LEAVES: [&str; 4] = [
    "mergeQueue.required",
    "mergeQueue.mergeMethod",
    "mergeQueue.buildConcurrency",
    "mergeQueue.allEntriesMustPass",
];

/// Spec 167 R-2 and V-1: on a private organization repository the declared
/// queue leaves are `unsupported` under `signature` and `report-only`,
/// `unverified` under `unknown`, and `drifted` only where the queue is
/// available and missing.
#[test]
fn the_queue_below_enterprise_is_unsupported_unverified_or_drifted_by_tier() {
    let doc = render(&full_remote());

    let host = private_org(&doc, Some("team"));
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    for leaf in QUEUE_LEAVES {
        assert_eq!(state(&c, leaf), FieldState::Unsupported, "{leaf}");
    }
    assert!(reason(&c, "mergeQueue.required").contains("Enterprise Cloud"));

    // Report-only from the protection read alone: rulesets still answer.
    let mut host = private_org(&doc, None);
    host.answers.insert(
        r("/branches/main/protection"),
        Err(HostError::Unsupported("HTTP 403, a plan limitation".into())),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    for leaf in QUEUE_LEAVES {
        assert_eq!(state(&c, leaf), FieldState::Unsupported, "{leaf}");
    }

    let host = private_org(&doc, None);
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    for leaf in QUEUE_LEAVES {
        assert_eq!(state(&c, leaf), FieldState::Unverified, "{leaf}");
    }
    assert!(reason(&c, "mergeQueue.required").contains("unknown"));

    let mut host = private_org(&doc, Some("enterprise"));
    host.answers
        .insert(r("/rules/branches/main"), Ok(serde_json::json!([])));
    let c = remote_state::compare_with_plans(Ok(Some(doc.clone())), Some(SLUG), &host, PLANS);
    for leaf in QUEUE_LEAVES {
        assert_eq!(state(&c, leaf), FieldState::Drifted, "{leaf}");
    }

    // A personal repository keeps spec 012's reason.
    let mut host = matching(&doc);
    host.answers.insert(
        r(""),
        Ok(serde_json::json!({"default_branch": "main", "private": true, "owner": {"login": "owner", "type": "User"}})),
    );
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    assert_eq!(state(&c, "mergeQueue.required"), FieldState::Unsupported);
    assert!(reason(&c, "mergeQueue.required").contains("organization repositories"));
}

/// Spec 167 R-3 and V-1: on a `report-only` repository the owner act is
/// `unsupported`, signer pinned or not, with a reason saying no required
/// check makes the signature binding; above the floor spec 141's states
/// hold.
#[test]
fn the_owner_act_below_the_floor_is_unsupported_signer_or_not() {
    for signers in [Some(serde_json::json!([FIXTURE_KEY])), None] {
        let doc = render(&full_remote());
        let mut host = private_org(&doc, None);
        below_the_floor(&mut host);
        if let Some(s) = &signers {
            pin(&mut host, &doc, s.clone());
        }
        let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
        assert_eq!(
            state(&c, remote_state::OWNER_ACT),
            FieldState::Unsupported,
            "{signers:?}"
        );
        assert!(
            reason(&c, remote_state::OWNER_ACT)
                .contains("no required check makes the owner's signature binding"),
            "{}",
            reason(&c, remote_state::OWNER_ACT)
        );
    }
    // Signature tier with a signer pinned: matching, as spec 141 says.
    let doc = render(&full_remote());
    let mut host = private_org(&doc, Some("team"));
    host.answers.insert(
        environment(),
        Ok(serde_json::json!({"protection_rules": []})),
    );
    pin(&mut host, &doc, serde_json::json!([FIXTURE_KEY]));
    let c = remote_state::compare_with_plans(Ok(Some(doc)), Some(SLUG), &host, PLANS);
    assert_eq!(state(&c, remote_state::OWNER_ACT), FieldState::Matching);
}

/// Spec 169 section 3.5: opt-in policy and desired-state rendering.
#[test]
fn the_approval_app_check_is_a_second_required_check_only_when_declared() {
    use serde_json::json;
    for declared in [false, true] {
        let dir = project();
        let block = if declared {
            BTreeMap::from([
                ("governance.approval_app".into(), json!({"id": u64::MAX})),
                ("remote.authoring_apps".into(), json!([42, 43])),
            ])
        } else {
            BTreeMap::new()
        };
        let plan = plan_with(dir.path(), &manifest(), &block).unwrap();
        let mut m = manifest();
        apply(dir.path(), &plan, &mut m);
        let doc = DesiredState::parse(&std::fs::read(dir.path().join(remote_state::PATH)).unwrap())
            .unwrap();
        let policy: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(setup::POLICY_PATH)).unwrap())
                .unwrap();
        assert_eq!(
            policy["parameters"].get("approvalApp"),
            declared.then_some(&json!({"id": u64::MAX}))
        );
        assert_eq!(doc.required_checks.len(), if declared { 2 } else { 1 });
        assert_eq!(
            serde_json::to_value(&doc.required_checks[0]).unwrap(),
            json!({"name": "ci-gate", "appId": setup::GATE_APP_ID})
        );
        assert_eq!(doc.authoring_apps, declared.then_some(vec![42, 43]));
        assert_eq!(
            serde_json::to_value(&doc).unwrap().get("authoringApps"),
            declared.then_some(&json!([42, 43]))
        );
        if declared {
            assert_eq!(
                serde_json::to_value(&doc.required_checks[1]).unwrap(),
                json!({"name": remote_state::OWNER_ACT_CHECK, "appId": u64::MAX})
            );
        } else {
            let host = matching(&doc);
            let comparison = remote_state::compare(Ok(Some(doc)), None, &host);
            assert!(
                !comparison
                    .fields
                    .iter()
                    .any(|f| f.field == "requiredChecks.statecraft-owner-act")
            );
            assert!(
                comparison
                    .fields
                    .iter()
                    .any(|f| f.field == "authoringApps" && !f.declared)
            );
        }
    }
}

/// Spec 169 sections 3.5 and 3.6: both protection APIs bind the check to its App.
#[test]
fn the_approval_app_check_from_another_app_is_drifted() {
    use serde_json::json;
    let mut doc = render(&full_remote());
    doc.required_checks.push(remote_state::RequiredCheck {
        name: remote_state::OWNER_ACT_CHECK.into(),
        app_id: 42,
    });
    for classic in [false, true] {
        for id in [Some(42), Some(43), None] {
            let mut host = matching(&doc);
            let checks = id.map(|id| json!({"context": remote_state::OWNER_ACT_CHECK, "app_id": id, "integration_id": id})).into_iter().collect::<Vec<_>>();
            if classic {
                host.answers.insert(
                    r("/branches/main/protection"),
                    Ok(json!({"required_status_checks": {"checks": checks}})),
                );
            } else {
                host.answers.insert(r("/rules/branches/main"), Ok(json!([{"ruleset_id": 7, "type": "required_status_checks", "parameters": {"required_status_checks": checks}}])));
            }
            let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
            assert_eq!(
                state(&c, "requiredChecks.statecraft-owner-act"),
                if id == Some(42) {
                    FieldState::Matching
                } else {
                    FieldState::Drifted
                }
            );
        }
    }
}

/// Spec 169 section 3.5: no alternate approval identity forms are admitted.
#[test]
fn the_approval_app_check_refuses_every_other_form() {
    use serde_json::json;
    let dir = project();
    for value in [
        json!(null),
        json!(true),
        json!(42),
        json!([]),
        json!({}),
        json!({"id": 0}),
        json!({"id": -1}),
        json!({"id": "42"}),
        json!({"id": 1.0}),
        json!({"id": 1, "extra": 2}),
    ] {
        let error = plan_with(
            dir.path(),
            &manifest(),
            &BTreeMap::from([("governance.approval_app".into(), value)]),
        )
        .unwrap_err();
        assert!(error.contains("governance.approval_app"), "{error}");
    }
}

/// Spec 169 section 3.5: authoring ids are a bounded, distinct positive list.
#[test]
fn the_approval_app_check_refuses_an_invalid_authoring_app_list() {
    use serde_json::json;
    let dir = project();
    for value in [
        json!(null),
        json!(42),
        json!({}),
        json!([]),
        json!([0]),
        json!([-1]),
        json!(["42"]),
        json!([1.0]),
        json!([true]),
        json!([1, 1]),
        json!((1..=33).collect::<Vec<_>>()),
    ] {
        let error = plan_with(
            dir.path(),
            &manifest(),
            &BTreeMap::from([("remote.authoring_apps".into(), value)]),
        )
        .unwrap_err();
        assert!(error.contains("remote.authoring_apps"), "{error}");
    }
    for value in [json!([u64::MAX]), json!((1..=32).collect::<Vec<_>>())] {
        assert!(
            plan_with(
                dir.path(),
                &manifest(),
                &BTreeMap::from([("remote.authoring_apps".into(), value)])
            )
            .is_ok()
        );
    }
}

/// Spec 169 section 3.5: bypass evidence wins; hidden lists cannot establish absence.
#[test]
fn the_approval_app_check_names_an_authoring_app_bypass_actor_as_drifted() {
    use serde_json::json;
    let mut remote = full_remote();
    remote.authoring_apps = Some(vec![42, 43]);
    let doc = render(&remote);
    for (answer, expected) in [
        (
            json!({"name": "release", "bypass_actors": []}),
            FieldState::Matching,
        ),
        (
            json!({"name": "release", "bypass_actors": [{"actor_type": "Integration", "actor_id": 42}]}),
            FieldState::Drifted,
        ),
        (
            json!({"name": "release", "bypass_actors": [{"actor_type": "Team", "actor_id": 42}]}),
            FieldState::Matching,
        ),
        (json!({"name": "release"}), FieldState::Unverified),
    ] {
        let mut host = matching(&doc);
        host.answers.insert(
            r("/rules/branches/main"),
            Ok(json!([{"ruleset_id": 7}, {"ruleset_id": 8}, {"ruleset_id": 8}])),
        );
        host.answers.insert(r("/rulesets/8"), Ok(answer));
        let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
        assert_eq!(state(&c, "authoringApps.42"), expected);
        assert_eq!(
            state(&c, "authoringApps.43"),
            if expected == FieldState::Unverified {
                expected
            } else {
                FieldState::Matching
            }
        );
        let leaf = c
            .fields
            .iter()
            .find(|f| f.field == "authoringApps.42")
            .unwrap();
        assert!(leaf.declared);
        assert_eq!(leaf.expected, Some(json!({"bypassActor": false})));
        if expected == FieldState::Drifted {
            assert!(leaf.reason.contains("8 (release)"));
        }
        if expected == FieldState::Unverified {
            assert!(leaf.reason.contains("not visible to the credential"));
        }
        // Two Apps are declared and ruleset 8 is listed twice, yet each
        // ruleset's bypass list is asked of the host exactly once.
        for id in [7, 8] {
            assert_eq!(
                host.asked
                    .borrow()
                    .iter()
                    .filter(|p| **p == r(&format!("/rulesets/{id}")))
                    .count(),
                1
            );
        }
    }
    for (error, expected) in [
        (
            HostError::Unauthorized("403".into()),
            FieldState::Unauthorized,
        ),
        (
            HostError::Unreachable("offline".into()),
            FieldState::Unavailable,
        ),
        (
            HostError::Unsupported("plan".into()),
            FieldState::Unsupported,
        ),
    ] {
        for path in ["/rulesets/7", "/rules/branches/main"] {
            let mut host = matching(&doc);
            host.answers.insert(r(path), Err(error.clone()));
            let c = remote_state::compare(Ok(Some(doc.clone())), Some(SLUG), &host);
            assert_eq!(state(&c, "authoringApps.42"), expected);
        }
    }
}

/// Spec 169 section 3.5: no rulesets means no bypass, with ordered declared leaves.
#[test]
fn the_approval_app_check_authoring_apps_match_without_rulesets() {
    let doc = render(&full_remote());
    let mut host = matching(&doc);
    host.answers
        .insert(r("/rules/branches/main"), Ok(serde_json::json!([])));
    for slug in [Some(SLUG), None] {
        let c = remote_state::compare(Ok(Some(doc.clone())), slug, &host);
        assert_eq!(
            state(&c, "authoringApps.42"),
            if slug.is_some() {
                FieldState::Matching
            } else {
                FieldState::Unverified
            }
        );
        let at = |name| c.fields.iter().position(|f| f.field == name).unwrap();
        assert_eq!(at("authoringApps.42"), at("requiredChecks.ci-gate") + 1);
    }
}
