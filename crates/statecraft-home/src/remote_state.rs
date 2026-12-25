//! Remote desired state (spec 012).
//!
//! A setup profile renders one committed, canonical JSON document that
//! declares what the profile expects of the remote repository: required
//! checks, extra required jobs, code-owner review, merge queue, the
//! review-exception Environment and its reviewers, workflow-token defaults,
//! secret names, repository custom properties, and the profile identity
//! (section 3.1). It declares expectations only: it is not an apply plan,
//! not proof of remote configuration, and not authority to change a
//! repository.
//!
//! `doctor --remote` reads the document and compares each leaf with
//! read-only host operations (sections 3.2 and 3.3), in
//! [`compare`]. Nothing here writes remote state or reads a secret value.

use crate::setup::{Host, HostError};
use serde::{Deserialize, Serialize};
use spec_spine_core::types::yaml::{self, YamlValue};
use std::collections::{BTreeMap, BTreeSet};

/// The document's schema version.
pub const SCHEMA: &str = "statecraft/remote-desired-state/1";
/// Where the profile renders it.
pub const PATH: &str = ".statecraft/setup/github-actions-rust.remote.json";
/// The aggregate job that requires each declared extra job.
pub const AGGREGATE: &str = "ci-gate";
/// Approval courier required check (spec 169 section 3.5).
pub const OWNER_ACT_CHECK: &str = "statecraft-owner-act";
/// The visibility classes a required secret may be satisfied from.
pub const SECRET_VISIBILITY: [&str; 2] = ["repository", "organization"];

/// The desired-state document. Unknown fields refuse a parse; an omitted
/// optional field is no claim, never a default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DesiredState {
    /// Apps forbidden to bypass default-branch rulesets (spec 169 section 3.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authoring_apps: Option<Vec<u64>>,
    /// [`SCHEMA`].
    pub schema: String,
    /// The profile that rendered it.
    pub profile: ProfileClaim,
    /// The branch the rules target.
    pub default_branch: String,
    /// Each required status check and the App that must report it.
    pub required_checks: Vec<RequiredCheck>,
    /// Every declared `ci.extra_required_jobs` entry and its aggregation.
    pub extra_required_jobs: ExtraJobs,
    /// Code-owner review and the governed paths `CODEOWNERS` must cover.
    pub code_owner_review: CodeOwnerReview,
    /// The merge queue, when the project declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_queue: Option<MergeQueue>,
    /// The review-exception Environment.
    pub review_exception: ReviewException,
    /// The workflow token's defaults.
    pub workflow_token: WorkflowToken,
    /// Required secrets, by name only.
    pub secrets: Vec<SecretRequirement>,
    /// Repository custom properties, when the project declares any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_properties: Option<CustomProperties>,
}

/// The rendering profile's identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileClaim {
    /// Profile id.
    pub id: String,
    /// Profile revision.
    pub revision: u32,
    /// Profile content identity.
    pub identity: String,
}

/// One required status check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequiredCheck {
    /// The check's context name.
    pub name: String,
    /// The GitHub App that must report it.
    pub app_id: u64,
}

/// The declared extra required jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtraJobs {
    /// The job whose result requires each of them.
    pub aggregate: String,
    /// Each job and the reusable workflow it calls.
    pub jobs: Vec<ExtraJob>,
}

/// One declared extra required job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtraJob {
    /// The job id.
    pub job: String,
    /// The reusable workflow.
    pub workflow: String,
}

/// Code-owner review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeOwnerReview {
    /// Whether the default branch requires it.
    pub required: bool,
    /// The governed paths `CODEOWNERS` must name owners for.
    pub paths: Vec<String>,
    /// The owners each path must name, when the project declares them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owners: Option<Vec<String>>,
}

/// The merge queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MergeQueue {
    /// Whether the default branch requires one.
    pub required: bool,
    /// `merge`, `squash` or `rebase`, when required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_method: Option<String>,
    /// The most entries built at once, when required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_concurrency: Option<u64>,
    /// Whether every queued entry must pass, when required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_entries_must_pass: Option<bool>,
}

/// The review-exception Environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewException {
    /// The Environment's name.
    pub environment: String,
    /// The required reviewers, when the project declares them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewers: Option<Vec<String>>,
    /// Whether a deployment's author may not approve it.
    pub prevent_self_review: bool,
}

/// The workflow token's defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowToken {
    /// `read` or `write`.
    pub default_permissions: String,
    /// Whether Actions may create or approve pull requests.
    pub can_approve_pull_request_reviews: bool,
}

/// One required secret: satisfied by any one of its names, visible in an
/// allowed class. Never a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretRequirement {
    /// The names, any one of which satisfies it.
    pub any_of: Vec<String>,
    /// The visibility classes that satisfy it.
    pub visibility: Vec<String>,
}

/// Repository custom properties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomProperties {
    /// Who defines the property schema: always `organization` on GitHub.
    pub schema_owner: String,
    /// Each property's exact repository value.
    pub values: BTreeMap<String, String>,
}

impl DesiredState {
    /// Parse a document. Unknown fields and a foreign schema refuse.
    pub fn parse(bytes: &[u8]) -> Result<DesiredState, String> {
        let doc: DesiredState = serde_json::from_slice(bytes)
            .map_err(|e| format!("{PATH} is not a desired-state document: {e}"))?;
        if doc.schema != SCHEMA {
            return Err(format!(
                "{PATH} declares schema `{}`; this product reads `{SCHEMA}`",
                doc.schema
            ));
        }
        Ok(doc)
    }

    /// The canonical bytes: keys sorted, two-space indentation, a final
    /// newline.
    pub fn canonical(&self) -> Vec<u8> {
        let mut value = serde_json::to_value(self).expect("serializable");
        value.sort_all_objects();
        let mut text = serde_json::to_string_pretty(&value).expect("serializable");
        text.push('\n');
        text.into_bytes()
    }
}

/// What the project declares under `remote.*` (spec 012 section 3.1). Each
/// is optional: an omitted one is no claim.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteParameters {
    /// `remote.authoring_apps` (spec 169 section 3.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authoring_apps: Option<Vec<u64>>,
    /// `remote.merge_queue`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_queue: Option<MergeQueue>,
    /// `remote.exception_reviewers`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception_reviewers: Option<Vec<String>>,
    /// `remote.custom_properties`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_properties: Option<BTreeMap<String, String>>,
}

/// Validate distinct positive App ids, bounded to 32 (spec 169 section 3.5).
pub fn authoring_apps(value: &serde_json::Value) -> Result<Vec<u64>, String> {
    let invalid = || {
        "remote.authoring_apps must be a list of 1 to 32 distinct positive integer App ids"
            .to_string()
    };
    let list = value
        .as_array()
        .filter(|v| (1..=32).contains(&v.len()))
        .ok_or_else(invalid)?;
    let mut seen = BTreeSet::new();
    list.iter()
        .map(|v| {
            v.as_u64()
                .filter(|id| *id > 0 && seen.insert(*id))
                .ok_or_else(invalid)
        })
        .collect()
}

fn handle(key: &str, v: &str) -> Result<String, String> {
    let body = v.strip_prefix('@').unwrap_or("");
    let ok = !body.is_empty()
        && body.split('/').count() <= 2
        && body.split('/').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        });
    if ok {
        Ok(v.to_string())
    } else {
        Err(format!(
            "{key} entry `{v}` is not an @user or @org/team handle"
        ))
    }
}

/// Validate `remote.merge_queue`: `{"required": false}`, or `required` true
/// with exactly `merge_method`, `build_concurrency` and
/// `all_entries_must_pass`.
pub fn merge_queue(value: &serde_json::Value) -> Result<MergeQueue, String> {
    const KEY: &str = "remote.merge_queue";
    let obj = value
        .as_object()
        .ok_or_else(|| format!("{KEY} must be an object"))?;
    let required = obj
        .get("required")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| format!("{KEY}.required must be true or false"))?;
    let allowed: &[&str] = if required {
        &[
            "required",
            "merge_method",
            "build_concurrency",
            "all_entries_must_pass",
        ]
    } else {
        &["required"]
    };
    if let Some(other) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(if required {
            format!("{KEY}: unknown key `{other}`")
        } else {
            format!("{KEY}: `{other}` is declared only when the queue is required")
        });
    }
    if !required {
        return Ok(MergeQueue {
            required,
            merge_method: None,
            build_concurrency: None,
            all_entries_must_pass: None,
        });
    }
    let method = obj
        .get("merge_method")
        .and_then(|v| v.as_str())
        .filter(|m| ["merge", "squash", "rebase"].contains(m))
        .ok_or_else(|| format!("{KEY}.merge_method must be merge, squash or rebase"))?;
    let concurrency = obj
        .get("build_concurrency")
        .and_then(|v| v.as_u64())
        .filter(|n| (1..=100).contains(n))
        .ok_or_else(|| format!("{KEY}.build_concurrency must be an integer in 1..=100"))?;
    let all = obj
        .get("all_entries_must_pass")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| format!("{KEY}.all_entries_must_pass must be true or false"))?;
    Ok(MergeQueue {
        required,
        merge_method: Some(method.to_string()),
        build_concurrency: Some(concurrency),
        all_entries_must_pass: Some(all),
    })
}

/// Validate `remote.exception_reviewers`: a nonempty list of distinct
/// handles.
pub fn exception_reviewers(value: &serde_json::Value) -> Result<Vec<String>, String> {
    const KEY: &str = "remote.exception_reviewers";
    let list = value
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or_else(|| format!("{KEY} must be a nonempty list of handles"))?;
    let mut out: Vec<String> = Vec::new();
    for item in list {
        let v = item
            .as_str()
            .ok_or_else(|| format!("{KEY} entries must be strings"))?;
        let h = handle(KEY, v)?;
        if out.iter().any(|o| o.eq_ignore_ascii_case(&h)) {
            return Err(format!("{KEY}: `{v}` is declared twice"));
        }
        out.push(h);
    }
    Ok(out)
}

