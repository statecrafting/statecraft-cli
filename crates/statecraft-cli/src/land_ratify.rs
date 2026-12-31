//! `land ratify` (spec 130 sections 3.5 to 3.8).
//!
//! The verb delivers the ratification record in force for a spec as one
//! commit on the remote default branch's tip, one push of
//! `statecraft/ratify/<spec-id>` and one pull request. The commit changes
//! only the spec's status line, one fixed dated entry and the derived shards
//! the base's pinned producer regenerates under confinement, as spec 085
//! section 3.4 builds the completion commit. Each effect is bracketed by a
//! `ratification-delivery` record; run again, the verb repeats no effect
//! recorded `done`.
//!
//! It stops at the open pull request (R-6, I-1): it never arms, waits,
//! merges, approves an Environment or pushes to the default branch. The spec
//! becomes `approved` only when that pull request merges under the owner's
//! review-exception approval (spec 024 section 3.5).
//!
//! The edit, the entry, the title and the body are `statecraft_land::ratify`'s,
//! the bound and the tree `statecraft_land::completion`'s, the Git and GitHub
//! effects `statecraft_land::deliver`'s with the operator's own `git` and
//! `gh`, and the confined refresh the product home's.

use crate::application::{Context, Response, Usage, failed, registered};
use crate::decision::{now, refused};
use crate::exit::Exit;
use crate::render::Answer;
use crate::spec_ratify::{default_branch, stale_draft, text_at};
use serde_json::{Value, json};
use statecraft_land::completion as tree_bound;
use statecraft_land::deliver::{self, CommitError};
use statecraft_land::ratify as change;
use statecraft_run::ratification::{self, Delivery, Effect, Recorded};
use statecraft_run::record::Chain;
use std::collections::BTreeMap;
use std::path::Path;

/// `land ratify`'s usage line.
pub const USAGE: &str = "usage: land ratify <path> <spec-id>";

/// The run record, the ratification record being delivered, and what is
/// already recorded of its delivery.
struct Delivering {
    chain: Chain,
    record: Recorded,
    deliveries: Vec<Delivery>,
}

impl Delivering {
    fn done(&self, effect: Effect) -> Option<&BTreeMap<String, Value>> {
        ratification::done(&self.deliveries, &self.record.digest, effect)
    }

    /// Append one `ratification-delivery` record, or answer the failure
    /// that kept it out.
    fn note(
        &mut self,
        ctx: &Context<'_>,
        effect: Effect,
        state: &str,
        facts: Value,
    ) -> Result<(), Response> {
        let delivery = Delivery {
            record: self.record.digest.clone(),
            spec: self.record.detail.spec.clone(),
            effect,
            state: state.to_string(),
            facts: match facts {
                Value::Object(map) => map.into_iter().collect(),
                _ => BTreeMap::new(),
            },
        };
        ratification::append_delivery(&mut self.chain, &delivery, &now(ctx))
            .map_err(|e| failed(&e.to_string()))?;
        self.deliveries.push(delivery);
        Ok(())
    }
}

