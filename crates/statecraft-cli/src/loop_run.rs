//! `loop run` (spec 083 sections 3.1 to 3.13).
//!
//! Admission (section 3.3) is checked here, in its order, before any step;
//! the loop lock is taken here and held for the invocation. The sequencing is
//! the loop crate's [`driver::drive`], and this module supplies the world it
//! runs over: each step is the entry point the verb's command binding calls,
//! given the argument vector the step record names, and each read is the
//! verb's own answer (`review show`, `work list`, `land status`). Nothing
//! here decides anything about a candidate, a verdict, a decision or a pull
//! request.

use crate::application::{self, Context, Response, Usage};
use crate::exit::Exit;
use crate::render::Answer;
use crate::{decision, delivery, judging, slice};
use serde_json::{Value, json};
use statecraft_environment::loop_member::{LoopMember, LoopMemberError};
use statecraft_home::authority::Layer;
use statecraft_loop::driver::{
    self, Account, Closing, Delivered, Options, Performed, Row, RunRef, World,
};
use statecraft_loop::record::{LoopRecord, NO_RUN, RecordRef, StepIntent, StepOutcome};
use statecraft_loop::stop::{self, Stop, Word};
use statecraft_loop::table::{Next, Step};
use statecraft_run::halt::{self, Scope};
use statecraft_run::record::{Chain, Kind, RecordError};
use statecraft_run::refusal::RefusalEvent;
use statecraft_run::report::ReportSource;
use statecraft_run::review::{self, Effect};
use statecraft_run::spec_return::builds_of;
use statecraft_run::{base, lock, loop_record, question, session, work_order};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The verb's usage line.
pub const USAGE: &str = "usage: loop run <path> <operator> [--max-runs <n>] [--spec <id>]... \
     [--session-metadata <key>=<value>]... [--delegation <id>]";

/// `review show`'s `nextReason` for a run whose latest attempt did not complete.
const NOT_COMPLETED: &str = "attempt-not-completed";

/// What `loop run` was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operands {
    /// The target.
    pub path: PathBuf,
    /// Who started the invocation.
    pub operator: String,
    /// `--max-runs`: lowers the committed bound for this invocation.
    pub max_runs: Option<u64>,
    /// `--spec`: the specs the pick is restricted to.
    pub specs: Vec<String>,
    /// `--session-metadata`: the pairs every run the loop starts records
    /// (spec 097 section 3.7), as given, already validated.
    pub session_metadata: Vec<String>,
    /// `--delegation`: the one every run the loop starts is under, and whose
    /// runs alone it continues (spec 154 section 3.12).
    pub delegation: Option<String>,
}

/// Read the operands. Anything that cannot be read is usage.
///
/// # Errors
///
/// The usage line and what was wrong.
pub fn parse(rest: &[String], absolute: impl Fn(&str) -> PathBuf) -> Result<Operands, String> {
    let mut words = Vec::new();
    let (mut max_runs, mut specs, mut metadata) = (None, Vec::new(), Vec::new());
    let mut delegation = None;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{USAGE}; {flag} needs a value"))
        };
        match arg.as_str() {
            "--max-runs" if max_runs.is_none() => {
                let n = value("--max-runs")?;
                max_runs = Some(
                    n.parse::<u64>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("{USAGE}; --max-runs is a count, not `{n}`"))?,
                );
            }
            "--spec" => specs.push(value("--spec")?),
            "--session-metadata" => metadata.push(value("--session-metadata")?),
            "--delegation" if delegation.is_none() => {
                let id = value("--delegation")?;
                if !crate::delegated::is_delegation_id(&id) {
                    return Err(format!(
                        "{USAGE}; --delegation is a delegation's id, 64 lowercase hexadecimal \
                         digits"
                    ));
                }
                delegation = Some(id);
            }
            flag if flag.starts_with("--") => return Err(format!("{USAGE}; unknown {flag}")),
            word => words.push(word.to_string()),
        }
    }
    let [path, operator] = words.as_slice() else {
        return Err(USAGE.to_string());
    };
    statecraft_trace::metadata::parse(&metadata).map_err(|e| format!("{USAGE}; {e}"))?;
    Ok(Operands {
        path: absolute(path),
        operator: operator.clone(),
        max_runs,
        specs,
        session_metadata: metadata,
        delegation,
    })
}

/// The committed `loop` member and the values one invocation runs under.
struct Configured {
    member: LoopMember,
    max_runs: u64,
    default_branch: Option<String>,
    view: Value,
}

fn layered(value: Value) -> Value {
    json!({ "value": value, "layer": Layer::ProjectRequirement.word() })
}

fn configuration(member: &LoopMember, max_runs: Option<u64>) -> Value {
    let order = &member.work_order;
    let mut work_order = serde_json::Map::new();
    for (name, value) in [
        ("adapter", json!(order.adapter)),
        ("mode", json!(order.mode)),
        ("budgetSeconds", json!(order.budget_seconds)),
        (
            "questionExpirySeconds",
            json!(order.question_expiry_seconds),
        ),
        ("review", json!(order.review)),
        ("judges", json!(order.judges)),
    ] {
        let shown = if value.is_null() {
            json!("defaulted")
        } else {
            layered(value)
        };
        work_order.insert(name.to_string(), shown);
    }
    let bound = match max_runs {
        Some(n) => json!({ "value": n, "layer": Layer::RunChoice.word(),
                           "constrainedBy": layered(json!(member.max_runs)) }),
        None => layered(json!(member.max_runs)),
    };
    json!({
        "digest": member.digest,
        "maxRuns": bound,
        "waitSeconds": layered(json!(member.wait_seconds)),
        "workOrder": work_order,
    })
}