/// Validate `remote.custom_properties`: a nonempty object of property name
/// to exact string value.
pub fn custom_properties(value: &serde_json::Value) -> Result<BTreeMap<String, String>, String> {
    const KEY: &str = "remote.custom_properties";
    let obj = value
        .as_object()
        .filter(|o| !o.is_empty())
        .ok_or_else(|| format!("{KEY} must be a nonempty object of name to string value"))?;
    let mut out = BTreeMap::new();
    for (name, v) in obj {
        let name_ok = (1..=75).contains(&name.len())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '$' | '#'));
        if !name_ok {
            return Err(format!("{KEY}: `{name}` is not a custom property name"));
        }
        let v = v
            .as_str()
            .ok_or_else(|| format!("{KEY}.{name} must be a string"))?;
        out.insert(name.clone(), v.to_string());
    }
    Ok(out)
}

/// Everything the profile supplies to render the document.
pub struct Rendering<'a> {
    /// The profile's id, revision and identity.
    pub profile: ProfileClaim,
    /// The branch the rules target.
    pub default_branch: &'a str,
    /// The App that must report `ci-gate`.
    pub gate_app_id: u64,
    /// Optional approval check source (spec 169 section 3.5).
    pub approval_app: Option<u64>,
    /// The declared extra jobs, as `(job, workflow)`.
    pub extra_jobs: Vec<(String, String)>,
    /// The governed paths `CODEOWNERS` must cover.
    pub governed_paths: Vec<String>,
    /// `review.code_owners`, empty when undeclared.
    pub code_owners: &'a [String],
    /// The review-exception Environment.
    pub exception_environment: &'a str,
    /// The reviewer credential names, any one of which satisfies the review.
    pub credentials: Vec<String>,
    /// What the project declared under `remote.*`.
    pub remote: &'a RemoteParameters,
}

/// Render the document.
pub fn render(r: &Rendering<'_>) -> DesiredState {
    let mut paths = r.governed_paths.clone();
    paths.sort();
    paths.dedup();
    let mut required_checks = vec![RequiredCheck {
        name: AGGREGATE.to_string(),
        app_id: r.gate_app_id,
    }];
    if let Some(app_id) = r.approval_app {
        required_checks.push(RequiredCheck {
            name: OWNER_ACT_CHECK.to_string(),
            app_id,
        });
    }
    DesiredState {
        authoring_apps: r.remote.authoring_apps.clone(),
        schema: SCHEMA.to_string(),
        profile: r.profile.clone(),
        default_branch: r.default_branch.to_string(),
        required_checks,
        extra_required_jobs: ExtraJobs {
            aggregate: AGGREGATE.to_string(),
            jobs: r
                .extra_jobs
                .iter()
                .map(|(job, workflow)| ExtraJob {
                    job: job.clone(),
                    workflow: workflow.clone(),
                })
                .collect(),
        },
        code_owner_review: CodeOwnerReview {
            required: true,
            paths,
            owners: (!r.code_owners.is_empty()).then(|| r.code_owners.to_vec()),
        },
        merge_queue: r.remote.merge_queue.clone(),
        review_exception: ReviewException {
            environment: r.exception_environment.to_string(),
            reviewers: r.remote.exception_reviewers.clone(),
            prevent_self_review: true,
        },
        workflow_token: WorkflowToken {
            default_permissions: "read".to_string(),
            can_approve_pull_request_reviews: false,
        },
        secrets: vec![SecretRequirement {
            any_of: r.credentials.clone(),
            visibility: SECRET_VISIBILITY.iter().map(|s| s.to_string()).collect(),
        }],
        custom_properties: r
            .remote
            .custom_properties
            .clone()
            .map(|values| CustomProperties {
                schema_owner: "organization".to_string(),
                values,
            }),
    }
}

/// The parameter-independent part of the document, which the profile
/// identity commits to: the schema and the fixed expectations.
pub fn static_part(
    gate_app_id: u64,
    exception_environment: &str,
    credentials: &[String],
) -> String {
    let mut value = serde_json::json!({
        "schema": SCHEMA,
        "path": PATH,
        "requiredChecks": [{"name": AGGREGATE, "appId": gate_app_id}],
        "aggregate": AGGREGATE,
        "codeOwnerReview": {"required": true},
        "reviewException": {"environment": exception_environment, "preventSelfReview": true},
        "workflowToken": {"defaultPermissions": "read", "canApprovePullRequestReviews": false},
        "secrets": [{"anyOf": credentials, "visibility": SECRET_VISIBILITY}],
        "customProperties": {"schemaOwner": "organization"},
    });
    value.sort_all_objects();
    value.to_string()
}

/// How one compared leaf stands (section 3.2). Exactly one per leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldState {
    /// The host answered and the observed value equals the declared one.
    Matching,
    /// The host answered and the observed value differs or is absent.
    Drifted,
    /// The host or resource could not be reached, not by a refusal.
    Unavailable,
    /// The host refused the credential's read authority.
    Unauthorized,
    /// The host, plan or API does not expose or support the capability.
    Unsupported,
    /// No comparison was possible without guessing.
    Unverified,
}

impl FieldState {
    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            FieldState::Matching => "matching",
            FieldState::Drifted => "drifted",
            FieldState::Unavailable => "unavailable",
            FieldState::Unauthorized => "unauthorized",
            FieldState::Unsupported => "unsupported",
            FieldState::Unverified => "unverified",
        }
    }
}

/// One leaf's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldResult {
    /// The leaf, as `field.leaf`.
    pub field: String,
    /// How it stands.
    pub state: FieldState,
    /// Whether the document declares it; an omitted field is no claim.
    pub declared: bool,
    /// The declared value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<serde_json::Value>,
    /// The observed value, when the host answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed: Option<serde_json::Value>,
    /// Why, sanitized: never a credential, a secret value or a response body.
    pub reason: String,
}

/// Remote state the host reported that the document does not declare.
/// Reported, never added to the desired state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Extra {
    /// Where it was observed.
    pub field: String,
    /// What was observed.
    pub observed: serde_json::Value,
}

/// The comparison `doctor --remote` reports beside the six results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// The document compared.
    pub document: String,
    /// Its schema, when it was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// A local finding raised before any host was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finding: Option<String>,
    /// Why no comparison was made, when that is not a finding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// One result per leaf, in document order.
    pub fields: Vec<FieldResult>,
    /// Observed state the document does not declare.
    pub extras: Vec<Extra>,
    /// How many leaves stand in each state. It never replaces the leaves.
    pub summary: BTreeMap<String, usize>,
    /// What the guard rests on (spec 167 section 3.3), outside the leaves,
    /// so no leaf, count or summary changes. Absent when no host was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
}

impl Comparison {
    fn without_fields(finding: Option<String>, note: Option<String>) -> Self {
        Comparison {
            document: PATH.to_string(),
            schema: None,
            finding,
            note,
            fields: Vec::new(),
            extras: Vec::new(),
            summary: BTreeMap::new(),
            guard: None,
        }
    }

    /// Whether it is a finding: a local finding, a `report-only` guard
    /// (spec 167 section 3.3), or any declared leaf that is not `matching`.
    pub fn has_findings(&self) -> bool {
        self.finding.is_some()
            || self.guard.as_ref().is_some_and(|g| g.finding.is_some())
            || self
                .fields
                .iter()
                .any(|f| f.declared && f.state != FieldState::Matching)
    }

    /// A human-readable rendering.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if let Some(f) = &self.finding {
            out.push_str(&format!("remote     finding: {f}\n"));
        }
        if let Some(n) = &self.note {
            out.push_str(&format!("remote     {n}\n"));
        }
        for f in &self.fields {
            out.push_str(&format!(
                "remote     {:<44} {} ({})\n",
                f.field,
                f.state.word(),
                f.reason
            ));
        }
        for e in &self.extras {
            out.push_str(&format!(
                "remote     observed, undeclared: {} = {}\n",
                e.field, e.observed
            ));
        }
        if let Some(g) = &self.guard {
            out.push_str(&g.render());
        }
        out
    }
}

/// What the local side says before any host is asked: the document, or
/// why none is compared. `Err` is a local finding (section 3.6, a
/// desired-state identity that differs from the selected profile).
pub fn read_local(
    root: &std::path::Path,
    manifest: &statecraft_environment::manifest::Manifest,
) -> Result<Option<DesiredState>, String> {
    let Some(selection) = manifest.project.setup.as_ref() else {
        return Ok(None);
    };
    let bytes = match std::fs::read(root.join(PATH)) {
        Ok(b) => b,
        Err(_) if selection.remote_state.is_none() => return Ok(None),
        Err(_) => {
            return Err(format!(
                "{PATH} is absent, and the selection {}@{} rendered it",
                selection.profile, selection.revision
            ));
        }
    };
    let doc = DesiredState::parse(&bytes)?;
    let claim = &doc.profile;
    if claim.id != selection.profile
        || claim.revision != selection.revision
        || claim.identity != selection.identity
    {
        return Err(format!(
            "{PATH} declares profile {}@{} (identity {}), and the selected profile is {}@{} (identity {})",
            claim.id,
            claim.revision,
            short(&claim.identity),
            selection.profile,
            selection.revision,
            short(&selection.identity)
        ));
    }
    if let Some(record) = &selection.remote_state {
        let digest = statecraft_environment::digest::digest_bytes(&bytes);
        if record.digest != digest {
            return Err(format!(
                "{PATH} is not the document the selection rendered (recorded {}, on disk {})",
                short(&record.digest),
                short(&digest)
            ));
        }
    }
    Ok(Some(doc))
}

fn short(s: &str) -> &str {
    &s[..s.char_indices().nth(12).map_or(s.len(), |(i, _)| i)]
}

/// The field spec 141 section 3.1 adds beside the document's own.
pub const OWNER_ACT: &str = "reviewException.ownerAct";

/// The comparison, from the local read and the host. The host is asked
/// nothing when the local side is a finding or has no document. A plan name
/// decides a tier only when it is in [`MEASURED_PLANS`] (spec 167 section
/// 3.3).
pub fn compare(
    local: Result<Option<DesiredState>, String>,
    slug: Option<&str>,
    host: &dyn Host,
) -> Comparison {
    compare_with_plans(local, slug, host, MEASURED_PLANS)
}