fn text(facts: &BTreeMap<String, Value>, key: &str) -> String {
    facts
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A failed effect that carries a word: exit 4 (section 3.6 step 3,
/// `refresh-failed`).
fn failed_as(reason: &str, detail: &str) -> Response {
    Answer::new(
        json!({ "outcome": "failed", "reason": reason, "detail": detail }),
        Exit::Failed,
        format!("failed: {reason}: {detail}\n"),
    )
}

/// `land ratify <path> <spec-id>`. Exit 0 opened or `already-delivered`, 2 a
/// refusal with nothing committed or pushed, 4 a failed effect, which
/// running the verb again resumes.
///
/// # Errors
///
/// [`Usage`] when no spec id was given.
pub fn execute(ctx: &Context<'_>, path: &Path, spec_id: Option<&str>) -> Result<Response, Usage> {
    let Some(spec_id) = spec_id else {
        return Err(Usage(USAGE.to_string()));
    };
    let root = match registered(ctx.registry, path) {
        Ok(root) => root,
        Err(answer) => return Ok(answer),
    };
    let _held = match statecraft_run::lock::try_acquire(ctx.home, &root) {
        Ok(held) => held,
        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
            return Ok(crate::slice::lock_busy_answer(&e.to_string()).erase());
        }
        Err(e) => return Ok(failed(&e.to_string())),
    };
    Ok(match deliver(ctx, &root, spec_id) {
        Ok(answer) | Err(answer) => answer,
    })
}

fn delivered(outcome: &str, d: &Delivering, facts: &BTreeMap<String, Value>) -> Value {
    json!({
        "outcome": outcome,
        "spec": d.record.detail.spec,
        "record": d.record.digest,
        "pullRequest": facts.get("number"),
        "url": facts.get("url"),
        "branch": facts.get("branch"),
        "repository": facts.get("repository"),
        "commit": facts.get("commit"),
    })
}

/// The checks of section 3.5 in its order, then the three effects of
/// sections 3.6 and 3.7.
fn deliver(ctx: &Context<'_>, root: &Path, spec_id: &str) -> Result<Response, Response> {
    // `landing.default_branch` is supplied.
    let (default_branch, signed) = default_branch(root)?;
    // A `ratification` record is in force for the spec (R-4: only that
    // record is delivered).
    let (chain, _) = Chain::open(ctx.home, root).map_err(|e| failed(&e.to_string()))?;
    let records = ratification::fold(&chain).map_err(|e| failed(&e.to_string()))?;
    let record = ratification::in_force(&records, spec_id)
        .cloned()
        .ok_or_else(|| {
            refused(
                "not-ratified",
                format!("no ratification record is in force for {spec_id}"),
            )
        })?;
    let deliveries = ratification::deliveries(&chain).map_err(|e| failed(&e.to_string()))?;
    let mut d = Delivering {
        chain,
        record,
        deliveries,
    };
    // Section 3.7: a delivered record answers `already-delivered`, naming
    // the pull request, and nothing is read from the remote.
    if let Some(facts) = d.done(Effect::PullRequest) {
        let summary = format!(
            "already-delivered: pull request {} ({})\n",
            facts.get("number").cloned().unwrap_or_default(),
            text(facts, "url")
        );
        return Ok(Answer::new(
            delivered("already-delivered", &d, facts),
            Exit::Ok,
            summary,
        ));
    }
    let recorded = d.record.detail.clone();

    // After a fetch, the bytes at the remote default branch tip are the
    // bytes the owner bound. A tip that advanced without changing them is
    // not a refusal.
    let tip = deliver::fetch_tip(root, &default_branch).map_err(|e| failed(&e))?;
    let Some(at_tip) = text_at(root, &tip, spec_id) else {
        return Err(stale_draft(&recorded.sha256, "absent", &tip));
    };
    let current = at_tip.sha256();
    if current != recorded.sha256 {
        return Err(stale_draft(&recorded.sha256, &current, &tip));
    }
    // Its status there is `draft`.
    let status = at_tip.status();
    if status.as_deref() != Some("draft") {
        return Err(refused(
            "not-draft",
            format!(
                "{spec_id} reads status {} at {tip}",
                status.as_deref().unwrap_or("absent")
            ),
        ));
    }
    // The base's producer configuration and pinned producer resolve, as
    // spec 085 section 3.4 step 3 resolves them.
    let unresolved = |e: String| refused("producer-unresolved", e);
    let program = crate::judge::program(root).map_err(unresolved)?;
    let base = crate::coverage::export(root, &tip).map_err(unresolved)?;

    let repository = statecraft_home::setup::repository_slug(root).ok_or_else(|| {
        refused(
            "origin-not-github",
            "the remote `origin` does not name a GitHub repository",
        )
    })?;
    // Section 3.6 step 2, decided from the bytes before any effect: the
    // entry holds the date of the record's `at`, the sha256, the head and
    // the record's digest, and nothing an operator typed.
    let date: String = recorded.at.chars().take(10).collect();
    let entry = change::entry(&date, &recorded.sha256, &recorded.head, &d.record.digest);
    let edited = change::edit(&at_tip.bytes, &entry).map_err(|e| {
        refused(
            e.word(),
            format!(
                "{} at {tip} does not hold exactly one of what the edit changes",
                ratification::spec_path(spec_id)
            ),
        )
    })?;
    let branch = change::branch(spec_id);
    let title = change::title(spec_id);
    let body = change::body(
        spec_id,
        &recorded.sha256,
        &recorded.blob,
        &recorded.head,
        &d.record.digest,
        &recorded.act.body_value(),
    );

    // 1. The commit: its parent is the tip. A commit recorded done on this
    // tip is not made again.
    let commit = match d
        .done(Effect::Commit)
        .filter(|facts| text(facts, "parent") == tip)
    {
        Some(facts) => text(facts, "commit"),
        None => {
            d.note(ctx, Effect::Commit, "intent", json!({ "parent": tip }))?;
            let built = build(
                ctx,
                root,
                &Change {
                    spec_id,
                    tip: &tip,
                    before: &at_tip.bytes,
                    edited: &edited,
                    base: &base,
                    program: &program,
                    message: &format!("{title}\n"),
                    signed,
                },
            );
            match built {
                Ok((commit, tree, paths)) => {
                    let facts = json!({ "commit": commit, "tree": tree, "parent": tip,
                                        "signed": signed, "paths": paths });
                    d.note(ctx, Effect::Commit, "done", facts)?;
                    commit
                }
                Err((reason, answer)) => {
                    let facts = json!({ "parent": tip, "failure": reason });
                    d.note(ctx, Effect::Commit, "failed", facts)?;
                    return Err(answer);
                }
            }
        }
    };

    // 2. The push: `statecraft/ratify/<spec-id>` and nothing else, without
    // force. A remote branch of that name at another head is refused.
    if d.done(Effect::Push)
        .is_none_or(|f| text(f, "commit") != commit)
    {
        let facts = json!({ "branch": branch, "commit": commit,
                            "repository": repository, "remote": "origin" });
        match deliver::remote_head(root, &branch) {
            Err(e) => return Err(failed(&e)),
            Ok(Some(found)) if found != commit => {
                return Err(refused(
                    "branch-exists",
                    format!("origin already has {branch} at {found}"),
                ));
            }
            // Left open by an earlier invocation: the remote head is the
            // commit, so the push happened.
            Ok(Some(_)) => {
                d.note(ctx, Effect::Push, "intent", facts.clone())?;
                d.note(ctx, Effect::Push, "done", facts)?;
            }
            Ok(None) => {
                d.note(ctx, Effect::Push, "intent", facts.clone())?;
                if let Err(e) = deliver::push(root, &commit, &branch) {
                    let mut failure = facts;
                    failure["failure"] = Value::from(e.clone());
                    d.note(ctx, Effect::Push, "failed", failure)?;
                    return Err(failed(&e));
                }
                d.note(ctx, Effect::Push, "done", facts)?;
            }
        }
    }

    // 3. The pull request, against `landing.default_branch`, not a draft.
    // An open one for the branch is the one this verb opened before it
    // could record it.
    d.note(
        ctx,
        Effect::PullRequest,
        "intent",
        json!({ "branch": branch }),
    )?;
    let made = deliver::open_for(&repository, &branch).and_then(|found| match found {
        Some(pr) => Ok(pr),
        None => deliver::create(&repository, &branch, &default_branch, &title, &body),
    });
    let pr = match made {
        Ok(pr) => pr,
        Err(e) => {
            let facts = json!({ "branch": branch, "failure": e });
            d.note(ctx, Effect::PullRequest, "failed", facts)?;
            return Err(failed(&e));
        }
    };
    let facts = json!({
        "number": pr.number,
        "url": pr.url,
        "branch": branch,
        "base": default_branch,
        "repository": repository,
        "commit": commit,
    });
    d.note(ctx, Effect::PullRequest, "done", facts.clone())?;
    let facts: BTreeMap<String, Value> = match facts {
        Value::Object(map) => map.into_iter().collect(),
        _ => BTreeMap::new(),
    };
    let mut value = delivered("opened", &d, &facts);
    value["parent"] = Value::from(tip.clone());
    value["title"] = Value::from(title);
    value["body"] = Value::from(body);
    Ok(Answer::new(
        value,
        Exit::Ok,
        format!(
            "opened pull request {} ({}) from {branch} at {commit}\n  the spec is approved only \
             when it merges under the owner's review-exception approval; nothing was armed\n",
            pr.number, pr.url
        ),
    ))
}

/// What the ratification commit is built from.
struct Change<'a> {
    spec_id: &'a str,
    /// The remote default branch tip: the commit's parent.
    tip: &'a str,
    /// The spec's bytes at the tip, whose SHA-256 is the recorded one.
    before: &'a [u8],
    /// Step 2's edit of those bytes.
    edited: &'a [u8],
    /// The tip's export, whose ignore rules and producer configuration the
    /// build reads.
    base: &'a crate::coverage::Export,
    program: &'a str,
    message: &'a str,
    signed: bool,
}

