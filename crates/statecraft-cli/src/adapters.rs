//! The configured adapter set, and the child environment it is probed against.
//!
//! Spec 006 section 3.2 says a command is a binding and never a second
//! implementation. Selecting *which* adapters are configured is not a rule about
//! their behavior: it is the input spec 002's operations take, and until spec 008
//! there was no ratified adapter to supply, which is why these verbs refused.
//!
//! Spec 008 ratifies the first one, so this module names it. Everything about
//! what that adapter declares, which prerequisites it needs and how they are
//! detected lives in the adapter's own crate, where spec 008 owns it. Nothing
//! here decides any of it.
//!
//! # Where the qualification records come from
//!
//! Spec 004 section 3.16 makes a qualification an act performed by an operator
//! against a named provider version and **recorded**. A record is therefore read
//! rather than derived: `<product home>/qualifications.json`, which spec 006
//! section 3.6 permits because the product home is one of the three things the
//! binary reads. An absent or unreadable file is no records, which makes the
//! adapter `unqualified`: spec 004 section 3.4 says such an adapter still runs,
//! and spec 004 section 3.15 says it does not claim a target's paths.

use statecraft_adapter::coverage::Coverage;
use statecraft_adapter::environment::{Blueprint, CheckSuiteCommands, ChildEnvironment, construct};
use statecraft_adapter_claude_code as provider;
use statecraft_adapter_claude_code::qualification::PairedRecord;
use statecraft_environment::adapter::Declaration;
use std::path::Path;

/// Where a recorded qualification lives under the product home.
pub const QUALIFICATIONS_FILE: &str = "qualifications.json";

/// The ratified adapter set.
///
/// One entry today. A second provider is spec 008 section 4's out of scope, and
/// adding one here without a spec that names it would be this binary ratifying
/// an adapter, which `AGENTS.md` makes the owner's act.
pub fn declarations() -> Vec<Declaration> {
    vec![provider::environment::declaration()]
}

/// The selected adapter's capability declaration (spec 047 section 3.1).
///
/// Launch and witness decisions read its fields; none asks which adapter it
/// is (section 3.2).
pub fn capabilities() -> statecraft_adapter::capabilities::AdapterCapabilities {
    provider::declared()
}

/// The ratified adapter set as it applies to one target.
///
/// Spec 030 section 3.2: the adapter's pointer is the last link of the delivery
/// chain, so it is declared only where it is needed. It is left out when
/// another link already reaches the managed instructions under the harness's
/// documented load rule, evaluated as if the pointer path were absent, and the
/// manifest records no pointer this adapter wrote. A recorded pointer stays
/// declared, so convergence rewrites it rather than orphaning it (section 3.3).
pub fn declarations_for(root: &Path) -> Vec<Declaration> {
    vec![provider::environment::declaration_for(needs_pointer(root))]
}

/// Whether the Claude Code pointer is needed in this target.
fn needs_pointer(root: &Path) -> bool {
    use provider::environment::{HARNESS, POINTER};
    use statecraft_environment::manifest::{Class, Manifest, SourceKind};
    use statecraft_home::delivery;

    // An unreadable manifest is the verb's to report; here it only means no
    // pointer is known to be recorded, which keeps the pointer declared.
    let recorded = match Manifest::read(root) {
        Ok(Some(m)) => m.entry(POINTER).is_some_and(|e| {
            e.class == Class::Managed
                && e.source.kind == SourceKind::Adapter
                && e.source.identity == HARNESS
        }),
        Ok(None) => false,
        Err(_) => return true,
    };
    if recorded {
        return true;
    }
    let Some(mut rule) = delivery::load_rules()
        .into_iter()
        .find(|r| r.harness == HARNESS)
    else {
        return true;
    };
    rule.entries.retain(|e| e != POINTER);
    !delivery::evaluate(root, &rule).reached()
}

