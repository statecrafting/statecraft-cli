//! `land open` and `land record` (spec 082 sections 3.9 and 3.10).
//!
//! `land open` is the one verb that publishes a candidate: one commit whose
//! tree is the accepted candidate's on the run's base, under the committed
//! completion policy one more that marks the spec complete (spec 085), one
//! push of a branch named from the run, one pull request. Each effect is bracketed in the run
//! record by a `delivery` record of state `intent` and one of `done` or
//! `failed`; run again, the verb repeats no effect recorded `done` and
//! reconciles one left open by reading whether it happened. `land record`
//! reads that pull request and appends, once, how it ended.
//!
//! The Git and GitHub effects are `statecraft_land::deliver`'s, run with the
//! operator's own `git` and `gh`; the record and the order are this module's.

use crate::application::{Context, Response, Usage, failed};
use crate::attempt_chain;
use crate::decision::{self, Loaded, judge_checks, now, refused};
use crate::exit::Exit;
use crate::render::Answer;
use serde_json::{Value, json};
use statecraft_land::deliver::{self, CommitError, Standing};
use statecraft_review::decision::{Decider, Disposition, FailedCheck, Value as Decided};
use statecraft_review::policy::slots;
use statecraft_review::verdict::Word;
use statecraft_run::review::{self, DELIVERY_SUBJECT, Delivery, Effect, Recorded};
use std::collections::BTreeMap;
use std::path::Path;

/// `inside-run-attempt` when this process runs inside a run attempt (spec
/// 063 section 3.9): the attempt binding is present, even empty. Checked
/// before anything else is read.
#[must_use]
pub fn inside_run_attempt() -> Option<Response> {
    ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
        .then(|| {
            refused(
                "inside-run-attempt",
                "land open publishes, and is refused inside a run attempt",
            )
        })
}

/// The latest record of one effect of the attempt that is not an intent.
fn settled(l: &Loaded, effect: Effect) -> Option<&Recorded<Delivery>> {
    let n = l.attempt.number;
    l.fold
        .deliveries
        .iter()
        .rfind(|d| d.attempt == n && d.detail.effect == effect && d.detail.state != "intent")
}

fn done(l: &Loaded, effect: Effect) -> Option<&BTreeMap<String, Value>> {
    settled(l, effect)
        .filter(|d| d.detail.state == "done")
        .map(|d| &d.detail.facts)
}

