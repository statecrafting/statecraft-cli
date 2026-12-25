//! The one initialization flow.
//!
//! Spec 002 section 3.17. Seven steps, in order, each reported separately, and
//! then it stops: arming and execution are separate explicit acts and are not
//! steps of initialization.
//!
//! **The bootstrap cycle is avoided by that order, not by an exception.**
//! Qualification is step seven because the corpus it judges is created by step
//! six. Nothing in steps one to six requires the project to be qualified, and
//! `init` never requires a prior qualified state.
//!
//! **An interrupted or repeated initialization is safe.** Each step is
//! idempotent, the last completed step is recorded under the project's runtime
//! state, a re-run re-reconciles and rewrites no authored file, and the outcome
//! is `complete` only when every step reported done.
//!
//! `plan` and `apply` are one function with one flag. A preview computed by
//! one code path and performed by another is not a preview.
//!
//! **Every precondition is decided before the first write** (spec 002 section
//! 5, 2026-09-24). The preflight is shared by both, writes nothing, takes no
//! lock and creates nothing; `plan` runs only the preflight. `apply` takes the
//! manifest lock first, runs the preflight, then performs, and reports every
//! change it made as read from disk. Four outcomes: `complete`, `partial`,
//! `refused` (a precondition, nothing written but the lock) and `failed` (an
//! execution error, whatever was written).

use crate::bridge;
use crate::delivery::{self, Delivery};
use crate::home::{Layout, NOT_RECORDED, Personal, ToolRecord, Tools};
use crate::ignore;
use crate::producer::{self, Conformance, Producer};
use crate::project;
use serde::Serialize;
use statecraft_environment::adapter::{Declaration, ManagedFile, StaticProbe};
use statecraft_environment::claimant::{ForeignClaims, resolve};
use statecraft_environment::digest::{digest_bytes, digest_file};
use statecraft_environment::manifest::{Class, Entry, Manifest, Pins, Source, SourceKind};
use statecraft_environment::plan::Withholding;
use statecraft_environment::probe::{CheckAnswer, Unavailability, check_unavailable, run_check};
use statecraft_environment::qualify::Qualification;
use statecraft_environment::registry::Registry;
use statecraft_environment::time::{Clock, rfc3339_utc};
use std::path::Path;

/// The pseudo-harness the governance files are declared under.
///
/// The governance starter files are not an agent-harness adapter's; they are
/// this product's own templates. The name exists so spec 002's plan, which is
/// where every withholding rule lives, can be reused without restating one of
/// them here.
pub const GOVERNANCE_SOURCE: &str = statecraft_environment::transfer::GOVERNANCE_SOURCE;

/// How `spec-spine` is asked about a corpus.
///
/// A trait because the real implementation runs a process, and because a test
/// must be able to initialize a project without a governance binary installed.
pub trait Corpus {
    /// Compile the corpus.
    fn compile(&self, root: &Path) -> Result<String, String>;
    /// Index the codebase.
    fn index(&self, root: &Path) -> Result<String, String>;
    /// Check that the committed artifacts are fresh and valid.
    fn check(&self, root: &Path) -> Result<String, String>;
    /// The tool's version, when it can be asked.
    fn version(&self) -> Option<String>;

    /// The program this double or command runs, when it names one. What
    /// [`Report::observed_spec_spine`] reports as the executable observed.
    fn program(&self) -> Option<String> {
        None
    }

    /// How [`Corpus::program`] was found, when a selection found it: the rule
    /// word of [`crate::spec_spine::Rule`]. `None` leaves the report to say
    /// `path` for a bare name and `explicit` for a path.
    fn found_by(&self) -> Option<String> {
        None
    }

    /// The resolution record that selected [`Corpus::program`] (spec 029
    /// section 3.3), when a selection did.
    fn judge(&self) -> Option<statecraft_environment::judge::JudgeRecord> {
        None
    }

    /// Whether the tool is there and carries `check`, asked before anything is
    /// run (spec 002 section 3.23, contract 5). `Err` carries the answer that
    /// says why not.
    ///
    /// The default is a tool that is always there, which is what a stated test
    /// double is.
    fn carries_check(&self, _root: &Path) -> Result<(), CheckAnswer> {
        Ok(())
    }

    /// `check`'s answer in spec-spine's own vocabulary, for the translation of
    /// section 3.23. The default reads [`Corpus::check`] as the two answers a
    /// stated double can give: fresh, or a corpus that does not validate.
    fn check_answer(&self, root: &Path) -> CheckAnswer {
        match self.check(root) {
            Ok(_) => CheckAnswer::Fresh,
            Err(detail) => CheckAnswer::DoesNotValidate { detail },
        }
    }

    /// `compile`'s answer, translated as `check`'s is. The default reads
    /// [`Corpus::compile`]'s `Err` as a finding, which is what a stated double
    /// means by it.
    fn compile_answer(&self, root: &Path) -> Ran {
        self.compile(root).map_or_else(Ran::Finding, |_| Ran::Done)
    }

    /// `index`'s answer, the same way.
    fn index_answer(&self, root: &Path) -> Ran {
        self.index(root).map_or_else(Ran::Finding, |_| Ran::Done)
    }
}

/// How a writing verb of the corpus tool ended, in section 3.23's reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    /// Exit 0.
    Done,
    /// Exit 1 or 2: a finding about the corpus.
    Finding(String),
    /// Any other end, a signal, or a spawn error: the verb did not perform.
    NotPerformed(String),
}

/// The real one: the `spec-spine` binary, asked rather than reimplemented.
///
/// There is no default: spec 029 section 3.1 requires the executable one
/// resolution selected (`spec_spine::corpus_for`), so the caller names it.
#[derive(Debug, Clone)]
pub struct SpecSpineCommand {
    /// The binary to run: a resolved path, never a bare name.
    pub program: String,
    /// The rule that selected it (spec 002 section 5, 2026-09-25), when a
    /// selection did; `None` for a program named directly.
    pub found_by: Option<String>,
    /// The whole resolution record (spec 029 section 3.3), when a selection
    /// made it; `None` for a program named directly.
    pub judge: Option<statecraft_environment::judge::JudgeRecord>,
}

impl SpecSpineCommand {
    fn run(&self, root: &Path, args: &[&str]) -> Result<String, String> {
        let output = std::process::Command::new(&self.program)
            .args(args)
            .current_dir(root)
            .output()
            .map_err(|e| format!("{} {}: {e}", self.program, args.join(" ")))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if output.status.success() {
            Ok(first_line(&text))
        } else {
            Err(first_line(&text))
        }
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("no output")
        .to_string()
}

impl SpecSpineCommand {
    fn ran(&self, root: &Path, verb: &str) -> Ran {
        let output = match std::process::Command::new(&self.program)
            .arg(verb)
            .current_dir(root)
            .output()
        {
            Ok(o) => o,
            Err(e) => return Ran::NotPerformed(format!("{} {verb}: {e}", self.program)),
        };
        let text = first_line(&format!(
            "{}{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        ));
        match output.status.code() {
            Some(0) => Ran::Done,
            Some(1 | 2) => Ran::Finding(text),
            Some(c) => Ran::NotPerformed(format!("exit {c}: {text}")),
            None => Ran::NotPerformed(format!("signal: {text}")),
        }
    }
}

impl Corpus for SpecSpineCommand {
    fn compile_answer(&self, root: &Path) -> Ran {
        self.ran(root, "compile")
    }
    fn index_answer(&self, root: &Path) -> Ran {
        self.ran(root, "index")
    }
    fn compile(&self, root: &Path) -> Result<String, String> {
        self.run(root, &["compile"])
    }
    fn index(&self, root: &Path) -> Result<String, String> {
        self.run(root, &["index"])
    }
    fn check(&self, root: &Path) -> Result<String, String> {
        self.run(root, &["check"])
    }
    fn carries_check(&self, root: &Path) -> Result<(), CheckAnswer> {
        match check_unavailable(&self.program, root) {
            Some(answer) => Err(answer),
            None => Ok(()),
        }
    }
    fn check_answer(&self, root: &Path) -> CheckAnswer {
        run_check(&self.program, root)
    }
    fn program(&self) -> Option<String> {
        Some(self.program.clone())
    }
    fn found_by(&self) -> Option<String> {
        self.found_by.clone()
    }
    fn judge(&self) -> Option<statecraft_environment::judge::JudgeRecord> {
        self.judge.clone()
    }
    fn version(&self) -> Option<String> {
        let output = std::process::Command::new(&self.program)
            .arg("--version")
            .output()
            .ok()?;
        output.status.success().then(|| {
            String::from_utf8_lossy(&output.stdout)
                .split_whitespace()
                .next_back()
                .unwrap_or(NOT_RECORDED)
                .to_string()
        })
    }
}

/// A corpus tool that is not installed.
///
/// Reports the absence rather than pretending the corpus compiled. Spec 002
/// section 3.23 translates an absent binary into a refusal: the corpus step
/// does nothing, and says a precondition was not met.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCorpusTool;

impl Corpus for NoCorpusTool {
    fn compile(&self, _root: &Path) -> Result<String, String> {
        Err("no spec-spine is available to compile the corpus".to_string())
    }
    fn index(&self, _root: &Path) -> Result<String, String> {
        Err("no spec-spine is available to index the codebase".to_string())
    }
    fn check(&self, _root: &Path) -> Result<String, String> {
        Err("no spec-spine is available to check the corpus".to_string())
    }
    fn version(&self) -> Option<String> {
        None
    }
    fn carries_check(&self, _root: &Path) -> Result<(), CheckAnswer> {
        Err(CheckAnswer::Unavailable {
            why: Unavailability::Absent,
            detail: "no spec-spine is available".to_string(),
        })
    }
}

/// The seven steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Resolve and check the global environment.
    Home,
    /// Compute every project change.
    Plan,
    /// Preserve every user file; classify what is already there.
    Reconcile,
    /// Obtain the starter files from the real producer and place them.
    Governance,
    /// Write the declaration and the instruction bridge.
    Project,
    /// Compile, index and check the intended corpus.
    Corpus,
    /// Register the project and evaluate its qualification.
    Register,
}

impl Step {
    /// Every step, in order.
    pub fn all() -> [Step; 7] {
        [
            Step::Home,
            Step::Plan,
            Step::Reconcile,
            Step::Governance,
            Step::Project,
            Step::Corpus,
            Step::Register,
        ]
    }

    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            Step::Home => "home",
            Step::Plan => "plan",
            Step::Reconcile => "reconcile",
            Step::Governance => "governance",
            Step::Project => "project",
            Step::Corpus => "corpus",
            Step::Register => "register",
        }
    }
}

/// How one step ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum StepState {
    /// It did what it was for.
    Done,
    /// It did part of it, and named what it withheld.
    Withheld {
        /// Why.
        reason: String,
    },
    /// A precondition stopped it.
    Refused {
        /// Why.
        reason: String,
    },
    /// Something nobody asked for went wrong.
    Failed {
        /// Why.
        reason: String,
    },
}

impl StepState {
    /// A one-word rendering.
    pub fn word(&self) -> &'static str {
        match self {
            StepState::Done => "done",
            StepState::Withheld { .. } => "withheld",
            StepState::Refused { .. } => "refused",
            StepState::Failed { .. } => "failed",
        }
    }

    /// Whether the step completed.
    pub fn done(&self) -> bool {
        matches!(self, StepState::Done)
    }
}

/// When a step refusal was decided (spec 002 section 5, 2026-09-24, rule 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Before any mutation.
    Preflight,
    /// After mutations, although the preflight passed.
    Late,
}

/// One step's report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepReport {
    /// Which step.
    pub step: Step,
    /// How it ended.
    pub state: StepState,
    /// What it did, for a person.
    pub detail: String,
    /// For a refusal, when it was decided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
}

impl StepReport {
    fn new(step: Step, state: StepState, detail: impl Into<String>) -> Self {
        let phase = matches!(state, StepState::Refused { .. }).then_some(Phase::Preflight);
        Self {
            step,
            state,
            detail: detail.into(),
            phase,
        }
    }

    fn late(mut self) -> Self {
        if self.phase.is_some() {
            self.phase = Some(Phase::Late);
        }
        self
    }
}

/// Whether this was a preview or a performance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Writes nothing.
    Plan,
    /// Performs it.
    Apply,
}

/// How an initialization ended.
///
/// Spec 002 section 5, 2026-09-24: four outcomes, one exit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// Every step reported done.
    Complete,
    /// Something was withheld, skipped or refused, and no step failed. Never
    /// reported as complete.
    Partial,
    /// A precondition stopped it in the preflight. Nothing was written but
    /// what taking the manifest lock created.
    Refused,
    /// An execution error in some step, whether or not anything was written.
    Failed,
}