/// The `loop` member and `landing.default_branch` committed at `HEAD`.
fn configured(root: &Path, max_runs: Option<u64>) -> Result<Configured, Stop> {
    let not_configured = |e: LoopMemberError| {
        let member = match &e {
            LoopMemberError::NotConfigured { member } => member.clone(),
            LoopMemberError::Malformed { entry, .. } => entry.clone(),
        };
        Stop::new(Word::NotConfigured)
            .reason(member)
            .detail(e.to_string())
    };
    let declaration = base::declaration_at_head(root)
        .map_err(|e| Stop::new(Word::NotConfigured).reason("loop").detail(e))?;
    let member = LoopMember::parse(
        declaration
            .as_ref()
            .and_then(|d| d.pointer("/project/loop")),
    )
    .map_err(not_configured)?;
    // Spec 116 section 3.2: the question policy every run of this loop would
    // read, read the way `run` reads it, so a policy `run` refuses refuses
    // the loop before it takes the base or starts anything.
    crate::question_policy::policy(
        declaration
            .as_ref()
            .and_then(|d| d.pointer("/project/questions")),
    )
    .map_err(|refusal| {
        Stop::new(Word::Refused)
            .reason(refusal.reason())
            .detail(refusal.detail().to_string())
    })?;
    let default_branch = declaration
        .as_ref()
        .and_then(|d| d.pointer("/project/landing/default_branch"))
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(Configured {
        max_runs: max_runs.unwrap_or(member.max_runs),
        view: configuration(&member, max_runs),
        member,
        default_branch,
    })
}

/// The halt that denies `run-admission` or `dispatch`, as its scope and a
/// detail naming the operator and the reason.
fn halted(chain: &Chain) -> Result<Option<(String, String)>, String> {
    let state = halt::fold(chain).map_err(|e| e.to_string())?;
    Ok([Scope::RunAdmission, Scope::Dispatch]
        .into_iter()
        .find_map(|scope| state.of(scope))
        .map(|h| {
            (
                h.scope.word().to_string(),
                format!("{} halted by {}: {}", h.scope.word(), h.operator, h.reason),
            )
        }))
}

fn performed(answer: Result<Response, Usage>) -> Performed {
    match answer {
        Ok(a) => {
            let word = |key: &str| a.value.get(key).and_then(Value::as_str).map(str::to_string);
            Performed {
                exit: a.exit.code(),
                reason: word("reason"),
                detail: word("detail").or_else(|| {
                    a.summary
                        .lines()
                        .next()
                        .map(str::to_string)
                        .filter(|s| !s.is_empty())
                }),
                ..Performed::default()
            }
        }
        Err(Usage(detail)) => Performed {
            exit: Exit::Usage.code(),
            detail: Some(detail),
            ..Performed::default()
        },
    }
}

/// What the record says beside `nextReason` (spec 109 sections 3.2 and
/// 3.3), read from records specs 080 and 082 already write, or `None`.
///
/// For `attempt-not-completed`, the question that stopped the latest
/// attempt: one recorded `expired` because its expiry passed, on an attempt
/// that ended `interrupted`; or, for an attempt that ended `refused` or
/// `failed`, the word its record gives (spec 147 section 3.4). For `not-accepted`, the word and reason word of
/// the acceptance in force, as `review show` reports it.
fn operator_detail(
    chain: &Chain,
    run: &str,
    reason: Option<&str>,
    shown: &Value,
) -> Option<String> {
    match reason? {
        NOT_COMPLETED => {
            let attempt = session::runs(chain)
                .into_iter()
                .find(|r| r.id == run)?
                .attempts
                .pop()?;
            use statecraft_run::attempt::Outcome;
            match attempt.outcome? {
                Outcome::Interrupted => {
                    if let Some(word) = lease_word(chain, run, attempt.number) {
                        return Some(word);
                    }
                }
                Outcome::Refused => return refusal_word(chain, run, attempt.number),
                Outcome::Failed => return failure_word(chain, run, attempt.number),
                _ => return None,
            }
            let folded = question::fold(chain);
            let expired = folded.for_attempt(run, attempt.number).find(|q| {
                q.expired
                    .as_ref()
                    .is_some_and(|e| e.why == question::EXPIRY_PASSED)
            })?;
            Some(format!("{}: {}", question::EXPIRED_GUARD, expired.id))
        }
        "not-accepted" => {
            let acceptance = &shown["acceptance"];
            let word = acceptance["word"].as_str()?;
            Some(match acceptance["reason"].as_str() {
                Some(why) => format!("{word}: {why}"),
                None => word.to_string(),
            })
        }
        _ => None,
    }
}

