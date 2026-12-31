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
//! Each owed slot is then launched, one after another and in the order the
//! checks and slots are listed, as a session restricted to the adapter's
//! reading class inside the reading confinement (`statecraft_home::judge`).
//! An adapter that declares no tool classes is refused
//! `capability-undeclared` before any session. A session is bracketed by a
//! `judge-session` intent and outcome, and its verdict, read by
//! `statecraft_review::verdict::of_session`, is appended between them, bound
//! to the candidate and the acceptance in force. A diff over the limit starts
//! no session and records `no-verdict`, `oversized`. The verb then answers
//! what every slot holds: 0 when every slot holds `no-findings`, 1 otherwise.

use crate::application::{Context, Response, failed};
use crate::decision::{self, refused};
use crate::exit::Exit;
use crate::render::Answer;
use crate::{adapters, bind, slice};
use serde_json::{Value, json};
use statecraft_adapter::capabilities::ToolClasses;
use statecraft_review::check::{self, Declared};
use statecraft_review::inputs::Inputs;
use statecraft_review::verdict::{Party, Reason, SessionEnd, Verdict, Word, independence};
use statecraft_run::review::{
    Acceptance, JUDGE_INTENT_SUBJECT, Owed, Recorded, VERDICT_SUBJECT, VerdictRecord,
};
use statecraft_run::work_order::{MAX_JUDGES, parse_duration};
use statecraft_run::{Entry, Identity, Kind};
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
    let mut l = decision::load(ctx, &op.path, &op.run_id, true)?;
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
    let mut sessions = Vec::new();
    if !owed.is_empty() {
        // A declared check's instructions are an input of the session it
        // owes, so a file the base does not hold refuses here, naming it.
        let mut instructions = std::collections::BTreeMap::new();
        for name in owed.iter().map(|o| o.check.as_str()) {
            let text = match committed.declared.iter().find(|d| d.name == name) {
                Some(declared) => instructions_at(&l.root, &l.attempt.base_commit, declared)
                    .map_err(|e| refused("malformed-policy", e))?,
                None => check::builtin(name).unwrap_or_default().to_string(),
            };
            instructions.insert(name.to_string(), text);
        }
        let declared = adapters::capabilities();
        let Ok(classes) = declared.require_tool_classes(&adapter) else {
            let mut answer = refused(
                statecraft_adapter::capabilities::REASON,
                format!(
                    "the adapter `{adapter}` does not declare `tool_classes`, so a judge session \
                     cannot be offered only reading tools; {} slot(s) owed, no session started",
                    owed.len()
                ),
            );
            answer.value["adapter"] = Value::from(adapter);
            answer.value["owed"] = json!(owed);
            return Err(answer);
        };
        let launch = Launch::prepare(ctx, &l, &acceptance)?;
        let intent = json!({
            "review": asked.review,
            "judges": asked.judges,
            "adapter": adapter,
            "budgetSeconds": budget,
        });
        for slot in &owed {
            let inputs = Inputs::new(
                &instructions[&slot.check],
                &launch.spec,
                &launch.contract,
                &launch.diff,
                &launch.acceptance,
            );
            sessions.push(launch.judge(
                ctx, &mut l, slot, &inputs, classes, &intent, budget, &adapter,
            )?);
        }
    }

    // Every slot now holds the latest reading it was given for this
    // candidate, or the session just run for it.
    l.fold = statecraft_run::review::fold(&l.chain, &l.run_id);
    let standings = l.fold.standings(n);
    let mut slots = Vec::new();
    let mut findings = false;
    for name in &checks {
        for slot in 1..=asked.judges {
            let held = standings
                .iter()
                .rfind(|s| &s.check == name && s.slot == slot && (s.holds || s.counts));
            if let Some(s) = held {
                findings |= s.verdict != Word::NoFindings;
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
        "run {} attempt {n}: {} judge session(s) run for candidate {}\n",
        l.run_id,
        sessions.len(),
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
            "sessions": sessions.len(),
            "recorded": sessions,
            "slots": slots,
        }),
        if findings { Exit::Finding } else { Exit::Ok },
        summary,
    ))
}