impl Outcome {
    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Complete => "complete",
            Outcome::Partial => "partial",
            Outcome::Refused => "refused",
            Outcome::Failed => "failed",
        }
    }
}

/// Which side of the boundary a change landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    /// Under the project root, outside `.statecraft/state/`.
    Project,
    /// Under `.statecraft/state/`.
    ProjectState,
    /// The product home.
    Home,
}

impl Category {
    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            Category::Project => "project",
            Category::ProjectState => "project-state",
            Category::Home => "home",
        }
    }
}

/// One change an initialization made, read from disk before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mutation {
    /// Where.
    pub category: Category,
    /// Which step made it: a step's word, or `lock` for the manifest lock.
    pub step: String,
    /// Repository-relative under the project, absolute in the home.
    pub path: String,
    /// A SHA-256 digest, `absent`, `directory` or `unreadable`.
    pub before: String,
    /// A SHA-256 digest, `removed`, `directory` or `unreadable`.
    pub after: String,
}

/// What an initialization did, or would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Preview or performance.
    pub mode: Mode,
    /// The project.
    pub root: String,
    /// One per step attempted, in order.
    pub steps: Vec<StepReport>,
    /// Repository-relative paths the plan writes. What was actually changed is
    /// [`Report::mutations`], never this list.
    pub writes: Vec<String>,
    /// Paths not written, each with its reason.
    pub withheld: Vec<String>,
    /// Paths already there and now depended on rather than rewritten.
    pub adopted: Vec<String>,
    /// Authored inputs on disk, left alone: `seeded` or `customized`, with a
    /// newer seed named by its digest (spec 002 section 5, 2026-09-24,
    /// provenance item 2). Information, never a withholding.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<String>,
    /// Every change made, observed on disk. Always empty for a plan.
    pub mutations: Vec<Mutation>,
    /// What the producer returned, and whether it stayed in contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conformance: Option<Conformance>,
    /// The instruction bridge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<bridge::Plan>,
    /// Per harness, whether the managed instructions are actually reached.
    pub delivery: Vec<DeliveryReport>,
    /// The qualification, when the project was registered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualification: Option<Qualification>,
    /// The `spec-spine` executable this run observed: an observation, never
    /// a pin (spec 002 section 5, 2026-09-24, provenance item 4). The pin the
    /// project declares is the declaration's `pins.spec_spine`.
    pub observed_spec_spine: ObservedExecutable,
    /// The resolution that selected the executable (spec 029 section 3.3):
    /// its program, rule, version, digest and every candidate passed over.
    /// Absent when a stated double answered, which no resolution selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge: Option<statecraft_environment::judge::JudgeRecord>,
    /// The selected setup profile's plan, and its six results (spec 002
    /// section 5, 2026-09-24, the setup-profile entry).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<crate::setup::Plan>,
    /// Spec 033: authored pin action and actual completion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spine_pin: Option<statecraft_environment::spine_pin::Disposition>,
    /// How it ended.
    pub outcome: Outcome,
}

/// An executable as observed: which program, what it answered, and how it
/// was found. Reported, never recorded as a pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedExecutable {
    /// The program as invoked, or `not-recorded` when none was named.
    pub program: String,
    /// The version it answered to `--version`, or `not-recorded`.
    pub version: String,
    /// The selection rule that found it (`supervisor`, `override`,
    /// `repository-build` or `path`; spec 002 section 5, 2026-09-25) when a
    /// selection did. Otherwise `path` when the program is a bare name
    /// resolved through `PATH`, `explicit` when it names a file, and
    /// `not-recorded` when none was named.
    pub found_by: String,
}

impl ObservedExecutable {
    fn of(corpus: &dyn Corpus) -> Self {
        let program = corpus.program();
        let found_by = corpus.found_by().unwrap_or_else(|| {
            match &program {
                Some(p) if p.contains('/') => "explicit",
                Some(_) => "path",
                None => NOT_RECORDED,
            }
            .to_string()
        });
        Self {
            program: program.unwrap_or_else(|| NOT_RECORDED.to_string()),
            version: corpus.version().unwrap_or_else(|| NOT_RECORDED.to_string()),
            found_by,
        }
    }
}

/// One harness's delivery verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryReport {
    /// The harness.
    pub harness: String,
    /// The verdict.
    pub verdict: Delivery,
}

impl Report {
    /// A human-readable rendering.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            let phase = match step.phase {
                Some(Phase::Preflight) => " (preflight)",
                Some(Phase::Late) => " (late)",
                None => "",
            };
            // Spec 143 section 3.3 gives this refusal's line as it is read.
            if let (UNRENDERABLE, StepState::Refused { reason }) =
                (step.detail.as_str(), &step.state)
            {
                out.push_str(&format!("setup      refused   {reason}\n"));
                continue;
            }
            let reason = match &step.state {
                StepState::Failed { reason } | StepState::Refused { reason }
                    if !step.detail.contains(reason) =>
                {
                    format!(": {reason}")
                }
                _ => String::new(),
            };
            out.push_str(&format!(
                "{:<11} {:<9} {}{reason}{phase}\n",
                step.step.word(),
                step.state.word(),
                step.detail
            ));
        }
        for path in &self.adopted {
            out.push_str(&format!("adopt      {path}\n"));
        }
        for kept in &self.kept {
            out.push_str(&format!("keep       {kept}\n"));
        }
        if self.mode == Mode::Plan {
            for path in &self.writes {
                out.push_str(&format!("would write {path}\n"));
            }
        }
        for path in &self.withheld {
            out.push_str(&format!("withhold   {path}\n"));
        }
        for m in &self.mutations {
            out.push_str(&format!(
                "changed    {} {} ({}): {} -> {}\n",
                m.category.word(),
                m.path,
                m.step,
                short(&m.before),
                short(&m.after)
            ));
        }
        for d in &self.delivery {
            out.push_str(&format!(
                "delivery   {}: {}\n",
                d.harness,
                d.verdict.describe()
            ));
        }
        if let Some(pin) = &self.spine_pin {
            out.push_str(&format!(
                "spine      ={} -> ={}: {} (original {}, value bytes {}..{}, plan {}, manifest {})\n",
                pin.source,
                pin.target,
                pin.outcome,
                pin.original_digest,
                pin.value_range.start,
                pin.value_range.end,
                pin.plan_identity,
                if pin.recorded { "recorded" } else { "not-recorded" }
            ));
        }
        if let Some(setup) = &self.setup {
            out.push_str(&setup.render());
        }
        out.push_str(&format!("{}\n", self.outcome.word()));
        out
    }

    /// Spec 002 section 5, 2026-09-24, rule 2. `stopped` is a precondition
    /// that ended the preflight.
    fn finish(mut self, stopped: bool) -> Self {
        let failed = self
            .steps
            .iter()
            .any(|s| matches!(s.state, StepState::Failed { .. }));
        self.outcome = if failed {
            Outcome::Failed
        } else if stopped {
            Outcome::Refused
        } else if self.steps.len() < Step::all().len() || self.steps.iter().any(|s| !s.state.done())
        {
            Outcome::Partial
        } else {
            Outcome::Complete
        };
        self
    }
}

fn short(state: &str) -> &str {
    if state.len() == 64 && state.bytes().all(|b| b.is_ascii_hexdigit()) {
        &state[..12]
    } else {
        state
    }
}

/// Where the flow records how far it got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Schema version.
    pub version: u32,
    /// The last step that reported done, if any.
    #[serde(default)]
    pub last_completed: Option<Step>,
    /// When, RFC 3339 UTC.
    pub updated_at: String,
}

impl Progress {
    /// Read the recorded progress, if any.
    pub fn read(root: &Path) -> Option<Self> {
        let bytes = std::fs::read(resolve(root, project::INIT_STATE)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn write(root: &Path, step: Step, now: &str) -> std::io::Result<()> {
        let path = resolve(root, project::INIT_STATE);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut json = serde_json::to_string_pretty(&Progress {
            version: 1,
            last_completed: Some(step),
            updated_at: now.to_string(),
        })?;
        json.push('\n');
        std::fs::write(path, json)
    }
}

/// Everything the flow needs, supplied rather than discovered.
pub struct Context<'a> {
    /// The product home.
    pub home: &'a Layout,
    /// The project.
    pub root: &'a Path,
    /// Where governance starter files come from.
    pub producer: &'a dyn Producer,
    /// How the corpus is compiled and checked.
    pub corpus: &'a dyn Corpus,
    /// How the project is qualified.
    pub target_probe: &'a dyn statecraft_environment::qualify::TargetProbe,
    /// The clock.
    pub clock: &'a dyn Clock,
    /// This build's version, for the pins.
    pub product_version: String,
    /// What the operator asked of a setup profile.
    pub setup: SetupRequest,
}

/// What the operator asked of a setup profile: `init plan|apply <path>
/// [--profile <id>] [--setup-input <file>] [--plan <identity>]
/// [--verify-local]`. A project whose declaration already selects a profile
/// is re-planned with it when no profile is named; a setup input selects its
/// own profile (spec 018 section 3.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupRequest {
    /// The profile named on the command line.
    pub profile: Option<String>,
    /// Spec 033: explicit consent to one canonical exact release.
    pub spine: Option<String>,
    /// The plan identity the operator approved: apply refuses, writing
    /// nothing but the lock, when the recomputed plan differs.
    pub plan: Option<String>,
    /// Run the rendered gate here after applying.
    pub verify_local: bool,
    /// The setup input document (spec 018 section 3.1), read-only and read
    /// again by an apply: never copied into the target or recorded.
    pub input: Option<std::path::PathBuf>,
    /// `env upgrade` (spec 143 section 3.4): plan the move of the recorded
    /// selection to the newest revision this binary renders, with the
    /// recorded parameters, under the identity `setup-upgrade:<digest>`.
    /// Every other request keeps the revision the repository declares.
    pub upgrade: bool,
}

/// The detail of the plan step that refuses a declared profile revision this
/// binary does not render (spec 143 section 3.3). Its reason is the message.
pub const UNRENDERABLE: &str = "the declared setup profile revision is not rendered by this binary";

/// The prefix of the plan identity `env upgrade` reports and applies (spec
/// 143 section 3.4). What follows it is the setup plan identity of spec 018
/// section 3.5, computed for the newest revision.
pub const UPGRADE_PLAN: &str = "setup-upgrade:";

/// Compute the initialization: the preflight alone. Writes nothing, takes no
/// lock and creates no file or directory.
pub fn plan(ctx: &Context<'_>) -> Report {
    run(ctx, Mode::Plan)
}

/// Perform the initialization: the manifest lock, the preflight, then the
/// steps.
pub fn apply(ctx: &Context<'_>) -> Report {
    run(ctx, Mode::Apply)
}

/// What the current selection would render, path by path (spec 026 section
/// 3.1, fact 3), computed by the same preflight `init plan` runs, which writes
/// nothing. The governance producer's paths and the setup profile's are
/// named here; the adapters' are named by the caller from the declarations
/// `env plan` reads. A path initialization adopts, or depends on without
/// rewriting, is `read-only`; a path the operator released is not rendered;
/// a profile path the profile leaves alone is not rendered.
pub fn rendering(ctx: &Context<'_>) -> statecraft_environment::ownership::RenderingFact {
    use statecraft_environment::ownership::{Rendered, Rendering, RenderingFact};
    use statecraft_environment::plan::Withholding;
    let now = rfc3339_utc(ctx.clock.now_unix());
    let mut scratch = Report {
        mode: Mode::Plan,
        root: ctx.root.display().to_string(),
        steps: Vec::new(),
        writes: Vec::new(),
        withheld: Vec::new(),
        adopted: Vec::new(),
        kept: Vec::new(),
        mutations: Vec::new(),
        conformance: None,
        bridge: None,
        delivery: Vec::new(),
        qualification: None,
        observed_spec_spine: ObservedExecutable::of(ctx.corpus),
        judge: None,
        setup: None,
        spine_pin: None,
        outcome: Outcome::Partial,
    };
    let prepared = match preflight_for(ctx, &now, &mut scratch, false) {
        Ok(prepared) => prepared,
        Err(step) => {
            let reason = match &step.state {
                StepState::Refused { reason }
                | StepState::Failed { reason }
                | StepState::Withheld { reason } => reason.clone(),
                StepState::Done => String::new(),
            };
            return RenderingFact::Unavailable(format!(
                "{} {}: {}: {reason}",
                step.step.word(),
                step.state.word(),
                step.detail
            ));
        }
    };
    let mut out = Rendering::new();
    let governance = format!(
        "governance producer {}",
        prepared.starter.conformance.producer.describe()
    );
    let released = |path: &str| {
        prepared
            .preserved_user
            .iter()
            .chain(&prepared.recovered)
            .any(|p| p == path)
    };
    for write in &prepared.computed.writes {
        if !released(&write.path) {
            out.name(&write.path, Rendered::Managed, &governance);
        }
    }
    for kept in &prepared.computed.kept {
        // A kept path has a manifest entry and a released one has none, so
        // the guard never fires today; it keeps the three loops one rule.
        if !released(&kept.path) {
            out.name(&kept.path, Rendered::Managed, &governance);
        }
    }
    for held in &prepared.computed.withheld {
        if released(&held.path) {
            continue;
        }
        let class = match held.reason {
            Withholding::Adopted => Rendered::ReadOnly,
            _ => Rendered::Managed,
        };
        out.name(&held.path, class, &governance);
    }
    for path in &prepared.adopted {
        out.name(path, Rendered::ReadOnly, &governance);
    }
    if let Some(plan) = &prepared.setup {
        let source = format!("setup profile {} revision {}", plan.profile, plan.revision);
        for f in &plan.files {
            if !matches!(f.action, crate::setup::Action::LeftAlone { .. }) {
                out.name(&f.path, Rendered::Managed, &source);
            }
        }
    }
    RenderingFact::Computed(out)
}