/// The child environment the adapter's prerequisites are probed against.
///
/// **Constructed, not filtered** (spec 004 section 3.6): the child gets exactly
/// what the blueprint allows. Everything else in this process's environment is
/// dropped, including the credential paths spec 004 section 3.6 refuses to place
/// in a child at all, and including `HOME`.
///
/// Two names are allowed, and each is a prerequisite spec 004 section 3.15 names:
///
/// - `PATH`, because an adapter that cannot resolve its own executable has
///   nothing to probe.
/// - `USER`, because spec 004 section 3.14's credential path runs through the
///   operating-system keychain and the lookup is keyed by the account name.
///   Measured: `PATH` alone terminates the provider with section 3.5's
///   `api_error` shape, reading `Not logged in`. This is not a credential and
///   carries none; it is the name under which the operating system answers one.
pub fn child_environment() -> ChildEnvironment {
    child_environment_with(&[], None)
}

/// The same constructed environment, plus the names a run's attempt binding
/// carries (spec 002 section 3.31 rule 17, spec 004 section 5 of 2026-09-22).
/// The names and values are the library's; this only places them.
///
/// **The two command inputs are independent** (spec 004 section 3.17 rule 6).
/// With a `coverage`, the posture's commands are its allowance (the adapter's
/// own plus the committed declaration's) and the check suite's are the
/// programs `spec-spine verify <spec> --plan --json` named, each read by its
/// own path in [`crate::coverage`]. Without one (the environment verbs, which
/// run no suite), the posture declares the adapter's own commands and no suite
/// is compared: nothing here supplies the allowance as the requirement, which
/// is the binding that made section 3.5 row 8's refusal unable to fire.
pub fn child_environment_with(
    binding: &[(String, String)],
    coverage: Option<&Coverage>,
) -> ChildEnvironment {
    let manifest = provider::manifest();
    let mut blueprint = Blueprint::empty();
    for (name, value) in binding {
        blueprint = blueprint.allowing(name, value);
    }
    if let Ok(path) = std::env::var("PATH") {
        blueprint = blueprint.allowing("PATH", &path);
    }
    if let Ok(user) = std::env::var("USER") {
        blueprint = blueprint.allowing("USER", &user);
    }
    let (allowed, required): (Vec<String>, Vec<String>) = match coverage {
        Some(c) => (
            c.allowance.iter().map(|e| e.program.clone()).collect(),
            c.required_programs(),
        ),
        None => (manifest.requires_commands.clone(), Vec::new()),
    };
    for command in &allowed {
        blueprint = blueprint.needing_command(command);
    }
    construct(&blueprint, &CheckSuiteCommands(required))
}

