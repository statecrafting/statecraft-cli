//! `run <path> <spec-id> --dry-run` (spec 094): what `run` would launch,
//! formed through the entry points `run` calls, with every admission step
//! that only reads evaluated, and nothing written, spawned or bound.
//!
//! Each step below calls the function `run` calls for it and keeps the
//! answer `run` would give when it refuses, so a refusal here is `run`'s by
//! the same code and word. Where `run` reads under the repository lock, this
//! reads the same files without it ([`statecraft_run::record::Chain::read`],
//! [`statecraft_run::overrides::read_unlocked`],
//! [`statecraft_run::halt::admit_unapplied`]): no lock file is created and a
//! held lock is not probed. Nothing here is recorded, cached or handed to a
//! later `run`, which decides again from scratch (section 3.4).

use crate::application::{Context, Response, Usage, WorkOrderChoices, failed, registered};
use crate::exit::Exit;
use crate::render::Answer;
use crate::{adapters, bind, launch, slice};
use serde::Serialize;
use serde_json::Value;
use statecraft_adapter::witness::posture::Requirement;
use std::path::{Path, PathBuf};

/// What `run --dry-run` was asked: every operand and flag `run` takes.
pub struct Asked<'a> {
    /// The target, as typed.
    pub path: &'a Path,
    /// The unit of work.
    pub spec_id: Option<&'a str>,
    /// `--witness` or `--require-witness`.
    pub witness: Requirement,
    /// `--context <file>`.
    pub context: Option<&'a Path>,
    /// The work-order flags of spec 080 section 3.1.
    pub choices: &'a WorkOrderChoices,
    /// `--discard-work` (spec 214 section 3.3).
    pub discard_work: bool,
    /// `--delegation` (spec 154).
    pub delegation: Option<&'a str>,
}

/// One admission step's verdict (section 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// `run` would pass it.
    Admitted,
    /// `run` would refuse here, with the answer under `refusal`.
    Refused,
    /// It depends on a step that refused or was not evaluated.
    NotEvaluated,
    /// It cannot be evaluated without writing or spawning.
    DeferredToLaunch,
}

impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Verdict::Admitted => "admitted",
            Verdict::Refused => "refused",
            Verdict::NotEvaluated => "not-evaluated",
            Verdict::DeferredToLaunch => "deferred-to-launch",
        }
    }
}

/// The answer `run` would give at a step that refuses: its exit code, its
/// `error.kind`, its message and its details, as `run`'s envelope carries
/// them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    /// `run`'s exit code.
    pub exit_code: i32,
    /// `run`'s `error.kind`, where its exit carries one.
    pub kind: Option<String>,
    /// `run`'s summary.
    pub message: String,
    /// `run`'s value: `error.details`, or `report` for exit 1.
    pub details: Value,
}

impl Refusal {
    fn of(answer: &Response) -> Self {
        Self {
            exit_code: answer.exit.code(),
            kind: answer.error_kind().map(|k| k.word().to_string()),
            message: answer.summary.trim_end_matches('\n').to_string(),
            details: answer.value.clone(),
        }
    }
}

/// One admission step.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// The step's name.
    pub step: &'static str,
    /// What was found.
    pub verdict: Verdict,
    /// The answer `run` would give, for a refused step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    /// The step whose refusal this one depends on, for a step not evaluated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depends_on: Option<&'static str>,
    /// Why a step is deferred to the launch, or what an admitted one read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// A value's length class, the only thing printed of a secret (section 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LengthClass {
    /// No bytes.
    Empty,
    /// At most [`SHORT_MAX`] bytes.
    Short,
    /// More.
    Long,
}

/// The longest value classed `short`.
pub const SHORT_MAX: usize = 16;

impl LengthClass {
    fn of(value: &str) -> Self {
        match value.len() {
            0 => LengthClass::Empty,
            n if n <= SHORT_MAX => LengthClass::Short,
            _ => LengthClass::Long,
        }
    }
}