/// Observes changes on disk around each write.
///
/// Spec 002 section 5, 2026-09-24, rule 1: a mutation is read from disk before
/// and after the operation, including one that failed part-way, and never
/// computed from the plan.
struct Recorder {
    root: std::path::PathBuf,
    list: Vec<Mutation>,
}

/// A path's state: a digest, `absent`, `directory` or `unreadable`.
fn observe(path: &Path) -> String {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "absent".to_string(),
        Err(_) => "unreadable".to_string(),
        Ok(m) if m.is_dir() => "directory".to_string(),
        Ok(_) => {
            std::fs::read(path).map_or_else(|_| "unreadable".to_string(), |b| digest_bytes(&b))
        }
    }
}

/// Whether `path` is absent. Other metadata failures remain failures instead
/// of being treated as permission to create the path.
fn is_absent(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// `path` and each ancestor that does not exist yet, so a `create_dir_all`
/// or a write that creates its parents is observed whole.
fn chain(path: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![path.to_path_buf()];
    let mut at = path.parent();
    while let Some(dir) = at {
        if dir.as_os_str().is_empty() || dir.exists() {
            break;
        }
        out.push(dir.to_path_buf());
        at = dir.parent();
    }
    out.reverse();
    out
}

/// Every path under `dir`, and `dir`'s missing ancestors. Used where a program
/// this product does not control writes (the corpus tool in step 6).
fn tree(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = chain(dir);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path.clone());
            }
            out.push(path);
        }
    }
    out.sort();
    out.dedup();
    out
}

impl Recorder {
    fn new(ctx: &Context<'_>) -> Self {
        let absolute = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        Self {
            root: absolute(ctx.root),
            list: Vec::new(),
        }
    }

    /// Where `path` belongs, and how it is named in the report.
    fn classify(&self, path: &Path) -> (Category, String) {
        let path = self.absolute(path);
        if let Ok(rel) = path.strip_prefix(&self.root) {
            let rel = rel.to_string_lossy().to_string();
            let state = Path::new(project::STATE);
            let category = if Path::new(&rel).starts_with(state) {
                Category::ProjectState
            } else {
                Category::Project
            };
            return (category, rel);
        }
        (Category::Home, path.display().to_string())
    }

    /// `path` with its existing prefix resolved, so a project reached through
    /// a link is still recognised as the project.
    fn absolute(&self, path: &Path) -> std::path::PathBuf {
        let mut existing = path.to_path_buf();
        let mut rest = Vec::new();
        while !existing.exists() {
            match (existing.file_name(), existing.parent()) {
                (Some(name), Some(parent)) => {
                    rest.push(name.to_os_string());
                    existing = parent.to_path_buf();
                }
                _ => return path.to_path_buf(),
            }
        }
        let mut out = std::fs::canonicalize(&existing).unwrap_or(existing);
        for name in rest.into_iter().rev() {
            out.push(name);
        }
        out
    }

    /// Run `op`, observing `paths` on either side of it, and record each one
    /// that changed.
    fn around<T>(
        &mut self,
        step: &str,
        paths: Vec<std::path::PathBuf>,
        op: impl FnOnce() -> T,
    ) -> T {
        let before: Vec<(std::path::PathBuf, String)> = paths
            .into_iter()
            .map(|p| {
                let state = observe(&p);
                (p, state)
            })
            .collect();
        let result = op();
        for (path, was) in before {
            let now = observe(&path);
            if now == was {
                continue;
            }
            let after = if now == "absent" {
                "removed".to_string()
            } else {
                now
            };
            let (category, name) = self.classify(&path);
            self.list.push(Mutation {
                category,
                step: step.to_string(),
                path: name,
                before: was,
                after,
            });
        }
        result
    }

    /// As [`Recorder::around`], over a whole directory tree read again after
    /// `op`, so files `op` created are found.
    fn around_tree<T>(&mut self, step: &str, dir: &Path, op: impl FnOnce() -> T) -> T {
        let before: std::collections::BTreeMap<std::path::PathBuf, String> = tree(dir)
            .into_iter()
            .map(|p| (p.clone(), observe(&p)))
            .collect();
        let result = op();
        let mut paths: Vec<std::path::PathBuf> = before.keys().cloned().collect();
        paths.extend(tree(dir));
        paths.sort();
        paths.dedup();
        for path in paths {
            let was = before
                .get(&path)
                .cloned()
                .unwrap_or_else(|| "absent".to_string());
            let now = observe(&path);
            if now == was {
                continue;
            }
            let after = if now == "absent" {
                "removed".to_string()
            } else {
                now
            };
            let (category, name) = self.classify(&path);
            self.list.push(Mutation {
                category,
                step: step.to_string(),
                path: name,
                before: was,
                after,
            });
        }
        result
    }
}

/// Everything the preflight established, and what performing it needs.
struct Prepared {
    personal: Option<Personal>,
    tools: Tools,
    starter: producer::Starter,
    manifest: Manifest,
    adopted: Vec<String>,
    preserved_user: Vec<String>,
    recovered: Vec<String>,
    computed: statecraft_environment::plan::Plan,
    ignore: IgnorePlan,
    bridge: bridge::Plan,
    corpus: Result<(), CheckAnswer>,
    setup: Option<crate::setup::Plan>,
    pin: Option<statecraft_environment::spine_pin::Edit>,
}

/// The `.gitignore` merge, decided in the preflight.
struct IgnorePlan {
    /// The bytes to write, when there is a change.
    contents: Option<String>,
    detail: String,
}

/// The preflight: every read and computation `init apply` depends on, and
/// every precondition it can refuse on. Writes nothing.
fn preflight(ctx: &Context<'_>, now: &str, report: &mut Report) -> Result<Prepared, StepReport> {
    preflight_for(ctx, now, report, true)
}

