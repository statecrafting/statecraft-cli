//! A scripted world: every verb the driver may invoke is an entry in a
//! script, and a test fails when the driver invokes anything else or in any
//! other order. No process is started.
#![allow(dead_code)]

use statecraft_loop::driver::{
    Account, Closing, Delivered, Options, Performed, Row, RunRef, World,
};
use statecraft_loop::record::{BaseMove, RecordRef, StepIntent, StepOutcome};
use statecraft_loop::table::{Next, Step};
use std::collections::{BTreeMap, VecDeque};

/// One scripted verb: the step expected, what it exits with, and what it
/// changes.
#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub exit: i32,
    pub reason: Option<&'static str>,
    /// The run's `next` after the verb, when it moves.
    pub next: Option<Next>,
    /// `land status`'s action for the delivered pull request.
    pub action: Option<&'static str>,
    /// Seconds the verb takes.
    pub takes: u64,
    /// The verb appends a record without moving `next`.
    pub writes: bool,
}

pub fn turn(exit: i32) -> Turn {
    Turn {
        exit,
        ..Turn::default()
    }
}

impl Turn {
    pub fn to(mut self, next: Next) -> Self {
        self.next = Some(next);
        self
    }
    pub fn action(mut self, action: &'static str) -> Self {
        self.action = Some(action);
        self
    }
    pub fn reason(mut self, reason: &'static str) -> Self {
        self.reason = Some(reason);
        self
    }
    pub fn takes(mut self, seconds: u64) -> Self {
        self.takes = seconds;
        self
    }
}

#[derive(Default)]
pub struct Fake {
    pub ready: Vec<Row>,
    pub delivered: Vec<RunRef>,
    /// Spec to its latest run.
    pub runs: BTreeMap<String, String>,
    /// Spec to a run of it that is not of the loop's kind and has not ended.
    pub others: BTreeMap<String, String>,
    /// The delivered run is under a delegation.
    pub delegated: bool,
    pub next: BTreeMap<String, Next>,
    pub next_reason: Option<String>,
    /// The detail the record gives beside `next_reason`.
    pub next_detail: Option<String>,
    pub version: BTreeMap<String, u64>,
    pub script: VecDeque<(Step, Turn)>,
    pub invoked: Vec<(Step, Vec<String>)>,
    pub intents: Vec<StepIntent>,
    pub outcomes: Vec<(String, StepOutcome)>,
    pub closings: Vec<Closing>,
    /// A halt that engages once this many steps were opened.
    pub halt_after: Option<usize>,
    pub base: Option<Turn>,
    pub base_moves: bool,
    pub clock: u64,
    pub slept: u64,
    pub unwritable: bool,
    current: Option<String>,
}

impl Fake {
    pub fn with_ready(specs: &[&str]) -> Self {
        Self {
            ready: specs
                .iter()
                .map(|s| Row {
                    spec: (*s).to_string(),
                    source: "registry plan: ready".to_string(),
                })
                .collect(),
            ..Self::default()
        }
    }

    pub fn script(mut self, turns: Vec<(Step, Turn)>) -> Self {
        self.script = turns.into();
        self
    }

    /// A run that already exists for a spec, at a `next`.
    pub fn existing(mut self, spec: &str, run: &str, next: Next) -> Self {
        self.runs.insert(spec.to_string(), run.to_string());
        self.next.insert(run.to_string(), next);
        self.version.insert(run.to_string(), 1);
        self
    }

    pub fn steps(&self) -> Vec<Step> {
        self.invoked
            .iter()
            .map(|(s, _)| *s)
            .filter(|s| *s != Step::Base)
            .collect()
    }
}

pub fn options(max_runs: u64) -> Options {
    Options {
        invocation: "loop-inv-1".into(),
        path: "/target".into(),
        operator: "ana".into(),
        max_runs,
        wait_seconds: 3600,
        specs: Vec::new(),
        run_flags: vec!["--mode".into(), "worktree".into()],
        default_branch: "main".into(),
    }
}

impl World for Fake {
    fn halt(&mut self) -> Result<Option<(String, String)>, String> {
        Ok(self
            .halt_after
            .filter(|n| self.intents.len() >= *n)
            .map(|_| ("dispatch".to_string(), "halted by ana: stop".to_string())))
    }