/// [`compare`], deciding a tier from the plan names in `plans` instead of
/// [`MEASURED_PLANS`]. The product calls [`compare`]; a recorded host's test
/// names the plans it measures against.
pub fn compare_with_plans(
    local: Result<Option<DesiredState>, String>,
    slug: Option<&str>,
    host: &dyn Host,
    plans: &[(&str, PlanClass)],
) -> Comparison {
    let doc = match local {
        Err(finding) => return Comparison::without_fields(Some(finding), None),
        Ok(None) => {
            return Comparison::without_fields(
                None,
                Some(format!(
                    "no desired-state document: {PATH} is rendered from profile revision 16"
                )),
            );
        }
        Ok(Some(doc)) => doc,
    };
    let Some(slug) = slug else {
        let mut c = Comparison::without_fields(None, None);
        c.schema = Some(doc.schema.clone());
        let mut all = leaves(&doc);
        // Spec 141 section 3.1: the field about the gate, beside the
        // document's own.
        let at = all
            .iter()
            .rposition(|(field, _, _)| field.starts_with("reviewException."))
            .map_or(all.len(), |i| i + 1);
        all.insert(
            at,
            (
                OWNER_ACT.to_string(),
                true,
                Some(serde_json::json!(OWNER_ACT_ENFORCED)),
            ),
        );
        // Spec 166 section 3.7: the completion value, at `at + 1`, so the
        // entry directly after the `reviewException.ownerAct` entry just
        // inserted at `at`.
        all.insert(
            at + 1,
            (
                REVIEW_COMPLETION.to_string(),
                true,
                Some(serde_json::json!(COMPLETION_EXPECTED)),
            ),
        );
        c.fields = all
            .into_iter()
            .map(|(field, declared, expected)| FieldResult {
                field,
                state: FieldState::Unverified,
                declared,
                expected,
                observed: None,
                reason: "the origin remote is not a GitHub repository this product can name".into(),
            })
            .collect();
        c.summary = summary(&c.fields);
        return c;
    };
    let reads = Reads {
        host,
        slug,
        cache: std::cell::RefCell::new(BTreeMap::new()),
    };
    let mut out = Vec::new();
    let mut extras = Vec::new();
    let repo = reads.get("");
    profile_leaf(&doc, &reads, &mut out);
    default_branch_leaf(&doc, &repo, &mut out);
    let rules = Rules::read(&reads, &doc.default_branch);
    let guard = guard(&reads, &repo, &rules, plans);
    required_checks_leaves(&doc, &rules, &mut out, &mut extras);
    authoring_app_leaves(&doc, &reads, &rules, &mut out);
    extra_job_leaves(&doc, &reads, &mut out);
    code_owner_leaves(&doc, &reads, &rules, &mut out);
    merge_queue_leaves(&doc, &repo, &rules, guard.tier, &mut out);
    exception_leaves(&doc, &reads, &repo, &mut out, &mut extras);
    out.push(owner_act(&doc, &reads, guard.tier));
    out.push(review_completion(&doc, &reads));
    token_leaves(&doc, &reads, &repo, &mut out);
    secret_leaves(&doc, &reads, &repo, &mut out);
    property_leaves(&doc, &reads, &repo, &mut out, &mut extras);
    Comparison {
        document: PATH.to_string(),
        schema: Some(doc.schema.clone()),
        finding: None,
        note: None,
        summary: summary(&out),
        fields: out,
        extras,
        guard: Some(guard),
    }
}

fn summary(fields: &[FieldResult]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for f in fields {
        *m.entry(f.state.word().to_string()).or_insert(0) += 1;
    }
    m
}

/// Every leaf the document has, declared or not, with its declared value.
fn leaves(doc: &DesiredState) -> Vec<(String, bool, Option<serde_json::Value>)> {
    use serde_json::json;
    let mut v = vec![
        ("profile".to_string(), true, Some(json!(doc.profile))),
        (
            "defaultBranch".to_string(),
            true,
            Some(json!(doc.default_branch)),
        ),
    ];
    for c in &doc.required_checks {
        v.push((format!("requiredChecks.{}", c.name), true, Some(json!(c))));
    }
    match &doc.authoring_apps {
        None => v.push(("authoringApps".into(), false, None)),
        Some(ids) => v.extend(ids.iter().map(|id| {
            (
                format!("authoringApps.{id}"),
                true,
                Some(json!({"bypassActor": false})),
            )
        })),
    }
    for j in &doc.extra_required_jobs.jobs {
        v.push((format!("extraRequiredJobs.{}", j.job), true, Some(json!(j))));
    }
    v.push((
        "codeOwnerReview.required".into(),
        true,
        Some(json!(doc.code_owner_review.required)),
    ));
    v.push((
        "codeOwnerReview.paths".into(),
        true,
        Some(json!(doc.code_owner_review.paths)),
    ));
    match &doc.merge_queue {
        None => v.push(("mergeQueue".into(), false, None)),
        Some(q) => {
            v.push(("mergeQueue.required".into(), true, Some(json!(q.required))));
            if q.required {
                v.push((
                    "mergeQueue.mergeMethod".into(),
                    true,
                    Some(json!(q.merge_method)),
                ));
                v.push((
                    "mergeQueue.buildConcurrency".into(),
                    true,
                    Some(json!(q.build_concurrency)),
                ));
                v.push((
                    "mergeQueue.allEntriesMustPass".into(),
                    true,
                    Some(json!(q.all_entries_must_pass)),
                ));
            }
        }
    }
    let ex = &doc.review_exception;
    v.push((
        "reviewException.environment".into(),
        true,
        Some(json!(ex.environment)),
    ));
    match &ex.reviewers {
        None => v.push(("reviewException.reviewers".into(), false, None)),
        Some(list) => {
            for r in list {
                v.push((
                    format!("reviewException.reviewers.{r}"),
                    true,
                    Some(json!(r)),
                ));
            }
        }
    }
    v.push((
        "reviewException.preventSelfReview".into(),
        true,
        Some(json!(ex.prevent_self_review)),
    ));
    v.push((
        "workflowToken.defaultPermissions".into(),
        true,
        Some(json!(doc.workflow_token.default_permissions)),
    ));
    v.push((
        "workflowToken.canApprovePullRequestReviews".into(),
        true,
        Some(json!(doc.workflow_token.can_approve_pull_request_reviews)),
    ));
    for s in &doc.secrets {
        v.push((secret_field(s), true, Some(json!(s))));
    }
    match &doc.custom_properties {
        None => v.push(("customProperties".into(), false, None)),
        Some(p) => {
            for (k, val) in &p.values {
                v.push((format!("customProperties.{k}"), true, Some(json!(val))));
            }
        }
    }
    v
}

fn secret_field(s: &SecretRequirement) -> String {
    format!("secrets.{}", s.any_of.join("|"))
}

/// Memoized read-only host reads, scoped to one repository.
struct Reads<'a> {
    host: &'a dyn Host,
    slug: &'a str,
    cache: std::cell::RefCell<BTreeMap<String, Result<serde_json::Value, HostError>>>,
}

impl Reads<'_> {
    /// `repos/<slug><suffix>`.
    fn get(&self, suffix: &str) -> Result<serde_json::Value, HostError> {
        self.raw(&format!("repos/{}{suffix}", self.slug))
    }

    fn raw(&self, path: &str) -> Result<serde_json::Value, HostError> {
        if let Some(hit) = self.cache.borrow().get(path) {
            return hit.clone();
        }
        let answer = self.host.get(path);
        self.cache
            .borrow_mut()
            .insert(path.to_string(), answer.clone());
        answer
    }

    /// A file's text at a ref, through the contents API.
    fn file(&self, path: &str, at: &str) -> Result<String, HostError> {
        let v = self.get(&format!("/contents/{path}?ref={at}"))?;
        let encoded = v["content"]
            .as_str()
            .ok_or_else(|| HostError::Unreachable("the contents answer has no content".into()))?;
        let bytes = base64_decode(encoded)
            .ok_or_else(|| HostError::Unreachable("the contents answer is not base64".into()))?;
        String::from_utf8(bytes).map_err(|_| HostError::Unreachable("the file is not UTF-8".into()))
    }
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// A host error as a leaf's state and sanitized reason. `NotFound` is the
/// caller's to interpret; here it means the resource is not visible.
fn failed(what: &str, e: &HostError) -> (FieldState, String) {
    match e {
        HostError::NotFound => (FieldState::Drifted, format!("{what}: not found")),
        HostError::Unreachable(why) => (
            FieldState::Unavailable,
            format!("{what}: the host did not answer ({why})"),
        ),
        HostError::Unauthorized(why) => (
            FieldState::Unauthorized,
            format!("{what}: the credential may not read it ({why})"),
        ),
        HostError::Unsupported(why) => (
            FieldState::Unsupported,
            format!("{what}: the host or plan does not support it ({why})"),
        ),
    }
}

fn result(
    field: impl Into<String>,
    state: FieldState,
    expected: Option<serde_json::Value>,
    observed: Option<serde_json::Value>,
    reason: impl Into<String>,
) -> FieldResult {
    FieldResult {
        field: field.into(),
        state,
        declared: true,
        expected,
        observed,
        reason: reason.into(),
    }
}

fn from_error(
    field: impl Into<String>,
    expected: Option<serde_json::Value>,
    what: &str,
    e: &HostError,
) -> FieldResult {
    let (state, reason) = failed(what, e);
    result(field, state, expected, None, reason)
}

fn equal(
    field: &str,
    expected: serde_json::Value,
    observed: serde_json::Value,
    what: &str,
) -> FieldResult {
    if expected == observed {
        result(
            field,
            FieldState::Matching,
            Some(expected),
            Some(observed),
            format!("{what} as declared"),
        )
    } else {
        let reason = format!("{what} is {observed}, declared {expected}");
        result(
            field,
            FieldState::Drifted,
            Some(expected),
            Some(observed),
            reason,
        )
    }
}

fn owner_is_user(repo: &Result<serde_json::Value, HostError>) -> Option<bool> {
    repo.as_ref().ok().map(|r| r["owner"]["type"] == "User")
}

fn is_private(repo: &Result<serde_json::Value, HostError>) -> bool {
    repo.as_ref()
        .is_ok_and(|r| r["private"] == serde_json::json!(true))
}

fn owner_login(repo: &Result<serde_json::Value, HostError>) -> Option<String> {
    repo.as_ref()
        .ok()
        .and_then(|r| r["owner"]["login"].as_str().map(str::to_string))
}