/// The detail of attempt `n`'s `kind` record about `subject`.
fn attempt_record(chain: &Chain, run: &str, n: u32, kind: Kind, subject: &str) -> Option<Value> {
    chain
        .entries()
        .into_iter()
        .find(|e| e.run_id == run && e.attempt == n && e.kind == kind && e.subject == subject)
        .map(|e| e.detail)
}

/// `text`, where it is one word: a stop's detail quotes no provider sentence.
fn one_word(text: &str) -> Option<String> {
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    ((1..=64).contains(&text.len()) && text.chars().all(fits)).then(|| text.to_string())
}

/// What refused a `refused` attempt: the guard its accounting names, which is
/// written with its outcome. A provider's own denial of one call names that
/// call, and gives way to a guard that refused the attempt itself.
fn refusal_word(chain: &Chain, run: &str, n: u32) -> Option<String> {
    let detail = attempt_record(chain, run, n, Kind::Accounting, session::ACCOUNTING_SUBJECT)?;
    let counted: statecraft_run::refusal::Accounting = serde_json::from_value(detail).ok()?;
    let of_one_call =
        |event: &&RefusalEvent| statecraft_run::refusal::tool_use_id_of(event).is_some();
    let event = counted
        .sample
        .iter()
        .find(|event| !of_one_call(event))
        .or(counted.sample.first())?;
    one_word(&event.guard)
}

/// Why a `failed` attempt failed: the terminal reason its outcome records, or
/// else the terminal event's subtype.
fn failure_word(chain: &Chain, run: &str, n: u32) -> Option<String> {
    let detail = attempt_record(chain, run, n, Kind::Outcome, session::OUTCOME_SUBJECT)?;
    let terminal = &detail["execution"]["providerTerminal"];
    ["terminal_reason", "subtype"]
        .into_iter()
        .find_map(|member| one_word(terminal[member].as_str()?))
}

/// The word that ended attempt `n` with its lease (spec 154 section 3.10).
fn lease_word(chain: &Chain, run: &str, n: u32) -> Option<String> {
    let detail = attempt_record(chain, run, n, Kind::Outcome, session::OUTCOME_SUBJECT)?;
    one_word(detail.pointer("/delegation/ended/reason")?.as_str()?)
}

/// Whether the run's latest attempt ended with its lease and no word of the
/// cell's.
fn lease_lapsed(chain: &Chain, run: &str) -> bool {
    let runs = session::runs(chain);
    let latest = runs.iter().find(|r| r.id == run);
    latest
        .and_then(|r| r.attempts.last())
        .and_then(|a| {
            attempt_record(
                chain,
                run,
                a.number,
                Kind::Outcome,
                session::OUTCOME_SUBJECT,
            )
        })
        .is_some_and(|d| d["delegation"]["ended"]["detail"] == crate::lease::LAPSED)
}

fn landed(exit: i32, reason: Option<String>) -> Performed {
    Performed {
        exit,
        detail: reason.clone(),
        reason,
        ..Performed::default()
    }
}

/// The work order choices `run` reads from the flags the driver built.
fn run_choices(flags: &[String]) -> Result<application::WorkOrderChoices, String> {
    use statecraft_run::work_order::{Mode, parse_duration};
    let mut choices = application::WorkOrderChoices::default();
    let mut metadata = Vec::new();
    let mut args = flags.iter();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("{} needs a value", flag))?
            .clone();
        match flag.as_str() {
            "--adapter" => choices.adapter = Some(value),
            "--mode" => {
                choices.mode = Some(
                    Mode::parse(&value).ok_or_else(|| format!("--mode `{value}` is not a mode"))?,
                );
            }
            "--budget" => choices.budget_seconds = Some(parse_duration(&value)?),
            "--question-expiry" => choices.question_expiry_seconds = Some(parse_duration(&value)?),
            "--check" => choices.checks.push(value),
            "--judges" => {
                choices.judges = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--judges `{value}` is not a count"))?,
                );
            }
            "--operator" => choices.operator = Some(value),
            // The world's own, which the step's argument vector names.
            "--delegation" => {}
            "--session-metadata" => metadata.push(value),
            other => return Err(format!("unknown {other}")),
        }
    }
    choices.session_metadata =
        statecraft_trace::metadata::parse(&metadata).map_err(|e| e.to_string())?;
    Ok(choices)
}

/// The world `loop run` drives: every step is a verb's entry point.
struct CliWorld<'a, 'c> {
    ctx: &'a Context<'c>,
    path: PathBuf,
    root: PathBuf,
    invocation: String,
    operator: String,
    configured: Configured,
    /// The run the step being performed names, from its intent.
    stepping: String,
    started: Instant,
    /// The invocation's trace context (spec 097 section 3.6), handed to every
    /// run it starts.
    trace: Option<statecraft_trace::context::TraceContext>,
    /// The delegation the loop is under.
    delegation: Option<String>,
}

impl CliWorld<'_, '_> {
    fn chain(&self) -> Result<Chain, String> {
        Chain::open(self.ctx.home, &self.root)
            .map(|(chain, _)| chain)
            .map_err(|e| e.to_string())
    }