/// Every qualification record recorded under the product home.
pub fn records(home: &Path) -> Vec<PairedRecord> {
    let path = home.join(QUALIFICATIONS_FILE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// The harness probe the environment operations are given.
///
/// Built from the constructed child environment, so "is the provider resolvable"
/// is asked of what the child would actually get and not of this process.
pub fn probe(home: &Path, target: &Path) -> Result<provider::ConstructedEnvironmentProbe, String> {
    probe_reporting_version(home, target).map(|result| result.0)
}

/// Observe one version in a disposable workspace under an admitted policy.
/// Missing providers remain a prerequisite finding; unavailable confinement
/// refuses the observation instead of running a provider outside the boundary.
pub fn probe_reporting_version(
    home: &Path,
    target: &Path,
) -> Result<(provider::ConstructedEnvironmentProbe, Option<String>), String> {
    let environment = child_environment();
    let probe =
        provider::ConstructedEnvironmentProbe::from_child_environment(&environment.variables);
    let Some(program) = probe.resolved_executable() else {
        return Ok((probe.with_records(records(home)), None));
    };
    let workspace = tempfile::tempdir().map_err(|error| error.to_string())?;
    let exchange_parent = home.join("exchange");
    std::fs::create_dir_all(&exchange_parent).map_err(|error| error.to_string())?;
    let exchange = tempfile::Builder::new()
        .prefix("version-")
        .tempdir_in(&exchange_parent)
        .map_err(|error| error.to_string())?;
    let executable =
        statecraft_adapter::boundary::own_program().map_err(|error| error.to_string())?;
    let admission = statecraft_home::confinement::admit(
        statecraft_home::confinement::Roots {
            home,
            target,
            workspace: workspace.path(),
            exchange: exchange.path(),
            records: &home.join("records"),
            gate: None,
            questions: None,
            git_writes: Vec::new(),
            provider: true,
            authenticated: false,
            credential: None,
            witness: false,
        },
        &executable,
        environment
            .variables
            .get("PATH")
            .map(String::as_str)
            .unwrap_or(""),
    )?;
    let mut variables = environment.variables;
    variables.extend(admission.variables.clone());
    let program = admission
        .boundary
        .resolve(
            &program,
            variables.get("PATH").map(String::as_str).unwrap_or(""),
        )
        .map_err(|error| error.to_string())?;
    let (probe, version) = probe_confined(home, &program, workspace.path(), &variables, &admission);
    match version {
        Ok(version) => Ok((probe, version)),
        Err(NoAnswer::NotStarted(why)) => Err(why),
        // The environment operations compare a version and start no session,
        // so an answer that failed is no version to them.
        Err(NoAnswer::Ended(_)) => Ok((probe, None)),
    }
}

/// Why the confined version query gave no answer to read (spec 147 section
/// 3.2). Either way the provider does not start inside the boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// No process was started.
    NotStarted(String),
    /// It started and did not exit 0 by itself.
    Ended(String),
}

impl NoAnswer {
    /// Why, in one line.
    pub fn why(&self) -> &str {
        match self {
            NoAnswer::NotStarted(why) | NoAnswer::Ended(why) => why,
        }
    }
}

/// What the run-path section says of the version query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionQuery {
    /// It exited 0, and named this version or none.
    Answered(Option<String>),
    /// The provider could not be started inside the boundary, and why.
    Refused(String),
    /// It was not asked, and why.
    NotAsked(String),
}

/// What `doctor`'s run-path section reads of the adapter and the boundary
/// (spec 094 section 3.5), from one confined version observation.
pub struct RunPathProbe {
    /// The harness probe the environment operations are given: the
    /// constructed `PATH`, the records on hand and the observed version.
    pub probe: provider::ConstructedEnvironmentProbe,
    /// Where the adapter's executable resolves on the constructed `PATH`.
    pub executable: Option<std::path::PathBuf>,
    /// The boundary self-test's verdict: the admission [`probe_reporting_version`]
    /// makes runs it before any version query, and here it is made whether
    /// or not an executable resolves.
    pub self_test: Result<(), String>,
    /// The version query.
    pub version: VersionQuery,
}