fn text(facts: &BTreeMap<String, Value>, key: &str) -> String {
    facts
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Append one delivery record for the latest attempt, or answer the
/// failure that kept it out.
fn note(
    ctx: &Context<'_>,
    l: &mut Loaded,
    effect: Effect,
    state: &str,
    candidate: &str,
    facts: Value,
) -> Result<(), Response> {
    let n = l.attempt.number;
    note_at(ctx, l, n, effect, state, candidate, facts)
}

/// [`note`], for a named attempt.
fn note_at(
    ctx: &Context<'_>,
    l: &mut Loaded,
    n: u32,
    effect: Effect,
    state: &str,
    candidate: &str,
    facts: Value,
) -> Result<(), Response> {
    let facts: BTreeMap<String, Value> = match facts {
        Value::Object(map) => map.into_iter().collect(),
        _ => BTreeMap::new(),
    };
    let record = Delivery {
        effect,
        state: state.to_string(),
        candidate: candidate.to_string(),
        facts,
    };
    let recorded = review::append(
        &mut l.chain,
        &l.run_id,
        n,
        DELIVERY_SUBJECT,
        "delivery",
        &record,
        &now(ctx),
    )
    .map_err(|e| failed(&e.to_string()))?;
    l.fold.deliveries.push(recorded);
    Ok(())
}

/// The intent's contract digest, as the attempt recorded it.
fn contract_digest(l: &Loaded) -> Option<String> {
    let n = l.attempt.number;
    l.chain
        .entries()
        .iter()
        .rfind(|e| {
            e.kind == statecraft_run::Kind::Intent
                && e.run_id == l.run_id
                && e.attempt == n
                && e.subject == statecraft_run::session::INTENT_SUBJECT
        })
        .and_then(|e| e.detail["contract"]["digest"].as_str().map(str::to_owned))
}

/// The spec's title as the producer reports it, or none.
fn title(root: &Path, spec_id: &str) -> String {
    use statecraft_run::report::ReportSource;
    let title = crate::judge::report_source(root)
        .and_then(|producer| producer.corpus_report(root))
        .ok()
        .and_then(|report| {
            report
                .ready
                .into_iter()
                .find(|r| r.id == spec_id)
                .map(|r| r.title)
        })
        .filter(|t| !t.trim().is_empty() && !t.contains(['\n', '\r']));
    match title {
        Some(t) => format!("{spec_id}: {t}"),
        None => spec_id.to_string(),
    }
}

/// The body of section 3.10: one line per fact under a label this product
/// fixes. Every value is an identifier, a digest, a count or a word from a
/// closed set; no summary, reason or name is written.
fn body(
    l: &Loaded,
    acceptance: &Recorded<review::Acceptance>,
    decided: &Recorded<statecraft_review::decision::Decision>,
    completion: Option<&review::Completion>,
) -> String {
    let n = l.attempt.number;
    let a = &acceptance.detail;
    let none = || "none".to_string();
    let mut lines = vec![
        format!("Statecraft-Run: {} attempt {n}", l.run_id),
        format!(
            "Statecraft-Spec: {} contract {}",
            statecraft_run::spec_return::spec_of_run(&l.chain, &l.run_id),
            contract_digest(l).unwrap_or_else(none)
        ),
        format!("Statecraft-Base: {}", l.attempt.base_commit),
        format!(
            "Statecraft-Candidate: {} tree {}",
            a.candidate.clone().unwrap_or_else(none),
            a.tree.clone().unwrap_or_else(none)
        ),
        format!(
            "Statecraft-Acceptance: accepted {} receipt {}",
            acceptance.digest,
            a.receipt_digest.clone().unwrap_or_else(none)
        ),
    ];
    let committed = decision::committed(&l.root, &l.attempt.base_commit).ok();
    let (checks, _) = judge_checks(&l.asked, committed.as_ref());
    let standings = l.fold.standings(n);
    for check in &checks {
        let passed: Vec<_> = slots(&standings, check)
            .into_iter()
            .filter(|s| s.verdict == Word::NoFindings)
            .collect();
        let least = passed.iter().map(|s| s.independence).min().flatten();
        lines.push(format!(
            "Statecraft-Review: {check} {}/{} no-findings {}",
            passed.len(),
            l.asked.judges,
            least
                .and_then(|i| serde_json::to_value(i).ok())
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(none)
        ));
    }
    let count = |d: Disposition| {
        decided
            .detail
            .findings
            .iter()
            .filter(|f| f.disposition == d)
            .count()
    };
    lines.push(format!(
        "Statecraft-Findings: {} blocking, {} waived, {} not blocking",
        count(Disposition::Carried),
        count(Disposition::Waived),
        count(Disposition::NotBlocking)
    ));
    lines.push(format!(
        "Statecraft-Decision: land by {} {}",
        match &decided.detail.by {
            Decider::Policy { digest, .. } => format!("policy {digest}"),
            Decider::Operator { .. } => "operator".to_string(),
        },
        decided.digest
    ));
    // Spec 085 section 3.5: whether delivery completed the spec, after the
    // decision. The delivered commit's message is written before that is
    // known, so it carries no such line.
    if let Some(completion) = completion {
        lines.push(format!(
            "Statecraft-Completion: {}",
            completion.body_value()
        ));
    }
    lines.join("\n") + "\n"
}

/// The commit of section 3.9 effect 1, compared with the accepted tree
/// before and after it is made; or why not, with the answer to give.
fn make_commit(
    root: &Path,
    candidate: &str,
    tree: &str,
    base: &str,
    message: &str,
    signed: bool,
) -> Result<String, (String, Response)> {
    let failure = |why: String| (why.clone(), failed(&why));
    if deliver::tree_of(root, candidate).as_deref() != Ok(tree) {
        return Err(failure(format!(
            "candidate {candidate} does not name the accepted tree {tree}"
        )));
    }
    // Spec 150 section 3.3: with a commit-signing key in the host directory,
    // the agent-branch commit is signed by that key only.
    let made = crate::commit_key::delivery_commit(root, tree, base, message, signed).map_err(
        |e| match e {
            CommitError::Unsigned(why) => (why.clone(), refused("unsigned", why)),
            CommitError::Failed(why) => failure(why),
        },
    )?;
    if deliver::tree_of(root, &made).as_deref() != Ok(tree) {
        return Err(failure(format!(
            "commit {made} does not hold the accepted tree {tree}"
        )));
    }
    Ok(made)
}

fn opened(outcome: &str, facts: &BTreeMap<String, Value>, summary: &str) -> Response {
    let value = json!({
        "outcome": outcome,
        "pullRequest": facts.get("number"),
        "url": facts.get("url"),
        "branch": facts.get("branch"),
        "repository": facts.get("repository"),
    });
    Answer::new(value, Exit::Ok, summary.to_string())
}

/// Effect 1 of a delivery or a redelivery: one commit of `tree` on
/// `parent`, and, under the completion policy, the completion commit after
/// it (spec 085). Completion is decided once, before the effect, and
/// recorded with it; a resumed delivery reads the answer and decides nothing
/// again. Answers the commit, the head and the completion.
fn commit_effect(
    ctx: &Context<'_>,
    l: &mut Loaded,
    candidate: &str,
    tree: &str,
    parent: &str,
    message: &str,
    signed: bool,
) -> Result<(String, String, Option<review::Completion>), Response> {
    if let Some(facts) = done(l, Effect::Commit) {
        let commit = text(facts, "commit");
        let head = facts
            .get("head")
            .and_then(Value::as_str)
            .map_or_else(|| commit.clone(), str::to_owned);
        let completion = facts
            .get("completion")
            .and_then(|v| serde_json::from_value::<review::Completion>(v.clone()).ok());
        return Ok((commit, head, completion));
    }
    let decision = crate::completion::decide(l)?;
    note(ctx, l, Effect::Commit, "intent", candidate, json!({}))?;
    match make_commit(&l.root, candidate, tree, parent, message, signed) {
        Ok(made) => {
            let completion = crate::completion::complete(ctx, l, decision, &made, signed);
            let head = completion.commit.clone().unwrap_or_else(|| made.clone());
            let facts = json!({
                "commit": made, "tree": tree, "parent": parent, "signed": signed,
                "head": head, "completion": completion,
            });
            note(ctx, l, Effect::Commit, "done", candidate, facts)?;
            Ok((made, head, Some(completion)))
        }
        Err((why, answer)) => {
            note(
                ctx,
                l,
                Effect::Commit,
                "failed",
                candidate,
                json!({ "failure": why }),
            )?;
            Err(answer)
        }
    }
}

/// `land open <path> <run-id>`: deliver a landed candidate as one pull
/// request (section 3.9). Exit 0 opened or `already-delivered`, 2 a refusal,
/// 4 a failed effect, which running the verb again resumes.
///
/// # Errors
///
/// [`Usage`] when no run id was given.
pub fn open(ctx: &Context<'_>, path: &Path, run_id: Option<&str>) -> Result<Response, Usage> {
    let Some(run_id) = run_id else {
        return Err(Usage("usage: land open <path> <run-id>".to_string()));
    };
    let mut l = match decision::load(ctx, path, run_id, true) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    Ok(match deliver(ctx, &mut l) {
        Ok(answer) | Err(answer) => answer,
    })
}

fn deliver(ctx: &Context<'_>, l: &mut Loaded) -> Result<Response, Response> {
    let n = l.attempt.number;
    let branch = attempt_chain::delivery_branch(&l.fold, &l.run_id, n);
    // Spec 154 section 3.6, before anything is written anywhere.
    if let Some(delegation) = attempt_chain::recorded(&l.chain, &l.run_id, n) {
        attempt_chain::within_prefix(&delegation, &branch)?;
    }
    // Spec 154 section 3.4: no route mints a delegated run's GitHub token yet,
    // and the operator's credential never stands in for it.
    if statecraft_run::spec_return::delegation_of_run(&l.chain, &l.run_id).is_some() {
        return Err(refused(
            "github-token-unavailable",
            format!(
                "run {} was started under a delegation, and no GitHub token can be had for one \
                 yet; its work stays local",
                l.run_id
            ),
        ));
    }
    if let Some(facts) = done(l, Effect::PullRequest) {
        let summary = format!(
            "already-delivered: pull request {} ({})\n",
            facts.get("number").cloned().unwrap_or_default(),
            text(facts, "url")
        );
        return Ok(opened("already-delivered", &facts.clone(), &summary));
    }
    let base = l.attempt.base_commit.clone();
    let (policy, signed) =
        deliver::policy_at(&l.root, &base).map_err(|e| refused("landing-unsupplied", e))?;
    let default_branch = policy
        .require(&["default_branch"])
        .map_err(|e| refused("landing-unsupplied", e))?
        .remove("default_branch")
        .and_then(|s| s.value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let decided = match l.fold.decision(n) {
        Some(d) if d.detail.value == Decided::Land => d.clone(),
        Some(d) => {
            return Err(refused(
                "not-landed",
                format!("the decision in force ({}) is hold", d.id),
            ));
        }
        None => {
            return Err(refused(
                "not-landed",
                "no decision is in force for the candidate and acceptance in force",
            ));
        }
    };
    let acceptance = l.accepted()?.clone();
    l.unmoved(ctx, &acceptance)?;
    match deliver::base_on(&l.root, &base, &default_branch) {
        Ok(true) => {}
        Ok(false) => {
            return Err(refused(
                "base-not-on-default-branch",
                format!("the run's base {base} is not an ancestor of origin's {default_branch}"),
            ));
        }
        Err(e) => return Err(failed(&e)),
    }
    let repository = statecraft_home::setup::repository_slug(&l.root).ok_or_else(|| {
        refused(
            "origin-not-github",
            "the remote `origin` does not name a GitHub repository",
        )
    })?;
    // Spec 087 section 3.5: an earlier attempt delivered to the run's pull
    // request, so this one is a redelivery to it.
    if let Some(prior) = l.fold.delivered().filter(|d| d.attempt != n) {
        return redeliver(ctx, l, &prior, &acceptance, &decided, signed);
    }
    let candidate = acceptance.detail.candidate.clone().unwrap_or_default();
    let tree = acceptance.detail.tree.clone().unwrap_or_default();
    // Spec 135 section 3.4 point 5: the title names the spec the run is for,
    // and a revision's says which return it answers.
    let spec_id = statecraft_run::spec_return::spec_of_run(&l.chain, &l.run_id);
    let title = if statecraft_run::spec_return::revision_of_run(&l.chain, &l.run_id).is_none() {
        title(&l.root, &spec_id)
    } else {
        format!("{spec_id}: revision of the returned draft ({})", l.run_id)
    };

    // 1. The commit. Its tree is the one spec 084's build wrote from the
    // workspace read as data and acceptance recorded; nothing is read from
    // the attempt's own object directory.
    let message = format!("{title}\n\n{}", body(l, &acceptance, &decided, None));
    let (commit, head, completion) =
        commit_effect(ctx, l, &candidate, &tree, &base, &message, signed)?;

    let body = body(l, &acceptance, &decided, completion.as_ref());

    // 2. The push: the run's branch and nothing else, without force. Its
    // head is the completion commit when there is one, so the one push
    // carries both commits.
    if done(l, Effect::Push).is_none() {
        let facts = json!({ "branch": branch, "commit": commit, "head": head, "repository": repository, "remote": "origin" });
        match deliver::remote_head(&l.root, &branch) {
            Err(e) => return Err(failed(&e)),
            Ok(Some(found)) if found != head => {
                return Err(refused(
                    "branch-exists",
                    format!("origin already has {branch} at {found}"),
                ));
            }
            Ok(Some(_)) => {
                note(ctx, l, Effect::Push, "intent", &candidate, facts.clone())?;
                note(ctx, l, Effect::Push, "done", &candidate, facts)?;
            }
            Ok(None) => {
                note(ctx, l, Effect::Push, "intent", &candidate, facts.clone())?;
                if let Err(e) = deliver::push(&l.root, &head, &branch) {
                    let mut failure = facts;
                    failure["failure"] = Value::from(e.clone());
                    note(ctx, l, Effect::Push, "failed", &candidate, failure)?;
                    return Err(failed(&e));
                }
                note(ctx, l, Effect::Push, "done", &candidate, facts)?;
            }
        }
    }

    // 3. The pull request: one per candidate, so an open one for the branch
    // is the one this verb opened before it could record it.
    note(
        ctx,
        l,
        Effect::PullRequest,
        "intent",
        &candidate,
        json!({ "branch": branch }),
    )?;
    let made = deliver::open_for(&repository, &branch).and_then(|found| match found {
        Some(pr) => Ok(pr),
        None => deliver::create(&repository, &branch, &default_branch, &title, &body),
    });
    let pr = match made {
        Ok(pr) => pr,
        Err(e) => {
            note(
                ctx,
                l,
                Effect::PullRequest,
                "failed",
                &candidate,
                json!({ "branch": branch, "failure": e }),
            )?;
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
        "head": head,
    });
    note(
        ctx,
        l,
        Effect::PullRequest,
        "done",
        &candidate,
        facts.clone(),
    )?;
    let facts: BTreeMap<String, Value> = match facts {
        Value::Object(map) => map.into_iter().collect(),
        _ => BTreeMap::new(),
    };
    let summary = format!(
        "opened pull request {} ({}) from {branch} at {head}\n  completion: {}\n",
        pr.number,
        pr.url,
        completion.as_ref().map_or_else(
            || "not recorded".to_string(),
            review::Completion::body_value
        )
    );
    let mut answer = opened("opened", &facts, &summary);
    answer.value["commit"] = Value::from(commit);
    answer.value["head"] = Value::from(head);
    answer.value["completion"] = serde_json::to_value(&completion).unwrap_or(Value::Null);
    answer.value["title"] = Value::from(title);
    answer.value["body"] = Value::from(body);
    Ok(answer)
}

/// A redelivery (spec 087 section 3.5): the latest attempt, decided `land`
/// after a hold on the failed outer result of the delivered attempt, as one
/// commit on the delivered head, pushed without force to the run's branch,
/// with the pull request disarmed first and its body regenerated. Each row
/// of section 3.5's table is checked in order, after spec 082's checks.
fn redeliver(
    ctx: &Context<'_>,
    l: &mut Loaded,
    prior: &review::Delivered,
    acceptance: &Recorded<review::Acceptance>,
    decided: &Recorded<statecraft_review::decision::Decision>,
    signed: bool,
) -> Result<Response, Response> {
    let n = l.attempt.number;
    let number = prior
        .facts
        .get("number")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let repository = text(&prior.facts, "repository");
    let branch = text(&prior.facts, "branch");
    // 1. The pull request is open.
    let closed = |why: String| refused("pull-request-closed", why);
    if let Some(end) = l
        .fold
        .deliveries
        .iter()
        .rfind(|d| d.attempt == prior.attempt && d.detail.effect == Effect::End)
    {
        return Err(closed(format!(
            "pull request {number} is recorded {}",
            end.detail.state
        )));
    }
    let armed = match deliver::read(&repository, number) {
        Ok(Standing::Open { armed, .. }) => armed,
        Ok(Standing::Merged(_)) => return Err(closed(format!("pull request {number} merged"))),
        Ok(Standing::Closed) => return Err(closed(format!("pull request {number} was closed"))),
        Err(e) => return Err(failed(&e.reason())),
    };
    // 2. A hold on a failed outer result stands between the two deliveries.
    let answered = l
        .fold
        .held_on(prior.attempt)
        .filter(|_| {
            l.fold
                .outer_result(prior.attempt)
                .is_some_and(|r| r.detail.result == "failed")
        })
        .and_then(|d| d.detail.delivery.as_ref())
        .map(|o| o.result.clone())
        .ok_or_else(|| {
            refused(
                "not-held-after-delivery",
                format!(
                    "attempt {} was delivered and no hold on a failed outer result of it is in \
                     force before attempt {n}",
                    prior.attempt
                ),
            )
        })?;
    // 3. The branch head is the delivered head, or, resumed, this
    // redelivery's own.
    let own = done(l, Effect::Commit).map(|facts| text(facts, "head"));
    match deliver::remote_head(&l.root, &branch) {
        Err(e) => return Err(failed(&e)),
        Ok(found) if found.as_deref() == Some(&prior.head) || found.is_some() && found == own => {}
        Ok(found) => {
            return Err(refused(
                "branch-moved",
                format!(
                    "origin's {branch} is at {}, and the delivered head is {}",
                    found.as_deref().unwrap_or("nothing"),
                    prior.head
                ),
            ));
        }
    }
    // 4. The attempt bound counts every delivery.
    let bound = decision::committed(&l.root, &l.attempt.base_commit)
        .map_err(|e| refused("malformed-policy", e))?
        .policy
        .max_attempts
        .value;
    let earlier = l.fold.delivered_attempts().len();
    if earlier >= usize::from(bound) {
        return Err(refused(
            "rework-bound",
            format!("the run has {earlier} deliveries and the bound is {bound}"),
        ));
    }

    let candidate = acceptance.detail.candidate.clone().unwrap_or_default();
    let tree = acceptance.detail.tree.clone().unwrap_or_default();
    let message = format!("statecraft: {} attempt {n}\n", l.run_id);
    let (commit, head, completion) =
        commit_effect(ctx, l, &candidate, &tree, &prior.head, &message, signed)?;

    // 2. Disarm: an arming made for the failed head must not carry over.
    let mut disarmed = false;
    if armed {
        let facts = json!({ "number": number, "repository": repository });
        note(ctx, l, Effect::Disarm, "intent", &candidate, facts.clone())?;
        if let Err(e) = deliver::disarm(&repository, number) {
            let mut failure = facts;
            failure["failure"] = Value::from(e.clone());
            note(ctx, l, Effect::Disarm, "failed", &candidate, failure)?;
            return Err(failed(&e));
        }
        note(ctx, l, Effect::Disarm, "done", &candidate, facts)?;
        disarmed = true;
    }

    // 3. The push: a fast-forward of the delivered branch, or refused.
    if done(l, Effect::Push).is_none() {
        let facts = json!({ "branch": branch, "commit": commit, "head": head,
                            "parent": prior.head, "repository": repository, "remote": "origin" });
        note(ctx, l, Effect::Push, "intent", &candidate, facts.clone())?;
        let pushed = match deliver::remote_head(&l.root, &branch) {
            Ok(Some(found)) if found == head => Ok(()),
            Ok(_) => deliver::push(&l.root, &head, &branch),
            Err(e) => Err(e),
        };
        if let Err(e) = pushed {
            let mut failure = facts;
            failure["failure"] = Value::from(e.clone());
            note(ctx, l, Effect::Push, "failed", &candidate, failure)?;
            return Err(failed(&e));
        }
        note(ctx, l, Effect::Push, "done", &candidate, facts)?;
    }

    // 4. The body, regenerated for this attempt, with the redelivery line
    // after `Statecraft-Run`.
    let generated = body(l, acceptance, decided, completion.as_ref());
    let mut lines: Vec<&str> = generated.lines().collect();
    let line = format!("Statecraft-Redelivery: {earlier} after {answered}");
    lines.insert(1.min(lines.len()), &line);
    let body = lines.join("\n") + "\n";
    note(
        ctx,
        l,
        Effect::PullRequest,
        "intent",
        &candidate,
        json!({ "branch": branch, "number": number }),
    )?;
    if let Err(e) = deliver::edit_body(&repository, number, &body) {
        note(
            ctx,
            l,
            Effect::PullRequest,
            "failed",
            &candidate,
            json!({ "branch": branch, "number": number, "failure": e }),
        )?;
        return Err(failed(&e));
    }
    let facts = json!({
        "number": number,
        "url": prior.facts.get("url"),
        "branch": branch,
        "base": prior.facts.get("base"),
        "repository": repository,
        "commit": commit,
        "parent": prior.head,
        "head": head,
        "redelivery": earlier,
        "answers": answered,
    });
    note(
        ctx,
        l,
        Effect::PullRequest,
        "done",
        &candidate,
        facts.clone(),
    )?;
    let facts: BTreeMap<String, Value> = match facts {
        Value::Object(map) => map.into_iter().collect(),
        _ => BTreeMap::new(),
    };
    let summary = format!(
        "redelivered attempt {n} to pull request {number} on {branch} at {head} \
         (parent {}){}\n",
        prior.head,
        if disarmed {
            ", auto-merge disabled first"
        } else {
            ""
        }
    );
    let mut answer = opened("redelivered", &facts, &summary);
    answer.value["commit"] = Value::from(commit);
    answer.value["parent"] = Value::from(prior.head.clone());
    answer.value["head"] = Value::from(head);
    answer.value["completion"] = serde_json::to_value(&completion).unwrap_or(Value::Null);
    answer.value["disarmed"] = Value::from(disarmed);
    answer.value["redelivery"] = Value::from(earlier);
    answer.value["answers"] = Value::from(answered);
    answer.value["body"] = Value::from(body);
    Ok(answer)
}

/// `land record <path> <run-id>`: read the run's delivered pull request
/// and append, once, how it ended (spec 082 section 3.10). While it is open,
/// read the outer gate for the delivered head and append, once, what it said
/// (spec 087 section 3.2). Exit 0 merged, now or before; 1 still open or
/// closed; 2 `not-delivered`; 4 a failed read.
///
/// # Errors
///
/// [`Usage`] when no run id was given.
pub fn record(ctx: &Context<'_>, path: &Path, run_id: Option<&str>) -> Result<Response, Usage> {
    let Some(run_id) = run_id else {
        return Err(Usage("usage: land record <path> <run-id>".to_string()));
    };
    let mut l = match decision::load(ctx, path, run_id, true) {
        Ok(l) => l,
        Err(answer) => return Ok(answer),
    };
    let answer = |state: &str, merge: Option<&Value>, number: &Value| {
        let exit = if state == "merged" {
            Exit::Ok
        } else {
            Exit::Finding
        };
        let summary = format!("pull request {number} is {state}\n");
        Answer::new(
            json!({ "outcome": state, "pullRequest": number, "mergeCommit": merge,
                    "outerResult": null, "headMoved": false }),
            exit,
            summary,
        )
    };
    // Spec 087 section 3.5: a run has one pull request, however many
    // attempts delivered to it, so it is the run's latest delivery that is
    // read, whichever attempt made it.
    let Some(delivered) = l.fold.delivered() else {
        return Ok(refused(
            "not-delivered",
            "the run has no opened pull request",
        ));
    };
    if let Some(end) = l
        .fold
        .deliveries
        .iter()
        .rfind(|d| d.attempt == delivered.attempt && d.detail.effect == Effect::End)
    {
        let facts = &end.detail.facts;
        return Ok(answer(
            &end.detail.state,
            facts.get("mergeCommit"),
            facts.get("number").unwrap_or(&Value::Null),
        ));
    }
    let opened = &delivered.facts;
    let number = opened.get("number").cloned().unwrap_or_default();
    let repository = text(opened, "repository");
    let candidate = l
        .fold
        .deliveries
        .iter()
        .rfind(|d| d.attempt == delivered.attempt)
        .map(|d| d.detail.candidate.clone())
        .unwrap_or_default();
    let standing = match deliver::read(&repository, number.as_u64().unwrap_or_default()) {
        Ok(standing) => standing,
        Err(e) => return Ok(failed(&e.reason())),
    };
    let (state, merge) = match standing {
        Standing::Open { head, .. } => {
            return Ok(outer(
                ctx,
                &mut l,
                &delivered,
                &head,
                answer("open", None, &number),
            ));
        }
        Standing::Merged(merge) => ("merged", merge.map(Value::from)),
        Standing::Closed => ("closed", None),
    };
    let facts = json!({ "number": number, "mergeCommit": merge });
    let attempt = delivered.attempt;
    if let Err(answer) = note_at(ctx, &mut l, attempt, Effect::End, state, &candidate, facts) {
        return Ok(answer);
    }
    Ok(answer(state, merge.as_ref(), &number))
}

/// Section 3.2 of spec 087 for an open pull request at `current`.
fn outer(
    ctx: &Context<'_>,
    l: &mut Loaded,
    delivered: &review::Delivered,
    current: &str,
    mut answer: Response,
) -> Response {
    // 1. Somebody pushed to the branch: nothing is appended.
    if current != delivered.head {
        answer.value["headMoved"] = Value::from(true);
        answer.value["deliveredHead"] = Value::from(delivered.head.clone());
        answer.value["currentHead"] = Value::from(current);
        answer.summary.push_str(&format!(
            "  head-moved: delivered {}, now {current}\n",
            delivered.head
        ));
        return answer;
    }
    // 4, read first: a result already recorded for this head is answered.
    let word = |r: &str| {
        let mut answer = answer.clone();
        answer.value["outerResult"] = Value::from(r);
        answer.summary.push_str(&format!("  outer result: {r}\n"));
        answer
    };
    if let Some(recorded) = l.fold.outer_result(delivered.attempt) {
        return word(&recorded.detail.result);
    }
    let number = delivered
        .facts
        .get("number")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let repository = text(&delivered.facts, "repository");
    // 2 and 3: the review, then the required checks.
    let gate = match deliver::outer_gate(&l.root, &repository, number, &delivered.head) {
        Ok(gate) => gate,
        Err(e) => return failed(&e.reason()),
    };
    let deliver::Gate::Ended {
        review: outcome,
        check_run,
        findings,
        failed: checks,
        exception_waiting,
    } = gate
    else {
        answer
            .summary
            .push_str("  outer result: none, the review has not ended\n");
        return answer;
    };
    let (findings, truncated) = statecraft_review::verdict::hosted_findings(findings.as_ref());
    let result = review::DeliveryResult {
        result: review::DeliveryResult::word(&outcome, !checks.is_empty()).to_string(),
        delivery: delivered.id.clone(),
        head: delivered.head.clone(),
        pull_request: number,
        review: outcome,
        check_run,
        findings,
        truncated,
        failed_checks: checks
            .into_iter()
            .map(|(name, conclusion)| FailedCheck { name, conclusion })
            .collect(),
        exception_waiting,
    };
    let recorded = review::append(
        &mut l.chain,
        &l.run_id,
        delivered.attempt,
        review::DELIVERY_RESULT_SUBJECT,
        "delivery-result",
        &result,
        &now(ctx),
    );
    match recorded {
        Ok(recorded) => {
            let mut answer = word(&recorded.detail.result);
            answer.value["resultRecord"] = Value::from(recorded.id.clone());
            l.fold.results.push(recorded);
            answer
        }
        Err(e) => failed(&e.to_string()),
    }
}