    /// Append under the repository lock, as every other writer of the chain.
    fn append<T>(
        &self,
        write: impl FnOnce(&mut Chain, &str) -> Result<T, RecordError>,
    ) -> Result<T, String> {
        let _held = lock::try_acquire(self.ctx.home, &self.root).map_err(|e| e.to_string())?;
        let mut chain = self.chain()?;
        let at = statecraft_environment::time::rfc3339_utc(self.ctx.clock.now_unix());
        write(&mut chain, &at).map_err(|e| e.to_string())
    }

    fn show(&self, run: &str) -> Result<Value, String> {
        match decision::show(self.ctx, &self.path, Some(run)) {
            Ok(a) if matches!(a.exit, Exit::Ok | Exit::Finding) => Ok(a.value),
            Ok(a) => Err(a.summary.trim().to_string()),
            Err(Usage(u)) => Err(u),
        }
    }

    fn base(&self) -> Performed {
        let Some(branch) = &self.configured.default_branch else {
            return landed(2, Some("landing.default_branch".into()));
        };
        match base::step(&self.root, branch) {
            Ok(moved) => {
                if moved.before != moved.after {
                    // Section 3.7: the declaration is read at the commit the
                    // step left. A member that differs from the one this
                    // invocation was admitted under stops it; the next
                    // invocation reads the new one at its admission.
                    let now = configured(&self.root, None);
                    let member = match now {
                        Err(stop) => stop.reason,
                        Ok(c) if c.member.digest != self.configured.member.digest => {
                            Some("loop".to_string())
                        }
                        Ok(_) => None,
                    };
                    if let Some(member) = member {
                        return Performed {
                            exit: 2,
                            reason: Some(stop::NOT_CONFIGURED.into()),
                            detail: Some(member),
                            base: Some(moved),
                            ..Performed::default()
                        };
                    }
                }
                Performed {
                    base: Some(moved),
                    ..Performed::default()
                }
            }
            Err(base::BaseError::Fetch { code, detail }) => Performed {
                exit: 4,
                reason: Some(stop::FETCH_FAILED.into()),
                detail: Some(format!("git fetch exited {code:?}: {detail}")),
                ..Performed::default()
            },
            Err(base::BaseError::Refused { reason, detail }) => Performed {
                exit: 2,
                reason: Some(reason.into()),
                detail: Some(detail),
                ..Performed::default()
            },
            Err(base::BaseError::Failed(detail)) => Performed {
                exit: 4,
                reason: Some("git: exit 4".into()),
                detail: Some(detail),
                ..Performed::default()
            },
        }
    }

    fn status(&mut self, args: &[String]) -> Performed {
        let answer = statecraft_land::status::run(&self.root, args, std::time::SystemTime::now());
        let code = answer.exit_code;
        let value = serde_json::to_value(answer).unwrap_or_default();
        let reason = value["reason"].as_str().map(str::to_string);
        if !matches!(code, 0 | 1) {
            return landed(code, reason);
        }
        let run = self.stepping.clone();
        let pr = match self.delivery(&run) {
            Ok(d) => d.pull_request,
            Err(e) => return landed(4, Some(e)),
        };
        let row = value["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["pullRequest"].as_u64() == Some(pr));
        Performed {
            exit: code,
            action: row.and_then(|r| r["action"].as_str()).map(str::to_string),
            detail: row.and_then(|r| r["detail"].as_str()).map(str::to_string),
            ..Performed::default()
        }
    }

    fn wait(&self, args: &[String]) -> Performed {
        let (Some(pr), Some(event), Some(timeout)) = (
            args.first().and_then(|p| p.parse::<u64>().ok()),
            args.get(2)
                .and_then(|e| e.parse::<statecraft_land::Event>().ok()),
            args.get(4).and_then(|t| statecraft_land::duration(t).ok()),
        ) else {
            return landed(3, Some(format!("land wait {}", args.join(" "))));
        };
        let answer = statecraft_land::wait(
            &statecraft_land::Gh::default(),
            &mut statecraft_land::SystemClock::default(),
            statecraft_land::Request {
                pull_requests: &[pr],
                event,
                timeout,
                repository: None,
                directory: &self.root,
            },
        );
        landed(answer.exit_code, answer.reason)
    }
}

impl World for CliWorld<'_, '_> {
    fn halt(&mut self) -> Result<Option<(String, String)>, String> {
        // Read before every step, when none is open.
        crate::interrupt::end_if_received();
        halted(&self.chain()?)
    }

    fn delivered(&mut self, specs: &[String]) -> Result<Vec<RunRef>, Box<Performed>> {
        let failed = |e: String| Box::new(landed(4, Some(e)));
        let chain = self.chain().map_err(failed)?;
        let mut out = Vec::new();
        for run in session::runs(&chain) {
            // The fold names every run id the chain carries, the loop's own
            // `none` among them; a run with no attempt has nothing delivered.
            if run.attempts.is_empty() {
                continue;
            }
            let spec = statecraft_run::spec_return::spec_of_run(&chain, &run.id);
            if !specs.is_empty() && !specs.contains(&spec) {
                continue;
            }
            // A revision's run is not named after a spec (spec 135 section
            // 3.4), and its pull request is merged by the reviewer who
            // returned the draft (spec 131 section 5, 2026-12-07), never
            // landed by the loop as a spec's delivery.
            if statecraft_run::spec_return::revision_of_run(&chain, &run.id).is_some() {
                continue;
            }
            let account = self.account(&run.id).map_err(failed)?;
            if account.next.delivered() {
                out.push(RunRef { spec, run: run.id });
            }
        }
        Ok(out)
    }