fn profile_leaf(doc: &DesiredState, reads: &Reads<'_>, out: &mut Vec<FieldResult>) {
    use serde_json::json;
    let expected = json!(doc.profile);
    let policy = reads.file(crate::setup::POLICY_PATH, &doc.default_branch);
    out.push(match policy {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) => equal(
                "profile",
                expected,
                json!({"id": v["id"], "revision": v["revision"], "identity": v["identity"]}),
                &format!("the policy on {}", doc.default_branch),
            ),
            Err(_) => result(
                "profile",
                FieldState::Drifted,
                Some(expected),
                None,
                format!("the policy on {} is not JSON", doc.default_branch),
            ),
        },
        Err(HostError::NotFound) => result(
            "profile",
            FieldState::Drifted,
            Some(expected),
            None,
            format!(
                "{} is absent on {}",
                crate::setup::POLICY_PATH,
                doc.default_branch
            ),
        ),
        Err(e) => from_error("profile", Some(expected), "the default branch's policy", &e),
    });
}

fn default_branch_leaf(
    doc: &DesiredState,
    repo: &Result<serde_json::Value, HostError>,
    out: &mut Vec<FieldResult>,
) {
    let expected = serde_json::json!(doc.default_branch);
    out.push(match repo {
        Ok(r) => equal(
            "defaultBranch",
            expected,
            r["default_branch"].clone(),
            "the repository's default branch",
        ),
        Err(e) => from_error("defaultBranch", Some(expected), "the repository", e),
    });
}

/// The default branch's rules, from classic branch protection and from the
/// rulesets that apply to it. Either may be absent.
struct Rules {
    protection: Result<Option<serde_json::Value>, HostError>,
    rulesets: Result<Vec<serde_json::Value>, HostError>,
}

impl Rules {
    fn read(reads: &Reads<'_>, branch: &str) -> Rules {
        let protection = match reads.get(&format!("/branches/{branch}/protection")) {
            Ok(v) => Ok(Some(v)),
            Err(HostError::NotFound) => Ok(None),
            Err(e) => Err(e),
        };
        let rulesets = match reads.get(&format!("/rules/branches/{branch}")) {
            Ok(v) => Ok(v.as_array().cloned().unwrap_or_default()),
            Err(HostError::NotFound) => Ok(Vec::new()),
            Err(e) => Err(e),
        };
        Rules {
            protection,
            rulesets,
        }
    }

    /// The first error, when either source failed.
    fn any_failed(&self) -> Option<&HostError> {
        self.protection
            .as_ref()
            .err()
            .or(self.rulesets.as_ref().err())
    }

    fn rules_of(&self, kind: &str) -> Vec<&serde_json::Value> {
        self.rulesets
            .as_ref()
            .map(|r| r.iter().filter(|x| x["type"] == kind).collect())
            .unwrap_or_default()
    }

    /// Every required check, as `(context, app id)`.
    fn checks(&self) -> Vec<(String, Option<u64>)> {
        let mut out = Vec::new();
        if let Ok(Some(p)) = &self.protection {
            let rsc = &p["required_status_checks"];
            for c in rsc["checks"].as_array().into_iter().flatten() {
                if let Some(ctx) = c["context"].as_str() {
                    out.push((ctx.to_string(), c["app_id"].as_u64()));
                }
            }
            for c in rsc["contexts"].as_array().into_iter().flatten() {
                if let Some(ctx) = c.as_str()
                    && !out.iter().any(|(n, _)| n == ctx)
                {
                    out.push((ctx.to_string(), None));
                }
            }
        }
        for rule in self.rules_of("required_status_checks") {
            for c in rule["parameters"]["required_status_checks"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(ctx) = c["context"].as_str() {
                    out.push((ctx.to_string(), c["integration_id"].as_u64()));
                }
            }
        }
        out
    }
}

/// Compare authoring identities against every applicable bypass list (spec 169 section 3.5).
fn authoring_app_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    rules: &Rules,
    out: &mut Vec<FieldResult>,
) {
    let Some(apps) = &doc.authoring_apps else {
        out.push(FieldResult {
            field: "authoringApps".into(),
            state: FieldState::Unverified,
            declared: false,
            expected: None,
            observed: None,
            reason: "the profile makes no claim: remote.authoring_apps is not declared".into(),
        });
        return;
    };
    // Each ruleset is read once, before any App is judged, so its bypass
    // list is asked of the host once however many Apps are declared.
    let entries = rules.rulesets.as_ref();
    let ids: BTreeSet<u64> = entries
        .map(|e| e.iter().filter_map(|r| r["ruleset_id"].as_u64()).collect())
        .unwrap_or_default();
    let rulesets: Vec<(u64, Result<serde_json::Value, HostError>)> = ids
        .into_iter()
        .map(|id| (id, reads.get(&format!("/rulesets/{id}"))))
        .collect();
    for app in apps {
        let field = format!("authoringApps.{app}");
        let expected = Some(serde_json::json!({"bypassActor": false}));
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) => {
                out.push(from_error(field, expected, "default-branch rulesets", e));
                continue;
            }
        };
        let mut uncertainty = entries
            .iter()
            .any(|r| r["ruleset_id"].as_u64().is_none())
            .then(|| {
                result(
                    &field,
                    FieldState::Unverified,
                    expected.clone(),
                    None,
                    "a default-branch rule has no ruleset id",
                )
            });
        let mut bypass = None;
        for (id, answer) in &rulesets {
            match answer {
                Err(e) => {
                    if uncertainty.is_none() {
                        uncertainty = Some(from_error(
                            &field,
                            expected.clone(),
                            "ruleset bypass actors",
                            e,
                        ));
                    }
                }
                Ok(rule) => match rule["bypass_actors"].as_array() {
                    None => {
                        if uncertainty.is_none() {
                            uncertainty = Some(result(
                                &field,
                                FieldState::Unverified,
                                expected.clone(),
                                None,
                                format!(
                                    "ruleset {id}: the bypass list is not visible to the credential"
                                ),
                            ));
                        }
                    }
                    Some(actors) => {
                        if actors.iter().any(|a| {
                            a["actor_type"] == "Integration" && a["actor_id"].as_u64() == Some(*app)
                        }) {
                            bypass = Some(result(
                                &field,
                                FieldState::Drifted,
                                expected.clone(),
                                Some(serde_json::json!({"bypassActor": true})),
                                format!(
                                    "ruleset {id} ({}) names this App as a bypass actor",
                                    rule["name"].as_str().unwrap_or("unnamed")
                                ),
                            ));
                        }
                    }
                },
            }
        }
        out.push(bypass.or(uncertainty).unwrap_or_else(|| {
            result(
                field,
                FieldState::Matching,
                expected.clone(),
                expected,
                "no applicable ruleset names this App as a bypass actor",
            )
        }));
    }
}

fn required_checks_leaves(
    doc: &DesiredState,
    rules: &Rules,
    out: &mut Vec<FieldResult>,
    extras: &mut Vec<Extra>,
) {
    use serde_json::json;
    let observed = rules.checks();
    for c in &doc.required_checks {
        let field = format!("requiredChecks.{}", c.name);
        let expected = json!(c);
        let same: Vec<&(String, Option<u64>)> =
            observed.iter().filter(|(n, _)| *n == c.name).collect();
        let seen = json!(
            same.iter()
                .map(|(n, a)| json!({"name": n, "appId": a}))
                .collect::<Vec<_>>()
        );
        if same.iter().any(|(_, a)| *a == Some(c.app_id)) {
            out.push(result(
                field,
                FieldState::Matching,
                Some(expected),
                Some(seen),
                format!("{} is required from app id {}", c.name, c.app_id),
            ));
        } else if let Some(e) = rules.any_failed() {
            // One source could not say, and the other did not match.
            out.push(from_error(
                field,
                Some(expected),
                "the default branch's rules",
                e,
            ));
        } else if same.is_empty() {
            out.push(result(
                field,
                FieldState::Drifted,
                Some(expected),
                None,
                format!("{} is not a required check", c.name),
            ));
        } else {
            // Section 3.3 rule 1: the right name from an unbound source.
            out.push(result(
                field,
                FieldState::Drifted,
                Some(expected),
                Some(seen),
                format!(
                    "{} is required, but not bound to app id {}",
                    c.name, c.app_id
                ),
            ));
        }
    }
    let mut undeclared: BTreeSet<String> = BTreeSet::new();
    for (n, a) in observed {
        if !doc.required_checks.iter().any(|c| c.name == n) {
            undeclared.insert(json!({"name": n, "appId": a}).to_string());
        }
    }
    for x in undeclared {
        extras.push(Extra {
            field: "requiredChecks".into(),
            observed: serde_json::from_str(&x).expect("own json"),
        });
    }
}

fn extra_job_leaves(doc: &DesiredState, reads: &Reads<'_>, out: &mut Vec<FieldResult>) {
    use serde_json::json;
    if doc.extra_required_jobs.jobs.is_empty() {
        return;
    }
    let branch = &doc.default_branch;
    let policy = reads
        .file(crate::setup::POLICY_PATH, branch)
        .map(|t| serde_json::from_str::<serde_json::Value>(&t).unwrap_or_default());
    let workflow = reads
        .file(".github/workflows/statecraft-ci.yml", branch)
        // Spec 045 section 3.1: the producer's one reader. A document it
        // refuses reads as no document, as an unparseable one did before.
        .map(|t| yaml::parse(&t).unwrap_or(YamlValue::Null));
    let aggregate = &doc.extra_required_jobs.aggregate;
    for j in &doc.extra_required_jobs.jobs {
        let field = format!("extraRequiredJobs.{}", j.job);
        let expected = json!(j);
        let (policy, workflow) = match (&policy, &workflow) {
            (Err(e), _) | (_, Err(e)) if !matches!(e, HostError::NotFound) => {
                out.push(from_error(
                    field,
                    Some(expected),
                    "the default branch's CI files",
                    e,
                ));
                continue;
            }
            (p, w) => (p.as_ref().ok(), w.as_ref().ok()),
        };
        let declared = policy.is_some_and(|p| {
            p["jobs"][j.job.as_str()]["required"] == json!(true)
                && p["jobs"][j.job.as_str()]["workflow"] == json!(j.workflow)
        });
        let needs = workflow.is_some_and(|w| {
            // Spec 045 section 3.2: a `needs` written as a string or a
            // sequence; a missing step on the path is no aggregation.
            let n = w
                .get("jobs")
                .and_then(|jobs| jobs.get(aggregate.as_str()))
                .and_then(|a| a.get("needs"));
            match n {
                Some(YamlValue::String(s)) => *s == j.job,
                Some(YamlValue::Sequence(list)) => {
                    list.iter().any(|x| x.as_str() == Some(j.job.as_str()))
                }
                _ => false,
            }
        });
        let observed = json!({"declaredRequired": declared, "aggregatedBy": if needs { Some(aggregate) } else { None }});
        // Section 3.3 rule 2: the declaration and the aggregation, both.
        out.push(if declared && needs {
            result(
                field,
                FieldState::Matching,
                Some(expected),
                Some(observed),
                format!("required by the policy and needed by {aggregate} on {branch}"),
            )
        } else {
            result(
                field,
                FieldState::Drifted,
                Some(expected),
                Some(observed),
                format!(
                    "on {branch}: required by the policy: {declared}; needed by {aggregate}: {needs}"
                ),
            )
        });
    }
}