/// The closed rule of section 3.3: the per-attempt token spec 051 gives the
/// child, the name the adapter's declaration marks as credential-bearing
/// (the operator's token spec 042 delivers under it), and any name ending
/// `_TOKEN`, `_KEY`, `_SECRET` or `_PASSWORD`.
#[must_use]
pub fn secret(name: &str) -> bool {
    name == statecraft_adapter_claude_code::gateway::ROUTE.token_variable
        || name == statecraft_home::provider_token::VARIABLE
        || ["_TOKEN", "_KEY", "_SECRET", "_PASSWORD"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

/// One variable the child would receive.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    /// Its name.
    pub name: String,
    /// Its value, where it is formed now and not classed secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// For a secret formed now: printed only as `redacted` with this class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redacted: Option<LengthClass>,
    /// Whether it is formed now (`constructed`) or assigned at the launch.
    pub assigned: &'static str,
    /// Whether its name is classed secret.
    pub secret: bool,
}

impl Variable {
    fn constructed(name: &str, value: &str) -> Self {
        let secret = secret(name);
        Self {
            name: name.to_string(),
            value: (!secret).then(|| value.to_string()),
            redacted: secret.then(|| LengthClass::of(value)),
            assigned: "constructed",
            secret,
        }
    }

    fn at_launch(name: &str) -> Self {
        Self {
            name: name.to_string(),
            value: None,
            redacted: None,
            assigned: "at-launch",
            secret: secret(name),
        }
    }
}

/// The constructed child environment (section 3.1 item 2).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    /// Every name, in order: the constructed ones, then the ones the launch
    /// assigns from the attempt's own paths, ports and tokens.
    pub variables: Vec<Variable>,
    /// The commands the posture declares.
    pub commands: Vec<String>,
    /// `applied`, or the construction's refusal.
    pub state: Value,
}

/// One file of the per-run configuration (section 3.1 item 3).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    /// Its path relative to the per-run directory; a part assigned at the
    /// launch is written `<assigned>`.
    pub path: String,
    /// The digest of the content it would have, where that is formed now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// What it is, and why a digest is absent.
    pub detail: String,
}

/// The per-run configuration (section 3.1 item 3).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    /// The per-run directory: the attempt's exchange directory.
    pub directory: PathBuf,
    /// Its files.
    pub files: Vec<ConfigFile>,
    /// The harness whose hooks a managed session's settings register, by the
    /// identity spec 002 records; the hooks are not reprinted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
}

/// The launch plan (section 3.1 item 4).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    /// The adapter.
    pub adapter: String,
    /// Its executable, as the constructed `PATH` resolves it.
    pub executable: Option<PathBuf>,
    /// The argument vector after the program.
    pub argv: Vec<String>,
    /// Whether a witness would be started.
    pub witness_started: bool,
    /// Whether one is required.
    pub witness_required: bool,
    /// Whether spec 051's gateway would be bound.
    pub gateway_bound: bool,
    /// Its address.
    pub gateway_address: Option<&'static str>,
    /// The boundary profile.
    pub boundary: Boundary,
}

/// The boundary profile a launch admits.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boundary {
    /// Its name: the platform and the network role.
    pub profile: String,
    /// Its digest, where it is formed now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// Why the digest is not.
    pub detail: String,
}

/// The context manifest's composition (section 3.1 item 5).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Composition {
    /// The packets spec 019 would assemble.
    pub packets: Vec<crate::context::PacketSource>,
    /// Always false: assembling them retains them.
    pub assembled: bool,
}

/// What `run --dry-run` answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DryRun {
    /// `would-launch` or `would-refuse`.
    pub outcome: &'static str,
    /// The run.
    pub run_id: String,
    /// The target, as stored when it is registered.
    pub target: PathBuf,
    /// The first refusal in `run`'s order: the one `run` would give.
    pub refusal: Option<Refusal>,
    /// Always false (section 3.4): a dry run admits nothing.
    pub admits: bool,
    /// Every admission step, in `run`'s order.
    pub steps: Vec<Step>,
    /// The work order and its digest.
    pub work_order: Option<statecraft_run::work_order::WorkOrder>,
    /// The constructed child environment.
    pub environment: Option<Environment>,
    /// The per-run configuration.
    pub configuration: Option<Configuration>,
    /// The launch plan.
    pub launch_plan: Option<LaunchPlan>,
    /// The context manifest's composition, when `--context` named a task file.
    pub context: Option<Composition>,
}

/// The steps as they are evaluated.
struct Steps(Vec<Step>);