    fn ready(&mut self) -> Result<Vec<Row>, Box<Performed>> {
        let root = &self.root;
        let report = work_report(root)?;
        let (policy, disagreement) = statecraft_run::policy::resolve(
            root,
            &statecraft_run::policy::NoDeclarationFiled,
            None,
        );
        let overrides = match statecraft_run::overrides::read(self.ctx.home, root) {
            Ok(journal) => journal.overrides(),
            Err(e) => return Err(Box::new(performed(Ok(slice::journal_error_answer(&e))))),
        };
        let work = statecraft_run::work::select(&report, &policy, &overrides, disagreement);
        Ok(work
            .eligible
            .into_iter()
            .map(|item| Row {
                spec: item.id,
                source: item.from_field,
            })
            .collect())
    }

    fn latest_run(&mut self, spec: &str) -> Result<Option<String>, String> {
        for (run, delegation) in builds_of(&self.chain()?, spec).into_iter().rev() {
            // With no delegation, spec 083 section 3.4 rule 4 holds as it is:
            // a run that merged or was closed is not built again, whichever
            // kind it was.
            if delegation == self.delegation
                || self.delegation.is_none() && self.account(&run)?.next.ended()
            {
                return Ok(Some(run));
            }
        }
        Ok(None)
    }

    fn other_open(&mut self, spec: &str) -> Result<Option<String>, String> {
        let chain = self.chain()?;
        for (run, delegation) in builds_of(&chain, spec) {
            if delegation == self.delegation {
                continue;
            }
            let (home, root) = (self.ctx.home, &self.root);
            let over = match &delegation {
                None => false,
                Some(_) => crate::attempt_chain::root_ended(home, root, &chain, &run)
                    .and_then(|over| Ok(over || crate::attempt_chain::revoked(home, &chain, &run)?))
                    .map_err(|(word, detail)| format!("{word}: {detail}"))?,
            };
            if !over && !self.account(&run)?.next.ended() {
                return Ok(Some(run));
            }
        }
        Ok(None)
    }

    fn account(&mut self, run: &str) -> Result<Account, String> {
        let value = self.show(run)?;
        let word = value["next"].as_str().unwrap_or_default();
        let next = Next::parse(word)
            .ok_or_else(|| format!("`{word}` is not a `next` word this build reads"))?;
        let chain = self.chain()?;
        let mut next_reason = value["nextReason"].as_str().map(str::to_string);
        let mut detail = operator_detail(&chain, run, next_reason.as_deref(), &value);
        // Spec 154 section 3.12 item 3: a renewal's word that only a person
        // can answer is the reason itself. A lease that only lapsed is not
        // one: the delegation may go on.
        let lapsed = lease_lapsed(&chain, run)
            && !crate::attempt_chain::root_ended(self.ctx.home, &self.root, &chain, run)
                .map_err(|(word, detail)| format!("{word}: {detail}"))?;
        let person = |word: &mut String| {
            !lapsed && stop::of_delegation(word) == Some(Word::OperatorRequired)
        };
        if next_reason.as_deref() == Some(NOT_COMPLETED)
            && let Some(word) = detail.take_if(person)
        {
            next_reason = Some(word);
        }
        Ok(Account {
            next,
            detail,
            next_reason,
            version: loop_record::run_version(&chain, run),
        })
    }

    fn delivery(&mut self, run: &str) -> Result<Delivered, String> {
        let fold = review::fold(&self.chain()?, run);
        let fact = |effect: Effect, key: &str| {
            fold.deliveries
                .iter()
                .rfind(|d| d.detail.effect == effect && d.detail.state == "done")
                .and_then(|d| d.detail.facts.get(key).cloned())
        };
        let pull_request = fact(Effect::PullRequest, "number")
            .and_then(|n| n.as_u64())
            .ok_or_else(|| format!("run {run} records no delivered pull request"))?;
        // Spec 085 section 3.5: the head the delivery record names, the
        // completion commit when delivery made one. A delivery recorded
        // before that member names its one commit.
        let head = fact(Effect::Push, "head")
            .or_else(|| fact(Effect::Push, "commit"))
            .and_then(|c| c.as_str().map(str::to_string))
            .ok_or_else(|| format!("run {run} records no pushed commit"))?;
        let delegated = statecraft_run::spec_return::delegation_of_run(&self.chain()?, run);
        Ok(Delivered {
            pull_request,
            head,
            delegated: delegated.is_some(),
        })
    }

    fn last_record(&mut self, run: &str) -> Option<RecordRef> {
        loop_record::last_record(&self.chain().ok()?, run)
    }

    fn open_step(&mut self, intent: &StepIntent) -> Result<String, String> {
        self.stepping.clone_from(&intent.run);
        self.append(|chain, at| loop_record::append_step_intent(chain, at, intent))
    }

    fn close_step(&mut self, id: &str, run: &str, outcome: &StepOutcome) -> Result<(), String> {
        self.append(|chain, at| loop_record::append_step_outcome(chain, at, id, run, outcome))
    }