/// What every judge session of one `review run` shares: the inputs that do
/// not depend on the check, the builder's facts, the run's hooks, and where
/// the sessions are launched.
struct Launch {
    spec: Vec<u8>,
    contract: Vec<u8>,
    diff: Vec<u8>,
    acceptance: Vec<u8>,
    candidate: String,
    acceptance_digest: String,
    builder: Party,
    hooks: Option<Value>,
    gate: Option<PathBuf>,
    binding: Vec<(String, String)>,
    workspace: PathBuf,
    attempt_exchange: PathBuf,
    records: PathBuf,
    program: PathBuf,
    path: String,
    probe_executable: PathBuf,
}

fn pretty(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// The spec's text at the base revision: the one `<spec-id>/spec.md` the
/// base's tree holds, wherever its specs directory is.
pub(crate) fn spec_at(root: &Path, base: &str, spec_id: &str) -> Result<Vec<u8>, String> {
    let git = |args: &[&str]| {
        statecraft_run::trusted_git::output(root, args)
            .map(|o| o.stdout)
            .map_err(|e| e.to_string())
    };
    let listed = git(&["ls-tree", "-r", "-z", "--name-only", base])?;
    let suffix = format!("{spec_id}/spec.md");
    let found: Vec<&str> = listed
        .split(|b| *b == 0)
        .filter_map(|p| std::str::from_utf8(p).ok())
        .filter(|p| *p == suffix || p.ends_with(&format!("/{suffix}")))
        .collect();
    match found.as_slice() {
        [one] => git(&["show", &format!("{base}:{one}")]),
        [] => Err(format!("the base {base} holds no {suffix}")),
        more => Err(format!(
            "the base {base} holds {} files named {suffix}",
            more.len()
        )),
    }
}

/// The globs `landing.generated` declares at the base. A landing block that
/// does not read leaves out no path's content.
fn generated_at(root: &Path, base: &str) -> Vec<String> {
    statecraft_land::deliver::policy_at(root, base)
        .ok()
        .and_then(|(policy, _)| policy.require(&["generated"]).ok())
        .and_then(|mut used| used.remove("generated"))
        .map(|supplied| {
            supplied
                .value
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|g| g["paths"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The candidate's diff against the base, from the two trees in the target's
/// object store and never through the workspace. A changed path under
/// `landing.generated` is listed with its content left out.
fn diff_of(
    root: &Path,
    base: &str,
    candidate: &str,
    generated: &[String],
) -> Result<Vec<u8>, String> {
    let git = |args: Vec<&str>| {
        statecraft_run::trusted_git::output(root, &args)
            .map(|o| o.stdout)
            .map_err(|e| format!("the candidate's diff: {e}"))
    };
    let excluded: Vec<String> = generated
        .iter()
        .map(|g| format!(":(exclude,glob){g}"))
        .collect();
    let included: Vec<String> = generated.iter().map(|g| format!(":(glob){g}")).collect();
    let tree = [
        "diff-tree",
        "-r",
        "--no-renames",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
    ];
    let mut args = tree.to_vec();
    args.extend(["-p", base, candidate, "--", "."]);
    args.extend(excluded.iter().map(String::as_str));
    let mut diff = git(args)?;
    if !included.is_empty() {
        let mut args = tree.to_vec();
        args.extend(["--name-only", base, candidate, "--"]);
        args.extend(included.iter().map(String::as_str));
        let omitted = git(args)?;
        if !omitted.is_empty() {
            diff.extend_from_slice(b"\n# Changed under landing.generated, content left out:\n");
            diff.extend_from_slice(&omitted);
        }
    }
    Ok(diff)
}

/// The builder's adapter, model and session identity, as its attempt's
/// outcome recorded them. An attempt recorded without them names neither
/// model nor session, and a judge is then shown independent of nothing.
fn builder_party(l: &decision::Loaded) -> Party {
    let outcome = l.chain.entries().into_iter().rfind(|e| {
        e.kind == Kind::Outcome
            && e.run_id == l.run_id
            && e.attempt == l.attempt.number
            && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    let detail = outcome.map(|e| e.detail).unwrap_or_default();
    serde_json::from_value(detail["providerSession"].clone()).unwrap_or_else(|_| Party {
        adapter: detail["posture"]["adapter"]
            .as_str()
            .unwrap_or("not-recorded")
            .to_string(),
        model: None,
        session: None,
    })
}

fn append_entry(
    l: &mut decision::Loaded,
    kind: Kind,
    detail: Value,
    at: &str,
) -> Result<(), Response> {
    let n = l.attempt.number;
    let key = format!(
        "{}/{n}/{JUDGE_INTENT_SUBJECT}/{}",
        l.run_id,
        l.chain.records().len()
    );
    let entry = Entry {
        kind,
        run_id: l.run_id.clone(),
        attempt: n,
        subject: JUDGE_INTENT_SUBJECT.to_string(),
        effect_id: Identity::Absent,
        idempotency_key: None,
        detail,
    };
    l.chain
        .append(&key, at, &entry)
        .map_err(|e| failed(&e.to_string()))
}

impl Launch {
    fn prepare(
        ctx: &Context<'_>,
        l: &decision::Loaded,
        acceptance: &Recorded<Acceptance>,
    ) -> Result<Self, Response> {
        let n = l.attempt.number;
        let base = l.attempt.base_commit.as_str();
        let candidate = acceptance.detail.candidate.clone().unwrap_or_default();
        // Spec 135 section 3.4 point 5: the spec the run is for, which a
        // revision's run is not named after.
        let spec_id = statecraft_run::spec_return::spec_of_run(&l.chain, &l.run_id);
        let spec = spec_at(&l.root, base, &spec_id).map_err(|e| refused("spec-unreadable", e))?;
        let contract = l
            .chain
            .entries()
            .into_iter()
            .rfind(|e| {
                e.kind == Kind::Intent
                    && e.run_id == l.run_id
                    && e.attempt == n
                    && e.subject == statecraft_run::session::INTENT_SUBJECT
            })
            .map_or(Value::Null, |e| e.detail["contract"].clone());
        let diff = diff_of(&l.root, base, &candidate, &generated_at(&l.root, base))
            .map_err(|e| failed(&e))?;
        // The run's hooks are those its attempt's launch registered, read
        // from its intent; they hold tool calls at the attempt's gate.
        let places = statecraft_home::launch::Places::of(ctx.home, &l.root);
        let identity = statecraft_home::launch::AttemptIdentity {
            run_id: l.run_id.clone(),
            attempt: n,
        };
        let intent = statecraft_home::launch::inspect(
            &places,
            &l.run_id,
            Some(n),
            &[statecraft_home::launch::AttemptFact {
                number: n,
                outcome: l.attempt.outcome.map(|o| o.word().to_string()),
            }],
        )
        .ok()
        .and_then(|startup| startup.intent);
        let gate = identity.gate_log_path(&places);
        let initial = adapters::child_environment();
        let path = initial.variables.get("PATH").cloned().unwrap_or_default();
        let program =
            statecraft_adapter_claude_code::ConstructedEnvironmentProbe::from_child_environment(
                &initial.variables,
            )
            .resolved_executable()
            .ok_or_else(|| refused("boundary-unavailable", "provider executable unavailable"))?;
        let probe_executable = statecraft_adapter::boundary::own_program()
            .map_err(|e| refused("boundary-unavailable", e.to_string()))?;
        Ok(Self {
            spec,
            contract: pretty(&contract),
            diff,
            acceptance: pretty(&serde_json::to_value(acceptance).unwrap_or_default()),
            candidate,
            acceptance_digest: acceptance.digest.clone(),
            builder: builder_party(l),
            hooks: intent.as_ref().and_then(|i| i.hooks()),
            gate: intent
                .as_ref()
                .filter(|i| i.gated() && gate.is_file())
                .map(|_| gate),
            binding: intent.map(|i| i.environment()).unwrap_or_default(),
            workspace: statecraft_run::workspace::workspace_path(&l.root, &l.run_id),
            attempt_exchange: identity.exchange_dir(&places),
            records: places.records,
            program,
            path,
            probe_executable,
        })
    }

    /// Run one owed slot: a session, or a `no-verdict` without one when the
    /// diff is oversized. The session is bracketed by a `judge-session`
    /// intent and outcome, and its verdict is appended between them. Answers
    /// the verdict record's identity.
    #[allow(clippy::too_many_arguments)]
    fn judge(
        &self,
        ctx: &Context<'_>,
        l: &mut decision::Loaded,
        owed: &Owed,
        inputs: &Inputs,
        classes: &ToolClasses,
        intent: &Value,
        budget: u64,
        adapter: &str,
    ) -> Result<String, Response> {
        let n = l.attempt.number;
        let party = |model, session| Party {
            adapter: adapter.to_string(),
            model,
            session,
        };
        let mut session = None;
        let (verdict, review_judge, cost) = if inputs.oversized() {
            (Verdict::none(Reason::Oversized), party(None, None), None)
        } else {
            let mut detail = intent.clone();
            detail["check"] = Value::from(owed.check.clone());
            detail["slot"] = Value::from(owed.slot);
            append_entry(l, Kind::Intent, detail, &decision::now(ctx))?;
            // Spec 097 section 3.6: the judge session's own span, beside the
            // rest of what the child receives.
            let mut environment = adapters::child_environment_with(&self.binding, None);
            environment
                .variables
                .extend(crate::trace::judge_variables(&l.chain, &l.run_id));
            let name = format!("{}.{}.{}", owed.check, owed.slot, l.chain.records().len());
            let directory =
                statecraft_home::judge::session_directory(&self.attempt_exchange, &name);
            let launched = statecraft_home::judge::launch(statecraft_home::judge::Judge {
                home: ctx.home,
                target: &l.root,
                workspace: &self.workspace,
                base_commit: &l.attempt.base_commit,
                attempt_exchange: &self.attempt_exchange,
                records: &self.records,
                name: &name,
                inputs: &inputs.files(),
                prompt: Inputs::prompt(&directory.display().to_string()),
                hooks: self.hooks.clone(),
                gate: self.gate.as_deref(),
                environment,
                program: &self.program,
                path: &self.path,
                probe_executable: &self.probe_executable,
                manifest: &statecraft_adapter_claude_code::manifest(),
                classes,
                per_run_config_dir: adapters::capabilities().per_run_config_dir,
                deadline_seconds: budget,
                run_id: &l.run_id,
                attempt: n,
                cancel: None,
            });
            let ended = match launched {
                Ok(ended) => ended,
                Err(not) => {
                    let detail = json!({ "notLaunched": not.reason, "detail": not.detail });
                    append_entry(l, Kind::Outcome, detail, &decision::now(ctx))?;
                    return Err(refused(not.reason, not.detail));
                }
            };
            let judge = party(ended.model.clone(), ended.session.clone());
            let verdict = statecraft_review::verdict::of_session(&SessionEnd {
                refused: ended.refused,
                timed_out: ended.timed_out,
                completed: ended.completed,
                final_message: ended.final_message.as_deref(),
                independence: independence(&judge, &self.builder),
            });
            let cost = ended.cost.clone();
            session = Some(ended);
            (verdict, judge, cost)
        };
        let record = VerdictRecord {
            check: owed.check.clone(),
            slot: owed.slot,
            independence: independence(&review_judge, &self.builder),
            verdict,
            review_judge,
            builder: self.builder.clone(),
            cost,
            inputs: inputs.digests(),
            candidate: self.candidate.clone(),
            acceptance: self.acceptance_digest.clone(),
        };
        let recorded = statecraft_run::review::append(
            &mut l.chain,
            &l.run_id,
            n,
            VERDICT_SUBJECT,
            "verdict",
            &record,
            &decision::now(ctx),
        )
        .map_err(|e| failed(&e.to_string()))?;
        if let Some(ended) = session {
            let detail = json!({
                "verdict": recorded.id,
                "applied": ended.applied,
                "outcome": ended.outcome,
                "failure": ended.failure,
                // Spec 103 section 3.3: the directory the launch granted.
                "grantedDirectory": ended.granted_directory.as_ref().map(|d| d.display().to_string()),
            });
            append_entry(l, Kind::Outcome, detail, &decision::now(ctx))?;
        }
        Ok(recorded.id)
    }
}