/// [`probe_reporting_version`] for `doctor`, keeping the self-test's verdict
/// and the version query's apart, and refusing neither: each is one fact of
/// the run-path section, and a failed self-test is that fact's `refused`.
pub fn run_path(home: &Path, target: &Path) -> RunPathProbe {
    let environment = child_environment();
    let unprobed =
        provider::ConstructedEnvironmentProbe::from_child_environment(&environment.variables)
            .with_records(records(home));
    let executable = unprobed.resolved_executable();
    let path = environment
        .variables
        .get("PATH")
        .cloned()
        .unwrap_or_default();
    let admitted = (|| {
        let workspace = tempfile::tempdir().map_err(|error| error.to_string())?;
        let exchange_parent = home.join("exchange");
        std::fs::create_dir_all(&exchange_parent).map_err(|error| error.to_string())?;
        let exchange = tempfile::Builder::new()
            .prefix("version-")
            .tempdir_in(&exchange_parent)
            .map_err(|error| error.to_string())?;
        let probe_executable =
            statecraft_adapter::boundary::own_program().map_err(|error| error.to_string())?;
        let admission = statecraft_home::confinement::admit(
            statecraft_home::confinement::Roots {
                home,
                target,
                workspace: workspace.path(),
                exchange: exchange.path(),
                records: &home.join("records"),
                gate: None,
                questions: None,
                git_writes: Vec::new(),
                provider: true,
                authenticated: false,
                credential: None,
                witness: false,
            },
            &probe_executable,
            &path,
        )?;
        Ok::<_, String>((workspace, exchange, admission))
    })();
    let (workspace, _exchange, admission) = match admitted {
        Ok(admitted) => admitted,
        Err(why) => {
            return RunPathProbe {
                probe: unprobed,
                executable,
                self_test: Err(why),
                version: VersionQuery::NotAsked(
                    "the boundary was not admitted, so the version was not asked".into(),
                ),
            };
        }
    };
    let Some(program) = executable.clone() else {
        return RunPathProbe {
            probe: unprobed,
            executable,
            self_test: Ok(()),
            version: VersionQuery::NotAsked(
                "no executable resolves on the constructed PATH".into(),
            ),
        };
    };
    let mut variables = environment.variables;
    variables.extend(admission.variables.clone());
    let observed = admission
        .boundary
        .resolve(
            &program,
            variables.get("PATH").map(String::as_str).unwrap_or(""),
        )
        .map_err(|error| error.to_string())
        .map(|program| probe_confined(home, &program, workspace.path(), &variables, &admission));
    let (probe, version) = match observed {
        Ok((probe, Ok(version))) => (probe, VersionQuery::Answered(version)),
        Ok((probe, Err(no))) => (probe, VersionQuery::Refused(no.why().to_string())),
        Err(why) => (unprobed, VersionQuery::NotAsked(why)),
    };
    RunPathProbe {
        probe,
        executable,
        self_test: Ok(()),
        version,
    }
}

/// The pins a first `env apply` records in the manifest.
///
/// Spec 002 section 3.4 makes the manifest carry the product version, the
/// spec-spine pin and each adapter's version. The product's is this build's;
/// each adapter's is its own declaration's. spec-spine's is the pin the
/// repository **declares** in its `spec-spine.toml`, or `unpinned`, and never
/// the version found on `PATH`, which is an observation that `doctor` compares
/// against it (spec 002 section 5, 2026-09-24, provenance item 4). The linked
/// producer is this build's, fixed from the lock file (item 3).
pub fn pins(root: &std::path::Path) -> statecraft_environment::manifest::Pins {
    statecraft_environment::manifest::Pins {
        product: env!("CARGO_PKG_VERSION").to_string(),
        spec_spine: statecraft_environment::manifest::declared_pin(root),
        adapters: declarations()
            .iter()
            .map(|d| (d.name.clone(), d.version.clone()))
            .collect(),
        producer: Some(statecraft_home::producer::linked()),
    }
}

/// What is true right now in `root`, for `doctor` to compare the pins
/// against.
///
/// The spec-spine version is the one the target's resolved judge reported
/// (spec 029 section 3.3), never a separate `PATH` probe. `None` when nothing
/// was selected or it did not answer, which `doctor` reports rather than
/// filling in: a pin compared against an invented version is worse than a pin
/// compared against nothing.
pub fn observed(root: &Path) -> statecraft_environment::doctor::Observed {
    statecraft_environment::doctor::Observed {
        product: Some(env!("CARGO_PKG_VERSION").to_string()),
        spec_spine: crate::judge::observed_version(root),
    }
}

/// How long the version query may take.
const VERSION_SECONDS: u64 = 10;

/// The longest first line of an error output that is quoted, in characters.
const QUOTED: usize = 300;