    fn invoke(&mut self, step: Step, argv: &[String]) -> Performed {
        let ctx = self.ctx;
        let arg = |i: usize| argv.get(i).map(String::as_str);
        let path = PathBuf::from(arg(1).unwrap_or_default());
        let attempt = statecraft_land::Attempt {
            run_id: std::env::var_os("STATECRAFT_RUN_ID").is_some(),
            attempt: std::env::var_os("STATECRAFT_ATTEMPT").is_some(),
        };
        match step {
            Step::Base => self.base(),
            Step::Run => match run_choices(argv.get(3..).unwrap_or_default()) {
                Ok(choices) => performed(application::run_in_loop(
                    ctx,
                    &path,
                    arg(2),
                    &choices,
                    self.trace.as_ref(),
                    self.delegation.as_deref(),
                )),
                Err(e) => performed(Err(Usage(e))),
            },
            Step::Rework => {
                let run = arg(4).unwrap_or_default();
                // A delivered run of another kind is carried to its end, and
                // no attempt of it is started (spec 154 R-12).
                match self.chain() {
                    Ok(chain)
                        if statecraft_run::spec_return::delegation_of_run(&chain, run)
                            == self.delegation =>
                    {
                        performed(application::run_rework(ctx, &path, arg(2), run))
                    }
                    Ok(_) => Performed {
                        exit: 2,
                        reason: Some(stop::OTHER_RUN_OPEN.into()),
                        detail: Some(run.to_string()),
                        ..Performed::default()
                    },
                    Err(e) => landed(4, Some(e)),
                }
            }
            Step::Accept => performed(application::accept(ctx, &path, arg(2))),
            Step::Judge => performed(
                judging::parse(&argv[2..], |p: &str| PathBuf::from(p))
                    .map(|operands| judging::run(ctx, &operands))
                    .map_err(Usage),
            ),
            Step::Decide => performed(decision::decide(
                ctx,
                &PathBuf::from(arg(2).unwrap_or_default()),
                arg(3),
            )),
            Step::Deliver => performed(delivery::open(
                ctx,
                &PathBuf::from(arg(2).unwrap_or_default()),
                arg(3),
            )),
            Step::LandRecord => performed(delivery::record(
                ctx,
                &PathBuf::from(arg(2).unwrap_or_default()),
                arg(3),
            )),
            Step::LandStatus => self.status(&argv[2..]),
            Step::LandArm => {
                let answer = statecraft_land::arm::run(&self.root, &argv[2..], attempt);
                landed(answer.exit_code, answer.reason)
            }
            Step::LandWait => self.wait(&argv[2..]),
        }
    }

    fn close_iteration(&mut self, closing: &Closing) -> Result<String, String> {
        let chain = self.chain()?;
        let run = closing.run.as_str();
        let (work_order_digest, pull_request, merge_commit, human_acts) = if run == NO_RUN {
            (None, None, None, Vec::new())
        } else {
            let fold = review::fold(&chain, run);
            let fact = |effect: Effect, key: &str| {
                fold.deliveries
                    .iter()
                    .rfind(|d| d.detail.effect == effect && d.detail.state != "intent")
                    .and_then(|d| d.detail.facts.get(key).cloned())
            };
            (
                work_order::recorded(&chain, run)
                    .ok()
                    .and_then(|orders| orders.last().map(|(_, o)| work_order::digest_of(o))),
                fact(Effect::PullRequest, "number").and_then(|n| n.as_u64()),
                fact(Effect::End, "mergeCommit").and_then(|c| c.as_str().map(str::to_string)),
                loop_record::human_acts(&chain, run),
            )
        };
        let record = LoopRecord {
            invocation: self.invocation.clone(),
            operator: self.operator.clone(),
            iteration: closing.iteration,
            spec: closing.spec.clone(),
            picked_from: closing.picked_from.clone(),
            run: closing.run.clone(),
            origin: closing.origin.to_string(),
            loop_digest: self.configured.member.digest.clone(),
            loop_layer: Layer::ProjectRequirement.word().to_string(),
            work_order_digest,
            steps: closing.steps.clone(),
            ended: closing.ended.clone(),
            pull_request,
            merge_commit,
            human_acts,
        };
        self.append(|chain, at| loop_record::append_loop(chain, at, &record))
    }

    fn now(&mut self) -> u64 {
        self.started.elapsed().as_secs()
    }