/// The owners `CODEOWNERS` gives `path`: `Some(owners)` when a rule decides
/// it, `None` when a pattern this reader cannot evaluate might.
fn codeowners_for(text: &str, path: &str) -> Option<Vec<String>> {
    let target = path.trim_start_matches('/');
    for line in text.lines().rev() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut parts = line.split_whitespace();
        let Some(pattern) = parts.next() else {
            continue;
        };
        let owners: Vec<String> = parts.map(str::to_string).collect();
        let anchored = pattern.trim_start_matches('/');
        let simple = !anchored.contains(['*', '?', '[', '!', '\\']);
        let matches = if pattern == "*" || pattern == "/**" || pattern == "**" {
            true
        } else if simple {
            let dir = anchored.trim_end_matches('/');
            if pattern.starts_with('/') || dir.contains('/') {
                // A leading or middle slash makes a literal root-relative.
                (!pattern.ends_with('/') && target == dir)
                    || target
                        .strip_prefix(dir)
                        .is_some_and(|rest| rest.starts_with('/'))
            } else {
                // A basename can match at any depth. A trailing slash only
                // matches directory components, not the final file name.
                let candidates = if pattern.ends_with('/') {
                    target.rsplit_once('/').map_or("", |(parent, _)| parent)
                } else {
                    target
                };
                candidates.split('/').any(|component| component == dir)
            }
        } else if let Some(dir) = anchored.strip_suffix("/**").or(anchored.strip_suffix("/*"))
            && !dir.contains(['*', '?', '[', '!', '\\'])
        {
            let rest = target.strip_prefix(dir).and_then(|r| r.strip_prefix('/'));
            match rest {
                Some(r) => anchored.ends_with("/**") || !r.contains('/'),
                None => false,
            }
        } else {
            return None;
        };
        if matches {
            return Some(owners);
        }
    }
    Some(Vec::new())
}

fn code_owner_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    rules: &Rules,
    out: &mut Vec<FieldResult>,
) {
    use serde_json::json;
    let cor = &doc.code_owner_review;
    // Section 3.3 rule 3: the protection setting and the CODEOWNERS
    // declaration, independently.
    let from_protection = matches!(&rules.protection, Ok(Some(p))
        if p["required_pull_request_reviews"]["require_code_owner_reviews"] == json!(true));
    let from_rules = rules
        .rules_of("pull_request")
        .iter()
        .any(|r| r["parameters"]["require_code_owner_review"] == json!(true));
    let observed = from_protection || from_rules;
    out.push(if observed == cor.required {
        result(
            "codeOwnerReview.required",
            FieldState::Matching,
            Some(json!(cor.required)),
            Some(json!(observed)),
            format!("code-owner review required: {observed}"),
        )
    } else if let Some(e) = if observed { None } else { rules.any_failed() } {
        from_error(
            "codeOwnerReview.required",
            Some(json!(cor.required)),
            "the default branch's rules",
            e,
        )
    } else {
        result(
            "codeOwnerReview.required",
            FieldState::Drifted,
            Some(json!(cor.required)),
            Some(json!(observed)),
            format!(
                "code-owner review required: {observed}, declared {}",
                cor.required
            ),
        )
    });

    let expected = json!(cor.paths);
    let mut file = None;
    let mut error = None;
    for loc in crate::setup::CODEOWNERS_LOCATIONS {
        match reads.file(loc, &doc.default_branch) {
            Ok(text) => {
                file = Some((loc, text));
                break;
            }
            Err(HostError::NotFound) => {}
            Err(e) => {
                error = Some(e);
                break;
            }
        }
    }
    out.push(match (file, error) {
        (_, Some(e)) => from_error("codeOwnerReview.paths", Some(expected), "CODEOWNERS", &e),
        (None, None) => result(
            "codeOwnerReview.paths",
            FieldState::Drifted,
            Some(expected),
            None,
            format!("no CODEOWNERS on {}", doc.default_branch),
        ),
        (Some((loc, text)), None) => {
            let mut uncovered = Vec::new();
            let mut unknown = Vec::new();
            for p in &cor.paths {
                match codeowners_for(&text, p) {
                    None => unknown.push(p.clone()),
                    Some(owners) => {
                        let ok = match &cor.owners {
                            None => !owners.is_empty(),
                            Some(want) => want
                                .iter()
                                .all(|w| owners.iter().any(|o| o.eq_ignore_ascii_case(w))),
                        };
                        if !ok {
                            uncovered.push(p.clone());
                        }
                    }
                }
            }
            if !uncovered.is_empty() {
                result(
                    "codeOwnerReview.paths",
                    FieldState::Drifted,
                    Some(expected),
                    Some(json!(uncovered)),
                    format!(
                        "{loc} does not give the declared owners: {}",
                        uncovered.join(", ")
                    ),
                )
            } else if !unknown.is_empty() {
                result(
                    "codeOwnerReview.paths",
                    FieldState::Unverified,
                    Some(expected),
                    None,
                    format!(
                        "{loc} has patterns this product does not evaluate that may decide: {}",
                        unknown.join(", ")
                    ),
                )
            } else {
                result(
                    "codeOwnerReview.paths",
                    FieldState::Matching,
                    Some(expected.clone()),
                    Some(expected),
                    format!("{loc} gives every governed path its owners"),
                )
            }
        }
    });
}

fn merge_queue_leaves(
    doc: &DesiredState,
    repo: &Result<serde_json::Value, HostError>,
    rules: &Rules,
    tier: Tier,
    out: &mut Vec<FieldResult>,
) {
    use serde_json::json;
    let Some(q) = &doc.merge_queue else {
        out.push(FieldResult {
            field: "mergeQueue".into(),
            state: FieldState::Unverified,
            declared: false,
            expected: None,
            observed: None,
            reason: "the profile makes no claim: remote.merge_queue is not declared".into(),
        });
        return;
    };
    let mut expected: Vec<(&str, serde_json::Value)> =
        vec![("mergeQueue.required", json!(q.required))];
    if q.required {
        expected.push(("mergeQueue.mergeMethod", json!(q.merge_method)));
        expected.push(("mergeQueue.buildConcurrency", json!(q.build_concurrency)));
        expected.push((
            "mergeQueue.allEntriesMustPass",
            json!(q.all_entries_must_pass),
        ));
    }
    let unsupported_reason = match (owner_is_user(repo), &rules.rulesets) {
        (Some(true), _) => Some(
            "merge queues are available only to organization repositories (public, or private on GitHub Enterprise Cloud)".to_string(),
        ),
        (_, Err(HostError::Unsupported(why))) => Some(format!("rulesets: {why}")),
        // Spec 167 section 3.3: a private organization repository below
        // Enterprise Cloud has no queue.
        (Some(false), _) if is_private(repo) && matches!(tier, Tier::Signature | Tier::ReportOnly) => {
            Some(format!(
                "merge queues on private organization repositories need GitHub Enterprise Cloud, and the guard tier is {}",
                tier.word()
            ))
        }
        _ => None,
    };
    if owner_is_user(repo) == Some(false) && is_private(repo) && tier == Tier::Unknown {
        // Section 3.3: whether the queue is available is not known, so
        // neither drifted nor matching.
        for (field, e) in expected {
            out.push(result(
                field,
                FieldState::Unverified,
                Some(e),
                None,
                "the guard tier of this private organization repository is unknown, so whether a merge queue is available is not known",
            ));
        }
        return;
    }
    if let Some(why) = unsupported_reason {
        // Section 3.3 rule 4: neither matching nor drifted.
        for (field, e) in expected {
            out.push(result(
                field,
                FieldState::Unsupported,
                Some(e),
                None,
                why.clone(),
            ));
        }
        return;
    }
    if let Err(e) = &rules.rulesets {
        for (field, x) in expected {
            out.push(from_error(
                field,
                Some(x),
                "the default branch's rulesets",
                e,
            ));
        }
        return;
    }
    let rule = rules.rules_of("merge_queue").into_iter().next();
    out.push(equal(
        "mergeQueue.required",
        json!(q.required),
        json!(rule.is_some()),
        "a merge queue required",
    ));
    if !q.required {
        return;
    }
    let params = rule.map(|r| r["parameters"].clone());
    let observed = |f: &dyn Fn(&serde_json::Value) -> serde_json::Value| params.as_ref().map(f);
    for (field, x) in expected.into_iter().skip(1) {
        let seen = match field {
            "mergeQueue.mergeMethod" => observed(&|p| {
                p["merge_method"]
                    .as_str()
                    .map_or(serde_json::Value::Null, |m| json!(m.to_ascii_lowercase()))
            }),
            "mergeQueue.buildConcurrency" => observed(&|p| p["max_entries_to_build"].clone()),
            _ => observed(&|p| json!(p["grouping_strategy"] == "ALLGREEN")),
        };
        out.push(match seen {
            Some(v) => equal(field, x, v, field.trim_start_matches("mergeQueue.")),
            None => result(
                field,
                FieldState::Drifted,
                Some(x),
                None,
                "no merge queue is configured",
            ),
        });
    }
}