/// The preflight. `initializing` is false only for spec 026's rendering, which
/// creates nothing and still needs what the selection would render: it reports
/// a journal disagreement as its own finding, and no installed engine will
/// judge a file it writes.
fn preflight_for(
    ctx: &Context<'_>,
    now: &str,
    report: &mut Report,
    initializing: bool,
) -> Result<Prepared, StepReport> {
    let failed = |step: Step, reason: String, detail: &str| {
        StepReport::new(step, StepState::Failed { reason }, detail)
    };

    let mut pin = match &ctx.setup.spine {
        Some(request) => {
            let version = statecraft_environment::spine_pin::exact(request).map_err(pin_refusal)?;
            if version != ctx.producer.identity().version || version != producer::PRODUCER_VERSION {
                return Err(pin_refusal(format!(
                    "requested {request} differs from linked producer {}",
                    producer::PRODUCER_VERSION
                )));
            }
            verify_pin_judge(ctx, version).map_err(pin_refusal)?;
            Some(
                statecraft_environment::spine_pin::Edit::plan(ctx.root, request)
                    .map_err(pin_refusal)?,
            )
        }
        None => None,
    };

    // 1. home: what step 1 would write, from what the home holds now.
    let personal = Personal::read(ctx.home).map_err(|e| {
        failed(
            Step::Home,
            e.to_string(),
            "the personal defaults could not be read",
        )
    })?;
    let personal = (!ctx.home.personal_file().exists()).then_some(personal);
    let mut tools = Tools::read(ctx.home).map_err(|e| {
        failed(
            Step::Home,
            e.to_string(),
            "the tools record could not be read",
        )
    })?;
    tools.upsert(ToolRecord {
        name: "spec-spine".to_string(),
        requested: "any".to_string(),
        resolved: ctx
            .corpus
            .version()
            .unwrap_or_else(|| NOT_RECORDED.to_string()),
        observed_from: "path".to_string(),
        recorded_at: now.to_string(),
    });
    for revision in crate::harness::installed_revisions(ctx.home) {
        tools.record_revision(&revision);
    }

    // 2. plan. The producer is asked once, here, and its answer carries every
    //    later step.
    let starter = producer::produce(ctx.producer).map_err(|e| {
        StepReport::new(
            Step::Plan,
            StepState::Refused {
                reason: e.to_string(),
            },
            "the governance producer did not answer",
        )
    })?;
    report.conformance = Some(starter.conformance.clone());

    // Spec 018 section 3.3: a `spec-spine.toml` this run would create
    // carries the producer's exact pin of its own identity, verified before
    // anything is written. An adopted file is never rewritten, and is judged
    // as a setup prerequisite instead.
    let pin_path = resolve(ctx.root, "spec-spine.toml");
    let pin_absent = is_absent(&pin_path).map_err(|e| {
        failed(
            Step::Plan,
            format!("spec-spine.toml: {e}"),
            "the project pin could not be inspected",
        )
    })?;
    if pin_absent && let Err(reason) = producer::verify_pin(&starter) {
        return Err(StepReport::new(
            Step::Plan,
            StepState::Refused { reason },
            "the governance producer's pin does not match its identity",
        ));
    }
    // The new file admits one release only, so an installed engine of another
    // release cannot judge the corpus this run would create. Said here, before
    // any write. No engine at all keeps its own report in the corpus step.
    let expected = &starter.conformance.producer.version;
    if pin_absent
        && initializing
        && let Some(found) = ctx.corpus.version()
        && found != *expected
    {
        let program = ctx.corpus.program().unwrap_or_else(|| "spec-spine".into());
        return Err(StepReport::new(
            Step::Plan,
            StepState::Refused {
                reason: format!(
                    "this project would be pinned to spec-spine {expected}, and {program} is \
                     {found}; install spec-spine {expected}, or set {} to it, and run again",
                    crate::spec_spine::ENV
                ),
            },
            "the installed spec-spine cannot judge the project this would create",
        ));
    }

    // The managed files this product places: the producer's in-contract set,
    // plus this product's own managed instructions.
    let mut managed: Vec<(String, String)> = starter
        .governance
        .iter()
        .map(|f| (f.rel_path.clone(), f.contents.clone()))
        .collect();
    managed.push((
        project::INSTRUCTIONS.to_string(),
        project::managed_instructions(),
    ));

    // Spec 011: the bootstrap spec is never scaffolded beside another `000`
    // spec, and a bootstrap spec this product writes is a draft.
    let bootstrap = producer::bootstrap_path();
    let other_zero = producer::other_zero_spec(ctx.root);
    if other_zero.is_some() {
        managed.retain(|(path, _)| *path != bootstrap);
    } else {
        for (path, contents) in managed.iter_mut() {
            if *path == bootstrap {
                // Spec 195: `now` is RFC 3339 UTC, so its date is before the `T`.
                let day = now.split('T').next().unwrap_or(now);
                *contents = producer::with_created(&producer::as_draft(contents), day);
            }
        }
    }

    // 3. reconcile, in memory. A contract path already on disk is ADOPTED:
    //    recorded with the digest observed, depended on, and never rewritten.
    let mut manifest = match Manifest::read(ctx.root) {
        Ok(Some(m)) => m,
        // The declared pin is read after the governance step, below; until
        // then nothing is declared. Never the version found on `PATH`.
        Ok(None) => Manifest::new(Pins {
            product: ctx.product_version.clone(),
            spec_spine: statecraft_environment::manifest::UNPINNED.to_string(),
            adapters: Default::default(),
            producer: None,
        }),
        Err(e) => {
            return Err(failed(
                Step::Reconcile,
                e.to_string(),
                "the declaration could not be read",
            ));
        }
    };
    // A record of a bootstrap spec an earlier initialization placed beside
    // another `000` spec, and that is not on disk, is dropped: the path is no
    // longer declared, and a record of an absent file would read as partial
    // on every later apply.
    let mut bootstrap_notes = Vec::new();
    if let Some(existing) = &other_zero {
        let stale = manifest
            .entry(&bootstrap)
            .is_some_and(|e| e.class == Class::Managed)
            && !resolve(ctx.root, &bootstrap).exists();
        if stale {
            manifest.remove(&bootstrap);
            bootstrap_notes.push(format!(
                "{bootstrap}: its managed record is removed, the file is absent and {existing} is this corpus's 000 spec"
            ));
        }
        bootstrap_notes.push(format!(
            "{bootstrap}: not scaffolded, {existing} already holds the ordinal 000 and a second 000 spec would collide"
        ));
    }
    let reconciled =
        step_reconcile(ctx, &managed, &mut manifest, now, initializing).map_err(|e| match e {
            ReconcileStop::Read(e) => failed(
                Step::Reconcile,
                e.to_string(),
                "the project could not be read",
            ),
            ReconcileStop::Journal(reason) => StepReport::new(
                Step::Reconcile,
                StepState::Refused { reason },
                "the transfer journal disagrees with the declaration",
            ),
        })?;

    // 4. governance. Which paths are written and which are withheld is spec
    //    002's plan, asked rather than restated here.
    let declaration = governance_declaration(&managed);
    let probe = StaticProbe::new().with_harness(GOVERNANCE_SOURCE);
    let computed = statecraft_environment::plan::plan(
        ctx.root,
        Some(&manifest),
        std::slice::from_ref(&declaration),
        &probe,
        &ForeignClaims::none(),
    )
    .map_err(|e| {
        failed(
            Step::Governance,
            e.to_string(),
            "the project could not be planned",
        )
    })?;
    let producer_identity = ctx.producer.identity().describe();
    for write in &computed.writes {
        let unchanged =
            unchanged_write(ctx.root, write, &manifest, &producer_identity).map_err(|e| {
                failed(
                    Step::Governance,
                    format!("{}: {e}", write.path),
                    "the project could not be planned",
                )
            })?;
        if !unchanged {
            report.writes.push(write.path.clone());
        }
    }
    for kept in &computed.kept {
        report.kept.push(kept.describe());
    }
    report.kept.extend(bootstrap_notes);
    for held in &computed.withheld {
        if reconciled.released(&held.path) {
            continue;
        }
        report
            .withheld
            .push(format!("{}: {}", held.path, held.reason.describe()));
    }
    report.kept.extend(
        reconciled
            .preserved_user
            .iter()
            .map(|path| format!("{path}: user-transfer-preserved")),
    );
    report.kept.extend(
        reconciled
            .recovered
            .iter()
            .map(|path| format!("{path}: inferred-adoption-recovered")),
    );

    // The setup profile, planned beside the governance plan and from the
    // same reconciliation. A parameter it refuses, or an approved plan that
    // is not the plan now, is a precondition: nothing is written.
    let mut setup = plan_setup(ctx, &starter, &manifest, pin.as_ref())?;
    if pin.is_some() && setup.is_none() {
        return Err(pin_refusal(
            "--spine requires a selected setup profile".into(),
        ));
    }
    if let Some(plan) = &setup {
        for f in plan.files.iter().filter(|f| f.action.writes()) {
            report.writes.push(f.path.clone());
        }
    }
    // A withheld profile changes nothing it previously wrote (#661): while
    // the declaration records this profile as selected, its ignore patterns
    // stay in the managed block, because the files they ignore are still
    // there. A profile never applied contributes none until it is.
    let recorded_selection = |plan: &crate::setup::Plan| {
        manifest
            .project
            .setup
            .as_ref()
            .is_some_and(|s| s.profile == plan.profile)
    };
    let fragment = match (&setup, starter.ignore_fragment.as_deref()) {
        (Some(plan), governance) if plan.withheld.is_none() || recorded_selection(plan) => {
            Some(format!(
                "{}{}{}",
                governance.unwrap_or(""),
                if governance.is_some_and(|g| !g.ends_with('\n')) {
                    "\n"
                } else {
                    ""
                },
                plan.ignore_fragment
            ))
        }
        (_, governance) => governance.map(str::to_string),
    };

    // The ignore fragment is merged, never installed as a file, and its
    // refusal is a precondition decided here, before anything is written.
    let ignore = plan_ignore(ctx.root, fragment.as_deref()).map_err(|e| match e {
        IgnoreStop::Refused(refusal) => StepReport::new(
            Step::Governance,
            StepState::Refused {
                reason: refusal.describe(),
            },
            "the ignore rules would take the project area out of version control",
        ),
        IgnoreStop::Unreadable(reason) => failed(
            Step::Governance,
            reason,
            "the ignore rules could not be read",
        ),
    })?;

    // 5. project. The instruction bridge is a tracked modification of a file
    //    this product does not own.
    let known = known_generated(&starter);
    let root_text = match std::fs::read_to_string(resolve(ctx.root, project::ROOT_INSTRUCTIONS)) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(failed(
                Step::Project,
                format!("{}: {e}", project::ROOT_INSTRUCTIONS),
                "the root instructions could not be read",
            ));
        }
    };
    let bridge_plan = bridge::plan(root_text.as_deref(), &known);
    if bridge_plan.action.changes_the_file() {
        report.writes.push(project::ROOT_INSTRUCTIONS.to_string());
    }
    report.bridge = Some(bridge_plan.clone());

    // 6. corpus. Degradable: whether the tool is there and carries `check` is
    //    decided now and reported, and it stops nothing but step 6.
    // The proposed pin is in memory: asking the actual tree's check would
    // judge its old pin. Availability was established by exact resolution.
    let corpus = if pin.is_some() {
        Ok(())
    } else {
        ctx.corpus.carries_check(ctx.root)
    };
    if let Some(edit) = &mut pin {
        let identity = pin_identity(
            ctx,
            &starter,
            &computed,
            &ignore,
            &bridge_plan,
            setup.as_ref().unwrap(),
            personal.is_some(),
        )
        .map_err(pin_refusal)?;
        edit.disposition.plan_identity = identity.clone();
        if let Some(approved) = &ctx.setup.plan
            && approved != &identity
        {
            return Err(pin_refusal(format!(
                "approved plan {approved} differs from complete initialization plan {identity}; review a new plan"
            )));
        }
        setup.as_mut().unwrap().plan_identity = identity;
        report.spine_pin = Some(edit.disposition.clone());
        if edit.disposition.changes {
            report.writes.push("spec-spine.toml".into());
        }
    }
    report.setup = setup.clone();

    Ok(Prepared {
        personal,
        tools,
        starter,
        manifest,
        adopted: reconciled.adopted,
        preserved_user: reconciled.preserved_user,
        recovered: reconciled.recovered,
        computed,
        ignore,
        bridge: bridge_plan,
        corpus,
        setup,
        pin,
    })
}

/// The setup profile's plan, when one is selected.
fn plan_setup(
    ctx: &Context<'_>,
    starter: &producer::Starter,
    manifest: &Manifest,
    pin: Option<&statecraft_environment::spine_pin::Edit>,
) -> Result<Option<crate::setup::Plan>, StepReport> {
    let refused = |reason: String| {
        StepReport::new(
            Step::Plan,
            StepState::Refused { reason },
            "the setup profile could not be planned",
        )
    };
    let recorded = manifest.project.setup.as_ref();
    // Spec 018 section 3.1: the setup input, read here by plan and apply
    // alike. A document that does not read is a planning refusal.
    let document = match &ctx.setup.input {
        Some(path) => Some(crate::setup_input::read(path).map_err(refused)?),
        None => None,
    };
    if let (Some(named), Some(doc)) = (&ctx.setup.profile, &document)
        && *named != doc.profile
    {
        return Err(refused(format!(
            "--profile {named} and the setup input's profile {} disagree; neither is selected",
            doc.profile
        )));
    }
    if let (Some(selection), Some(doc)) = (recorded, &document)
        && selection.profile != doc.profile
    {
        return Err(refused(format!(
            "the declaration records setup profile {} and the setup input names {}; a supplied input must name the recorded profile",
            selection.profile, doc.profile
        )));
    }
    let Some(id) = ctx
        .setup
        .profile
        .clone()
        .or_else(|| document.as_ref().map(|d| d.profile.clone()))
        .or_else(|| recorded.map(|s| s.profile.clone()))
    else {
        if ctx.setup.plan.is_some() {
            return Err(refused(
                "--plan names a setup plan, and no setup profile is selected".to_string(),
            ));
        }
        return Ok(None);
    };
    if crate::setup::Profile::named(&id).is_none() {
        return Err(refused(format!(
            "unknown setup profile `{id}`; this build knows {}",
            crate::setup::PROFILE_ID
        )));
    }
    // Spec 143 section 3.1: the declared revision is kept. A supplied input,
    // a declared parameter and a --spine request never change it, so none of
    // them is consulted here. Only `env upgrade` renders the newest revision
    // over a recorded older one, and it refuses a recorded newer one
    // (section 3.4). A revision this binary does not render is refused
    // before any write, naming both revisions and `env upgrade` (section
    // 3.3); the unknown-parameter message never stands in for it.
    let unrenderable = |why: crate::setup::Unrenderable| {
        StepReport::new(
            Step::Plan,
            StepState::Refused {
                reason: why.message(ctx.root),
            },
            UNRENDERABLE,
        )
    };
    let profile = if ctx.setup.upgrade {
        use crate::setup::UpgradeState;
        match crate::setup::upgrade_state(recorded) {
            UpgradeState::Due { .. } => crate::setup::Profile::registered(),
            UpgradeState::Newer(why) => return Err(unrenderable(why)),
            UpgradeState::Current => {
                return Err(refused(format!(
                    "the repository declares profile revision {}, the newest this binary renders, and its identity reproduces: there is no profile upgrade to plan",
                    crate::setup::REVISION
                )));
            }
            UpgradeState::NotSelected => {
                return Err(refused(
                    "the repository records no setup profile: there is no profile upgrade to plan"
                        .to_string(),
                ));
            }
        }
    } else {
        crate::setup::Profile::declared(recorded.filter(|s| s.profile == id))
            .map_err(unrenderable)?
    };
    // The recorded parameters, with the input's named ones over them: a
    // requested upgrade under spec 002's managed reconciliation (spec 018
    // section 5, 2026-09-28).
    let mut block = recorded
        .filter(|s| s.profile == id)
        .map(|s| s.parameters.clone())
        .unwrap_or_default();
    let bound = bound(ctx, starter, document.as_ref());
    if let Some(doc) = &document {
        block.extend(doc.parameters.clone());
    }
    let pin_path = resolve(ctx.root, "spec-spine.toml");
    let adopted_pin = std::fs::symlink_metadata(&pin_path).is_ok();
    let toml = if let Some(edit) = pin {
        Some(edit.proposed.clone())
    } else if adopted_pin {
        std::fs::read_to_string(&pin_path).ok()
    } else {
        starter
            .governance
            .iter()
            .find(|f| f.rel_path == "spec-spine.toml")
            .map(|f| f.contents.clone())
    };
    let plan = crate::setup::plan(&crate::setup::Inputs {
        root: ctx.root,
        profile: &profile,
        block: &block,
        manifest,
        spec_spine_toml: toml.as_deref(),
        bound: &bound,
    })
    .map_err(refused)?;
    let mut plan = plan;
    if ctx.setup.upgrade {
        // Spec 143 section 3.4: the upgrade's identity is the setup plan
        // identity of the newest revision, marked as an upgrade so that it
        // approves nothing but `env upgrade --plan`.
        plan.plan_identity = format!("{UPGRADE_PLAN}{}", plan.plan_identity);
    }
    if let Some(approved) = &ctx.setup.plan
        && pin.is_none()
        && *approved != plan.plan_identity
    {
        // The identity is one-way, so the input's current digest is named
        // for the operator to compare with the plan they reviewed (spec 018
        // section 5, 2026-09-28).
        let input = document.as_ref().map_or_else(String::new, |d| {
            format!(
                "; the setup input {} now has digest {}, and the plan identity binds it",
                d.path, d.digest
            )
        });
        return Err(refused(format!(
            "the approved setup plan {approved} is not the plan now, {}: an input changed after it was planned{input}",
            plan.plan_identity
        )));
    }
    Ok(Some(plan))
}