    fn delivered(&mut self, specs: &[String]) -> Result<Vec<RunRef>, Box<Performed>> {
        Ok(self
            .delivered
            .iter()
            .filter(|r| specs.is_empty() || specs.contains(&r.spec))
            .filter(|r| self.next.get(&r.run).is_some_and(|n| n.delivered()))
            .cloned()
            .collect())
    }

    fn ready(&mut self) -> Result<Vec<Row>, Box<Performed>> {
        Ok(self.ready.clone())
    }

    fn latest_run(&mut self, spec: &str) -> Result<Option<String>, String> {
        Ok(self.runs.get(spec).cloned())
    }

    fn other_open(&mut self, spec: &str) -> Result<Option<String>, String> {
        Ok(self.others.get(spec).cloned())
    }

    fn account(&mut self, run: &str) -> Result<Account, String> {
        self.current = Some(run.to_string());
        let next = *self.next.get(run).ok_or("unknown run")?;
        Ok(Account {
            next,
            next_reason: (next == Next::Operator)
                .then(|| self.next_reason.clone())
                .flatten(),
            version: self.version.get(run).copied().unwrap_or(0),
            detail: (next == Next::Operator)
                .then(|| self.next_detail.clone())
                .flatten(),
        })
    }

    fn delivery(&mut self, _run: &str) -> Result<Delivered, String> {
        Ok(Delivered {
            pull_request: 41,
            head: "abc123".into(),
            delegated: self.delegated,
        })
    }

    fn last_record(&mut self, run: &str) -> Option<RecordRef> {
        Some(RecordRef {
            id: format!("{run}/{}", self.version.get(run).copied().unwrap_or(0)),
            digest: "sha256:00".into(),
        })
    }

    fn open_step(&mut self, intent: &StepIntent) -> Result<String, String> {
        if self.unwritable {
            return Err("disk full".into());
        }
        self.intents.push(intent.clone());
        Ok(format!("loop-step-{:06}", self.intents.len()))
    }

    fn close_step(&mut self, id: &str, _run: &str, outcome: &StepOutcome) -> Result<(), String> {
        self.outcomes.push((id.to_string(), outcome.clone()));
        Ok(())
    }

    fn invoke(&mut self, step: Step, argv: &[String]) -> Performed {
        self.invoked.push((step, argv.to_vec()));
        if step == Step::Base {
            let turn = self.base.clone().unwrap_or_default();
            let after = if self.base_moves { "b" } else { "a" };
            return Performed {
                exit: turn.exit,
                reason: turn.reason.map(str::to_string),
                base: Some(BaseMove {
                    before: "a".into(),
                    after: after.into(),
                }),
                ..Performed::default()
            };
        }
        let (expected, turn) = self
            .script
            .pop_front()
            .unwrap_or_else(|| panic!("the driver invoked {step:?} past the script: {argv:?}"));
        assert_eq!(step, expected, "the driver invoked {argv:?}");
        self.clock += turn.takes;
        let run = if step == Step::Run {
            let spec = argv[2].clone();
            let run = format!("run-{}", self.runs.len() + 1);
            self.runs.insert(spec, run.clone());
            self.version.insert(run.clone(), 0);
            Some(run)
        } else {
            self.current.clone()
        };
        if let Some(run) = run {
            if let Some(next) = turn.next {
                self.next.insert(run.clone(), next);
                *self.version.entry(run.clone()).or_default() += 1;
                if next == Next::Done {
                    // A merged delivery completes the spec (spec 085), so the
                    // ready set no longer offers it.
                    let spec = self
                        .runs
                        .iter()
                        .find(|(_, r)| **r == run)
                        .map(|(s, _)| s.clone());
                    self.ready.retain(|r| Some(&r.spec) != spec.as_ref());
                }
            } else if turn.writes {
                *self.version.entry(run).or_default() += 1;
            }
        }
        Performed {
            exit: turn.exit,
            reason: turn.reason.map(str::to_string),
            // `land status` gives a detail beside each action.
            detail: turn.action.map(|a| format!("{a}, as land status gave it")),
            action: turn.action.map(str::to_string),
            base: None,
        }
    }

    fn close_iteration(&mut self, closing: &Closing) -> Result<String, String> {
        self.closings.push(closing.clone());
        Ok(format!("loop-{:06}", self.closings.len()))
    }

    fn now(&mut self) -> u64 {
        self.clock
    }

    fn sleep(&mut self, seconds: u64) {
        self.clock += seconds;
        self.slept += seconds;
    }
}