fn exception_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    out: &mut Vec<FieldResult>,
    extras: &mut Vec<Extra>,
) {
    use serde_json::json;
    let ex = &doc.review_exception;
    let env = reads.get(&format!("/environments/{}", ex.environment));
    let mut reviewer_fields: Vec<(String, serde_json::Value)> = Vec::new();
    match &ex.reviewers {
        Some(list) => {
            for r in list {
                reviewer_fields.push((format!("reviewException.reviewers.{r}"), json!(r)));
            }
        }
        None => out.push(FieldResult {
            field: "reviewException.reviewers".into(),
            state: FieldState::Unverified,
            declared: false,
            expected: None,
            observed: None,
            reason: "the profile makes no claim: remote.exception_reviewers is not declared".into(),
        }),
    }
    let self_review = (
        "reviewException.preventSelfReview".to_string(),
        json!(ex.prevent_self_review),
    );
    let env = match env {
        Ok(v) => {
            out.push(result(
                "reviewException.environment",
                FieldState::Matching,
                Some(json!(ex.environment)),
                Some(json!(ex.environment)),
                format!("the Environment {} exists", ex.environment),
            ));
            v
        }
        Err(e) => {
            let (state, reason) = match &e {
                HostError::NotFound => (
                    FieldState::Drifted,
                    format!("the Environment {} does not exist", ex.environment),
                ),
                other => failed("the exception Environment", other),
            };
            out.push(result(
                "reviewException.environment",
                state,
                Some(json!(ex.environment)),
                None,
                reason.clone(),
            ));
            for (field, x) in reviewer_fields.into_iter().chain([self_review]) {
                out.push(result(field, state, Some(x), None, reason.clone()));
            }
            return;
        }
    };
    let rule = env["protection_rules"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["type"] == "required_reviewers")
        .cloned();
    let Some(rule) = rule else {
        let private = repo.as_ref().ok().map(|r| r["private"] == json!(true));
        let (state, reason) = match (private, owner_is_user(repo)) {
            (Some(true), Some(true)) => (
                FieldState::Unsupported,
                "Environment required reviewers on GitHub Free, Pro or Team are available only for public repositories".to_string(),
            ),
            (Some(true), _) => (
                FieldState::Unverified,
                "no required reviewers, and the organization's plan, which decides whether a private repository may have them, is not visible".to_string(),
            ),
            (Some(false), _) => (
                FieldState::Drifted,
                format!("the Environment {} has no required reviewers", ex.environment),
            ),
            (None, _) => match repo {
                Err(e) => failed("the repository", e),
                Ok(_) => (FieldState::Unverified, "the repository's visibility is unknown".into()),
            },
        };
        for (field, x) in reviewer_fields.into_iter().chain([self_review]) {
            out.push(result(field, state, Some(x), None, reason.clone()));
        }
        return;
    };
    let configured: Vec<String> = rule["reviewers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| match r["type"].as_str() {
            Some("User") => r["reviewer"]["login"].as_str().map(|l| format!("@{l}")),
            Some("Team") => {
                let org = owner_login(repo)?;
                r["reviewer"]["slug"]
                    .as_str()
                    .map(|s| format!("@{org}/{s}"))
            }
            _ => None,
        })
        .collect();
    // Section 3.3 rule 5: each declared reviewer separately.
    for (field, x) in reviewer_fields {
        let want = x.as_str().unwrap_or_default();
        if want.contains('/') && owner_login(repo).is_none() {
            let (state, reason) = match repo {
                Err(e) => failed("the repository owner needed to identify team reviewers", e),
                Ok(_) => (
                    FieldState::Unverified,
                    "the repository owner needed to identify team reviewers is unknown".into(),
                ),
            };
            out.push(result(field, state, Some(x), None, reason));
            continue;
        }
        let found = configured.iter().any(|c| c.eq_ignore_ascii_case(want));
        out.push(result(
            field,
            if found {
                FieldState::Matching
            } else {
                FieldState::Drifted
            },
            Some(x.clone()),
            Some(json!(configured)),
            if found {
                format!("{want} is a required reviewer")
            } else {
                format!("{want} is not a required reviewer")
            },
        ));
    }
    let declared: Vec<&String> = ex.reviewers.iter().flatten().collect();
    for c in &configured {
        if !declared.iter().any(|d| d.eq_ignore_ascii_case(c)) {
            extras.push(Extra {
                field: "reviewException.reviewers".into(),
                observed: json!(c),
            });
        }
    }
    out.push(equal(
        &self_review.0,
        self_review.1,
        json!(rule["prevent_self_review"] == json!(true)),
        "self-review prevention",
    ));
}

const OWNER_ACT_ENFORCED: &str = "an owner act cannot pass by itself";

/// Spec 141 section 3.1: whether the owner exception can pass with no one
/// asked. The policy read is the one the gate judges by, the default
/// branch's, which the `profile` field already reads. Where it pins a signer
/// the gate requires spec 119's signature whatever the Environment asks.
/// Where it pins none, the Environment is the only party, and it must exist,
/// ask a reviewer and refuse the author. The state is about the gate, so an
/// Environment that cannot have reviewers on this plan is `drifted` like any
/// other: pinning a signer is open on every plan. The Environment is the one
/// the existing fields read, from the same cache.
///
/// Spec 167 section 3.4: on a `report-only` repository it is `unsupported`,
/// signer or not, because no rule requires the check that verifies the
/// signature.
fn owner_act(doc: &DesiredState, reads: &Reads<'_>, tier: Tier) -> FieldResult {
    use serde_json::json;
    let expected = Some(json!(OWNER_ACT_ENFORCED));
    let branch = &doc.default_branch;
    if tier == Tier::ReportOnly {
        return result(
            OWNER_ACT,
            FieldState::Unsupported,
            expected,
            None,
            "the guard tier is report-only: no required check makes the owner's signature binding, because ci-gate verifies it and no rule on this plan requires ci-gate",
        );
    }
    // A policy that is absent or is not JSON pins no signer; one that cannot
    // be read says nothing either way.
    let signer_pinned = match reads.file(crate::setup::POLICY_PATH, branch) {
        Ok(text) => serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|policy| {
            policy["parameters"]["ownerSigners"]
                .as_array()
                .is_some_and(|signers| !signers.is_empty())
        }),
        Err(HostError::NotFound) => false,
        Err(e) => return from_error(OWNER_ACT, expected, "the default branch's policy", &e),
    };
    if signer_pinned {
        return result(
            OWNER_ACT,
            FieldState::Matching,
            expected.clone(),
            expected,
            format!(
                "the policy on {branch} pins an owner signer, so an owner act needs the owner's signature whatever the Environment asks"
            ),
        );
    }
    let name = &doc.review_exception.environment;
    let open = |what: String| {
        result(
            OWNER_ACT,
            FieldState::Drifted,
            expected.clone(),
            Some(json!("the owner exception fails open")),
            format!(
                "the owner exception fails open: the policy on {branch} pins no owner signer and {what}, so the exception passes with no one asked; pin governance.owner_signers"
            ),
        )
    };
    let env = match reads.get(&format!("/environments/{name}")) {
        Ok(env) => env,
        Err(HostError::NotFound) => {
            return open(format!("the Environment {name} does not exist"));
        }
        Err(HostError::Unsupported(why)) => {
            return open(format!(
                "the Environment {name} is not supported here ({why})"
            ));
        }
        Err(e) => return from_error(OWNER_ACT, expected, "the exception Environment", &e),
    };
    let rule = env["protection_rules"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["type"] == "required_reviewers");
    let Some(rule) = rule else {
        return open(format!("the Environment {name} has no required reviewers"));
    };
    if rule["reviewers"].as_array().is_none_or(Vec::is_empty) {
        return open(format!(
            "the Environment {name} has a required-reviewers rule naming no reviewer"
        ));
    }
    if rule["prevent_self_review"] != json!(true) {
        return open(format!(
            "the Environment {name} lets the author approve (prevent_self_review is false)"
        ));
    }
    result(
        OWNER_ACT,
        FieldState::Matching,
        expected.clone(),
        expected,
        format!("the Environment {name} asks a reviewer who is not the author"),
    )
}

/// The field spec 166 section 3.7 adds beside the document's own.
pub const REVIEW_COMPLETION: &str = "review.completion";

const COMPLETION_EXPECTED: &str = "a person or delivery completes a spec";

/// Why a declaration of `review` is a finding (spec 166 section 3.7).
pub const REVIEW_COMPLETION_REASON: &str =
    "a move to complete is admitted by the AI review's verdict with no person asked";

/// What an adopter gives up under `review`. This text must equal spec 166
/// section 3.9, one line per item; section 3.10 has the finding repeat it.
/// The reader's own copy lives with the completion member; this one is kept
/// here so doctor does not depend on it.
pub const REVIEW_GIVES_UP: &str = concat!(
    "- **A person.** Under `owner` the owner signs every completion; under `review` a model reviewer's verdict admits it. An AI review that returns `no-findings` on a flip that is wrong (code not actually complete, a requirement unbuilt, a test that does not test it) lands with no human.\n",
    "- **The suite.** `delivery` exempts only a completion `land open` decided after an acceptance in force ran the spec's whole suite (spec 085 section 3.3), though the gate proves only the commit's shape (spec 134 section 3.6). `review` asks for no acceptance: the reviewer reads the diff's hunks, not the spec's verification run.\n",
    "- **A deterministic answer.** One head can draw `findings`, then `no-findings` on a re-run; the gate counts no earlier verdict, so re-running the review until it passes admits the move.\n",
    "- **A signed record.** The owner's signature records who completed the spec; under `review` the record is the review's evidence artifact, kept for the run's retention period.\n",
    "- **What it keeps.** A review with findings, a skipped review and every other reserved act still need the owner. Compared with `delivery`, `review` admits a hand-made flip anywhere in a pull request and needs no run of the product; `delivery` admits only the completion commit and does not depend on the reviewer's verdict for the flip.",
);