/// Observe the provider version under the exact admitted launch policy, or
/// say how the query ended when it did not exit 0 by itself.
pub fn probe_confined(
    home: &Path,
    program: &Path,
    workspace: &Path,
    variables: &std::collections::BTreeMap<String, String>,
    admission: &statecraft_home::confinement::Admission,
) -> (
    provider::ConstructedEnvironmentProbe,
    Result<Option<String>, NoAnswer>,
) {
    let probe = provider::ConstructedEnvironmentProbe::from_child_environment(variables)
        .with_records(records(home));
    let observed = statecraft_adapter::supervisor::capture_confined(
        program,
        &["--version"],
        workspace,
        variables,
        b"",
        std::time::Duration::from_secs(VERSION_SECONDS),
        &admission.boundary,
    )
    .map_err(|error| {
        NoAnswer::NotStarted(format!(
            "{} boundary version-launch: {error}",
            std::env::consts::OS
        ))
    })
    .and_then(|output| match unfinished(&output) {
        Some(how) => Err(NoAnswer::Ended(format!(
            "`{} --version` inside the boundary {how}",
            program.display()
        ))),
        None => Ok(statecraft_home::capture::version_of(
            &String::from_utf8_lossy(&output.stdout),
        )),
    });
    match &observed {
        Ok(Some(version)) => (probe.observing_provider_version(version), observed),
        _ => (probe, observed),
    }
}