    fn sleep(&mut self, seconds: u64) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}

/// `work list`'s read of the producer's report, as the verb's binding reads
/// it.
fn work_report(root: &Path) -> Result<statecraft_run::CorpusReport, Box<Performed>> {
    crate::judge::report_source(root)
        .and_then(|cli| cli.corpus_report(root))
        .map_err(|e| Box::new(performed(Ok(slice::report_error_answer(&e).erase()))))
}

/// The verb that starts a new attempt of a run whose latest did not complete
/// (spec 147 section 3.4). The loop starts none itself.
fn next_attempt(path: &Path, stop: &Stop, delegation: Option<&str>) -> Option<Vec<String>> {
    let spec = stop.spec.as_ref().or(stop.run.as_ref())?;
    let mut verb = vec!["run".into(), path.display().to_string(), spec.clone()];
    if let Some(id) = delegation {
        verb.extend(["--delegation".into(), id.into()]);
    }
    (stop.word == Word::OperatorRequired && stop.reason.as_deref() == Some(NOT_COMPLETED))
        .then_some(verb)
}

/// The answer of section 3.8: one object, and the exit its stop gives.
fn answer(
    invocation: &str,
    op: &Operands,
    configuration: Value,
    iterations: Vec<Value>,
    stop: &Stop,
    any_step: bool,
) -> Response {
    let exit = match stop.exit(any_step) {
        0 => Exit::Ok,
        1 => Exit::Finding,
        2 => Exit::Refused,
        _ => Exit::Failed,
    };
    let operator = &op.operator;
    let mut summary = format!("loop {invocation} by {operator}: {}", stop.word.word());
    for part in [&stop.reason, &stop.detail].into_iter().flatten() {
        summary.push_str(&format!(", {part}"));
    }
    if let Some(spec) = &stop.spec {
        summary.push_str(&format!(" (spec {spec})"));
    }
    summary.push_str(&format!("\n{} iteration(s) closed\n", iterations.len()));
    let mut value = json!({
        "invocation": invocation,
        "operator": operator,
        "configuration": configuration,
        "iterations": iterations,
        "stop": stop,
    });
    if let Some(next) = next_attempt(&op.path, stop, op.delegation.as_deref()) {
        summary.push_str(&format!(
            "a new attempt is: statecraft-cli {}\n",
            next.join(" ")
        ));
        value["nextVerb"] = json!(next);
    }
    Answer::new(value, exit, summary)
}

/// `loop run <path> <operator>`: admission, then the driver until a stop.
pub fn run(ctx: &Context<'_>, op: &Operands) -> Response {
    let invocation = format!("loop-{}-{}", ctx.clock.now_unix(), std::process::id());
    let refuse = |stop: Stop, configuration: Value| {
        answer(&invocation, op, configuration, Vec::new(), &stop, false)
    };
    let refused =
        |reason: &str, detail: String| Stop::new(Word::Refused).reason(reason).detail(detail);
    if ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
    {
        let detail = "loop run is refused inside a run attempt".to_string();
        return refuse(refused("inside-run-attempt", detail), Value::Null);
    }
    let root = match statecraft_run::repository::resolve(ctx.registry, &op.path) {
        Ok(registration) if registration.armed => registration.root.clone(),
        Ok(_) => {
            let detail = format!("{} is registered and not armed", op.path.display());
            return refuse(Stop::new(Word::NotArmed).detail(detail), Value::Null);
        }
        Err(_) => {
            let detail = format!("{} is not a registered project", op.path.display());
            return refuse(Stop::new(Word::NotArmed).detail(detail), Value::Null);
        }
    };
    let chain = match Chain::open(ctx.home, &root) {
        Ok((chain, _)) => chain,
        Err(e) => return refuse(refused("halt-state-unreadable", e.to_string()), Value::Null),
    };
    match halted(&chain) {
        Ok(None) => {}
        Ok(Some((scope, detail))) => {
            return refuse(
                Stop::new(Word::Halted).reason(scope).detail(detail),
                Value::Null,
            );
        }
        Err(e) => return refuse(refused("halt-state-unreadable", e), Value::Null),
    }
    let mut configured = match configured(&root, op.max_runs) {
        Ok(c) => c,
        Err(stop) => return refuse(stop, Value::Null),
    };
    if let Some(id) = &op.delegation {
        configured.view["delegation"] = json!({"value": id, "layer": Layer::RunChoice.word()});
    }
    // Spec 002 section 3.16: a run choice outside a constraint is refused.
    if configured.max_runs > configured.member.max_runs {
        let detail = format!(
            "--max-runs {} is above loop.max_runs {}, supplied by the {} layer, and may only lower it",
            configured.max_runs,
            configured.member.max_runs,
            Layer::ProjectRequirement.word()
        );
        return refuse(refused("loop.max_runs", detail), configured.view);
    }
    let _loop_lock = match lock::try_acquire_loop(ctx.home, &root) {
        Ok(held) => held,
        Err(lock::LockError::Busy { path }) => {
            let detail = format!("another loop run holds {path}");
            return refuse(refused("loop-held", detail), configured.view);
        }
        Err(e) => return refuse(refused("loop-held", e.to_string()), configured.view),
    };
    if let Some(live) = session::live_attempt(&chain) {
        let detail = format!(
            "run {} attempt {} has an intent and no outcome; reconciling it is an operator's act",
            live.run_id, live.number
        );
        return refuse(refused("live-attempt", detail), configured.view);
    }
    drop(chain);
    // Spec 097 sections 3.6 and 3.7: the context and the pairs every run this
    // invocation starts records. A random source that cannot be read leaves
    // the loop with none, and each run then resolves its own.
    let export_configured = matches!(crate::trace::configured(ctx.home, &root), Ok(Some(_)));
    let trace = statecraft_trace::context::resolve(
        std::env::var("TRACEPARENT").ok().as_deref(),
        std::env::var("TRACESTATE").ok().as_deref(),
        None,
        export_configured,
    )
    .ok()
    .flatten();
    let mut run_flags = configured.member.work_order.flags();
    for pair in &op.session_metadata {
        run_flags.extend(["--session-metadata".to_string(), pair.clone()]);
    }
    if let Some(id) = &op.delegation {
        run_flags.extend(["--delegation".to_string(), id.clone()]);
    }
    let options = Options {
        invocation: invocation.clone(),
        path: op.path.display().to_string(),
        operator: op.operator.clone(),
        max_runs: configured.max_runs,
        wait_seconds: configured.member.wait_seconds,
        specs: op.specs.clone(),
        run_flags,
        default_branch: configured.default_branch.clone().unwrap_or_default(),
    };
    let view = configured.view.clone();
    let mut world = CliWorld {
        ctx,
        path: op.path.clone(),
        root,
        invocation: invocation.clone(),
        operator: op.operator.clone(),
        configured,
        stepping: NO_RUN.to_string(),
        started: Instant::now(),
        trace,
        delegation: op.delegation.clone(),
    };
    // Section 3.10 rule 1, once admission has passed and under the loop lock,
    // so a refused invocation appends nothing.
    if let Err(e) = world.append(loop_record::close_abandoned) {
        let stop = Stop::new(Word::Failed)
            .reason(stop::RECORD_UNWRITABLE)
            .detail(e);
        return refuse(stop, view);
    }
    let outcome = driver::drive(&mut world, &options);
    let closed: Vec<Value> = match world.chain() {
        Ok(chain) => loop_record::fold(&chain)
            .loops
            .into_iter()
            .filter(|(id, _)| outcome.iterations.contains(id))
            .map(|(id, record)| {
                let mut value = serde_json::to_value(record).unwrap_or_default();
                value["id"] = json!(id);
                value
            })
            .collect(),
        Err(_) => outcome
            .iterations
            .iter()
            .map(|id| json!({ "id": id }))
            .collect(),
    };
    answer(
        &invocation,
        op,
        view,
        closed,
        &outcome.stop,
        outcome.any_step,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_run::record::{Entry, Identity};

    /// The detail a stop reads from an attempt that ended `outcome`, with
    /// `sample` counted and `terminal` as the provider's last event.
    fn detail(outcome: &str, sample: Value, terminal: Value) -> Option<String> {
        let (home, target) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
        let accounting = json!({
            "count": sample.as_array().map_or(0, Vec::len),
            "sample": sample,
            "tamperFindings": [],
            "tamperAnswers": statecraft_run::tamper::Answers::without_process(),
        });
        let ended = json!({
            "outcome": outcome,
            "execution": { "providerTerminal": terminal },
        });
        for (kind, subject, detail) in [
            (Kind::Intent, session::INTENT_SUBJECT, json!({})),
            (Kind::Accounting, session::ACCOUNTING_SUBJECT, accounting),
            (Kind::Outcome, session::OUTCOME_SUBJECT, ended),
        ] {
            let entry = Entry {
                kind,
                run_id: "107-x".into(),
                attempt: 1,
                subject: subject.into(),
                effect_id: Identity::Absent,
                idempotency_key: None,
                detail,
            };
            let id = format!("107-x/1/{subject}/{}", chain.records().len());
            chain.append(&id, "2026-12-25T00:00:00Z", &entry).unwrap();
        }
        operator_detail(&chain, "107-x", Some(NOT_COMPLETED), &Value::Null)
    }

    #[test]
    fn a_refused_attempt_names_its_guard_before_a_denied_call() {
        let call = json!({"guard": "provider-denial", "detail": "{\"tool_use_id\":\"t1\"}"});
        let guard = json!({"guard": "startup-admission", "detail": "no response"});
        let both = detail("refused", json!([call, guard]), Value::Null);
        assert_eq!(both.as_deref(), Some("startup-admission"));
        let one = detail("refused", json!([call]), Value::Null);
        assert_eq!(one.as_deref(), Some("provider-denial"));
        assert_eq!(detail("refused", json!([]), Value::Null), None);
        let sentence = json!([{"guard": "it was not allowed", "detail": ""}]);
        assert_eq!(detail("refused", sentence, Value::Null), None);
    }

    #[test]
    fn a_failed_attempt_names_the_terminal_reason_or_the_subtype() {
        let word = |terminal| detail("failed", json!([]), terminal);
        let both = json!({"terminal_reason": "tool_error", "subtype": "error"});
        assert_eq!(word(both).as_deref(), Some("tool_error"));
        let subtype = json!({"terminal_reason": null, "subtype": "error"});
        assert_eq!(word(subtype).as_deref(), Some("error"));
        assert_eq!(word(Value::Null), None);
        assert_eq!(word(json!({"terminal_reason": "a long story"})), None);
    }

    /// An interrupted attempt with no expired question, and a completed one,
    /// give none, whatever their records hold.
    #[test]
    fn other_outcomes_have_no_word() {
        let guard = json!([{"guard": "startup-admission", "detail": ""}]);
        for outcome in ["interrupted", "cancelled", "completed"] {
            let terminal = json!({"terminal_reason": "api_error"});
            assert_eq!(detail(outcome, guard.clone(), terminal), None, "{outcome}");
        }
    }
}