/// Spec 166 section 3.7: who completes a spec, as the declaration on the
/// default branch says, read through the host the way [`owner_act`] reads
/// the policy there. `review` is `drifted`, a finding that repeats section
/// 3.9's list (section 3.10); `owner`, `delivery`, no member and no file are
/// `matching`; a failed read is reported as the existing fields report it.
/// A value this product does not read, or a declaration that is not JSON,
/// is `unverified`: no comparison is possible without guessing.
fn review_completion(doc: &DesiredState, reads: &Reads<'_>) -> FieldResult {
    use serde_json::json;
    let expected = Some(json!(COMPLETION_EXPECTED));
    let branch = &doc.default_branch;
    let path = statecraft_environment::manifest::MANIFEST_PATH;
    let text = match reads.file(path, branch) {
        Ok(text) => text,
        Err(HostError::NotFound) => {
            return result(
                REVIEW_COMPLETION,
                FieldState::Matching,
                expected,
                Some(json!("owner")),
                format!("{branch} has no {path}, so the owner completes a spec"),
            );
        }
        Err(e) => {
            return from_error(
                REVIEW_COMPLETION,
                expected,
                "the default branch's declaration",
                &e,
            );
        }
    };
    let Ok(declaration) = serde_json::from_str::<serde_json::Value>(&text) else {
        return result(
            REVIEW_COMPLETION,
            FieldState::Unverified,
            expected,
            None,
            format!("{path} on {branch} does not parse as JSON"),
        );
    };
    match declaration["project"]["review"].get("completion") {
        None => result(
            REVIEW_COMPLETION,
            FieldState::Matching,
            expected,
            Some(json!("owner")),
            format!("{path} on {branch} declares no completion, so the owner completes a spec"),
        ),
        Some(serde_json::Value::String(word)) if word == "owner" || word == "delivery" => result(
            REVIEW_COMPLETION,
            FieldState::Matching,
            expected,
            Some(json!(word)),
            format!("{path} on {branch} declares {word}"),
        ),
        Some(serde_json::Value::String(word)) if word == "review" => result(
            REVIEW_COMPLETION,
            FieldState::Drifted,
            expected,
            Some(json!(word)),
            format!("{REVIEW_COMPLETION_REASON}\n{REVIEW_GIVES_UP}"),
        ),
        Some(other) => result(
            REVIEW_COMPLETION,
            FieldState::Unverified,
            expected,
            Some(other.clone()),
            format!("{path} on {branch} declares {other}, which this product does not read"),
        ),
    }
}

fn token_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    out: &mut Vec<FieldResult>,
) {
    use serde_json::json;
    let wt = &doc.workflow_token;
    let fields = [
        (
            "workflowToken.defaultPermissions",
            json!(wt.default_permissions),
            "default_workflow_permissions",
        ),
        (
            "workflowToken.canApprovePullRequestReviews",
            json!(wt.can_approve_pull_request_reviews),
            "can_approve_pull_request_reviews",
        ),
    ];
    let observed = reads.get("/actions/permissions/workflow");
    // Section 3.3 rule 6: a stricter organization policy, where visible.
    let org = match (owner_is_user(repo), owner_login(repo)) {
        (Some(false), Some(login)) => {
            Some(reads.raw(&format!("orgs/{login}/actions/permissions/workflow")))
        }
        _ => None,
    };
    for (field, expected, key) in fields {
        out.push(match &observed {
            Ok(v) => {
                let mut r = equal(field, expected, v[key].clone(), "the repository's value");
                match &org {
                    Some(Ok(o)) if o[key] == v[key] => {
                        r.reason.push_str(&format!(
                            "; the organization policy is the same ({}), so it may be inherited",
                            o[key]
                        ));
                    }
                    Some(Ok(o)) => r
                        .reason
                        .push_str(&format!("; the organization policy is {}", o[key])),
                    Some(Err(e)) => r.reason.push_str(&format!(
                        "; the organization policy was not read ({})",
                        failed("organization", e).1
                    )),
                    None => {}
                }
                r
            }
            Err(e) => from_error(field, Some(expected), "the workflow token policy", e),
        });
    }
}

// The absence of a name is evidence only after every page was read.
fn organization_secret_names(
    reads: &Reads<'_>,
    wanted: &[String],
) -> Result<Vec<String>, HostError> {
    let mut names = Vec::new();
    let mut page = 1;
    loop {
        let path = if page == 1 {
            "/actions/organization-secrets?per_page=100".into()
        } else {
            format!("/actions/organization-secrets?per_page=100&page={page}")
        };
        let answer = reads.get(&path).map_err(|e| match e {
            HostError::NotFound if page > 1 => {
                HostError::Unreachable("a secret names page is absent".into())
            }
            other => other,
        })?;
        let entries = answer["secrets"]
            .as_array()
            .ok_or_else(|| HostError::Unreachable("the secret names answer has no list".into()))?;
        for entry in entries {
            names.push(
                entry["name"]
                    .as_str()
                    .ok_or_else(|| {
                        HostError::Unreachable("a secret name is absent from the answer".into())
                    })?
                    .to_owned(),
            );
        }
        let more = answer["total_count"]
            .as_u64()
            .map_or(entries.len() == 100, |total| (names.len() as u64) < total);
        if !more || names.iter().any(|name| wanted.contains(name)) {
            return Ok(names);
        }
        if entries.is_empty() {
            return Err(HostError::Unreachable(
                "the secret names listing is incomplete".into(),
            ));
        }
        page += 1;
    }
}

fn secret_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    out: &mut Vec<FieldResult>,
) {
    use serde_json::json;
    for s in &doc.secrets {
        let field = secret_field(s);
        let expected = json!(s);
        let mut seen: Vec<serde_json::Value> = Vec::new();
        let mut errors: Vec<HostError> = Vec::new();
        // Section 3.3 rule 7: the name and its visible scope, never a value.
        if s.visibility.iter().any(|v| v == "repository") {
            for name in &s.any_of {
                match reads.get(&format!("/actions/secrets/{name}")) {
                    Ok(_) => seen.push(json!({"name": name, "visibility": "repository"})),
                    Err(HostError::NotFound) => {}
                    Err(e) => errors.push(e),
                }
            }
        }
        if s.visibility.iter().any(|v| v == "organization") && owner_is_user(repo) != Some(true) {
            match organization_secret_names(reads, &s.any_of) {
                Ok(v) => {
                    for n in &v {
                        if s.any_of.iter().any(|a| a == n) {
                            seen.push(json!({"name": n, "visibility": "organization"}));
                        }
                    }
                }
                Err(HostError::NotFound) => {}
                Err(e) => errors.push(e),
            }
        }
        out.push(if !seen.is_empty() {
            result(
                field,
                FieldState::Matching,
                Some(expected),
                Some(json!(seen)),
                "a declared name is visible in an allowed scope",
            )
        } else if let Some(e) = errors.first() {
            from_error(field, Some(expected), "the secret names", e)
        } else {
            result(
                field,
                FieldState::Drifted,
                Some(expected),
                None,
                format!(
                    "none of {} is visible to the repository",
                    s.any_of.join(", ")
                ),
            )
        });
    }
}

fn property_leaves(
    doc: &DesiredState,
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    out: &mut Vec<FieldResult>,
    extras: &mut Vec<Extra>,
) {
    use serde_json::json;
    let Some(props) = &doc.custom_properties else {
        out.push(FieldResult {
            field: "customProperties".into(),
            state: FieldState::Unverified,
            declared: false,
            expected: None,
            observed: None,
            reason: "the profile makes no claim: remote.custom_properties is not declared".into(),
        });
        // Still read, so a value the host holds is reported as extra state.
        if owner_is_user(repo) == Some(false)
            && let Ok(v) = reads.get("/properties/values")
        {
            for x in v.as_array().into_iter().flatten() {
                if let Some(k) = x["property_name"].as_str()
                    && !x["value"].is_null()
                {
                    extras.push(Extra {
                        field: format!("customProperties.{k}"),
                        observed: x["value"].clone(),
                    });
                }
            }
        }
        return;
    };
    if owner_is_user(repo) == Some(true) {
        for (k, v) in &props.values {
            out.push(result(
                format!("customProperties.{k}"),
                FieldState::Unsupported,
                Some(json!(v)),
                None,
                "custom properties exist only for organization repositories",
            ));
        }
        return;
    }
    let values = reads.get("/properties/values");
    let schema = owner_login(repo).map(|o| reads.raw(&format!("orgs/{o}/properties/schema")));
    let observed: BTreeMap<String, serde_json::Value> = values
        .as_ref()
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| Some((x["property_name"].as_str()?.to_string(), x["value"].clone())))
        .collect();
    for (k, v) in &props.values {
        let field = format!("customProperties.{k}");
        let expected = json!(v);
        if let Err(e) = &values {
            out.push(from_error(
                field,
                Some(expected),
                "the repository's custom properties",
                e,
            ));
            continue;
        }
        let seen = observed.get(k).cloned().filter(|x| !x.is_null());
        if seen.as_ref() == Some(&expected) {
            out.push(result(
                field,
                FieldState::Matching,
                Some(expected.clone()),
                Some(expected),
                "the repository value as declared",
            ));
            continue;
        }
        // Section 3.3 rule 8: a missing schema is distinct from a missing
        // repository value.
        let in_schema = match &schema {
            Some(Ok(s)) => Some(
                s.as_array()
                    .into_iter()
                    .flatten()
                    .any(|p| p["property_name"] == json!(k)),
            ),
            _ => None,
        };
        let reason = match (in_schema, &seen) {
            (Some(false), _) => format!("the organization schema defines no property {k}"),
            (_, None) => format!("the repository has no value for {k}"),
            (_, Some(x)) => format!("the repository value of {k} is {x}, declared {expected}"),
        };
        out.push(result(
            field,
            FieldState::Drifted,
            Some(expected),
            seen,
            reason,
        ));
    }
    for (k, v) in observed {
        if !v.is_null() && !props.values.contains_key(&k) {
            extras.push(Extra {
                field: format!("customProperties.{k}"),
                observed: v,
            });
        }
    }
}

/// The guard tier of spec 167 section 3.2: what the owner act rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    /// Public, any plan; private on Enterprise Cloud.
    Enforced,
    /// Private on Pro or Team: the owner's signature is the effective guard.
    Signature,
    /// Private on GitHub Free: below the floor, the profile only reports.
    ReportOnly,
    /// No answer decided.
    Unknown,
}