impl Steps {
    /// The first named dependency that was not admitted.
    fn blocked(&self, depends: &[&'static str]) -> Option<&'static str> {
        depends.iter().copied().find(|d| {
            self.0
                .iter()
                .find(|s| s.step == *d)
                .is_none_or(|s| s.verdict != Verdict::Admitted)
        })
    }

    /// Evaluate `check` unless a dependency was not admitted.
    fn step<T>(
        &mut self,
        name: &'static str,
        depends: &[&'static str],
        check: impl FnOnce() -> Result<T, Response>,
    ) -> Option<T> {
        if let Some(on) = self.blocked(depends) {
            self.0.push(Step {
                step: name,
                verdict: Verdict::NotEvaluated,
                refusal: None,
                depends_on: Some(on),
                detail: None,
            });
            return None;
        }
        let (verdict, refusal, found) = match check() {
            Ok(found) => (Verdict::Admitted, None, Some(found)),
            Err(answer) => (Verdict::Refused, Some(Refusal::of(&answer)), None),
        };
        self.0.push(Step {
            step: name,
            verdict,
            refusal,
            depends_on: None,
            detail: None,
        });
        found
    }

    fn deferred(&mut self, name: &'static str, why: &str) {
        self.0.push(Step {
            step: name,
            verdict: Verdict::DeferredToLaunch,
            refusal: None,
            depends_on: None,
            detail: Some(why.to_string()),
        });
    }
}

/// The base every attempt of a plain `run` is prepared at.
const BASE: &str = "HEAD";

/// `run <path> <spec-id> --dry-run` (spec 094 sections 3.1 to 3.4).
///
/// # Errors
///
/// [`Usage`] when no spec id was given.
#[allow(clippy::too_many_lines)]
pub fn dry_run(ctx: &Context<'_>, asked: &Asked<'_>) -> Result<Response, Usage> {
    let Some(spec_id) = asked.spec_id else {
        return Err(Usage(crate::application::RUN_USAGE.to_string()));
    };
    let home = ctx.home;
    let mut steps = Steps(Vec::new());

    let root = steps.step("registered", &[], || registered(ctx.registry, asked.path));
    let root_or_typed = root.clone().unwrap_or_else(|| asked.path.to_path_buf());
    let root = root.as_deref();
    steps.step("armed", &["registered"], || {
        let root = root.expect("registered");
        match ctx.registry.get(root) {
            Some(r) if r.armed => Ok(()),
            _ => Err(bind::unarmed_answer(root).erase()),
        }
    });
    let report = steps.step("corpusReport", &["registered"], || {
        use statecraft_run::report::ReportSource;
        let root = root.expect("registered");
        crate::judge::report_source(root)
            .and_then(|cli| cli.corpus_report(root))
            .map_err(|e| slice::report_error_answer(&e).erase())
    });
    let overrides = steps.step("overrideJournal", &["registered"], || {
        statecraft_run::overrides::read_unlocked(home, root.expect("registered"))
            .map(|journal| journal.overrides())
            .map_err(|e| slice::journal_error_answer(&e).erase())
    });
    steps.step("specReady", &["corpusReport", "overrideJournal"], || {
        let root = root.expect("registered");
        let (policy, disagreement) = statecraft_run::policy::resolve(
            root,
            &statecraft_run::policy::NoDeclarationFiled,
            None,
        );
        let work = statecraft_run::work::select(
            report.as_ref().expect("read"),
            &policy,
            overrides.as_ref().expect("read"),
            disagreement,
        );
        match work.eligibility_of(spec_id) {
            statecraft_run::work::Eligibility::Eligible(_) => Ok(()),
            other => Err(slice::work_show_answer(other).erase()),
        }
    });
    let planned =
        steps.step(
            "postureCoverage",
            &["registered"],
            || match crate::coverage::at_planning(root.expect("registered"), spec_id) {
                Err(why) => Err(crate::coverage::planning_refused_answer(&why, None)),
                Ok(planned) => match planned.refusal() {
                    Some(why) => Err(crate::coverage::planning_refused_answer(
                        &why,
                        Some(&planned),
                    )),
                    None => Ok(planned),
                },
            },
        );
    let manifest = steps.step("harnessRequirement", &["registered"], || {
        let root = root.expect("registered");
        let manifest = statecraft_environment::manifest::Manifest::read(root)
            .map_err(|e| failed(&e.to_string()))?;
        let Some(m) = &manifest else {
            return Ok((false, None));
        };
        let layout = statecraft_home::home::Layout::new(home);
        let standing = statecraft_home::required::evaluate(&layout, m, None);
        if let Some(reason) = standing.refuses_a_run() {
            return Err(bind::harness_refused_answer(root, &reason).erase());
        }
        Ok((true, standing.required().map(str::to_string)))
    });
    let managed = manifest.as_ref().is_some_and(|(managed, _)| *managed);
    let harness = manifest.and_then(|(_, required)| required);
    let chain = steps.step("runRecord", &["registered"], || {
        use statecraft_run::record::{Chain, RecordError};
        match Chain::read(home, root.expect("registered")) {
            Ok((chain, _)) => Ok(chain),
            Err(e @ RecordError::FiledElsewhere { .. }) => Err(failed(&e.to_string())),
            Err(e) => Err(slice::halt_refused_answer(
                &statecraft_run::halt::Refusal::from(e),
            )),
        }
    });
    // Spec 154 sections 3.1 and 3.11: a run under a delegation has an id of its
    // own, which the launch chooses for a new one.
    let run_id = match asked.delegation {
        None => spec_id.to_string(),
        Some(id) => chain
            .as_ref()
            .and_then(|chain| crate::delegated::open_run(chain, id, spec_id, None))
            .unwrap_or_else(|| format!("{spec_id}.<assigned>")),
    };
    let run_id = run_id.as_str();
    steps.step("halt", &["runRecord"], || {
        let root = root.expect("registered");
        statecraft_run::halt::admit_unapplied(chain.as_ref().expect("read"), home, root)
            .map_err(|r| slice::halt_refused_answer(&r))
    });
    // Spec 214 section 3.3: what `run` would remove, or its refusal to.
    let removal = steps.step("workspace", &["runRecord"], || {
        launch::would_remove(
            chain.as_ref().expect("read"),
            root.expect("registered"),
            run_id,
            BASE,
            false,
            asked.discard_work,
        )
    });
    if let (Some(Some(removal)), Some(step)) = (removal, steps.0.last_mut()) {
        let attempts: Vec<String> = removal.attempts.iter().map(u32::to_string).collect();
        let left = match attempts.len() {
            0 => String::new(),
            _ => format!(", with what attempt {} left in it", attempts.join(", ")),
        };
        step.detail = Some(format!(
            "the workspace {} would be removed{left}, and prepared afresh",
            removal.workspace.display()
        ));
    }
    let order = steps.step("workOrder", &["runRecord"], || {
        launch::resolve_work_order(
            root.expect("registered"),
            BASE,
            chain.as_ref().expect("read"),
            run_id,
            asked.choices,
        )
    });
    steps.step("askAdmission", &["workOrder", "harnessRequirement"], || {
        launch::admit_asks(
            root.expect("registered"),
            BASE,
            order.as_ref().expect("resolved"),
            launch::AskGate::of(managed, harness.as_deref()),
        )
        .map(|_| ())
    });
    let composition = match asked.context {
        None => None,
        Some(file) => steps.step("contextTask", &[], || {
            crate::context::composition(file).map_err(|why| launch::context_refused(&why))
        }),
    };
    let initial = adapters::child_environment();
    let program = steps.step("providerExecutable", &[], || {
        statecraft_adapter_claude_code::ConstructedEnvironmentProbe::from_child_environment(
            &initial.variables,
        )
        .resolved_executable()
        .ok_or_else(|| launch::boundary_refused("provider executable unavailable"))
    });
    let declared = adapters::capabilities();
    let fitted = statecraft_adapter::capabilities::fit(
        &declared,
        &statecraft_adapter::capabilities::Needs::launch(asked.witness, managed),
    );
    let requirement = fitted.witness_requirement(asked.witness);
    let witnessed = crate::witness::Witness::resolve(home, requirement)
        .degraded(&fitted.degraded)
        .reserves();
    steps.step("spendLimits", &["workOrder", "harnessRequirement"], || {
        launch::spend_limits_refused(
            order.as_ref().expect("resolved"),
            witnessed,
            statecraft_adapter_claude_code::gateway::route().is_some(),
            declared.per_run_config_dir,
        )
        .map_or(Ok(()), Err)
    });
    let placed = order
        .as_ref()
        .map(|o| launch::place(home, ctx.clock, declared.per_run_config_dir, Some(o)));
    // Spec 212: a home with no account and no token is refused here too.
    // Placement looks at what is stored and reads no credential.
    steps.step("providerAccount", &["workOrder"], || {
        placed
            .expect("asked with the order")
            .map(|_| ())
            .map_err(|e| launch::placement_refused(&e))
    });
    steps.step("liveAttempt", &["runRecord"], || {
        let chain = chain.as_ref().expect("read");
        match statecraft_run::session::live_attempt(chain) {
            None => Ok(()),
            Some(live) => Err(launch::live_attempt_refused(
                home,
                root.expect("registered"),
                chain,
                managed,
                &live.run_id,
                live.number,
            )),
        }
    });
    let adapter_manifest = statecraft_adapter_claude_code::manifest();
    steps.step("capabilities", &["harnessRequirement"], || {
        match fitted.refusal(&adapter_manifest.adapter) {
            None => Ok(()),
            Some(undeclared) => Err(Answer::new(
                serde_json::json!({
                    "outcome": "refused",
                    "reason": statecraft_adapter::capabilities::REASON,
                    "undeclared": undeclared.fields,
                    "detail": undeclared.to_string(),
                }),
                Exit::Refused,
                format!("statecraft: capability refused: {undeclared}"),
            )),
        }
    });
    steps.deferred(
        "postureCoverageAtBase",
        "compared at the launch from the base commit the intent records",
    );
    steps.deferred(
        "providerCredential",
        "a dry run never reads the credential of the account; the launch does",
    );
    steps.deferred(
        "boundarySelfTest",
        "it spawns a probe under the boundary; `doctor` runs it",
    );
    steps.deferred(
        "providerVersion",
        "it starts the provider under the boundary; `doctor` runs it",
    );
    steps.deferred(
        "startupAcknowledgment",
        "spec 002 section 3.32 reads it from the session itself",
    );
    let mut sent = 0;
    if asked.delegation.is_some() {
        // Spec 154 section 3.1: a number a mint was sent under is used.
        sent = steps
            .step("executionsSent", &[], || {
                crate::delegated::highest_sent(home, run_id)
            })
            .unwrap_or(0);
        steps.deferred(
            "executionBlock",
            "the launch asks the cell for the attempt's block, last of all before its intent; \
             a dry run sends nothing",
        );
    }
    if requirement.requested {
        steps.deferred("witnessStart", "the producer is started at the launch");
    }
    if asked.context.is_some() {
        steps.deferred(
            "contextAssembly",
            "assembling the packets retains them in the product home",
        );
    }

    // What `run` forms, where the steps it needs were admitted.
    let gateway_bound = declared.per_run_config_dir && !witnessed;
    let environment = planned.as_ref().map(|planned| {
        let constructed = adapters::child_environment_with(&[], Some(planned));
        environment(&constructed, managed, witnessed)
    });
    let number = chain.as_ref().map_or(1, |chain| {
        statecraft_run::session::next_number(chain, run_id, sent)
    });
    let configuration = root.map(|root| {
        configuration(
            home,
            root,
            run_id,
            number,
            managed,
            gateway_bound,
            harness.clone(),
        )
    });
    let launch_plan = program.as_ref().map(|program| {
        let floor: Vec<String> = statecraft_home::settings::DENY_FLOOR
            .iter()
            .map(|r| (*r).to_string())
            .collect();
        let invocation = statecraft_adapter_claude_code::Invocation::new(
            &program.display().to_string(),
            &floor,
            None,
        );
        let mut argv: Vec<String> = invocation.args().into_iter().map(str::to_string).collect();
        argv.extend([
            "--settings".to_string(),
            "<exchange>/statecraft-settings-<assigned>.json".to_string(),
        ]);
        LaunchPlan {
            adapter: order
                .as_ref()
                .map_or_else(|| adapter_manifest.adapter.clone(), |o| o.adapter.clone()),
            executable: Some(program.clone()),
            argv,
            witness_started: witnessed,
            witness_required: requirement.required,
            gateway_bound,
            gateway_address: gateway_bound.then_some("loopback, port assigned at launch"),
            boundary: Boundary {
                profile: format!(
                    "{}-{}",
                    std::env::consts::OS,
                    if witnessed {
                        "witnessed"
                    } else if gateway_bound {
                        "gatewayed"
                    } else {
                        "ordinary"
                    }
                ),
                digest: None,
                detail: "the digest is of the profile compiled at the launch from the attempt's \
                         own paths and ports, so it is recorded with the attempt"
                    .to_string(),
            },
        }
    });

    let refusal = steps
        .0
        .iter()
        .find_map(|s| s.refusal.clone())
        .filter(|r| r.exit_code != 0);
    let value = DryRun {
        outcome: if refusal.is_some() {
            "would-refuse"
        } else {
            "would-launch"
        },
        run_id: run_id.to_string(),
        target: root_or_typed,
        refusal,
        admits: false,
        steps: steps.0,
        work_order: order,
        environment,
        configuration,
        launch_plan,
        context: composition.map(|packets| Composition {
            packets,
            assembled: false,
        }),
    };
    let exit = if value.refusal.is_some() {
        Exit::Finding
    } else {
        Exit::Ok
    };
    let summary = render(&value);
    Ok(Answer::new(value, exit, summary).erase())
}

fn environment(
    constructed: &statecraft_adapter::environment::ChildEnvironment,
    managed: bool,
    witnessed: bool,
) -> Environment {
    use statecraft_home::confinement::{CONFIG_DIR_VARIABLE, TMPDIR_VARIABLE};
    let mut variables: Vec<Variable> = constructed
        .variables
        .iter()
        .map(|(name, value)| Variable::constructed(name, value))
        .collect();
    // Spec 004 section 3.18 and spec 042: the boundary's temporary area and
    // the per-run configuration directory; spec 003: the attempt's Git roots.
    let mut assigned = vec![
        "TMPDIR",
        "TMP",
        "TEMP",
        CONFIG_DIR_VARIABLE,
        TMPDIR_VARIABLE,
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ];
    let route = statecraft_adapter_claude_code::gateway::ROUTE;
    if witnessed {
        // Spec 051 section 5: a witnessed attempt keeps spec 042's delivery.
        assigned.push(statecraft_home::provider_token::VARIABLE);
    } else {
        // Spec 051 sections 3.1 to 3.4: the gateway's address and the token
        // minted for this attempt.
        assigned.extend([route.base_url_variable, route.token_variable]);
    }
    for name in assigned {
        if !variables.iter().any(|v| v.name == name) {
            variables.push(Variable::at_launch(name));
        }
    }
    let mut state = serde_json::to_value(&constructed.state).unwrap_or_default();
    if managed && let Value::Object(map) = &mut state {
        map.insert(
            "managedBinding".into(),
            "the managed session's binding, named in its startup intent at the launch".into(),
        );
    }
    Environment {
        variables,
        commands: constructed.commands.clone(),
        state,
    }
}

fn configuration(
    home: &Path,
    root: &Path,
    run_id: &str,
    attempt: u32,
    managed: bool,
    gateway: bool,
    harness: Option<String>,
) -> Configuration {
    use statecraft_home::confinement::PROVIDER_CONFIG_DIR;
    let places = statecraft_home::launch::Places::of(home, root);
    let directory = statecraft_home::launch::AttemptIdentity {
        run_id: run_id.to_string(),
        attempt,
    }
    .exchange_dir(&places);
    let scratch = "temporary-<assigned>";
    let mut files = vec![ConfigFile {
        path: format!("{scratch}/{PROVIDER_CONFIG_DIR}/"),
        digest: None,
        detail: "the provider's per-run configuration directory (spec 042), created empty"
            .to_string(),
    }];
    if gateway {
        files.push(ConfigFile {
            path: format!(
                "{scratch}/{PROVIDER_CONFIG_DIR}/{}",
                statecraft_home::provider_token::gateway::TOKEN_FILE
            ),
            digest: None,
            detail: "the token spec 051 mints for the attempt at the launch; redacted".to_string(),
        });
    }
    let settings = "statecraft-settings-<assigned>.json".to_string();
    files.push(if managed {
        ConfigFile {
            path: settings,
            digest: None,
            detail: "the managed session's settings document, which registers the harness's \
                     hooks for this attempt's exchange paths; formed with the startup intent"
                .to_string(),
        }
    } else {
        ConfigFile {
            path: settings,
            digest: Some(statecraft_environment::digest::digest_bytes(
                statecraft_home::session::payload_json().as_bytes(),
            )),
            detail: "the settings document an unmanaged session is given".to_string(),
        }
    });
    Configuration {
        directory,
        files,
        harness,
    }
}

/// The human rendering: the five forms in section 3.1's order, then the
/// admission steps.
fn render(d: &DryRun) -> String {
    use std::fmt::Write;
    let mut out = format!(
        "run {} --dry-run: {}; nothing was written, spawned or bound, and nothing is admitted\n",
        d.run_id, d.outcome
    );
    if let Some(r) = &d.refusal {
        let _ = writeln!(
            out,
            "run would refuse (exit {}): {}",
            r.exit_code, r.message
        );
    }
    match &d.work_order {
        Some(o) => {
            let _ = writeln!(out, "work order: {}", o.describe());
        }
        None => out.push_str("work order: not formed\n"),
    }
    match &d.environment {
        Some(e) => {
            out.push_str("environment:\n");
            for v in &e.variables {
                let shown = match (&v.value, v.redacted) {
                    (Some(value), _) => format!("{}={value}", v.name),
                    (None, Some(class)) => format!(
                        "{}=redacted ({})",
                        v.name,
                        serde_json::to_value(class)
                            .ok()
                            .and_then(|c| c.as_str().map(str::to_string))
                            .unwrap_or_default()
                    ),
                    (None, None) if v.secret => {
                        format!("{} (assigned at the launch, redacted)", v.name)
                    }
                    (None, None) => format!("{} (assigned at the launch)", v.name),
                };
                let _ = writeln!(out, "  {shown}");
            }
        }
        None => out.push_str("environment: not formed\n"),
    }
    if let Some(c) = &d.configuration {
        let _ = writeln!(out, "per-run configuration: {}", c.directory.display());
        for f in &c.files {
            let _ = writeln!(
                out,
                "  {} {}",
                f.path,
                f.digest
                    .as_deref()
                    .unwrap_or("(digest formed at the launch)")
            );
        }
        if let Some(h) = &c.harness {
            let _ = writeln!(out, "  harness hooks: revision {h}");
        }
    }
    match &d.launch_plan {
        Some(p) => {
            let _ = writeln!(
                out,
                "launch plan: adapter {}, executable {}\n  argv {}\n  witness started {}, \
                 required {}; gateway {}; boundary {}",
                p.adapter,
                p.executable
                    .as_ref()
                    .map_or_else(String::new, |e| e.display().to_string()),
                p.argv.join(" "),
                p.witness_started,
                p.witness_required,
                p.gateway_address.unwrap_or("not bound"),
                p.boundary.profile,
            );
        }
        None => out.push_str("launch plan: not formed\n"),
    }
    if let Some(c) = &d.context {
        out.push_str("context packets (not assembled):\n");
        for p in &c.packets {
            let _ = writeln!(out, "  {} {} {}", p.id, p.kind, p.source.display());
        }
    }
    out.push_str("admission:\n");
    for s in &d.steps {
        let _ = write!(out, "  {:<22} {}", s.step, s.verdict.word());
        if let Some(r) = &s.refusal {
            let _ = write!(out, " (exit {}): {}", r.exit_code, r.message);
        }
        if let Some(on) = s.depends_on {
            let _ = write!(out, " (depends on {on})");
        }
        if let Some(why) = &s.detail {
            let _ = write!(out, ": {why}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_secret_rule_is_closed_and_named() {
        for name in [
            "CLAUDE_CODE_OAUTH_TOKEN",
            "ANTHROPIC_API_KEY",
            "X_SECRET",
            "DB_PASSWORD",
        ] {
            assert!(secret(name), "{name}");
        }
        for name in ["PATH", "USER", "TOKEN_FILE", "KEYS"] {
            assert!(!secret(name), "{name}");
        }
    }

    #[test]
    fn a_secret_is_printed_only_as_its_length_class() {
        let v = Variable::constructed("A_TOKEN", "abcdefghijklmnopqrstuvwxyz");
        assert_eq!(v.value, None);
        assert_eq!(v.redacted, Some(LengthClass::Long));
        let text = serde_json::to_string(&v).unwrap();
        assert!(!text.contains("abcdef"), "{text}");
        assert_eq!(
            Variable::constructed("A_KEY", "").redacted,
            Some(LengthClass::Empty)
        );
        assert_eq!(
            Variable::constructed("A_KEY", "short").redacted,
            Some(LengthClass::Short)
        );
        assert_eq!(
            Variable::constructed("PATH", "/bin").value.as_deref(),
            Some("/bin")
        );
    }
}
