//! Whether `land open` completes the run's spec, and the completion commit
//! when it does (spec 085 sections 3.3 and 3.4).
//!
//! [`decide`] reads the first three conditions of section 3.3 before the
//! delivery's first effect; [`complete`] builds the commit once the
//! delivered commit exists. Neither refuses a delivery for an unmet
//! condition: the answer is recorded, and the pull request says a person
//! completes the spec. The one refusal is a policy value this product does
//! not read.

use crate::application::Response;
use crate::decision::{Loaded, refused, review_at};
use statecraft_environment::completion::{Completion as Policy, MEMBER};
use statecraft_land::completion::{self as land, Reason};
use statecraft_land::deliver::{self, CommitError};
use statecraft_run::review::Completion;
use std::path::Path;

/// The answer [`decide`] reached before the first effect.
pub struct Decided {
    /// The digest of the `review` member at the base.
    digest: String,
    /// The first unmet condition and its detail.
    unmet: Option<(Reason, String)>,
    /// The base's export, whose ignore rules and producer configuration the
    /// completion commit reads.
    export: Option<crate::coverage::Export>,
}

/// Conditions 1 to 3 of section 3.3, in order, each read at the run's base.
///
/// # Errors
///
/// `malformed-policy` when the base's `project.review.completion` is no word
/// this product reads, or the declaration cannot be read.
pub fn decide(l: &Loaded) -> Result<Decided, Response> {
    let base = &l.attempt.base_commit;
    let review = review_at(&l.root, base).map_err(|e| refused("malformed-policy", e))?;
    let policy =
        Policy::from_review(review.as_ref()).map_err(|e| refused("malformed-policy", e))?;
    let digest = statecraft_environment::digest::digest_bytes(
        &serde_json::to_vec(&review.unwrap_or(serde_json::Value::Null)).unwrap_or_default(),
    );
    let unmet = |reason, detail: String| Decided {
        digest: digest.clone(),
        unmet: Some((reason, detail)),
        export: None,
    };
    if policy != Policy::Delivery {
        return Ok(unmet(
            Reason::NotConfigured,
            format!("{MEMBER} at the base is {}", policy.word()),
        ));
    }
    // The spec the run is for: its id, except for a revision's run (spec
    // 135 section 3.4), whose spec is a draft and so is never pending.
    let spec = statecraft_run::spec_return::spec_of_run(&l.chain, &l.run_id);
    let spec = spec.as_str();
    let program = match crate::judge::program(&l.root) {
        Ok(program) => program,
        Err(e) => return Ok(unmet(Reason::SpecNotPending, e)),
    };
    let export = match crate::coverage::export(&l.root, base) {
        Ok(export) => export,
        Err(e) => return Ok(unmet(Reason::SpecNotPending, e)),
    };
    match lifecycle_at(&program, &export.tree(), spec) {
        Ok((status, implementation))
            if status == "approved"
                && matches!(implementation.as_str(), "pending" | "in-progress") => {}
        Ok((status, implementation)) => {
            return Ok(unmet(
                Reason::SpecNotPending,
                format!("the producer reports {spec} {status} and {implementation} at the base"),
            ));
        }
        Err(e) => return Ok(unmet(Reason::SpecNotPending, e)),
    }
    // An acceptance that reads `accepted` ran every command of the plan and
    // each passed (spec 005); what it cannot show is a block the plan
    // declined, so the plan is read again at the base, as acceptance read it.
    match statecraft_adapter::coverage::read_plan(&program, &export.tree(), spec) {
        Ok(plan) if plan.commands.is_empty() => {
            return Ok(unmet(
                Reason::SuiteIncomplete,
                format!("{spec} declares no command"),
            ));
        }
        Ok(plan) if !plan.skipped.is_empty() => {
            let tags: Vec<_> = plan.skipped.iter().map(|s| s.tag.as_str()).collect();
            return Ok(unmet(
                Reason::SuiteIncomplete,
                format!("the suite skips {}", tags.join(", ")),
            ));
        }
        Ok(_) => {}
        Err(e) => return Ok(unmet(Reason::SuiteIncomplete, e.to_string())),
    }
    Ok(Decided {
        digest,
        unmet: None,
        export: Some(export),
    })
}

/// The spec's `status` and `implementation` as `registry list --json`
/// reports them over `tree`.
fn lifecycle_at(program: &str, tree: &Path, spec: &str) -> Result<(String, String), String> {
    let out = std::process::Command::new(program)
        .args(["registry", "list", "--json"])
        .current_dir(tree)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("registry list could not run: {e}"))?;
    let value: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("registry list --json is not JSON: {e}"))?;
    let row = statecraft_run::report::parse_lifecycle(&value, "")
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|row| row.id == spec)
        .ok_or_else(|| format!("the producer reports no spec {spec} at the base"))?;
    Ok((row.status, row.implementation.unwrap_or_default()))
}

