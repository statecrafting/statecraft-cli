//! The driver (spec 083 sections 3.4 to 3.8).
//!
//! One library operation, [`drive`], over a [`World`] that performs a step.
//! The driver reads two closed vocabularies and an exit code and orders the
//! verbs; it holds no rule about a candidate, a verdict, a decision or a pull
//! request (obligation R-1), and it never invokes a writing verb a second
//! time while the run's version and `next` are unchanged (invariant I-1).
//!
//! Admission (section 3.3) is the caller's: it is checked before this
//! operation is entered. The halt state is the exception, because it is
//! folded again before every step.

use crate::record::{BaseMove, Ending, NO_RUN, RecordRef, StepIntent, StepOutcome};
use crate::stop::{self, Stop, Word};
use crate::table::{Action, Landing, Next, Selected, Step, landing, select};

/// What `review show` answered for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The `next` word.
    pub next: Next,
    /// `nextReason`, present when `next` is `operator`.
    pub next_reason: Option<String>,
    /// The run's version: the count of records about it.
    pub version: u64,
    /// What the record says beside `nextReason`, carried onto the
    /// `operator-required` stop (spec 109 sections 3.2 and 3.3): the expired
    /// question, or the acceptance in force's word and reason. `None` where
    /// the record holds nothing to name.
    pub detail: Option<String>,
}

/// What a step returned.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Performed {
    /// The verb's exit code.
    pub exit: i32,
    /// Its reason word when it refused.
    pub reason: Option<String>,
    /// The detail it gave, carried into a stop.
    pub detail: Option<String>,
    /// `land status` only: the action for the delivered pull request, or
    /// `None` when no row names it.
    pub action: Option<String>,
    /// The base step only: the default branch's head before and after.
    pub base: Option<BaseMove>,
}

/// A row of `work list`'s admitted ready set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The spec.
    pub spec: String,
    /// The report field the row came from.
    pub source: String,
}

/// A run and the spec it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRef {
    /// The run.
    pub run: String,
    /// Its spec.
    pub spec: String,
}

/// The delivered pull request of a run, as its `delivery` record names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    /// The pull request's number.
    pub pull_request: u64,
    /// The head the branch was pushed at (spec 085 section 3.5).
    pub head: String,
    /// The run is under a delegation, so a person arms it (spec 154 section
    /// 3.12).
    pub delegated: bool,
}

/// What closes an iteration, as far as the driver knows it. The world adds
/// what it reads from the run's records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closing {
    /// The iteration's number.
    pub iteration: u32,
    /// The spec.
    pub spec: String,
    /// The report row, or `delivered`.
    pub picked_from: String,
    /// The run, or [`NO_RUN`].
    pub run: String,
    /// `started` or `continued`.
    pub origin: &'static str,
    /// The iteration's step records, in order.
    pub steps: Vec<String>,
    /// How it ended.
    pub ended: Ending,
}

