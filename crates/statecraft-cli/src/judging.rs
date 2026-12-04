//! `review run <path> <run-id>` (spec 082 sections 3.2 and 3.3): which
//! judge sessions a run's latest attempt still owes, and the refusals that
//! start none.
//!
//! The order is the verb's: the repository lock and the run (as every
//! writing review verb takes them), arming and the halt record (section 3.3
//! condition 1), the declaration committed at the run's base, the operands,
//! the acceptance in force (condition 2), the candidate recomputed now
//! (condition 3), no live attempt (condition 4), and then the slots. A slot
//! that has used its sessions refuses `judge-attempts-exhausted`.
//!
//! A slot that is owed a session is refused `capability-undeclared`: the
//! request must allow only the tools the adapter does not declare as writing
//! or executing, and no ratified adapter declares that list (spec 080
//! section 3.2, the same fact `run --mode ask` is refused on). Nothing is
//! appended and no session starts. When no slot is owed, the verb answers
//! from the record what every slot already holds.

use crate::application::{Context, Response};
use crate::decision::{self, refused};
use crate::exit::Exit;
use crate::render::Answer;
use crate::{adapters, bind, slice};
use serde_json::{Value, json};
use statecraft_review::check::{self, Declared};
use statecraft_review::verdict::Word;
use statecraft_run::work_order::{MAX_JUDGES, parse_duration};
use std::path::{Path, PathBuf};

/// A judge session's deadline when `--budget` is not given, in seconds.
pub const DEFAULT_BUDGET_SECONDS: u64 = 900;
/// The longest a judge session's deadline may be, in seconds.
pub const MAX_BUDGET_SECONDS: u64 = 3600;

/// The verb's usage line.
pub const USAGE: &str = "usage: review run <path> <run-id> [--check <name>]... [--judges <n>] \
     [--adapter <name>] [--budget <duration>]";

/// What `review run` was given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Operands {
    /// The target.
    pub path: PathBuf,
    /// The run.
    pub run_id: String,
    /// Each `--check <name>`, in the order given.
    pub checks: Vec<String>,
    /// `--judges <n>`.
    pub judges: Option<u8>,
    /// `--adapter <name>`.
    pub adapter: Option<String>,
    /// `--budget <duration>`, in seconds.
    pub budget_seconds: Option<u64>,
}

/// Read the operands. A value that cannot be read is usage; one the verb's
/// rules refuse is refused by [`run`], under the lock.
///
/// # Errors
///
/// The usage line and what was wrong.
pub fn parse(rest: &[String], absolute: impl Fn(&str) -> PathBuf) -> Result<Operands, String> {
    let mut out = Operands::default();
    let mut words = Vec::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{USAGE}; {flag} needs a value"))
        };
        match arg.as_str() {
            "--check" => out.checks.push(value("--check")?),
            "--judges" => {
                let n = value("--judges")?;
                out.judges = Some(
                    n.parse()
                        .map_err(|_| format!("{USAGE}; --judges is a count, not `{n}`"))?,
                );
            }
            "--adapter" => out.adapter = Some(value("--adapter")?),
            "--budget" => {
                let text = value("--budget")?;
                out.budget_seconds =
                    Some(parse_duration(&text).map_err(|why| format!("{USAGE}; --budget: {why}"))?);
            }
            flag if flag.starts_with("--") => return Err(format!("{USAGE}; unknown {flag}")),
            word => words.push(word),
        }
    }
    let [path, run_id] = words.as_slice() else {
        return Err(USAGE.to_string());
    };
    out.path = absolute(path);
    out.run_id = (*run_id).to_string();
    Ok(out)
}

/// The instructions of a declared check, read at the base revision and never
/// from the candidate (section 3.2).
fn instructions_at(root: &Path, base: &str, declared: &Declared) -> Result<String, String> {
    let at = format!("project.review.checks.{}", declared.name);
    let shown = statecraft_run::trusted_git::output(
        root,
        &["show", &format!("{base}:{}", declared.instructions)],
    )
    .map_err(|_| format!("{at}: the base {base} holds no {}", declared.instructions))?;
    check::instructions(declared, &shown.stdout)
}

fn out_of_bounds(member: &str, detail: String) -> Response {
    let mut answer = refused("out-of-bounds", detail);
    answer.value["member"] = Value::from(member);
    answer
}

/// `review run <path> <run-id> [--check <name>]... [--judges <n>]
/// [--adapter <name>] [--budget <duration>]`.
pub fn run(ctx: &Context<'_>, op: &Operands) -> Response {
    match judged(ctx, op) {
        Ok(answer) | Err(answer) => answer,
    }
}