/// What spec 018 binds into the setup plan: the input or its absence, the
/// parameters it named, the producer that answered and the digest of its
/// pinned scaffold (section 3.5 items 1 and 3).
fn bound(
    ctx: &Context<'_>,
    starter: &producer::Starter,
    document: Option<&crate::setup_input::Document>,
) -> crate::setup_input::Bound {
    let identity = ctx.producer.identity();
    crate::setup_input::Bound {
        input: document.map_or_else(
            crate::setup_input::InputReport::absent,
            crate::setup_input::InputReport::of,
        ),
        supplied: document
            .map(|d| d.parameters.keys().cloned().collect())
            .unwrap_or_default(),
        producer_version: identity.version.clone(),
        facts: vec![
            format!("producer {}", identity.describe()),
            format!("scaffold {}", scaffold_digest(starter)),
        ],
        spine_verbs: None,
    }
}

/// The pinned scaffold as path and content-digest rows. Sorting the complete
/// set includes the synthetic `.gitignore` path and makes the identity
/// independent of the order in which the producer returned governance files.
fn scaffold_digest(starter: &producer::Starter) -> String {
    let mut files: Vec<(&str, &str)> = starter
        .governance
        .iter()
        .map(|file| (file.rel_path.as_str(), file.contents.as_str()))
        .collect();
    if let Some(fragment) = &starter.ignore_fragment {
        files.push((".gitignore", fragment));
    }
    files.sort_by_key(|(path, _)| *path);

    let mut scaffold = String::new();
    for (path, contents) in files {
        scaffold.push_str(&format!("{path} {}\n", digest_bytes(contents.as_bytes())));
    }
    digest_bytes(scaffold.as_bytes())
}

/// A pin precondition is a refusal, including unreadable original inputs.
fn pin_refusal(reason: String) -> StepReport {
    StepReport::new(
        Step::Plan,
        StepState::Refused { reason },
        "the consented spec-spine pin could not be planned",
    )
}

fn verify_pin_judge(ctx: &Context<'_>, version: &str) -> Result<(), String> {
    let prepare = crate::spec_spine::prepare_requested(version);
    let judge = ctx
        .corpus
        .judge()
        .ok_or_else(|| format!("no exact judge for ={version}; {prepare}"))?;
    let program = Path::new(&judge.program);
    if !program.is_absolute()
        || judge.version.as_deref() != Some(version)
        || ctx.corpus.version().as_deref() != Some(version)
    {
        return Err(format!(
            "the selected absolute judge must report requested ={version}; {prepare}"
        ));
    }
    let bytes = std::fs::read(program).map_err(|e| format!("judge bytes unreadable: {e}"))?;
    if judge.digest.as_deref() != Some(format!("sha256:{}", digest_bytes(&bytes)).as_str()) {
        return Err("the selected judge's executable digest changed; review a new plan".into());
    }
    Ok(())
}

/// The walk of a target that is not a git work tree (spec 033 section 3.2 as
/// spec 139 section 3.6 amends it): every file is read and digested, without
/// following links or reading transient state.
///
/// Not descended and not bound: `.git`, `.bin`, `.tooling` and `target` at the
/// top level, and the declared state directory, which taking the manifest
/// lock creates. Not descended and bound by name only: a directory holding a
/// `.git` entry at any depth (`nested-repository`), `.claude/worktrees`, and
/// a `node_modules` directory at any depth (each `directory`).
fn pin_tree(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut rows = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in
            std::fs::read_dir(&dir).map_err(|e| format!("observe {}: {e}", dir.display()))?
        {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
            if matches!(
                rel.components().next().and_then(|c| c.as_os_str().to_str()),
                Some(".git" | ".bin" | ".tooling" | "target")
            ) || rel.starts_with(project::STATE)
            {
                continue;
            }
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let state = if kind.is_symlink() {
                format!(
                    "link:{}",
                    std::fs::read_link(&path)
                        .map_err(|e| e.to_string())?
                        .display()
                )
            } else if kind.is_dir() {
                if entry.file_name() == "node_modules" || rel == Path::new(".claude/worktrees") {
                    // A dependency install or an agent harness's checkouts:
                    // never authored here, bound by name only.
                    "directory".into()
                } else if std::fs::symlink_metadata(path.join(".git")).is_ok() {
                    // A nested clone or worktree: its content is another
                    // repository's, so it is bound by name and not descended.
                    NESTED_REPOSITORY.into()
                } else {
                    stack.push(path.clone());
                    // The manifest lock can create this parent. Its meaningful
                    // children, plus every planned target observation, are bound.
                    if rel == Path::new(".statecraft") {
                        continue;
                    }
                    "directory".into()
                }
            } else if kind.is_file() {
                digest_bytes(
                    &std::fs::read(&path)
                        .map_err(|e| format!("observe {}: {e}", path.display()))?,
                )
            } else {
                "special-file".into()
            };
            rows.push((rel.to_string_lossy().into_owned(), state));
        }
    }
    rows.sort();
    Ok(rows)
}

/// The state of a directory that is another repository's work tree (spec 139
/// sections 3.2 and 3.6). It is never descended.
const NESTED_REPOSITORY: &str = "nested-repository";

/// What precedes the verb in every git read of the plan (spec 139 section
/// 3.5): `status` refreshes no index, so the read writes nothing in the
/// repository, and a configured file-system monitor command does not run.
const GIT_READ: [&str; 3] = ["--no-optional-locks", "-c", "core.fsmonitor=false"];

/// One git read of the canonical target. A read that fails, or prints what
/// cannot be parsed, is an `Err` naming the command and its exit code; the
/// caller refuses the plan with it and never falls back to the walk.
struct GitRead<'a> {
    program: &'a str,
    root: &'a Path,
}

impl GitRead<'_> {
    fn named(args: &[&str]) -> String {
        format!("`git {} {}`", GIT_READ.join(" "), args.join(" "))
    }

    fn run(&self, args: &[&str]) -> Result<std::process::Output, String> {
        std::process::Command::new(self.program)
            .args(GIT_READ)
            .args(args)
            .current_dir(self.root)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| {
                format!(
                    "{} could not be run ({e}); a git work tree is bound by git and never by the walk",
                    Self::named(args)
                )
            })
    }

    fn failed(args: &[&str], out: &std::process::Output) -> String {
        let code = out.status.code().map_or_else(
            || "no exit code (ended by a signal)".to_string(),
            |c| format!("exit code {c}"),
        );
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        format!(
            "{} failed with {code}{}{said}; a git work tree is bound by git and never by the walk",
            Self::named(args),
            if said.is_empty() { "" } else { ": " },
        )
    }

    fn unparsed(args: &[&str], what: &str) -> String {
        format!(
            "{} exited 0 and printed a record the planner cannot parse ({what}); a git work tree is bound by git and never by the walk",
            Self::named(args)
        )
    }

    /// The standard output of a read that must exit 0.
    fn stdout(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let out = self.run(args)?;
        if !out.status.success() {
            return Err(Self::failed(args, &out));
        }
        Ok(out.stdout)
    }
}

/// Whether `text` is a git object id: SHA-1 or SHA-256, lowercase hex.
fn is_object_id(text: &[u8]) -> bool {
    matches!(text.len(), 40 | 64)
        && text
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

/// A path as the bytes git printed it, in the identity. Text when the bytes
/// are UTF-8 and the byte values otherwise, so no two paths read the same.
fn path_value(path: &[u8]) -> serde_json::Value {
    match std::str::from_utf8(path) {
        Ok(text) => serde_json::Value::from(text),
        Err(_) => serde_json::Value::from(path.to_vec()),
    }
}

#[cfg(unix)]
fn path_of(bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    Ok(std::ffi::OsStr::from_bytes(bytes).into())
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    std::str::from_utf8(bytes)
        .map(Into::into)
        .map_err(|_| "git printed a path that is not UTF-8".to_string())
}

/// Spec 139 section 3.2: the state of a path git reports changed or
/// untracked, observed without following a link.
fn path_state(path: &Path) -> Result<String, String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let meta = match std::fs::symlink_metadata(path) {
        // A tracked file deleted, or one whose parent is a file now.
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => return Ok("absent".into()),
        Err(e) => return Err(format!("observe {}: {e}", path.display())),
        Ok(meta) => meta,
    };
    let kind = meta.file_type();
    Ok(if kind.is_symlink() {
        format!(
            "link:{}",
            std::fs::read_link(path)
                .map_err(|e| format!("observe {}: {e}", path.display()))?
                .display()
        )
    } else if kind.is_dir() {
        "directory".into()
    } else if kind.is_file() {
        digest_bytes(&std::fs::read(path).map_err(|e| format!("observe {}: {e}", path.display()))?)
    } else {
        "special-file".into()
    })
}

/// Whether a target-relative path is the declared state directory or under
/// it. Spec 139 section 3.3: it is never bound, whatever git reports, because
/// taking the manifest lock creates it.
fn under_state(rel: &[u8]) -> bool {
    rel.strip_prefix(project::STATE.as_bytes())
        .is_some_and(|rest| rest.is_empty() || rest[0] == b'/')
}

/// The observed target of a git work tree (spec 139 section 3.1): `head`,
/// `index`, `changed` and `untracked`, and nothing else from the tree.
///
/// No file git reports unchanged is opened: its index entry names its bytes.
/// No ignored path is opened or listed: `status` is not asked for them. A
/// nested repository and a submodule's work tree are never descended.
fn pin_git(program: &str, root: &Path) -> Result<serde_json::Value, String> {
    use std::collections::BTreeMap;
    let git = GitRead { program, root };

    // head: the one expected nonzero exit is 1 with no output, an unborn branch.
    let args = ["rev-parse", "--verify", "--quiet", "HEAD"];
    let out = git.run(&args)?;
    let head = match out.status.code() {
        Some(0) => {
            let id = out.stdout.trim_ascii();
            if !is_object_id(id) {
                return Err(GitRead::unparsed(&args, "HEAD is not an object id"));
            }
            String::from_utf8_lossy(id).into_owned()
        }
        Some(1) if out.stdout.is_empty() && out.stderr.is_empty() => "absent".to_string(),
        _ => return Err(GitRead::failed(&args, &out)),
    };

    // The target's place in its work tree: empty at the top level, else a
    // path ending in `/`. `status --porcelain=v2` prints from the top level.
    let args = ["rev-parse", "--show-prefix"];
    let out = git.stdout(&args)?;
    let prefix = out.strip_suffix(b"\n").unwrap_or(&out);
    if !(prefix.is_empty() || prefix.ends_with(b"/")) || prefix.contains(&0) {
        return Err(GitRead::unparsed(&args, "the prefix is not a directory"));
    }

    // index: path, mode, object id and stage, as git holds them. No file
    // content is read to produce it.
    let args = ["ls-files", "--stage", "-z", "--", "."];
    let out = git.stdout(&args)?;
    let mut index = Vec::new();
    for record in records(&out).ok_or_else(|| GitRead::unparsed(&args, "no NUL terminator"))? {
        let entry = index_entry(record)
            .ok_or_else(|| GitRead::unparsed(&args, "not `<mode> <object> <stage>\\t<path>`"))?;
        index.push(entry);
    }
    index.sort();

    // changed and untracked: what `status` reports, each with its state.
    let args = [
        "status",
        "--porcelain=v2",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=none",
        "--",
        ".",
    ];
    let out = git.stdout(&args)?;
    let mut changed: BTreeMap<Vec<u8>, String> = BTreeMap::new();
    let mut untracked: BTreeMap<Vec<u8>, String> = BTreeMap::new();
    let outside = || GitRead::unparsed(&args, "an entry outside the target's prefix");
    let mut fields = records(&out)
        .ok_or_else(|| GitRead::unparsed(&args, "no NUL terminator"))?
        .into_iter();
    while let Some(record) = fields.next() {
        let malformed = || GitRead::unparsed(&args, "not a porcelain v2 entry");
        let (kind, rest) = record.split_at_checked(2).ok_or_else(malformed)?;
        match kind {
            b"? " => {
                let rel = rest.strip_prefix(prefix).ok_or_else(outside)?;
                if rel.is_empty() {
                    return Err(malformed());
                }
                if under_state(rel) {
                    continue;
                }
                // With every untracked file listed, the one entry git ends
                // in `/` is a nested repository: bound by path, not descended.
                let state = if rel.ends_with(b"/") {
                    NESTED_REPOSITORY.to_string()
                } else {
                    path_state(&root.join(path_of(rel)?))?
                };
                untracked.insert(rel.to_vec(), state);
            }
            // Ordinary, renamed or copied, and unmerged entries carry 7, 8
            // and 9 fields between the `<XY> <sub>` pair and the path.
            b"1 " | b"2 " | b"u " => {
                let before_path = match kind[0] {
                    b'1' => 7,
                    b'2' => 8,
                    _ => 9,
                };
                let parts: Vec<&[u8]> = rest.splitn(before_path + 1, |b| *b == b' ').collect();
                if parts.len() != before_path + 1 || parts[0].len() != 2 || parts[1].len() != 4 {
                    return Err(malformed());
                }
                let rel = parts[before_path]
                    .strip_prefix(prefix)
                    .ok_or_else(outside)?;
                if rel.is_empty() {
                    return Err(malformed());
                }
                // A rename's source is the next NUL-terminated field. One
                // outside the target is not under it and is not bound.
                let source = if kind[0] == b'2' {
                    let from = fields.next().ok_or_else(malformed)?;
                    from.strip_prefix(prefix)
                } else {
                    None
                };
                let submodule = parts[1][0] == b'S';
                for rel in std::iter::once(rel).chain(source) {
                    if under_state(rel) {
                        continue;
                    }
                    // A submodule is bound by its index entry and, when git
                    // reports it changed, by what git printed for it.
                    let state = if submodule {
                        format!(
                            "submodule:{}:{}",
                            String::from_utf8_lossy(parts[0]),
                            String::from_utf8_lossy(parts[1])
                        )
                    } else {
                        path_state(&root.join(path_of(rel)?))?
                    };
                    changed.insert(rel.to_vec(), state);
                }
            }
            _ => return Err(malformed()),
        }
    }

    let rows = |map: BTreeMap<Vec<u8>, String>| -> Vec<serde_json::Value> {
        map.into_iter()
            .map(|(path, state)| serde_json::json!([path_value(&path), state]))
            .collect()
    };
    Ok(serde_json::json!({
        "head": head,
        "index": index
            .iter()
            .map(|(path, stage, mode, object)| serde_json::json!([path_value(path), mode, object, stage]))
            .collect::<Vec<_>>(),
        "changed": rows(changed),
        "untracked": rows(untracked),
    }))
}