/// Everything the driver needs done. Each method is one read or one verb;
/// none of them decides anything.
pub trait World {
    /// The halt that denies `run-admission` or `dispatch`, as its scope and
    /// its detail, or `None`. An unreadable halt state is an `Err`.
    fn halt(&mut self) -> Result<Option<(String, String)>, String>;
    /// Runs whose `next` is `land` or `record`, oldest first, restricted to
    /// the named specs when any is named.
    fn delivered(&mut self, specs: &[String]) -> Result<Vec<RunRef>, Box<Performed>>;
    /// `work list`'s admitted rows in the producer's order. A refusal of the
    /// read is the `Err`.
    fn ready(&mut self) -> Result<Vec<Row>, Box<Performed>>;
    /// The spec's latest run of the loop's own kind (spec 154 section 3.12),
    /// by the order of the record.
    fn latest_run(&mut self, spec: &str) -> Result<Option<String>, String>;
    /// A run of the spec that is not of the loop's kind and has not ended.
    fn other_open(&mut self, spec: &str) -> Result<Option<String>, String>;
    /// `review show <path> <run> --json`.
    fn account(&mut self, run: &str) -> Result<Account, String>;
    /// The run's delivered pull request.
    fn delivery(&mut self, run: &str) -> Result<Delivered, String>;
    /// The last record about the run.
    fn last_record(&mut self, run: &str) -> Option<RecordRef>;
    /// Append a step intent, durable before the verb is invoked.
    fn open_step(&mut self, intent: &StepIntent) -> Result<String, String>;
    /// Append that step's outcome.
    fn close_step(&mut self, id: &str, run: &str, outcome: &StepOutcome) -> Result<(), String>;
    /// Invoke one verb through the entry point its command binding calls.
    fn invoke(&mut self, step: Step, argv: &[String]) -> Performed;
    /// Append the loop record and return its identity.
    fn close_iteration(&mut self, closing: &Closing) -> Result<String, String>;
    /// Seconds on a clock that only moves forward.
    fn now(&mut self) -> u64;
    /// Wait.
    fn sleep(&mut self, seconds: u64);
}

/// The values one invocation runs under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The invocation's identity.
    pub invocation: String,
    /// The target path, as the verbs take it.
    pub path: String,
    /// Who started the invocation.
    pub operator: String,
    /// The iterations this invocation may begin.
    pub max_runs: u64,
    /// How long it waits on one delivered pull request.
    pub wait_seconds: u64,
    /// `--spec`: the specs the pick is restricted to.
    pub specs: Vec<String>,
    /// The flags of `run` built from the committed work order.
    pub run_flags: Vec<String>,
    /// The default branch, for the base step's record.
    pub default_branch: String,
}

/// How an invocation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The stop.
    pub stop: Stop,
    /// The loop records this invocation closed.
    pub iterations: Vec<String>,
    /// Whether any step did something (section 3.8's exit rule).
    pub any_step: bool,
}

impl Outcome {
    /// The exit code.
    #[must_use]
    pub fn exit(&self) -> i32 {
        self.stop.exit(self.any_step)
    }
}

/// The least interval between two reads of `land status` for one pull
/// request (section 3.6 rule 6).
pub const STATUS_INTERVAL_SECONDS: u64 = 60;

struct Iteration {
    number: u32,
    spec: String,
    picked_from: String,
    run: String,
    origin: &'static str,
    steps: Vec<String>,
}

struct Driver<'a, W: World> {
    world: &'a mut W,
    options: &'a Options,
    any_step: bool,
    closed: Vec<String>,
}

fn failed(reason: &str) -> Stop {
    Stop::new(Word::Failed).reason(reason)
}

fn after(verb: &str, performed: &Performed) -> Option<Stop> {
    let detail = |stop: Stop| match &performed.detail {
        Some(d) => stop.detail(d.clone()),
        None => stop,
    };
    match performed.exit {
        0 | 1 => None,
        2 => Some(detail(Stop::new(Word::Refused).reason(format!(
            "{verb}: {}",
            performed.reason.as_deref().unwrap_or("refused")
        )))),
        code => Some(detail(failed(&format!("{verb}: exit {code}")))),
    }
}

/// [`after`] a verb that starts an attempt, where a delegation's word may be
/// no refusal (spec 154 section 3.12).
fn after_launch(verb: &str, performed: &Performed) -> Option<Stop> {
    let stop = after(verb, performed)?;
    let word = performed.reason.as_deref().filter(|_| performed.exit == 2);
    match word.and_then(|w| Some((stop::of_delegation(w)?, w))) {
        Some((kind, word)) => Some(Stop {
            word: kind,
            reason: Some(word.to_string()),
            ..stop
        }),
        None => Some(stop),
    }
}