impl Tier {
    /// The word the report uses.
    pub fn word(self) -> &'static str {
        match self {
            Tier::Enforced => "enforced",
            Tier::Signature => "signature",
            Tier::ReportOnly => "report-only",
            Tier::Unknown => "unknown",
        }
    }
}

/// How the tier was learned (spec 167 section 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LearnedFrom {
    /// The repository's visibility, or a refusal naming an upgrade.
    Answers,
    /// A plan name the product lists.
    Plan,
    /// Nothing decided.
    None,
}

impl LearnedFrom {
    /// The word the report uses.
    pub fn word(self) -> &'static str {
        match self {
            LearnedFrom::Answers => "answers",
            LearnedFrom::Plan => "plan",
            LearnedFrom::None => "none",
        }
    }
}

/// A plan, as a measured plan name maps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanClass {
    /// GitHub Free, personal or organization.
    Free,
    /// GitHub Pro (personal).
    Pro,
    /// GitHub Team (organization).
    Team,
    /// GitHub Enterprise Cloud.
    EnterpriseCloud,
}

/// The `plan.name` values that decide a tier. GitHub's documentation does
/// not list them, so a name is added only once the owner has measured it on
/// a real account; none is listed yet, and any other name, or none, decides
/// nothing (spec 167 section 3.3, section 5 item 3).
pub const MEASURED_PLANS: &[(&str, PlanClass)] = &[];

/// Whether a feature of spec 167 section 3.1 is offered to this repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Availability {
    /// Offered.
    Available,
    /// Not offered on this plan or to this owner.
    Unsupported,
    /// Not known.
    Unverified,
}

impl Availability {
    /// The word the report uses.
    pub fn word(self) -> &'static str {
        match self {
            Availability::Available => "available",
            Availability::Unsupported => "unsupported",
            Availability::Unverified => "unverified",
        }
    }
}

/// One row of spec 167 section 3.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardFeature {
    /// The feature.
    pub feature: String,
    /// Whether it is offered here.
    pub state: Availability,
    /// The docs.github.com path the availability was read from.
    pub documentation: String,
    /// What the profile does when it is absent.
    pub consequence: String,
}

/// The `guard` block of `remoteState` (spec 167 section 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Guard {
    /// The tier.
    pub tier: Tier,
    /// How it was learned.
    pub learned_from: LearnedFrom,
    /// One entry per row of section 3.1.
    pub features: Vec<GuardFeature>,
    /// A `report-only` tier: the floor and the remedy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finding: Option<String>,
    /// A `signature` or `unknown` tier: what it rests on, or what could not
    /// be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Guard {
    /// A human-readable rendering.
    pub fn render(&self) -> String {
        let mut out = format!(
            "remote     guard tier {} (learned from {})\n",
            self.tier.word(),
            self.learned_from.word()
        );
        if let Some(f) = &self.finding {
            out.push_str(&format!("remote     guard finding: {f}\n"));
        }
        if let Some(n) = &self.note {
            out.push_str(&format!("remote     guard note: {n}\n"));
        }
        for f in &self.features {
            out.push_str(&format!(
                "remote     guard {:<34} {} ({})\n",
                f.feature,
                f.state.word(),
                f.documentation
            ));
        }
        out
    }
}

const PROTECTED_BRANCHES: &str = "/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches";
const RULESET_RULES: &str = "/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets";
const CODE_OWNERS: &str = "/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners";
const MANAGE_ENVIRONMENTS: &str =
    "/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments";
const DEPLOYMENTS: &str =
    "/en/actions/reference/workflows-and-actions/deployments-and-environments";
const MERGE_QUEUE: &str = "/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue";

/// The rows of spec 167 section 3.1, in order: the feature, its page, and
/// what the profile does when it is absent.
const FEATURES: [(&str, &str, &str); 7] = [
    (
        "required-status-checks",
        PROTECTED_BRANCHES,
        "ci-gate runs and can fail, and nothing blocks the merge; the signature it checks binds nothing (the floor)",
    ),
    (
        "pinned-check-source",
        RULESET_RULES,
        "comes and goes with required checks; a candidate workflow's ci-gate still arrives from the pinned App (spec 119 section 4)",
    ),
    (
        "code-owner-review",
        CODE_OWNERS,
        "no code owner's approval is required on the governed paths, so nothing closes a workflow edit",
    ),
    (
        "exception-environment",
        MANAGE_ENVIRONMENTS,
        "a job naming a missing Environment creates one with no protection rules",
    ),
    (
        "environment-required-reviewers",
        DEPLOYMENTS,
        "the exception job succeeds unapproved; the owner's signature carries the owner act (spec 141)",
    ),
    (
        "prevent-self-review",
        DEPLOYMENTS,
        "as required reviewers: nothing keeps the author from approving",
    ),
    (
        "merge-queue",
        MERGE_QUEUE,
        "no merge_group run, so spec 119 R-4's re-verification never happens; strict checks stand in for it",
    ),
];

const REPORT_ONLY_FINDING: &str = "report-only: this private repository is below the floor, the ability to require a status check, so no signature, code-owner review or Environment can block a merge and the profile can only report; the remedy is a plan with required checks on private repositories (Pro, Team or Enterprise Cloud) or a public repository";

const SIGNATURE_NOTE: &str = "signature: on this plan the exception Environment's approval asks no one and there is no merge queue, so the owner's signature, checked by the required ci-gate, is the effective guard; unless the repository keeps GitHub's default strict setting (up to date before merging), a signed head can merge onto a base that moved after ci-gate judged it";

/// Spec 167 section 3.3: the tier, from the reads `doctor --remote` makes,
/// in order. Observed answers decide first; a plan name decides only when
/// `plans` lists it.
fn guard(
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    rules: &Rules,
    plans: &[(&str, PlanClass)],
) -> Guard {
    let owner_user = owner_is_user(repo);
    let (tier, learned_from, why) = match repo {
        Err(e) => (
            Tier::Unknown,
            LearnedFrom::None,
            Some(format!("the repository could not be read ({})", e.reason())),
        ),
        Ok(r) => match r["private"].as_bool() {
            None => (
                Tier::Unknown,
                LearnedFrom::None,
                Some("the repository's visibility is not stated".to_string()),
            ),
            Some(false) => (Tier::Enforced, LearnedFrom::Answers, None),
            Some(true) => {
                let refused = |x: Option<&HostError>| matches!(x, Some(HostError::Unsupported(_)));
                if refused(rules.protection.as_ref().err())
                    || refused(rules.rulesets.as_ref().err())
                {
                    (Tier::ReportOnly, LearnedFrom::Answers, None)
                } else {
                    match plan_name(reads, repo, owner_user) {
                        Err(why) => (Tier::Unknown, LearnedFrom::None, Some(why)),
                        Ok(name) => match plans.iter().find(|(n, _)| *n == name) {
                            Some((_, class)) => (
                                match class {
                                    PlanClass::Free => Tier::ReportOnly,
                                    PlanClass::Pro | PlanClass::Team => Tier::Signature,
                                    PlanClass::EnterpriseCloud => Tier::Enforced,
                                },
                                LearnedFrom::Plan,
                                None,
                            ),
                            None => (
                                Tier::Unknown,
                                LearnedFrom::None,
                                Some(format!(
                                    "the plan name {name:?} is not one this product has measured, so it decides nothing"
                                )),
                            ),
                        },
                    }
                }
            }
        },
    };
    let features = FEATURES
        .iter()
        .enumerate()
        .map(|(i, (feature, documentation, consequence))| {
            let state = match tier {
                Tier::Enforced => Availability::Available,
                Tier::Signature if i < 4 => Availability::Available,
                Tier::Signature | Tier::ReportOnly => Availability::Unsupported,
                Tier::Unknown => Availability::Unverified,
            };
            // The queue is never offered to a personal repository.
            let state = match (*feature, owner_user) {
                ("merge-queue", Some(true)) => Availability::Unsupported,
                ("merge-queue", None) if state == Availability::Available => {
                    Availability::Unverified
                }
                _ => state,
            };
            GuardFeature {
                feature: (*feature).to_string(),
                state,
                documentation: (*documentation).to_string(),
                consequence: (*consequence).to_string(),
            }
        })
        .collect();
    let (finding, note) = match tier {
        Tier::Enforced => (None, None),
        Tier::Signature => (None, Some(SIGNATURE_NOTE.to_string())),
        Tier::ReportOnly => (Some(REPORT_ONLY_FINDING.to_string()), None),
        Tier::Unknown => (
            None,
            Some(format!(
                "unknown: {}",
                why.unwrap_or_else(|| "no answer decided the tier".into())
            )),
        ),
    };
    Guard {
        tier,
        learned_from,
        features,
        finding,
        note,
    }
}

/// The owner's `plan.name`: an organization's from `orgs/{org}`, a user's
/// from `user` when the authenticated user owns the repository. `Err` says
/// why none was read.
fn plan_name(
    reads: &Reads<'_>,
    repo: &Result<serde_json::Value, HostError>,
    owner_user: Option<bool>,
) -> Result<String, String> {
    let Some(login) = owner_login(repo) else {
        return Err("the repository's owner is not stated".into());
    };
    let plan = match owner_user {
        Some(false) => match reads.raw(&format!("orgs/{login}")) {
            Ok(org) => org["plan"]["name"].clone(),
            Err(e) => {
                return Err(format!(
                    "the organization's plan could not be read ({})",
                    e.reason()
                ));
            }
        },
        Some(true) => match reads.raw("user") {
            Ok(user) if user["login"].as_str() == Some(login.as_str()) => {
                user["plan"]["name"].clone()
            }
            Ok(_) => {
                return Err(
                    "the repository is another user's, whose plan this credential cannot read"
                        .into(),
                );
            }
            Err(e) => {
                return Err(format!(
                    "the authenticated user could not be read ({})",
                    e.reason()
                ));
            }
        },
        None => return Err("the repository's owner type is not stated".into()),
    };
    plan.as_str().map(str::to_string).ok_or_else(|| {
        "the plan is not shown to this credential (an organization's plan needs an owner, admin:org or the Organization plan permission)".to_string()
    })
}