/// The NUL-terminated records of a `-z` listing, or `None` when output that
/// is not empty does not end in NUL.
fn records(out: &[u8]) -> Option<Vec<&[u8]>> {
    if out.is_empty() {
        return Some(Vec::new());
    }
    Some(out.strip_suffix(&[0])?.split(|b| *b == 0).collect())
}

/// One `ls-files --stage -z` record, `<mode> <object> <stage>\t<path>`, as
/// path, stage, mode and object id, which is the order entries sort in.
fn index_entry(record: &[u8]) -> Option<(Vec<u8>, String, String, String)> {
    let tab = record.iter().position(|b| *b == b'\t')?;
    let (meta, path) = (&record[..tab], &record[tab + 1..]);
    let mut parts = meta.split(|b| *b == b' ');
    let (mode, object, stage) = (parts.next()?, parts.next()?, parts.next()?);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (parts.next().is_none()
        && !path.is_empty()
        && mode.len() == 6
        && mode.iter().all(|b| (b'0'..=b'7').contains(b))
        && is_object_id(object)
        && matches!(stage, b"0" | b"1" | b"2" | b"3"))
    .then(|| (path.to_vec(), text(stage), text(mode), text(object)))
}

/// Spec 139 section 3.3: every target path the plan reads or writes, observed
/// by content whatever git says of it (tracked, untracked or ignored). The
/// declared state directory is never bound.
fn pin_own(
    ctx: &Context<'_>,
    root: &Path,
    computed: &statecraft_environment::plan::Plan,
    bridge: &bridge::Plan,
    setup: &crate::setup::Plan,
) -> Vec<(String, String)> {
    let mut paths = std::collections::BTreeSet::new();
    // Each managed write and each withheld path, of the governance and
    // adapter plan and of the setup profile.
    paths.extend(computed.writes.iter().map(|w| w.path.clone()));
    paths.extend(computed.withheld.iter().map(|w| w.path.clone()));
    paths.extend(computed.kept.iter().map(|k| k.path.clone()));
    paths.extend(computed.retired.iter().map(|r| r.path.clone()));
    for file in &setup.files {
        paths.insert(file.path.clone());
        paths.extend(file.intended_copy.clone());
    }
    // The pin the move edits, the manifest, the managed ignore file and the
    // root instructions.
    paths.insert("spec-spine.toml".to_string());
    paths.insert(statecraft_environment::manifest::MANIFEST_PATH.to_string());
    paths.insert(".gitignore".to_string());
    paths.insert(bridge.path.clone());
    paths.insert(project::ROOT_INSTRUCTIONS.to_string());
    // Each path a profile prerequisite observes.
    paths.extend(crate::prerequisite::observed_paths(
        &setup.parameters,
        setup.revision,
    ));
    // The setup input, when it lies under the target.
    if let Some(rel) = ctx
        .setup
        .input
        .as_ref()
        .and_then(|input| std::fs::canonicalize(input).ok())
        .and_then(|input| input.strip_prefix(root).ok().map(Path::to_path_buf))
    {
        paths.insert(rel.to_string_lossy().into_owned());
    }
    paths
        .into_iter()
        .filter(|rel| !under_state(rel.as_bytes()))
        .map(|rel| {
            let state = observe(&root.join(&rel));
            (rel, state)
        })
        .collect()
}

fn pin_identity(
    ctx: &Context<'_>,
    starter: &producer::Starter,
    computed: &statecraft_environment::plan::Plan,
    ignore: &IgnorePlan,
    bridge: &bridge::Plan,
    setup: &crate::setup::Plan,
    personal_absent: bool,
) -> Result<String, String> {
    let root = std::fs::canonicalize(ctx.root).map_err(|e| e.to_string())?;
    let mut home_paths = ctx.home.owned_files();
    home_paths.extend(ctx.home.directories());
    home_paths.push(ctx.home.registry_file());
    home_paths.push(ctx.home.qualifications_file());
    home_paths.extend(tree(&ctx.home.harness_dir()));
    home_paths.sort();
    home_paths.dedup();
    let home: Vec<_> = home_paths
        .iter()
        .map(|p| (p.display().to_string(), observe(p)))
        .collect();
    let writes: Vec<_> = computed
        .writes
        .iter()
        .map(|w| {
            (
                &w.path,
                &w.adapter,
                &w.digest,
                w.replaces_existing,
                observe(&root.join(&w.path)),
            )
        })
        .collect();
    // Spec 139: a git work tree is bound by what git holds and reports, with
    // the git the target probe runs; any other target keeps the walk. A git
    // read that fails is this function's error, never a walk instead.
    let git = ctx.target_probe.is_git_work_tree(&root);
    let target = if git {
        pin_git(&ctx.target_probe.git_program(), &root)?
    } else {
        serde_json::json!(pin_tree(&root)?)
    };
    let data = serde_json::json!({
        "contract": "033", "root": root, "request": ctx.setup.spine,
        "setupInputNow": ctx.setup.input.as_ref().map(|p| (p.display().to_string(), observe(p))),
        "judge": ctx.corpus.judge(), "producer": ctx.producer.identity().describe(),
        "productVersion": ctx.product_version, "scaffold": scaffold_digest(starter),
        "target": target, "own": pin_own(ctx, &root, computed, bridge, setup),
        "manifest": observe(&root.join(statecraft_environment::manifest::MANIFEST_PATH)),
        "home": home, "personalDefault": personal_absent,
        "orderedActions": ["pin", "home", "governance", "ignore", "setup", "bridge", "manifest", "compile", "index", "check", "register", "delivery", "local-checks"],
        "governanceWrites": writes, "setup": setup, "ignore": ignore.contents,
        "bridge": bridge, "verifyLocal": ctx.setup.verify_local,
        "git": git, "base": ctx.target_probe.has_base_revision(&root),
    });
    Ok(format!(
        "spine-init:{}",
        digest_bytes(data.to_string().as_bytes())
    ))
}