/// How a query that did not exit 0 by itself ended, with the first line of
/// its error output; `None` for one that did.
fn unfinished(output: &statecraft_adapter::supervisor::Captured) -> Option<String> {
    let how = if output.timed_out {
        format!("did not end within {VERSION_SECONDS} seconds")
    } else if let Some(left) = &output.surviving_processes {
        format!("left a process running: {left}")
    } else {
        match (output.code, output.signal) {
            (Some(0), _) => return None,
            (Some(code), _) => format!("exited {code}"),
            (None, Some(signal)) => format!("was ended by signal {signal}"),
            (None, None) => "ended without an exit status".to_string(),
        }
    };
    let said: String = String::from_utf8_lossy(&output.stderr)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(QUOTED)
        .collect();
    Some(if said.is_empty() {
        how
    } else {
        format!("{how}: {said}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configured_set_is_the_one_adapter_spec_008_ratifies() {
        let set = declarations();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].harness, provider::environment::HARNESS);
    }

    // Spec 047: the selected adapter fits every launch `run` can ask for,
    // through the same code the seam's fixture adapter is refused by, so
    // declaring today's behaviour changes no run.
    #[test]
    fn the_selected_adapter_fits_every_launch_it_ran_before() {
        use statecraft_adapter::capabilities::{Needs, fit};
        use statecraft_adapter::witness::posture::Requirement;
        for (requested, required) in [(false, false), (true, false), (true, true)] {
            for managed in [false, true] {
                let witness = Requirement {
                    requested,
                    required,
                };
                let fitted = fit(&capabilities(), &Needs::launch(witness, managed));
                assert!(!fitted.refuses(), "{fitted:?}");
                assert!(fitted.degraded.is_empty(), "{fitted:?}");
                assert_eq!(fitted.witness_requirement(witness), witness);
            }
        }
    }

    #[test]
    fn the_child_environment_is_constructed_and_carries_no_credential() {
        let environment = child_environment();
        for name in statecraft_adapter::environment::WITHHELD_PREFIXES {
            assert!(!environment.variables.contains_key(name));
        }
        // Constructed, so at most the two names the blueprint allowed, and
        // nothing this process happens to be carrying beside them.
        assert!(environment.variables.len() <= 2);
        for name in environment.variables.keys() {
            assert!(name == "PATH" || name == "USER", "unexpected name {name}");
        }
        // Spec 004 section 3.14: the home directory is not among them, so the
        // keychain is reached by the account name and not by a home path.
        assert!(!environment.variables.contains_key("HOME"));
    }

    fn coverage(declared: &[&str], suite: &[&str]) -> Coverage {
        use statecraft_adapter::coverage::{Allowance, Declared, SuitePlan};
        let declared = if declared.is_empty() {
            Declared::Absent
        } else {
            Declared::Commands(declared.iter().map(|c| (*c).to_string()).collect())
        };
        let allowance = Allowance::new(
            &provider::manifest().requires_commands,
            &declared,
            Some("d".into()),
        );
        let plan = SuitePlan {
            spec_id: "fixture".into(),
            commands: suite.iter().map(|c| (*c).to_string()).collect(),
            skipped: vec![],
            acceptance_from: None,
        };
        Coverage::compare("fixture", None, &plan, "p".into(), &allowance, "a".into())
    }

    #[test]
    fn the_suite_is_not_the_allowance_so_an_environment_can_be_refused() {
        // Spec 004 section 3.17 rule 6: the requirement comes from the suite
        // plan, the allowance from the adapter and the declaration. A suite
        // naming `cargo` against an allowance without it is refused here too.
        let refused = child_environment_with(&[], Some(&coverage(&[], &["cargo test"])));
        match refused.state {
            statecraft_adapter::EnvironmentState::Refused { reasons } => {
                assert!(reasons.iter().any(|r| r.contains("`cargo`")), "{reasons:?}");
            }
            other => panic!("expected refused, got {other:?}"),
        }
        let applied = child_environment_with(&[], Some(&coverage(&["cargo"], &["cargo test"])));
        assert_eq!(applied.state, statecraft_adapter::EnvironmentState::Applied);
        assert!(applied.commands.contains(&"cargo".to_string()));
        // With no suite (the environment verbs), nothing is compared, and the
        // manifest's commands are the posture's, never also the requirement.
        assert_eq!(
            child_environment().commands,
            provider::manifest().requires_commands
        );
    }

    #[test]
    fn the_account_name_is_carried_with_the_operators_own_value() {
        // Spec 004 section 3.14 measured that the keychain lookup is keyed by the
        // account name, so a placeholder or an empty value is not a substitute.
        let Ok(user) = std::env::var("USER") else {
            return;
        };
        let environment = child_environment();
        assert_eq!(environment.variables.get("USER"), Some(&user));
    }

    #[test]
    fn the_pins_name_every_configured_adapter_and_this_builds_product_version() {
        let root = tempfile::tempdir().unwrap();
        let pins = pins(root.path());
        assert_eq!(pins.product, env!("CARGO_PKG_VERSION"));
        assert_eq!(pins.adapters.len(), declarations().len());
        assert!(pins.adapters.contains_key(provider::environment::HARNESS));
        // No `spec-spine.toml` declares a pin, so the pin says so; whatever
        // `spec-spine` is on `PATH` is not consulted.
        assert_eq!(pins.spec_spine, "unpinned");
        assert_eq!(pins.producer, Some(statecraft_home::producer::linked()));
        std::fs::write(
            root.path().join("spec-spine.toml"),
            "[meta]\nrequired_version = \"=9.8.7\"\n",
        )
        .unwrap();
        assert_eq!(super::pins(root.path()).spec_spine, "9.8.7");
    }

    #[test]
    fn what_is_observed_carries_this_builds_product_version() {
        assert_eq!(
            observed(std::path::Path::new(".")).product.as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn an_absent_qualifications_file_is_no_records_and_not_a_failure() {
        let home = tempfile::tempdir().unwrap();
        assert!(records(home.path()).is_empty());
    }

    #[test]
    fn an_unreadable_qualifications_file_is_no_records_rather_than_a_guess() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(QUALIFICATIONS_FILE), b"{not json").unwrap();
        assert!(records(home.path()).is_empty());
    }

    #[test]
    fn a_recorded_qualification_round_trips_from_the_product_home() {
        let home = tempfile::tempdir().unwrap();
        let record = provider::record("2.1.267", "008.3.9", "2026-09-17T00:00:00Z");
        std::fs::write(
            home.path().join(QUALIFICATIONS_FILE),
            serde_json::to_vec(std::slice::from_ref(&record)).unwrap(),
        )
        .unwrap();
        assert_eq!(records(home.path()), [record]);
    }
}