/// Section 3.4, after the delivered commit exists: the completion record,
/// with the commit when every condition held.
pub fn complete(
    ctx: &crate::application::Context<'_>,
    l: &Loaded,
    decided: Decided,
    delivered: &str,
    signed: bool,
) -> Completion {
    let not = |reason: Reason, detail: String| Completion {
        state: "not-completed".into(),
        commit: None,
        policy_digest: None,
        paths: Vec::new(),
        reason: Some(reason.word().into()),
        detail: Some(detail),
    };
    let export = match (decided.unmet, decided.export) {
        (Some((reason, detail)), _) => return not(reason, detail),
        (None, Some(export)) => export,
        (None, None) => return not(Reason::RefreshFailed, "no export of the base".into()),
    };
    match build(ctx, l, &export, delivered, signed) {
        Ok((commit, paths)) => Completion {
            state: "completed".into(),
            commit: Some(commit),
            policy_digest: Some(decided.digest),
            paths,
            reason: None,
            detail: None,
        },
        Err((reason, detail)) => not(reason, detail),
    }
}

fn build(
    ctx: &crate::application::Context<'_>,
    l: &Loaded,
    export: &crate::coverage::Export,
    delivered: &str,
    signed: bool,
) -> Result<(String, Vec<String>), (Reason, String)> {
    let failed = |detail: String| (Reason::RefreshFailed, detail);
    let spec = statecraft_run::spec_return::spec_of_run(&l.chain, &l.run_id);
    let spec_id = spec.as_str();
    // 1. Export, into the attempt's exchange area of the product home.
    let places = statecraft_home::launch::Places::of(ctx.home, &l.root);
    let exchange = statecraft_home::launch::AttemptIdentity {
        run_id: l.run_id.clone(),
        attempt: l.attempt.number,
    }
    .exchange_dir(&places);
    std::fs::create_dir_all(&exchange).map_err(|e| failed(e.to_string()))?;
    let scratch = tempfile::Builder::new()
        .prefix("completion-")
        .tempdir_in(&exchange)
        .map_err(|e| failed(e.to_string()))?;
    let tree = scratch.path().join("tree");
    std::fs::create_dir(&tree).map_err(|e| failed(e.to_string()))?;
    statecraft_run::trusted_git::export(&l.root, delivered, &tree)
        .map_err(|e| failed(e.to_string()))?;
    let listed = statecraft_run::candidate::base_tree(&l.root, delivered)
        .map_err(|e| failed(e.to_string()))?;
    let skipped = listed.gitlinks.keys().cloned().collect();
    let read = || {
        statecraft_adapter::boundary::DataRoot::open(&tree)
            .map_err(|e| e.to_string())
            .and_then(|root| crate::candidate::read(&root, &listed.paths, &skipped, &export.tree()))
            .map(|(files, _)| files)
    };
    let before = read().map_err(failed)?;
    // 2. The edit.
    let spec = land::spec_path(spec_id);
    let edited = before
        .get(&spec)
        .filter(|(mode, _)| matches!(*mode, 0o100644 | 0o100755))
        .and_then(|(_, bytes)| land::edit(bytes))
        .ok_or_else(|| {
            (
                Reason::SpecNotPending,
                format!(
                    "{} has no single implementation line in its front matter",
                    spec.display()
                ),
            )
        })?;
    std::fs::write(tree.join(&spec), &edited).map_err(|e| failed(e.to_string()))?;
    // 3. The refresh, confined, by the producer the base pins.
    let program = crate::judge::program(&l.root).map_err(failed)?;
    let probe = statecraft_adapter::boundary::own_program().map_err(|e| failed(e.to_string()))?;
    let path = std::env::var("PATH").unwrap_or_default();
    statecraft_home::refresh::refresh(&statecraft_home::refresh::Refresh {
        home: ctx.home,
        target: &l.root,
        exchange: &exchange,
        records: &places.records,
        tree: &tree,
        program: Path::new(&program),
        probe: &probe,
        path: &path,
        spec_id,
        expect: statecraft_home::refresh::Expect::Complete,
    })
    .map_err(failed)?;
    // 4. The bound, over the tree read as data.
    let after = read().map_err(failed)?;
    let toml = std::fs::read_to_string(export.tree().join("spec-spine.toml")).ok();
    let derived = statecraft_home::setup::derived_dir_of(toml.as_deref());
    let changes =
        land::bound(&before, &after, &spec, &edited, Path::new(derived)).map_err(|p| {
            (
                Reason::OutOfBounds,
                format!("the refresh changed {}, outside {derived}", p.display()),
            )
        })?;
    let made =
        land::tree(&l.root, delivered, &changes, &scratch.path().join("index")).map_err(failed)?;
    // Spec 150 section 3.3: the completion commit is on the agent branch too.
    let commit = crate::commit_key::delivery_commit(
        &l.root,
        &made,
        delivered,
        &land::message(spec_id),
        signed,
    )
    .map_err(|e| match e {
        CommitError::Unsigned(why) | CommitError::Failed(why) => failed(why),
    })?;
    if deliver::tree_of(&l.root, &commit).as_deref() != Ok(made.as_str()) {
        return Err(failed(format!("commit {commit} does not hold tree {made}")));
    }
    let paths = changes
        .iter()
        .map(|(p, _)| p.display().to_string())
        .collect();
    Ok((commit, paths))
}