fn judged(ctx: &Context<'_>, op: &Operands) -> Result<Response, Response> {
    let l = decision::load(ctx, &op.path, &op.run_id, true)?;
    let n = l.attempt.number;
    // Condition 1: armed, and no halt denies run admission (spec 050).
    if !ctx.registry.get(&l.root).is_some_and(|r| r.armed) {
        return Err(bind::unarmed_answer(&l.root).erase());
    }
    statecraft_run::halt::admit(&l.chain).map_err(|r| slice::halt_refused_answer(&r))?;
    let committed = decision::committed(&l.root, &l.attempt.base_commit)
        .map_err(|e| refused("malformed-policy", e))?;
    for name in &op.checks {
        if name != check::ACCEPTANCE && !check::is_judge_check(name, &committed.declared) {
            return Err(refused(
                "unknown-check",
                format!(
                    "`{name}` is neither a built-in check nor one the declaration at the run's \
                     base declares"
                ),
            ));
        }
    }
    if let Some(k) = op.judges.filter(|k| *k == 0 || *k > MAX_JUDGES) {
        return Err(out_of_bounds(
            "judges",
            format!("{k} judges is outside 1 to {MAX_JUDGES}"),
        ));
    }
    let budget = op.budget_seconds.unwrap_or(DEFAULT_BUDGET_SECONDS);
    if budget == 0 || budget > MAX_BUDGET_SECONDS {
        return Err(out_of_bounds(
            "budgetSeconds",
            format!("{budget} seconds is outside 1 to {MAX_BUDGET_SECONDS}"),
        ));
    }
    let ratified: Vec<String> = adapters::declarations()
        .into_iter()
        .map(|d| d.name)
        .collect();
    let adapter = match (&op.adapter, ratified.as_slice()) {
        (Some(name), _) if ratified.contains(name) => name.clone(),
        (None, [only]) => only.clone(),
        (given, _) => {
            return Err(refused(
                "adapter-not-ratified",
                format!(
                    "{} the ratified set is: {}",
                    given.as_ref().map_or_else(
                        || "`--adapter` must name one adapter;".to_string(),
                        |name| format!("`{name}` is not a ratified adapter;")
                    ),
                    ratified.join(", ")
                ),
            ));
        }
    };
    // Conditions 2 and 3: an acceptance in force that reads `accepted`, for
    // the candidate the workspace still holds.
    let acceptance = l.accepted()?.clone();
    l.unmoved(ctx, &acceptance)?;
    // Condition 4: a judge session would hold the one live slot.
    if let Some(live) = statecraft_run::session::live_attempt(&l.chain) {
        return Err(refused(
            "attempt-live",
            format!(
                "run {} attempt {} is live, and a judge session holds the one live slot",
                live.run_id, live.number
            ),
        ));
    }

    // Section 3.2: the run's review list, the policy's requirements and this
    // verb's `--check`; the count raised by `--judges` and never lowered.
    let mut asked = l.asked.clone();
    for name in &op.checks {
        if !asked.review.contains(name) {
            asked.review.push(name.clone());
        }
    }
    asked.judges = asked.judges.max(op.judges.unwrap_or(1));
    let (checks, defaulted) = decision::judge_checks(&asked, Some(&committed));
    let owed = l.fold.owed(n, &checks, asked.judges);
    if let Some(spent) = owed.iter().find(|o| o.exhausted()) {
        return Err(refused(
            "judge-attempts-exhausted",
            format!(
                "check {} slot {} has had {} sessions for this candidate and acceptance",
                spent.check, spent.slot, spent.sessions
            ),
        ));
    }
    if !owed.is_empty() {
        // A declared check's instructions are an input of the session it
        // owes, so a file the base does not hold refuses here, naming it.
        for declared in committed
            .declared
            .iter()
            .filter(|d| owed.iter().any(|o| o.check == d.name))
        {
            if let Err(e) = instructions_at(&l.root, &l.attempt.base_commit, declared) {
                return Err(refused("malformed-policy", e));
            }
        }
        let detail = format!(
            "the adapter `{adapter}` does not declare which of its tools write or execute, so a \
             judge session cannot be offered only reading tools; {} slot(s) owed, no session \
             started",
            owed.len()
        );
        let mut answer = refused(statecraft_adapter::capabilities::REASON, detail);
        answer.value["adapter"] = Value::from(adapter);
        answer.value["owed"] = json!(owed);
        return Err(answer);
    }

    // Nothing is owed: every slot holds a reading for this candidate.
    let standings = l.fold.standings(n);
    let mut slots = Vec::new();
    let mut findings = false;
    for name in &checks {
        for slot in 1..=asked.judges {
            let held = standings.iter().rfind(|s| {
                &s.check == name
                    && s.slot == slot
                    && (s.holds || (s.counts && s.verdict != Word::NoVerdict))
            });
            if let Some(s) = held {
                findings |= s.verdict == Word::Findings;
                slots.push(json!({
                    "check": name,
                    "slot": slot,
                    "verdict": s.verdict,
                    "record": s.id,
                }));
            }
        }
    }
    let mut summary = format!(
        "run {} attempt {n}: no judge session owed for candidate {}\n",
        l.run_id,
        acceptance.detail.candidate.as_deref().unwrap_or_default()
    );
    for s in &slots {
        summary.push_str(&format!(
            "  {} slot {}  {}\n",
            s["check"].as_str().unwrap_or_default(),
            s["slot"],
            s["verdict"].as_str().unwrap_or_default()
        ));
    }
    Ok(Answer::new(
        json!({
            "run": l.run_id,
            "attempt": n,
            "candidate": acceptance.detail.candidate,
            "acceptance": acceptance.id,
            "checks": checks,
            "defaulted": defaulted,
            "judges": asked.judges,
            "budgetSeconds": budget,
            "adapter": adapter,
            "sessions": 0,
            "slots": slots,
        }),
        if findings { Exit::Finding } else { Exit::Ok },
        summary,
    ))
}