/// Section 3.6 steps 1, 3 and 4 and the commit, in the target's Git
/// directory and in no workspace. Answers the commit, its tree and the paths
/// it changes; or the failure's word and the answer to give.
fn build(
    ctx: &Context<'_>,
    root: &Path,
    c: &Change<'_>,
) -> Result<(String, String, Vec<String>), (String, Response)> {
    let failure = |why: String| (why.clone(), failed(&why));
    let refresh_failed = |why: String| {
        (
            "refresh-failed".to_string(),
            failed_as("refresh-failed", &why),
        )
    };
    // 1. Export, to a scratch directory in the delivery exchange area of
    // the product home.
    let places = statecraft_home::launch::Places::of(ctx.home, root);
    let exchange = places.exchange.join("ratify").join(c.spec_id);
    std::fs::create_dir_all(&exchange).map_err(|e| failure(e.to_string()))?;
    let scratch = tempfile::Builder::new()
        .prefix("ratification-")
        .tempdir_in(&exchange)
        .map_err(|e| failure(e.to_string()))?;
    let tree = scratch.path().join("tree");
    std::fs::create_dir(&tree).map_err(|e| failure(e.to_string()))?;
    statecraft_run::trusted_git::export(root, c.tip, &tree).map_err(|e| failure(e.to_string()))?;
    let listed =
        statecraft_run::candidate::base_tree(root, c.tip).map_err(|e| failure(e.to_string()))?;
    let skipped = listed.gitlinks.keys().cloned().collect();
    let read = || {
        statecraft_adapter::boundary::DataRoot::open(&tree)
            .map_err(|e| e.to_string())
            .and_then(|data| crate::candidate::read(&data, &listed.paths, &skipped, &c.base.tree()))
            .map(|(files, _)| files)
    };
    let before = read().map_err(failure)?;
    // 2. The edit, of the bytes whose SHA-256 the record holds.
    let spec = tree_bound::spec_path(c.spec_id);
    if !before
        .get(&spec)
        .is_some_and(|(mode, bytes)| matches!(*mode, 0o100644 | 0o100755) && bytes == c.before)
    {
        return Err(failure(format!(
            "the export of {} does not hold the bytes read at {}",
            spec.display(),
            c.tip
        )));
    }
    std::fs::write(tree.join(&spec), c.edited).map_err(|e| failure(e.to_string()))?;
    // 3. The refresh, confined, by the producer the base pins; it must then
    // report the spec `approved` and the tree fresh.
    let probe = statecraft_adapter::boundary::own_program().map_err(|e| failure(e.to_string()))?;
    let path = std::env::var("PATH").unwrap_or_default();
    statecraft_home::refresh::refresh(&statecraft_home::refresh::Refresh {
        home: ctx.home,
        target: root,
        exchange: &exchange,
        records: &places.records,
        tree: &tree,
        program: Path::new(c.program),
        probe: &probe,
        path: &path,
        spec_id: c.spec_id,
        expect: statecraft_home::refresh::Expect::Approved,
    })
    .map_err(refresh_failed)?;
    // 4. The bound, over the tree read as data: only the spec, holding
    // exactly the edit, and paths under the declared derived directory.
    let after = read().map_err(failure)?;
    let toml = std::fs::read_to_string(c.base.tree().join("spec-spine.toml")).ok();
    let derived = statecraft_home::setup::derived_dir_of(toml.as_deref());
    let changes =
        tree_bound::bound(&before, &after, &spec, c.edited, Path::new(derived)).map_err(|p| {
            let why = format!("the change holds {}, outside {derived}", p.display());
            ("out-of-bounds".to_string(), refused("out-of-bounds", why))
        })?;
    let made =
        tree_bound::tree(root, c.tip, &changes, &scratch.path().join("index")).map_err(failure)?;
    let commit = deliver::commit(root, &made, c.tip, c.message, c.signed).map_err(|e| match e {
        CommitError::Unsigned(why) => ("unsigned".to_string(), refused("unsigned", why)),
        CommitError::Failed(why) => failure(why),
    })?;
    if deliver::tree_of(root, &commit).as_deref() != Ok(made.as_str()) {
        return Err(failure(format!(
            "commit {commit} does not hold tree {made}"
        )));
    }
    let paths = changes
        .iter()
        .map(|(p, _)| p.display().to_string())
        .collect();
    Ok((commit, made, paths))
}