fn run(ctx: &Context<'_>, mode: Mode) -> Report {
    let writing = mode == Mode::Apply;
    let now = rfc3339_utc(ctx.clock.now_unix());
    let mut report = Report {
        mode,
        root: ctx.root.display().to_string(),
        steps: Vec::new(),
        writes: Vec::new(),
        withheld: Vec::new(),
        adopted: Vec::new(),
        kept: Vec::new(),
        mutations: Vec::new(),
        conformance: None,
        bridge: None,
        delivery: Vec::new(),
        qualification: None,
        observed_spec_spine: ObservedExecutable::of(ctx.corpus),
        judge: ctx.corpus.judge(),
        setup: None,
        spine_pin: None,
        outcome: Outcome::Partial,
    };
    let mut rec = Recorder::new(ctx);

    if writing
        && ctx.setup.spine.is_none()
        && ctx
            .setup
            .plan
            .as_deref()
            .is_some_and(|p| p.starts_with("spine-init:"))
    {
        report.steps.push(pin_refusal(
            "this plan requires the same explicit --spine request".into(),
        ));
        return report.finish(true);
    }

    // Spec 143 section 3.4: a profile upgrade is a change to the authority
    // set, so it is applied only as the plan the operator reviewed. Refused
    // before the lock, so nothing at all is written.
    if writing && ctx.setup.upgrade && ctx.setup.plan.is_none() {
        report.steps.push(StepReport::new(
            Step::Plan,
            StepState::Refused {
                reason: "a profile upgrade is applied only with --plan <identity>, the plan `env upgrade <path>` reported".to_string(),
            },
            "the profile upgrade's plan was not approved",
        ));
        return report.finish(true);
    }

    // Spec 018 section 3.5: an apply from a setup input performs only the
    // plan the operator reviewed. Refused before the lock, so nothing at all
    // is written.
    if writing
        && (ctx.setup.input.is_some() || ctx.setup.spine.is_some())
        && ctx.setup.plan.is_none()
    {
        report.steps.push(StepReport::new(
            Step::Plan,
            StepState::Refused {
                reason: "--setup-input or --spine on apply needs --plan <identity>, the plan the operator reviewed".to_string(),
            },
            "the setup input's plan was not approved",
        ));
        return report.finish(true);
    }

    // The manifest lock, first and only when performing: every write of the
    // declaration below happens under it, taken before the read, so a transfer
    // or an `env apply` recorded in between cannot be erased by this run's
    // write (spec 002 section 3.35). What taking it created is reported, also
    // when it is where the initialization stops.
    let _manifest_lock = if writing {
        let lock_paths = chain(&ctx.root.join(statecraft_environment::manifest::LOCK_PATH));
        let taken = rec.around("lock", lock_paths, || {
            statecraft_environment::manifest::lock(
                ctx.root,
                statecraft_environment::manifest::WRITER_WAIT,
            )
        });
        match taken {
            Ok(held) => Some(held),
            Err(e) => {
                // Another writer held it past the wait: a precondition.
                let busy = matches!(
                    e,
                    statecraft_environment::manifest::ManifestError::Busy { .. }
                );
                let reason = e.to_string();
                report.steps.push(StepReport::new(
                    Step::Home,
                    if busy {
                        StepState::Refused { reason }
                    } else {
                        StepState::Failed { reason }
                    },
                    "the declaration could not be locked for writing",
                ));
                report.mutations = rec.list;
                return report.finish(busy);
            }
        }
    } else {
        None
    };

    let prepared = match preflight(ctx, &now, &mut report) {
        Ok(p) => p,
        Err(mut stop) => {
            if ctx.setup.spine.is_some()
                && let StepState::Failed { reason } = &stop.state
            {
                stop.state = StepState::Refused {
                    reason: reason.clone(),
                };
            }
            let refused = matches!(stop.state, StepState::Refused { .. });
            report.steps.push(stop);
            report.mutations = rec.list;
            return report.finish(refused);
        }
    };
    let Prepared {
        personal,
        tools,
        starter,
        mut manifest,
        adopted,
        preserved_user,
        recovered,
        computed,
        ignore,
        bridge: bridge_plan,
        corpus: corpus_ready,
        setup,
        pin,
    } = prepared;

    macro_rules! stop_failed {
        ($step:expr, $reason:expr, $detail:expr) => {{
            report.steps.push(StepReport::new(
                $step,
                StepState::Failed { reason: $reason },
                $detail,
            ));
            report.mutations = rec.list;
            return report.finish(false);
        }};
    }

    // Spec 033: revalidate the same judge and original bytes before effects.
    // A failed atomic pin operation stops every subsequent initialization write.
    if writing && let Some(edit) = &pin {
        if let Err(reason) =
            verify_pin_judge(ctx, &edit.disposition.target).and_then(|_| edit.revalidate())
        {
            report.steps.push(pin_refusal(reason));
            report.mutations = rec.list;
            return report.finish(true);
        }
        let checked = plan_setup(ctx, &starter, &manifest, Some(edit)).and_then(|fresh| {
            let fresh = fresh.ok_or_else(|| pin_refusal("the profile selection changed".into()))?;
            let identity = pin_identity(
                ctx,
                &starter,
                &computed,
                &ignore,
                &bridge_plan,
                &fresh,
                personal.is_some(),
            )
            .map_err(pin_refusal)?;
            if identity != edit.disposition.plan_identity {
                return Err(pin_refusal(
                    "the reviewed action set changed before effects; review a new plan".into(),
                ));
            }
            Ok(())
        });
        if let Err(stop) = checked {
            report.steps.push(stop);
            report.mutations = rec.list;
            return report.finish(true);
        }
        let result = rec.around(
            "spine-pin",
            chain(&ctx.root.join("spec-spine.toml")),
            || edit.apply(),
        );
        let committed = edit.committed();
        let disposition = report.spine_pin.as_mut().unwrap();
        disposition.outcome = if committed {
            if disposition.changes {
                "written"
            } else {
                "unchanged"
            }
        } else {
            "not-written"
        }
        .into();
        if let Err(reason) = result {
            stop_failed!(
                Step::Governance,
                reason,
                "the pin operation failed; later initialization writes stopped"
            );
        }
        manifest.spine_pin = report.spine_pin.clone();
        manifest.spine_pin.as_mut().unwrap().recorded = true;
    }

    // 1. home. The product's own home, never a native agent location: writing
    //    into one of those is `home apply` and an explicit operator act.
    if writing {
        if let Err(reason) = step_home(ctx, &mut rec, personal.as_ref(), &tools) {
            stop_failed!(Step::Home, reason, "the product home could not be written");
        }
        if let Err(e) = progress(&mut rec, ctx.root, Step::Home, &now) {
            stop_failed!(
                Step::Home,
                e,
                "the initialization's progress could not be recorded"
            );
        }
    }
    let presence = crate::home::presence(ctx.home);
    report.steps.push(StepReport::new(
        Step::Home,
        StepState::Done,
        format!(
            "{} ({} harness revision(s)); no account, login or token was consulted",
            presence.root.display(),
            crate::harness::installed_revisions(ctx.home).len()
        ),
    ));

    // 2. plan.
    report.steps.push(StepReport::new(
        Step::Plan,
        StepState::Done,
        format!(
            "{} governance file(s), {}",
            starter.governance.len(),
            starter.conformance.describe()
        ),
    ));

    // 3. reconcile.
    report.adopted = adopted.clone();
    report.steps.push(StepReport::new(
        Step::Reconcile,
        StepState::Done,
        format!(
            "{} existing file(s) adopted, {} explicit user transfer(s) preserved, {} inferred adoption(s) recovered; no file rewritten",
            adopted.len(),
            preserved_user.len(),
            recovered.len()
        ),
    ));

    // 4. governance.
    if writing {
        if let Err(e) = perform_writes(
            ctx.root,
            &mut rec,
            &computed,
            &mut manifest,
            ctx.producer,
            &now,
        ) {
            stop_failed!(
                Step::Governance,
                e.to_string(),
                "a governance file could not be written"
            );
        }
        if let Some(contents) = &ignore.contents {
            let path = ctx.root.join(".gitignore");
            let written = rec.around(Step::Governance.word(), chain(&path), || {
                std::fs::write(&path, contents)
            });
            if let Err(e) = written {
                stop_failed!(
                    Step::Governance,
                    format!(".gitignore: {e}"),
                    "the ignore rules could not be written"
                );
            }
        }
        if let Some(plan) = &setup {
            let root = ctx.root;
            let performed =
                crate::setup::apply(root, plan, &mut manifest, &now, &mut |path, bytes| {
                    rec.around(Step::Governance.word(), chain(path), || {
                        if let Some(parent) = path.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        std::fs::write(path, bytes)
                    })
                });
            if let Err(e) = performed {
                report.setup = Some(plan.clone());
                stop_failed!(
                    Step::Governance,
                    format!("setup profile: {e}"),
                    "a setup profile file could not be written"
                );
            }
        }
    }
    // Spec 002 section 5, 2026-09-24 (I-3): a path withheld for any reason
    // but `adopted` leaves this step withheld, so the initialization is
    // `partial` and never `complete`. An adopted path is reconcile's intended
    // result and is reported under `adopted` instead.
    let conflicts: Vec<&str> = computed
        .withheld
        .iter()
        .filter(|held| !preserved_user.contains(&held.path) && !recovered.contains(&held.path))
        .filter(|held| !matches!(held.reason, Withholding::Adopted))
        .map(|held| held.path.as_str())
        .collect();
    let setup_shortfall = setup.as_ref().and_then(crate::setup::Plan::shortfall);
    report.steps.push(StepReport::new(
        Step::Governance,
        if !starter.conformance.conforming {
            StepState::Withheld {
                reason: starter.conformance.describe(),
            }
        } else if !conflicts.is_empty() || setup_shortfall.is_some() {
            // Both are named when both hold: the governance paths withheld,
            // then the setup profile's shortfall.
            let governance = (!conflicts.is_empty()).then(|| {
                format!(
                    "{} path(s) withheld: {}",
                    conflicts.len(),
                    conflicts.join(", ")
                )
            });
            StepState::Withheld {
                reason: governance
                    .into_iter()
                    .chain(setup_shortfall)
                    .collect::<Vec<_>>()
                    .join("; "),
            }
        } else {
            StepState::Done
        },
        format!(
            "{} write(s), {} withheld, {}",
            computed.writes.len(),
            computed.withheld.len(),
            ignore.detail
        ),
    ));

    // Spec 002 section 5, 2026-09-24, provenance items 3 and 4: the pins
    // record the one producer identity this build links, and the pin the
    // project now declares, read after the governance step wrote or adopted
    // `spec-spine.toml`. The executable observed is in the report, not here.
    if writing {
        manifest.pins.spec_spine = statecraft_environment::manifest::declared_pin(ctx.root);
        manifest.pins.producer = Some(producer::linked());
    }

    // 5. project. The declaration and the instruction bridge.
    if writing {
        if let Err(e) = write_project(ctx.root, &mut rec, &bridge_plan, &mut manifest, &now) {
            stop_failed!(
                Step::Project,
                e,
                format!(
                    "declaration and instructions; root bridge {}",
                    bridge_plan.action.word()
                )
            );
        }
        if let Some(pin) = &mut report.spine_pin {
            pin.recorded = true;
        }
        // The manifest is written, so the setup's resume record has done its
        // work: an interrupted run before this point re-plans from it.
        if setup.is_some() {
            let path = ctx.root.join(crate::setup::RESUME_PATH);
            if let Err(e) = rec.around(Step::Project.word(), chain(&path), || {
                crate::setup::finish(ctx.root)
            }) {
                stop_failed!(
                    Step::Project,
                    format!("{}: {e}", crate::setup::RESUME_PATH),
                    "the setup resume record could not be removed"
                );
            }
        }
        if let Err(e) = progress(&mut rec, ctx.root, Step::Project, &now) {
            stop_failed!(
                Step::Project,
                e,
                "the initialization's progress could not be recorded"
            );
        }
    }
    report.steps.push(StepReport::new(
        Step::Project,
        StepState::Done,
        format!(
            "declaration and instructions; root bridge {}",
            bridge_plan.action.word()
        ),
    ));

    // 6. corpus. Compile, index, then check. `check` last and never replaced by
    //    a writing verb: a read that repairs what it measures cannot measure it.
    let corpus_refused_early = corpus_ready.is_err();
    let corpus_report = match corpus_ready {
        Err(answer) => StepReport::new(
            Step::Corpus,
            StepState::Refused {
                reason: answer.describe(),
            },
            answer.describe(),
        ),
        Ok(()) if !writing => StepReport::new(
            Step::Corpus,
            StepState::Done,
            "would compile, index and check",
        ),
        Ok(()) => {
            let derived = ctx.root.join(project::DERIVED);
            let state = rec.around_tree(Step::Corpus.word(), &derived, || step_corpus(ctx));
            let late = matches!(state, StepState::Refused { .. });
            let detail = match &state {
                StepState::Done => "compiled, indexed and checked".to_string(),
                StepState::Withheld { reason }
                | StepState::Refused { reason }
                | StepState::Failed { reason } => reason.clone(),
            };
            let r = StepReport::new(Step::Corpus, state, detail);
            if late { r.late() } else { r }
        }
    };
    let corpus_done = corpus_report.state.done();
    let corpus_failed = matches!(corpus_report.state, StepState::Failed { .. });
    report.steps.push(corpus_report);
    if corpus_failed {
        report.mutations = rec.list;
        return report.finish(false);
    }
    if writing
        && corpus_done
        && let Err(e) = progress(&mut rec, ctx.root, Step::Corpus, &now)
    {
        stop_failed!(
            Step::Corpus,
            e,
            "the initialization's progress could not be recorded"
        );
    }

    // 7. register. Registration and qualification, and then it stops: arming
    //    is a separate act and execution is another one again.
    let register_report = if pin.is_some() && !writing {
        StepReport::new(Step::Register, StepState::Withheld {
            reason: "qualification needs the proposed pin on disk; the actual tree and trusted base gate have not passed".into(),
        }, "would register after apply; trusted-base engine compatibility is unverified and may require a separately reviewed bridge")
    } else {
        match step_register(ctx, &mut rec, writing) {
            Ok((qualification, detail)) => {
                report.qualification = Some(qualification);
                StepReport::new(Step::Register, StepState::Done, detail)
            }
            Err(RegisterFailure::Refused(reason)) => {
                let r = StepReport::new(
                    Step::Register,
                    StepState::Refused { reason },
                    "the project was not registered",
                );
                // Decided in the preflight when step 6 already found the tool
                // unavailable; otherwise a producer refused after mutations.
                if corpus_refused_early || !writing {
                    r
                } else {
                    r.late()
                }
            }
            Err(RegisterFailure::Failed(reason)) => StepReport::new(
                Step::Register,
                StepState::Failed { reason },
                "the project could not be registered",
            ),
        }
    };
    let registered = register_report.state.done();
    report.steps.push(register_report);
    if writing
        && registered
        && let Err(e) = progress(&mut rec, ctx.root, Step::Register, &now)
    {
        stop_failed!(
            Step::Register,
            e,
            "the initialization's progress could not be recorded"
        );
    }

    // Delivery is evaluated after the files are in place, because the whole
    // point is to look at the tree rather than at an intention.
    for rule in delivery::load_rules() {
        report.delivery.push(DeliveryReport {
            harness: rule.harness.clone(),
            verdict: delivery::evaluate(ctx.root, &rule),
        });
    }

    // The six results, after everything else, because `local-checks` runs the
    // rendered gate over the finished tree.
    if let Some(mut plan) = setup {
        if writing {
            plan.results = crate::setup::applied_results(ctx.root, &plan, ctx.setup.verify_local);
        }
        report.setup = Some(plan);
    }

    report.writes.sort();
    report.writes.dedup();
    report.withheld.sort();
    report.adopted.sort();
    report.kept.sort();
    report.mutations = rec.list;
    report.finish(false)
}

/// Record how far the flow got. A record that could not be written is an
/// execution error: section 3.17's "the last completed step is recorded" is
/// part of the contract.
fn progress(rec: &mut Recorder, root: &Path, step: Step, now: &str) -> Result<(), String> {
    let path = resolve(root, project::INIT_STATE);
    rec.around(step.word(), chain(&path), || {
        Progress::write(root, step, now)
    })
    .map_err(|e| format!("{}: {e}", project::INIT_STATE))
}