impl<W: World> Driver<'_, W> {
    fn step(
        &mut self,
        it: &mut Iteration,
        step: Step,
        selected_by: &str,
        version: u64,
        argv: Vec<String>,
    ) -> Result<Performed, Stop> {
        match self.world.halt() {
            Ok(None) => {}
            Ok(Some((scope, detail))) => {
                return Err(Stop::new(Word::Halted).reason(scope).detail(detail));
            }
            Err(e) => {
                return Err(Stop::new(Word::Refused)
                    .reason("halt-state-unreadable")
                    .detail(e));
            }
        }
        let intent = StepIntent {
            invocation: self.options.invocation.clone(),
            iteration: it.number,
            spec: it.spec.clone(),
            run: it.run.clone(),
            step: step.word().to_string(),
            selected_by: selected_by.to_string(),
            run_version: version,
            argv: argv.clone(),
            operator: Some(self.options.operator.clone()),
        };
        let id = self
            .world
            .open_step(&intent)
            .map_err(|e| failed(stop::RECORD_UNWRITABLE).detail(e))?;
        it.steps.push(id.clone());
        let performed = self.world.invoke(step, &argv);
        let moved = performed.base.as_ref().is_none_or(|b| b.before != b.after);
        if matches!(performed.exit, 0 | 1) && (step != Step::Base || moved) {
            self.any_step = true;
        }
        // Spec 109 section 3.4: a `run` step is taken only for a spec with no
        // run of this loop's kind, so the latest such run after it is the one
        // it started.
        let about = if it.run != NO_RUN {
            Some(it.run.clone())
        } else if step == Step::Run {
            self.world.latest_run(&it.spec).ok().flatten()
        } else {
            None
        };
        let last_record = about.and_then(|run| self.world.last_record(&run));
        let outcome = StepOutcome {
            exit: Some(performed.exit),
            reason: performed.reason.clone(),
            abandoned: false,
            last_record,
            base: performed.base.clone(),
        };
        self.world
            .close_step(&id, &it.run, &outcome)
            .map_err(|e| failed(stop::RECORD_UNWRITABLE).detail(e))?;
        Ok(performed)
    }

    fn account(&mut self, run: &str) -> Result<Account, Stop> {
        self.world
            .account(run)
            .map_err(|e| failed("review show").detail(e))
    }

    fn argv(&self, words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    /// Section 3.6, one pass: `land record`, then the action for the
    /// delivered pull request. Returns when `next` has left the land stage.
    fn land_stage(&mut self, it: &mut Iteration, entered: Next) -> Result<(), Stop> {
        let path = self.options.path.clone();
        let run = it.run.clone();
        let started = self.world.now();
        let mut last_status: Option<u64> = None;
        let mut absent = 0u32;
        let mut selected_by = entered.word().to_string();
        loop {
            let version = self.account(&run)?.version;
            let performed = self.step(
                it,
                Step::LandRecord,
                &selected_by,
                version,
                self.argv(&["land", "record", &path, &run]),
            )?;
            if let Some(stop) = after("land record", &performed) {
                return Err(stop);
            }
            let account = self.account(&run)?;
            if !account.next.delivered() {
                return Ok(());
            }
            let mut read =
                self.status(it, account.next.word(), account.version, &mut last_status)?;
            let Some((first, _)) = read.clone() else {
                // No row: the pull request is no longer open. `land record`
                // reads it again; twice with nothing recorded is no progress.
                absent += 1;
                if absent > 1 {
                    return Err(failed(stop::NO_PROGRESS).detail(
                        "land status names no open pull request and land record recorded no end",
                    ));
                }
                continue;
            };
            absent = 0;
            selected_by = first.word().to_string();
            if landing(first) == Landing::Arm {
                let delivered = self
                    .world
                    .delivery(&run)
                    .map_err(|e| failed("delivery record").detail(e))?;
                if delivered.delegated {
                    return Err(Stop::new(Word::OperatorRequired)
                        .reason(stop::LAND_ARM_DELEGATED)
                        .detail(format!("pull request {}", delivered.pull_request)));
                }
                let pr = delivered.pull_request.to_string();
                let performed = self.step(
                    it,
                    Step::LandArm,
                    first.word(),
                    account.version,
                    self.argv(&["land", "arm", &pr, "--head", &delivered.head]),
                )?;
                match performed.exit {
                    0 => continue,
                    2 => {
                        // Rule 4: one more read. If the action moved, the
                        // table decides; if it did not, the arm's refusal is
                        // the stop.
                        read =
                            self.status(it, "land-arm-refused", account.version, &mut last_status)?;
                        if read.as_ref().is_none_or(|(a, _)| *a == Action::Arm) {
                            return Err(after("land arm", &performed)
                                .unwrap_or_else(|| Stop::new(Word::Refused)));
                        }
                    }
                    code => {
                        return Err(failed(&format!("land arm: exit {code}")));
                    }
                }
            }
            let Some((now, detail)) = read else { continue };
            // Section 3.8: a stop carries the detail the verb that caused it
            // returned, here `land status`'s for the delivered pull request.
            let detailed = |stop: Stop| match &detail {
                Some(d) => stop.detail(d.clone()),
                None => stop,
            };
            match landing(now) {
                Landing::Arm => continue,
                Landing::Wait(event) => {
                    let spent = self.world.now().saturating_sub(started);
                    let remaining = self.options.wait_seconds.saturating_sub(spent);
                    if remaining == 0 {
                        return Err(detailed(Stop::new(Word::Waiting).reason(now.word())));
                    }
                    let delivered = self
                        .world
                        .delivery(&run)
                        .map_err(|e| failed("delivery record").detail(e))?;
                    let performed = self.step(
                        it,
                        Step::LandWait,
                        now.word(),
                        account.version,
                        self.argv(&[
                            "land",
                            "wait",
                            &delivered.pull_request.to_string(),
                            "--until",
                            event,
                            "--timeout",
                            &format!("{remaining}s"),
                        ]),
                    )?;
                    if let Some(stop) = after("land wait", &performed) {
                        return Err(stop);
                    }
                    selected_by = now.word().to_string();
                }
                Landing::ReviewException => {
                    return Err(detailed(
                        Stop::new(Word::OperatorRequired).reason(stop::REVIEW_EXCEPTION),
                    ));
                }
                Landing::DeliveryFailed => {
                    return Err(detailed(Stop::new(Word::DeliveryFailed).reason(now.word())));
                }
                Landing::Operator => {
                    return Err(detailed(
                        Stop::new(Word::OperatorRequired).reason(format!("land-{}", now.word())),
                    ));
                }
            }
        }
    }

    /// `land status --json`, and from it the delivered pull request's action.
    /// Rule 6: at most one read a minute for one pull request.
    fn status(
        &mut self,
        it: &mut Iteration,
        selected_by: &str,
        version: u64,
        last: &mut Option<u64>,
    ) -> Result<Option<(Action, Option<String>)>, Stop> {
        if let Some(at) = *last {
            let since = self.world.now().saturating_sub(at);
            if since < STATUS_INTERVAL_SECONDS {
                self.world.sleep(STATUS_INTERVAL_SECONDS - since);
            }
        }
        *last = Some(self.world.now());
        let performed = self.step(
            it,
            Step::LandStatus,
            selected_by,
            version,
            self.argv(&["land", "status", "--json"]),
        )?;
        if let Some(stop) = after("land status", &performed) {
            return Err(stop);
        }
        match performed.action.as_deref() {
            None => Ok(None),
            Some(word) => Action::parse(word)
                .map(|a| Some((a, performed.detail.clone())))
                .ok_or_else(|| {
                    failed("land status")
                        .detail(format!("`{word}` is not an action this build reads"))
                }),
        }
    }

    /// Sections 3.5 and 3.6 for one run, until it is `done` or the loop
    /// stops.
    fn work(&mut self, it: &mut Iteration) -> Result<(), Stop> {
        let path = self.options.path.clone();
        if it.run == NO_RUN {
            let mut argv = self.argv(&["run", &path, &it.spec]);
            argv.extend(self.options.run_flags.iter().cloned());
            argv.push("--operator".to_string());
            argv.push(self.options.operator.clone());
            let performed = self.step(it, Step::Run, "no-run", 0, argv)?;
            if let Some(stop) = after_launch("run", &performed) {
                return Err(stop);
            }
            match self.world.latest_run(&it.spec) {
                Ok(Some(run)) => it.run = run,
                Ok(None) => {
                    return Err(failed(stop::NO_PROGRESS).detail("run exited and recorded no run"));
                }
                Err(e) => return Err(failed("run list").detail(e)),
            }
        }
        loop {
            let run = it.run.clone();
            let account = self.account(&run)?;
            let (step, argv) = match select(account.next) {
                Selected::Done => return Ok(()),
                Selected::Closed => {
                    return Err(Stop::new(Word::OperatorRequired).reason(stop::CLOSED));
                }
                Selected::Operator => {
                    let stop = Stop::new(Word::OperatorRequired)
                        .reason(account.next_reason.as_deref().unwrap_or("operator"));
                    return Err(match account.detail {
                        Some(detail) => stop.detail(detail),
                        None => stop,
                    });
                }
                Selected::LandStage => {
                    self.land_stage(it, account.next)?;
                    continue;
                }
                Selected::Invoke(step) => {
                    let argv = match step {
                        Step::Accept => self.argv(&["accept", &path, &run]),
                        Step::Judge => self.argv(&["review", "run", &path, &run]),
                        Step::Decide => self.argv(&["review", "decide", &path, &run]),
                        Step::Rework => self.argv(&["run", &path, &it.spec, "--rework", &run]),
                        _ => self.argv(&["land", "open", &path, &run]),
                    };
                    (step, argv)
                }
            };
            let verb = step.verb();
            let performed = self.step(it, step, account.next.word(), account.version, argv)?;
            let stopped = match step {
                Step::Rework => after_launch(verb, &performed),
                _ => after(verb, &performed),
            };
            if let Some(stop) = stopped {
                return Err(stop);
            }
            // Section 3.5 rule 2. A verb that wrote nothing and moved nothing
            // is not invoked again.
            let now = self.account(&run)?;
            if now.version == account.version && now.next == account.next {
                return Err(failed(stop::NO_PROGRESS).detail(format!(
                    "{verb} exited {} and neither the run's version nor `next` moved",
                    performed.exit
                )));
            }
        }
    }

    /// Section 3.4: what this iteration works on, or the stop.
    fn pick(&mut self, it: &mut Iteration) -> Result<(), Stop> {
        let refused = |verb: &str, p: Box<Performed>| {
            after(verb, &p).unwrap_or_else(|| failed(verb).detail("an unreadable answer"))
        };
        let delivered = self
            .world
            .delivered(&self.options.specs)
            .map_err(|p| refused("run list", p))?;
        if let Some(first) = delivered.into_iter().next() {
            it.spec = first.spec;
            it.run = first.run;
            it.picked_from = "delivered".to_string();
            it.origin = "continued";
            return Ok(());
        }
        let rows = self.world.ready().map_err(|p| refused("work list", p))?;
        let specs = &self.options.specs;
        let Some(row) = rows
            .into_iter()
            .find(|r| specs.is_empty() || specs.contains(&r.spec))
        else {
            return Err(Stop::new(Word::Idle));
        };
        it.spec = row.spec;
        it.picked_from = row.source;
        let other = self
            .world
            .other_open(&it.spec)
            .map_err(|e| failed("run list").detail(e))?;
        if let Some(run) = other {
            return Err(Stop::new(Word::OperatorRequired)
                .reason(stop::OTHER_RUN_OPEN)
                .detail(run));
        }
        let latest = self
            .world
            .latest_run(&it.spec)
            .map_err(|e| failed("run list").detail(e))?;
        if let Some(run) = latest {
            let account = self.account(&run)?;
            it.run = run;
            it.origin = "continued";
            match account.next {
                Next::Done => {
                    return Err(Stop::new(Word::OperatorRequired).reason(stop::STILL_READY));
                }
                Next::Closed => {
                    return Err(Stop::new(Word::OperatorRequired).reason(stop::CLOSED));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn close(&mut self, it: Iteration, ended: Ending) -> Result<(), Stop> {
        // An iteration that took no spec has nothing to close: its base step
        // is in the record under its own bracket.
        if it.spec.is_empty() {
            return Ok(());
        }
        let closing = Closing {
            iteration: it.number,
            spec: it.spec,
            picked_from: it.picked_from,
            run: it.run,
            origin: it.origin,
            steps: it.steps,
            ended,
        };
        let id = self
            .world
            .close_iteration(&closing)
            .map_err(|e| failed(stop::RECORD_UNWRITABLE).detail(e))?;
        self.closed.push(id);
        Ok(())
    }

    fn iteration(&mut self, it: &mut Iteration) -> Result<(), Stop> {
        let branch = self.options.default_branch.clone();
        let performed = self.step(
            it,
            Step::Base,
            "iteration",
            0,
            self.argv(&["git", "fetch", "origin", &branch]),
        )?;
        if performed.exit != 0 {
            let detail = performed.detail.clone().unwrap_or_default();
            return Err(match performed.exit {
                // Section 3.7: the declaration is read at the commit the base
                // step leaves at `HEAD`, so a member that moved there stops
                // the loop as one absent at admission does.
                2 if performed.reason.as_deref() == Some(stop::NOT_CONFIGURED) => {
                    Stop::new(Word::NotConfigured).reason(detail)
                }
                2 => Stop::new(Word::Refused)
                    .reason(performed.reason.as_deref().unwrap_or("refused"))
                    .detail(detail),
                _ => {
                    failed(performed.reason.as_deref().unwrap_or(stop::FETCH_FAILED)).detail(detail)
                }
            });
        }
        self.pick(it)?;
        self.work(it)
    }
}

/// Run the loop until a stop (section 3.8).
pub fn drive<W: World>(world: &mut W, options: &Options) -> Outcome {
    let mut driver = Driver {
        world,
        options,
        any_step: false,
        closed: Vec::new(),
    };
    let mut begun = 0u64;
    let stop = loop {
        if begun >= options.max_runs {
            break Stop::new(Word::Bound);
        }
        begun += 1;
        let mut it = Iteration {
            number: u32::try_from(begun).unwrap_or(u32::MAX),
            spec: String::new(),
            picked_from: String::new(),
            run: NO_RUN.to_string(),
            origin: "started",
            steps: Vec::new(),
        };
        let result = driver.iteration(&mut it);
        let (spec, run) = (it.spec.clone(), it.run.clone());
        let ended = match &result {
            Ok(()) => Ending {
                word: "done".to_string(),
                reason: None,
                detail: None,
            },
            Err(stop) => Ending {
                word: stop.word.word().to_string(),
                reason: stop.reason.clone(),
                detail: stop.detail.clone(),
            },
        };
        let closed = driver.close(it, ended);
        match (result, closed) {
            (_, Err(unwritable)) => break unwritable,
            (Ok(()), Ok(())) => {}
            (Err(mut stop), Ok(())) => {
                if !spec.is_empty() {
                    stop.spec = Some(spec);
                }
                if run != NO_RUN {
                    stop.run = Some(run);
                }
                break stop;
            }
        }
    };
    Outcome {
        stop,
        iterations: driver.closed,
        any_step: driver.any_step,
    }
}