fn step_home(
    ctx: &Context<'_>,
    rec: &mut Recorder,
    personal: Option<&Personal>,
    tools: &Tools,
) -> Result<(), String> {
    let step = Step::Home.word();
    for dir in ctx.home.directories() {
        rec.around(step, chain(&dir), || std::fs::create_dir_all(&dir))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if let Some(personal) = personal {
        let path = ctx.home.personal_file();
        rec.around(step, chain(&path), || personal.write(ctx.home))
            .map_err(|e| e.to_string())?;
    }
    let path = ctx.home.tools_file();
    rec.around(step, chain(&path), || tools.write(ctx.home))
        .map_err(|e| e.to_string())
}

#[derive(Debug, Default)]
struct Reconciled {
    adopted: Vec<String>,
    preserved_user: Vec<String>,
    recovered: Vec<String>,
}

impl Reconciled {
    fn released(&self, path: &str) -> bool {
        self.preserved_user.iter().any(|p| p == path) || self.recovered.iter().any(|p| p == path)
    }
}

#[derive(Debug)]
enum ReconcileStop {
    Read(std::io::Error),
    Journal(String),
}

impl From<std::io::Error> for ReconcileStop {
    fn from(value: std::io::Error) -> Self {
        Self::Read(value)
    }
}

fn step_reconcile(
    ctx: &Context<'_>,
    managed: &[(String, String)],
    manifest: &mut Manifest,
    now: &str,
    journal_refuses: bool,
) -> Result<Reconciled, ReconcileStop> {
    let mut out = Reconciled::default();
    for (path, _) in managed {
        if statecraft_environment::transfer::latest(manifest, path)
            .is_some_and(|record| record.to == statecraft_environment::transfer::Ownership::User)
        {
            let exact_legacy = manifest.entry(path).is_some_and(|entry| {
                entry.class == Class::Adopted
                    && entry.source.kind == SourceKind::Template
                    && entry.source.identity == GOVERNANCE_SOURCE
                    && entry.transfer.is_none()
            });
            if exact_legacy {
                manifest.remove(path);
                out.recovered.push(path.clone());
            }
            if !resolve(ctx.root, path).exists() {
                continue;
            }
            if manifest.records(path) {
                continue;
            }
            if !exact_legacy {
                out.preserved_user.push(path.clone());
            }
            continue;
        }
        if manifest.records(path) {
            continue;
        }
        let Some((digest, bytes)) = digest_file(&resolve(ctx.root, path))? else {
            continue;
        };
        manifest.upsert(Entry {
            path: path.clone(),
            class: Class::Adopted,
            source: Source {
                kind: SourceKind::Template,
                identity: GOVERNANCE_SOURCE.to_string(),
            },
            digest,
            bytes,
            written_at: now.to_string(),
            transfer: None,
            role: Default::default(),
        });
        out.adopted.push(path.clone());
    }
    let disagreements = statecraft_environment::transfer::disagreements(manifest);
    if journal_refuses && !disagreements.is_empty() {
        return Err(ReconcileStop::Journal(disagreements.join("; ")));
    }
    Ok(out)
}

fn governance_declaration(managed: &[(String, String)]) -> Declaration {
    Declaration {
        name: GOVERNANCE_SOURCE.to_string(),
        harness: GOVERNANCE_SOURCE.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        files: managed
            .iter()
            .map(|(path, contents)| {
                if producer::is_authored_input(path) {
                    ManagedFile::authored_input(path, contents.as_bytes().to_vec())
                } else {
                    ManagedFile::owned(path, contents.as_bytes().to_vec())
                }
            })
            .collect(),
        unexpressible: Vec::new(),
        prerequisites: Vec::new(),
    }
}

/// Write the planned governance files.
///
/// Every decision about WHAT to write and what to withhold came from spec
/// 002's plan above. What is here is the write itself and the entry it records,
/// and the entry's source is a **template**, because these files are this
/// product's templates and not an agent-harness adapter's.
fn perform_writes(
    root: &Path,
    rec: &mut Recorder,
    computed: &statecraft_environment::plan::Plan,
    manifest: &mut Manifest,
    producer: &dyn Producer,
    now: &str,
) -> std::io::Result<()> {
    let identity = producer.identity().describe();
    for write in &computed.writes {
        let target = resolve(root, &write.path);
        let entry = governance_entry(write, manifest, &identity, now);
        if unchanged_write(root, write, manifest, &identity)? {
            continue;
        }
        rec.around(Step::Governance.word(), chain(&target), || {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&target, &write.contents)
        })?;
        manifest.upsert(entry);
    }
    Ok(())
}

/// The manifest entry a governance write records.
fn governance_entry(
    write: &statecraft_environment::plan::PlannedWrite,
    manifest: &Manifest,
    identity: &str,
    now: &str,
) -> Entry {
    let released_rewrite = statecraft_environment::transfer::governance_contract_path(&write.path)
        && statecraft_environment::transfer::latest(manifest, &write.path)
            .is_some_and(|record| record.to == statecraft_environment::transfer::Ownership::User);
    Entry {
        path: write.path.clone(),
        class: Class::Managed,
        source: Source {
            kind: SourceKind::Template,
            identity: if write.path == project::INSTRUCTIONS || released_rewrite {
                GOVERNANCE_SOURCE.to_string()
            } else {
                identity.to_string()
            },
        },
        digest: write.digest.clone(),
        bytes: write.contents.len() as u64,
        written_at: now.to_string(),
        transfer: manifest.entry(&write.path).and_then(|e| e.transfer.clone()),
        role: write.role,
    }
}

/// A write whose bytes are already on disk, over an entry that records
/// exactly what this one would, changes nothing: the file is left alone and
/// the entry keeps the time it was really written. Without this a repeated
/// `init apply` re-dated every such entry, so the committed manifest changed
/// on each run although no file did. The plan asks the same question, so a
/// preview never lists a write the apply would not perform (spec 018 section
/// 3.5: a converged plan proposes zero target writes).
fn unchanged_write(
    root: &Path,
    write: &statecraft_environment::plan::PlannedWrite,
    manifest: &Manifest,
    identity: &str,
) -> std::io::Result<bool> {
    let on_disk = digest_file(&resolve(root, &write.path))?.map(|(d, _)| d);
    let entry = governance_entry(write, manifest, identity, "");
    Ok(on_disk.as_deref() == Some(write.digest.as_str())
        && manifest.entry(&write.path).is_some_and(|recorded| {
            Entry {
                written_at: recorded.written_at.clone(),
                ..entry
            } == *recorded
        }))
}

/// Why the ignore merge stopped the preflight.
enum IgnoreStop {
    /// A precondition: the rules would ignore the project area.
    Refused(ignore::Refusal),
    /// `.gitignore` is there and could not be read.
    Unreadable(String),
}

fn plan_ignore(root: &Path, fragment: Option<&str>) -> Result<IgnorePlan, IgnoreStop> {
    let Some(fragment) = fragment else {
        return Ok(IgnorePlan {
            contents: None,
            detail: "the producer returned no ignore fragment".to_string(),
        });
    };
    let path = root.join(".gitignore");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(IgnoreStop::Unreadable(format!(".gitignore: {e}"))),
    };
    let merged = ignore::merge(existing.as_deref(), fragment).map_err(IgnoreStop::Refused)?;
    if merged.unchanged {
        return Ok(IgnorePlan {
            contents: None,
            detail: "ignore rules already carry every pattern".to_string(),
        });
    }
    let mut detail = format!("{} ignore pattern(s) merged", merged.added.len());
    if !merged.removed.is_empty() {
        detail.push_str(&format!(
            ", {} removed from the managed block: {}",
            merged.removed.len(),
            merged.removed.join(", ")
        ));
    }
    Ok(IgnorePlan {
        detail,
        contents: Some(merged.contents_after),
    })
}

/// The generated files this product can recognize by their exact bytes.
///
/// Only what the producer actually returned out of contract. Nothing is
/// vendored, and nothing is recognized on a hardcoded digest.
fn known_generated(starter: &producer::Starter) -> Vec<bridge::KnownGenerated> {
    starter
        .out_of_contract
        .iter()
        .filter(|f| f.rel_path == project::ROOT_INSTRUCTIONS)
        .map(|f| bridge::KnownGenerated {
            label: format!("generated by {}", starter.conformance.producer.describe()),
            contents: f.contents.clone(),
        })
        .collect()
}

fn write_project(
    root: &Path,
    rec: &mut Recorder,
    bridge_plan: &bridge::Plan,
    manifest: &mut Manifest,
    now: &str,
) -> Result<(), String> {
    let step = Step::Project.word();
    if bridge_plan.action.changes_the_file() {
        let path = resolve(root, project::ROOT_INSTRUCTIONS);
        rec.around(step, chain(&path), || {
            std::fs::write(&path, &bridge_plan.contents_after)
        })
        .map_err(|e| format!("{}: {e}", project::ROOT_INSTRUCTIONS))?;
    }
    // Recorded only when this run inserted or moved the line, because the
    // record is the authority removal acts on (spec 002 section 3.13 rule 4).
    // A file that already begins with the line gets no new record: if an
    // earlier run recorded the insertion, that record, with its digest before,
    // is kept as it is; if none did, the line is not this product's, and a
    // record now would let removal take away a line the user wrote.
    if bridge_plan.action.changes_the_file() {
        manifest.upsert_modification(bridge::record(bridge_plan, now));
    }
    let path = resolve(root, project::DECLARATION);
    rec.around(step, chain(&path), || manifest.write(root))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn step_corpus(ctx: &Context<'_>) -> StepState {
    // Spec 002 section 3.23, contract 5: the tool and its `check` are
    // established again before anything runs. The preflight found them; a
    // tool gone since is a late refusal, and nothing in this step was done.
    if let Err(answer) = ctx.corpus.carries_check(ctx.root) {
        return StepState::Refused {
            reason: answer.describe(),
        };
    }
    // `compile` and `index` translated as `check` is: a finding about the
    // corpus is withheld, a verb that did not perform is a failure.
    for (what, ran) in [
        ("compile", ctx.corpus.compile_answer(ctx.root)),
        ("index", ctx.corpus.index_answer(ctx.root)),
    ] {
        match ran {
            Ran::Done => {}
            Ran::Finding(reason) => {
                return StepState::Withheld {
                    reason: format!("{what}: {reason}"),
                };
            }
            Ran::NotPerformed(reason) => {
                return StepState::Failed {
                    reason: format!("{what}: {reason}"),
                };
            }
        }
    }
    // `check`'s answer, translated rather than passed through: 1 and 2 are
    // findings about the corpus (withheld, with the readings named in the
    // text), 3 is a read not performed (failed), and absence is a refusal.
    let answer = ctx.corpus.check_answer(ctx.root);
    match answer {
        CheckAnswer::Fresh => StepState::Done,
        CheckAnswer::DoesNotValidate { .. } | CheckAnswer::Stale { .. } => StepState::Withheld {
            reason: format!("check: {}", answer.describe()),
        },
        CheckAnswer::NotPerformed { .. } => StepState::Failed {
            reason: format!("check: {}", answer.describe()),
        },
        CheckAnswer::Unavailable { .. } => StepState::Refused {
            reason: format!("check: {}", answer.describe()),
        },
    }
}

/// Why step 7 did not register the project.
enum RegisterFailure {
    /// A precondition: spec-spine is absent or lacks `check`.
    Refused(String),
    /// Anything else, including a `check` that did not perform its read.
    Failed(String),
}

fn step_register(
    ctx: &Context<'_>,
    rec: &mut Recorder,
    writing: bool,
) -> Result<(Qualification, String), RegisterFailure> {
    let failed = |e: statecraft_environment::registry::RegistryError| match e {
        e @ statecraft_environment::registry::RegistryError::CorpusCheckUnavailable { .. } => {
            RegisterFailure::Refused(e.to_string())
        }
        e => RegisterFailure::Failed(e.to_string()),
    };
    let mut registry = Registry::read(ctx.home.root()).map_err(failed)?;
    let registration = registry
        .register(ctx.root, ctx.target_probe)
        .map_err(failed)?
        .clone();
    if writing {
        let path = ctx.home.registry_file();
        rec.around(Step::Register.word(), chain(&path), || {
            registry.write(ctx.home.root())
        })
        .map_err(failed)?;
    }
    let detail = format!(
        "{}; armed: {}. Arming and execution are separate explicit acts.",
        registration.qualification.verdict.word(),
        registration.armed
    );
    Ok((registration.qualification, detail))
}

/// The bytes a report would write for a path, for a caller that wants to show
/// a diff. Reads nothing.
pub fn digest_of(contents: &str) -> String {
    digest_bytes(contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::{is_absent, scaffold_digest};
    use crate::producer::{Conformance, Identity, ScaffoldFile, Starter};
    use std::path::Path;

    #[test]
    fn absence_is_distinct_from_an_unreadable_path() {
        let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(!is_absent(&crate_root.join("Cargo.toml")).unwrap());
        assert!(is_absent(&crate_root.join("definitely-not-a-statecraft-file")).unwrap());

        let error = is_absent(Path::new("\0")).unwrap_err();
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn scaffold_identity_sorts_the_ignore_fragment_with_governance_paths() {
        let identity = Identity {
            name: "recorded".to_string(),
            version: "1.0.0".to_string(),
        };
        let starter = Starter {
            governance: vec![ScaffoldFile {
                rel_path: "Makefile".to_string(),
                contents: "governance".to_string(),
                overwrite: false,
                executable: false,
                append: false,
                append_marker: None,
            }],
            ignore_fragment: Some("target/".to_string()),
            out_of_contract: Vec::new(),
            conformance: Conformance {
                producer: identity,
                conforming: true,
                out_of_contract: Vec::new(),
            },
        };
        let ignore = super::digest_bytes(b"target/");
        let makefile = super::digest_bytes(b"governance");
        let sorted = format!(".gitignore {ignore}\nMakefile {makefile}\n");

        assert_eq!(
            scaffold_digest(&starter),
            super::digest_bytes(sorted.as_bytes())
        );
    }
}
