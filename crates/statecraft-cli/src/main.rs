//! The `statecraft-cli` executable.
//!
//! Spec 006. This file is deliberately thin: it parses, dispatches to one
//! binding, prints one rendering, and exits with the code that binding chose.
//! Every decision worth testing lives in the library beside it, which is why
//! `tests/` can cover the command surface without spawning a process for the
//! cases that do not need one.

use statecraft_cli::adapters;
use statecraft_cli::bind;
use statecraft_cli::commands::{Invocation, Verb, parse, usage_verb};
use statecraft_cli::exit::Exit;
use statecraft_cli::product_home;
use statecraft_cli::render::{Answer, Format, usage_envelope};
use statecraft_cli::slice;
use statecraft_cli::version;
use statecraft_environment::claimant::{ForeignClaims, UnobservedShadows};
use statecraft_environment::manifest::Manifest;
use statecraft_environment::registry::Registry;
use statecraft_environment::time::SystemClock;
use statecraft_run::policy::NoDeclarationFiled;
use statecraft_run::record::Chain;
use statecraft_run::report::ReportSource;
use std::path::PathBuf;

/// Spec 171: the time since the last input at this host, which macOS gives
/// only through a C call.
#[cfg(unix)]
#[allow(unsafe_code)]
mod host_idle;
/// Spec 176: the signals `host run` answers, and spec 004's an attempt holds,
/// set and sent through C calls.
#[cfg(unix)]
#[allow(unsafe_code)]
mod host_signals;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The boundary self-test re-executes this binary inside the confinement.
    // The probe parses one typed JSON argument, only attempts accesses with the
    // caller's own rights, and reports booleans; a malformed argument exits 3.
    if args.len() == 2 && args[0] == "__boundary_probe" {
        return std::process::ExitCode::from(statecraft_adapter::boundary::probe(&args[1]) as u8);
    }
    // Spec 210 section 3.1: a supervisor starts this binary to end its provider
    // if the supervisor goes first. It reads no record and no credential.
    if let [word, rest @ ..] = &args[..]
        && word == statecraft_adapter::watcher::ARGUMENT
    {
        return std::process::ExitCode::from(statecraft_adapter::watcher::watch(rest) as u8);
    }
    // Spec 194 section 3.4: a tool in a pane starts this binary as its hook.
    #[cfg(unix)]
    if let [word, tool, pane] = &args[..]
        && word == statecraft_cli::pane_hook::WORD
    {
        if let Some(said) = statecraft_cli::pane_hook::answer(tool, pane, std::io::stdin()) {
            println!("{said}");
        }
        return std::process::ExitCode::SUCCESS;
    }
    // Spec 127 section 3.3: every chain this process opens signs its appends
    // with the host key, when one is usable. Nothing is read here; the key is
    // loaded by the first append.
    statecraft_cli::host_key::HostSigner::install_for_process();
    let code = run(&args);
    std::process::ExitCode::from(code as u8)
}

fn run(args: &[String]) -> i32 {
    let invocation = match parse(args) {
        Ok(i) => i,
        Err(e) => {
            // Usage errors go to stderr: a caller piping `--json` into a parser
            // should not have to filter a help text out of its input. Under
            // `--json` the envelope goes to stdout instead (spec 007 section
            // 3.3), naming the attempted operation without its operands.
            if args.iter().any(|a| a == "--json") {
                let verb = usage_verb(args);
                print!("{}", usage_envelope(&verb, &e.describe()));
            } else {
                eprint!("{}", e.describe());
            }
            return Exit::Usage.code();
        }
    };
    // Spec 182 section 3.2: what a verb appended to a repository's chain is
    // sent after its answer is written, and changes neither.
    #[cfg(unix)]
    let watch = appends(invocation.verb)
        .then(|| {
            let path = invocation.rest.iter().find(|a| !a.starts_with("--"))?;
            Some(statecraft_cli::session_events::watch(
                &product_home(),
                &absolute(path),
                &mut std::io::stderr(),
            ))
        })
        .flatten();
    let code = dispatch(&invocation);
    #[cfg(unix)]
    if let Some(watch) = watch {
        use std::io::Write;
        let _ = std::io::stdout().flush();
        watch.send(&mut std::io::stderr());
    }
    code
}

/// Whether a verb can append to the chain of the repository its first operand
/// names.
#[cfg(unix)]
fn appends(verb: Verb) -> bool {
    matches!(
        verb,
        Verb::Run
            | Verb::Accept
            | Verb::LoopRun
            | Verb::ReviewRun
            | Verb::ReviewDecide
            | Verb::ReviewLand
            | Verb::ReviewHold
            | Verb::LandOpen
            | Verb::LandRecord
            | Verb::Halt
            | Verb::Resume
            | Verb::RunOp
            | Verb::RunReconcile
            | Verb::RunAnswer
            | Verb::OverrideRecover
            | Verb::SpecReturn
            | Verb::SpecRatify
            | Verb::InputNote
            | Verb::InputCommand
    )
}

fn dispatch(invocation: &Invocation) -> i32 {
    // Spec 211 section 3.3: answered before anything is read.
    if invocation.verb == Verb::Version {
        let format = if invocation.json {
            Format::Json(invocation.verb)
        } else {
            Format::Human
        };
        return match invocation.rest.first() {
            None => emit(&version::answer(version::built_from()), format),
            Some(extra) => usage(format, format!("`version` takes no operand: `{extra}`")),
        };
    }
    if invocation.verb == Verb::LandWait {
        return statecraft_cli::land::run(&invocation.rest, invocation.json);
    }
    // The landing verbs dispatch before any product home read. Of these, the
    // four write verbs (arm, push, restack, cancel-superseded) check the
    // attempt binding first (R-9); `land status` is a read and does not.
    if matches!(
        invocation.verb,
        Verb::LandArm
            | Verb::LandPush
            | Verb::LandRestack
            | Verb::LandCancelSuperseded
            | Verb::LandStatus
    ) {
        return statecraft_cli::land::act(invocation.verb, &invocation.rest, invocation.json);
    }
    if invocation.verb == Verb::ReviewStatus {
        return statecraft_cli::review::run(&invocation.rest, invocation.json);
    }
    let format = if invocation.json {
        Format::Json(invocation.verb)
    } else {
        Format::Human
    };
    // Spec 082 section 3.9: `land open` publishes, so the attempt binding is
    // checked before any usage or read, as spec 063's landing acts check it.
    if invocation.verb == Verb::LandOpen
        && let Some(answer) = statecraft_cli::delivery::inside_run_attempt()
    {
        return emit(&answer, format);
    }
    // Spec 130 section 3.8: `spec ratify` and `land ratify` read the attempt
    // binding before any other read or write, usage included.
    if matches!(invocation.verb, Verb::SpecRatify | Verb::LandRatify)
        && let Some(answer) =
            statecraft_cli::spec_ratify::inside_run_attempt(invocation.verb.spelling())
    {
        return emit(&answer, format);
    }

    // Spec 194 section 5: a pane is a person's, so a run attempt reaches none.
    // It may read the list.
    #[cfg(unix)]
    if matches!(
        invocation.verb,
        Verb::PaneStart | Verb::PaneAttach | Verb::PaneShow | Verb::PaneStop
    ) && let Some(answer) =
        statecraft_cli::spec_ratify::inside_run_attempt(invocation.verb.spelling())
    {
        return emit(&answer, format);
    }

    if !matches!(invocation.verb, Verb::InitPlan | Verb::InitApply)
        && invocation
            .rest
            .iter()
            .any(|a| a == "--spine" || a.starts_with("--spine="))
    {
        return usage(
            format,
            "--spine is accepted only by init plan and init apply".into(),
        );
    }
    // Spec 049: the admission dry-run reads two files and writes nothing, so
    // it too is dispatched before the product home is consulted.
    if invocation.verb == Verb::AdmissionDryRun {
        return match statecraft_cli::admission::dry_run(&invocation.rest) {
            Ok(answer) => emit(&answer, format),
            Err(message) => usage(format, message),
        };
    }
    // Spec 172 R-5: `act verify` reads the two files it is given and no state
    // of its own.
    if invocation.verb == Verb::ActVerify {
        return match statecraft_cli::act_verify::execute(&invocation.rest) {
            Ok(answer) => emit(&answer, format),
            Err(message) => usage(format, message),
        };
    }
    // Spec 036: the offline trust verbs read no product home and no
    // registered project, so they are dispatched before either is consulted.
    if matches!(
        invocation.verb,
        Verb::TrustRootGenerate | Verb::TrustIssuerSign | Verb::TrustIssuerVerify
    ) {
        return trust_verb(invocation.verb, &invocation.rest, format);
    }
    // Spec 127: four of the host key verbs read the host directory and no
    // product home; `host key verify` reads a chain and is dispatched below.
    if matches!(
        invocation.verb,
        Verb::HostKeyInit
            | Verb::HostKeyShow
            | Verb::HostKeyRequest
            | Verb::HostKeyRotate
            | Verb::HostCommitKeyInit
            | Verb::HostCommitKeyShow
            | Verb::HostCommitKeyRequest
            | Verb::DelegateIdentityInit
            | Verb::DelegateIdentityShow
            | Verb::DelegateIdentityRemove
    ) {
        return host_key_verb(invocation.verb, &invocation.rest, format);
    }
    // Spec 121 section 3.2: the host's hub login reads the host directory
    // and no product home.
    if matches!(
        invocation.verb,
        Verb::HostLogin
            | Verb::HostLogout
            | Verb::HostStatus
            | Verb::HostNotify
            | Verb::HostRun
            | Verb::HostServiceEnable
            | Verb::HostServiceStatus
            | Verb::HostServiceDisable
    ) {
        return host_mode_verb(invocation.verb, &invocation.rest, format);
    }
    // Spec 052 section 3.4: the golden comparison reads two named
    // directories and nothing else, so it consults no home either.
    if invocation.verb == Verb::ProviderCompare {
        return match statecraft_cli::golden::compare_verb(&invocation.rest) {
            Ok(answer) => emit(&answer, format),
            Err(message) => usage(format, message),
        };
    }
    // Spec 004 section 5, 2026-12-30 and 2026-12-31: what a verb started in a
    // process group of its own, a provider, a suite or a query, is ended before
    // a signal ends the verb. Set for every verb from here, because many start
    // one; no verb above does, and `host run` has its own handler.
    #[cfg(unix)]
    if let Err(e) = host_signals::end_what_was_started() {
        eprintln!("statecraft: signals cannot be handled: {}", e.kind());
        return Exit::Failed.code();
    }
    // Spec 052 section 3.5: the capture spends provider usage, so it runs
    // only when invoked by name; it writes only the directory it is given.
    if invocation.verb == Verb::ProviderCapture {
        return match statecraft_cli::capture::capture_verb(&invocation.rest) {
            Ok(answer) => emit(&answer, format),
            Err(message) => usage(format, message),
        };
    }
    // Spec 091: the qualification record's writer. It reads and writes only
    // the product home's qualification file, never the registry.
    if invocation.verb == Verb::ProviderQualify {
        // The attempt binding is read here, present even when empty, because
        // the comparison's source names no environment API (spec 052 R-3).
        let inside_attempt = ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"]
            .iter()
            .any(|key| std::env::var_os(key).is_some());
        return match statecraft_cli::golden::qualify_verb(
            &invocation.rest,
            &product_home(),
            inside_attempt,
        ) {
            Ok(answer) => emit(&answer, format),
            Err(message) => usage(format, message),
        };
    }
    let home = product_home();
    let mut registry = match Registry::read(&home) {
        Ok(r) => r,
        Err(e) => return fail(&e.to_string(), format),
    };

    match invocation.verb {
        Verb::ProjectRegister => {
            let Some(path) = invocation.rest.first() else {
                return usage(format, "usage: project register <path>".to_string());
            };
            let path = absolute(path);
            // Spec 003 section 5 (2026-09-23): a re-registration keeps the
            // stored spelling, except where the stored spelling has no records
            // and the typed one has, which is the one case where re-storing it
            // points the registration back at its only history. Held under the
            // stored root's lock, so no run appends while the key moves.
            // The lock is taken first and held until the registry is written,
            // and the condition is decided again under it.
            let records = home.join("records");
            let mut held = None;
            let respelled = match registry.get(&path).map(|r| r.root.clone()) {
                Some(stored)
                    if statecraft_run::repository::respell_allowed(&records, &stored, &path) =>
                {
                    held = Some(match statecraft_run::lock::try_acquire(&home, &stored) {
                        Ok(held) => held,
                        Err(e @ statecraft_run::lock::LockError::Busy { .. }) => {
                            return emit(&slice::lock_busy_answer(&e.to_string()), format);
                        }
                        Err(e) => return fail(&e.to_string(), format),
                    });
                    if statecraft_run::repository::respell_allowed(&records, &stored, &path) {
                        if let Err(e) = registry.respell(&path) {
                            return fail(&e.to_string(), format);
                        }
                        Some(stored)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let probe =
                statecraft_home::spec_spine::probe_for(&statecraft_cli::judge::selection(&path));
            match bind::project_register(&mut registry, &path, &probe) {
                Ok(mut answer) => {
                    if let Err(e) = registry.write(&home) {
                        return fail(&e.to_string(), format);
                    }
                    drop(held);
                    if let Some(stored) = respelled {
                        answer.summary.push_str(&format!(
                            "\nre-stored from {} as {}: the records filed under this spelling \
                             are read again, and the previous spelling had none\n",
                            stored.display(),
                            path.display()
                        ));
                    }
                    emit(&answer, format)
                }
                Err(answer) => emit(&answer, format),
            }
        }
        Verb::ProjectSpecs => {
            const USAGE: &str = "usage: project specs <path> [--against <full commit id>] [--json]";
            let rest: Vec<&str> = invocation.rest.iter().map(String::as_str).collect();
            let (path, against) = match rest[..] {
                [path] => (path, None),
                [path, "--against", commit] if statecraft_cli::project_specs::is_commit(commit) => {
                    (path, Some(commit))
                }
                _ => return usage(format, USAGE.into()),
            };
            let root = match registered(&registry, &absolute(path)) {
                Ok(root) => root,
                Err(answer) => return emit(&answer, format),
            };
            emit(
                &statecraft_cli::project_specs::answer(&root, against),
                format,
            )
        }
        Verb::ProjectList => emit(&bind::project_list(&registry), format),
        Verb::ProjectArm | Verb::ProjectDisarm => {
            let Some(path) = invocation.rest.first() else {
                return usage(
                    format,
                    format!("usage: {} <path>", invocation.verb.spelling()),
                );
            };
            let armed = invocation.verb == Verb::ProjectArm;
            match bind::project_set_armed(&mut registry, &absolute(path), armed) {
                Ok(answer) => {
                    if let Err(e) = registry.write(&home) {
                        return fail(&e.to_string(), format);
                    }
                    emit(&answer, format)
                }
                Err(answer) => emit(&answer, format),
            }
        }
        // The environment verbs have a configured adapter set as of spec 008,
        // which ratified the first provider adapter. Until then they refused
        // for want of one, and the refusal was correct rather than a stub: the
        // reason it stated is what spec 008 falsified, so the binding changed
        // in the same change.
        Verb::EnvPlan | Verb::EnvApply | Verb::EnvUpgrade | Verb::EnvRemove | Verb::Doctor => {
            let Some(path) = invocation.rest.first() else {
                return usage(
                    format,
                    format!("usage: {} <path>", invocation.verb.spelling()),
                );
            };
            let root = absolute(path);
            // Every environment verb needs a registered target. A precondition,
            // so a refusal (2) naming the path, which is spec 006 section 3.7.
            if registry.get(&root).is_none() {
                return emit(&bind::unregistered_answer(&root), format);
            }
            // Spec 002 section 3.4: a drifted managed file is replaced only
            // when the operator names it, so `--replace` is parsed strictly and
            // only where a verb can carry it.
            let consenting = matches!(invocation.verb, Verb::EnvApply | Verb::EnvUpgrade);
            // `doctor --remote [--head <sha>]` (spec 002 section 5, 2026-09-24,
            // the setup-profile entry): a read-only verification against the
            // host, asked for explicitly and never performed otherwise.
            let (remote, rest) = if invocation.verb == Verb::Doctor {
                match bind::remote_arguments(&invocation.rest[1..]) {
                    Ok(split) => split,
                    Err(detail) => {
                        return usage(format, format!("usage: {detail}"));
                    }
                }
            } else {
                (None, invocation.rest[1..].to_vec())
            };
            // Spec 143 section 3.4: `env upgrade <path> --plan <identity>`
            // applies the profile upgrade the operator reviewed. Only that
            // verb takes it.
            let (upgrade_plan, rest) = if invocation.verb == Verb::EnvUpgrade {
                match bind::upgrade_plan_argument(&rest) {
                    Ok(split) => split,
                    Err(detail) => {
                        return usage(format, format!("usage: {detail}"));
                    }
                }
            } else {
                (None, rest)
            };
            let named = match bind::replace_arguments(consenting, &rest) {
                Ok(named) => named,
                Err(detail) => {
                    return usage(format, format!("usage: {detail}"));
                }
            };
            if !named.is_empty() && matches!(invocation.verb, Verb::EnvRemove | Verb::Doctor) {
                return usage(
                    format,
                    format!(
                        "usage: {} does not take --replace; name a path to `env plan`, then consent to it with `env apply`",
                        invocation.verb.spelling()
                    ),
                );
            }
            environment_verb(
                invocation.verb,
                &root,
                &home,
                &named,
                remote,
                upgrade_plan.as_deref(),
                format,
            )
        }
        // Spec 082: the local review verbs, each a callable operation that
        // resolves its own registration.
        Verb::ReviewShow
        | Verb::ReviewDecide
        | Verb::ReviewLand
        | Verb::ReviewHold
        | Verb::LandOpen
        | Verb::LandRecord => {
            review_verb(invocation.verb, &home, &registry, &invocation.rest, format)
        }
        // Spec 125 section 3.3: every run's review summary. Writes nothing.
        Verb::ReviewList => {
            let [path] = invocation.rest.as_slice() else {
                return usage(format, "usage: review list <path>".to_string());
            };
            let clock = statecraft_cli::application::process_clock();
            let ctx = statecraft_cli::application::Context {
                home: &home,
                registry: &registry,
                clock: clock.as_ref(),
            };
            emit(
                &statecraft_cli::decision::list(&ctx, &absolute(path)),
                format,
            )
        }
        // Spec 083 section 3.1: the fold of the loop records. Writes nothing.
        Verb::LoopShow => {
            let [path] = invocation.rest.as_slice() else {
                return usage(format, "usage: loop show <path>".to_string());
            };
            let clock = statecraft_cli::application::process_clock();
            let ctx = statecraft_cli::application::Context {
                home: &home,
                registry: &registry,
                clock: clock.as_ref(),
            };
            emit(&statecraft_cli::loops::show(&ctx, &absolute(path)), format)
        }
        // Spec 083 sections 3.1 to 3.13: admission, then the driver over the
        // verbs' own entry points until a stop.
        Verb::LoopRun => match statecraft_cli::loop_run::parse(&invocation.rest, absolute) {
            Ok(operands) => {
                let clock = statecraft_cli::application::process_clock();
                let ctx = statecraft_cli::application::Context {
                    home: &home,
                    registry: &registry,
                    clock: clock.as_ref(),
                };
                // Spec 097 section 3.2: the spans the invocation closed are
                // sent once, after its answer.
                let watch = statecraft_cli::trace::watch_typed(
                    &home,
                    &registry,
                    &operands.path,
                    &mut std::io::stderr(),
                );
                let code = emit(&statecraft_cli::loop_run::run(&ctx, &operands), format);
                watch.send(&mut std::io::stderr());
                code
            }
            Err(detail) => usage(format, detail),
        },
        Verb::ReviewRun => match statecraft_cli::judging::parse(&invocation.rest, absolute) {
            Ok(operands) => {
                let clock = statecraft_cli::application::process_clock();
                let ctx = statecraft_cli::application::Context {
                    home: &home,
                    registry: &registry,
                    clock: clock.as_ref(),
                };
                // Spec 097 section 3.2: the judge spans the verdicts close are
                // sent once, after the answer.
                let watch = statecraft_cli::trace::watch_typed(
                    &home,
                    &registry,
                    &operands.path,
                    &mut std::io::stderr(),
                );
                let code = emit(&statecraft_cli::judging::run(&ctx, &operands), format);
                watch.send(&mut std::io::stderr());
                code
            }
            Err(detail) => usage(format, detail),
        },
        // Spec 006's edges: the verbs 003, 004 and 005 name, bound here for the
        // first time. Same precondition as the environment verbs, for the same
        // reason: this product works in registered targets.
        Verb::WorkList
        | Verb::WorkShow
        | Verb::Run
        | Verb::RunList
        | Verb::RunSupervision
        | Verb::RunShow
        | Verb::Accept => {
            let Some(path) = invocation.rest.first() else {
                return usage(
                    format,
                    format!(
                        "usage: {} <path>{}",
                        invocation.verb.spelling(),
                        argument_hint(invocation.verb)
                    ),
                );
            };
            // Spec 040: `accept` is a callable operation that resolves its
            // own registration; the adapter only parses and renders.
            if invocation.verb == Verb::Accept {
                return accept_verb(
                    &absolute(path),
                    &home,
                    &registry,
                    &invocation.rest[1..],
                    format,
                );
            }
            if invocation.verb == Verb::Run {
                return run_verb(
                    &absolute(path),
                    &home,
                    &registry,
                    &invocation.rest[1..],
                    format,
                );
            }
            let root = match registered(&registry, &absolute(path)) {
                Ok(root) => root,
                Err(answer) => return emit(&answer, format),
            };
            slice_verb(invocation.verb, &root, &home, &invocation.rest[1..], format)
        }
        // Spec 010's verbs. Three of them take no path at all: the `home`
        // verbs are about the product's own home and not about a target, and
        // requiring one would be requiring a project in order to look at the
        // environment that exists before any project does.
        // `session payload` joins them for the same reason (spec 006 section
        // 3.11.1): the payload is a property of this build, and requiring a
        // project in order to print it would be requiring a target in order to
        // read a constant.
        Verb::HomeShow | Verb::HomePlan | Verb::HomeApply | Verb::SessionPayload => {
            manage_verb(invocation.verb, &invocation.rest, None, &home, format)
        }
        // The rest take a path, and deliberately NOT a registered one:
        // `init apply` is what makes a project registrable, so a registration
        // precondition here would be the bootstrap cycle spec 002 section 3.17
        // avoids by ordering.
        Verb::InitPlan
        | Verb::InitApply
        | Verb::MigratePlan
        | Verb::MigrateApply
        | Verb::ProjectEnroll
        | Verb::ProjectUnenroll
        | Verb::ConfigShow
        | Verb::ApprovalGrant
        | Verb::ApprovalShow
        | Verb::HarnessShow
        | Verb::HarnessUpgrade
        | Verb::StartupRecord
        | Verb::StartupCapture
        | Verb::StartupQualify => {
            let Some(path) = invocation.rest.first() else {
                return usage(
                    format,
                    format!(
                        "usage: {}{}",
                        invocation.verb.spelling(),
                        statecraft_cli::manage::usage(invocation.verb)
                    ),
                );
            };
            let root = absolute(path);
            manage_verb(
                invocation.verb,
                &invocation.rest[1..],
                Some(&root),
                &home,
                format,
            )
        }
        // Spec 006 section 3.11.4. The trial drives a session, so it has
        // `run`'s preconditions: a registered and armed target.
        Verb::StartupTrial => {
            let Some(path) = invocation.rest.first() else {
                return usage(
                    format,
                    format!(
                        "usage: startup trial{}",
                        statecraft_cli::manage::usage(invocation.verb)
                    ),
                );
            };
            trial_verb(
                &absolute(path),
                &home,
                &registry,
                &invocation.rest[1..],
                format,
            )
        }
        // Spec 006 section 3.11.3. A read: the run record says which attempts
        // exist and how they ended, and the library judges their startup
        // records. Registration is not required, as for the other `startup`
        // verbs; a manifest is, and the library refuses without one.
        Verb::StartupShow => {
            let (Some(path), Some(run_id)) = (invocation.rest.first(), invocation.rest.get(1))
            else {
                return usage(
                    format,
                    format!(
                        "usage: startup show{}",
                        statecraft_cli::manage::usage(invocation.verb)
                    ),
                );
            };
            let (mut attempt, mut output) = (None, false);
            for flag in invocation.rest.get(2..).unwrap_or_default().chunks(2) {
                match flag {
                    [flag, n] if flag == "--attempt" && attempt.is_none() => {
                        attempt = n.parse::<u32>().ok().filter(|n| *n > 0);
                        if attempt.is_some() {
                            continue;
                        }
                    }
                    [flag, stream] if flag == "--output" && stream == "stderr" && !output => {
                        output = true;
                        continue;
                    }
                    _ => {}
                }
                return usage(
                    format,
                    format!(
                        "usage: startup show{}",
                        statecraft_cli::manage::usage(invocation.verb)
                    ),
                );
            }
            // Not a registration precondition, as above; but where the path
            // is registered, its records are filed under the stored root.
            let root = match stored_or_typed(&registry, &absolute(path)) {
                Ok(root) => root,
                Err(answer) => return emit(&answer, format),
            };
            let facts = match Chain::open(&home, &root) {
                Ok((chain, _)) => statecraft_run::session::runs(&chain)
                    .into_iter()
                    .find(|r| r.id == *run_id)
                    .map(|r| {
                        r.attempts
                            .iter()
                            .map(|a| statecraft_home::launch::AttemptFact {
                                number: a.number,
                                outcome: a.outcome.map(|o| o.word().to_string()),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                Err(e) => return fail(&e.to_string(), format),
            };
            let shown = statecraft_cli::manage::execute(
                &home,
                statecraft_home::service::Operation::StartupShow {
                    root,
                    run_id: run_id.clone(),
                    attempt,
                    facts,
                },
            );
            if output {
                let json = matches!(format, Format::Json(_));
                return emit(&statecraft_cli::manage::error_tail(shown, json), format);
            }
            emit(&shown, format)
        }
        // Spec 006 section 3.11.5: the readiness override of 003 section
        // 3.1.4. A registered target, as for the work verbs; the journal is
        // the product's own state, so arming is not required to change it.
        Verb::OverrideGrant | Verb::OverrideRevoke | Verb::OverrideShow => {
            let show_usage = || {
                usage(
                    format,
                    format!(
                        "usage: {} <path>{}",
                        invocation.verb.spelling(),
                        if invocation.verb == Verb::OverrideShow {
                            ""
                        } else {
                            " <spec-id> <operator> <reason...>"
                        }
                    ),
                )
            };
            let Some(path) = invocation.rest.first() else {
                return show_usage();
            };
            let root = match registered(&registry, &absolute(path)) {
                Ok(root) => root,
                Err(answer) => return emit(&answer, format),
            };
            if invocation.verb == Verb::OverrideShow {
                if invocation.rest.len() != 1 {
                    return show_usage();
                }
                return match statecraft_run::overrides::read(&home, &root) {
                    Ok(journal) => emit(
                        &slice::override_show_answer(&root.display().to_string(), &journal),
                        format,
                    ),
                    Err(e) => emit(&slice::journal_error_answer(&e), format),
                };
            }
            let (Some(spec_id), Some(operator)) = (invocation.rest.get(1), invocation.rest.get(2))
            else {
                return show_usage();
            };
            let reason = invocation.rest.get(3..).unwrap_or_default().join(" ");
            let at = statecraft_environment::time::rfc3339_utc(
                statecraft_environment::time::Clock::now_unix(&SystemClock),
            );
            let request = statecraft_run::overrides::Request {
                home: &home,
                target: &root,
                spec_id,
                operator,
                reason: &reason,
                at: &at,
            };
            if invocation.verb == Verb::OverrideRevoke {
                return emit(
                    &slice::override_change_answer(
                        "revoked",
                        statecraft_run::overrides::revoke(&request),
                    ),
                    format,
                );
            }
            // Rule 1: the spec id must be one the corpus report names. The
            // report is spec-spine's, read the way `work list` reads it.
            let known = match statecraft_cli::judge::report_source(&root)
                .and_then(|cli| cli.corpus_report(&root))
            {
                Ok(report) => report.lifecycle_of(spec_id).is_some(),
                Err(e) => return emit(&slice::report_error_answer(&e), format),
            };
            emit(
                &slice::override_change_answer(
                    "granted",
                    statecraft_run::overrides::grant(&request, known),
                ),
                format,
            )
        }
        // Spec 006 section 3.11.8: the recovery of 003 section 3.1.5.
        Verb::OverrideRecover => recover_verb(&invocation.rest, &registry, &home, format),
        // Spec 006 section 3.11.6: the reconciliation of 003 section 3.6.1.
        Verb::RunReconcile => reconcile_verb(&invocation.rest, &registry, &home, format),
        // Spec 048: the typed run operations, their lease and their cursor,
        // each a binding on its application operation.
        Verb::RunLease | Verb::RunOp | Verb::RunEvents => {
            run_operation_verb(invocation.verb, &invocation.rest, &registry, &home, format)
        }
        // Spec 050: the local halt record. A registered target, as for the
        // override verbs; the record is the product's own state, so arming is
        // not required to halt or resume it.
        Verb::Halt | Verb::Resume => {
            halt_verb(invocation.verb, &invocation.rest, &registry, &home, format)
        }
        // Spec 053: operator input to a live attempt, through spec 040's
        // callable operation. The CLI's operator is the local user, so no
        // control grant is asked of it.
        Verb::InputNote | Verb::InputCommand => {
            input_verb(invocation.verb, &invocation.rest, &registry, &home, format)
        }
        // Spec 080 section 3.5: an operator's answer to a held call, through
        // spec 040's callable operation. The CLI's operator is the local
        // user, so no control grant is asked of it.
        Verb::RunAnswer => answer_verb(&invocation.rest, &registry, &home, format),
        // Spec 194: a tool in the person's own terminal session.
        Verb::PaneStart | Verb::PaneList | Verb::PaneAttach | Verb::PaneShow | Verb::PaneStop => {
            pane_verb(invocation.verb, &invocation.rest, &registry, format)
        }
        // Spec 164: cost and outcome per landed change, read only.
        Verb::RunReport => {
            let operands = match statecraft_cli::run_report::parse(&invocation.rest, absolute) {
                Ok(operands) => operands,
                Err(u) => return usage(format, u.0),
            };
            let clock = statecraft_cli::application::process_clock();
            let ctx = statecraft_cli::application::Context {
                home: &home,
                registry: &registry,
                clock: clock.as_ref(),
            };
            emit(&statecraft_cli::run_report::report(&ctx, &operands), format)
        }
        // Spec 125: the repository's record after a cursor, read only.
        Verb::RecordEvents => record_events_verb(&invocation.rest, &registry, &home, format),
        // Spec 102: one attempt as an ATIF trajectory, to the file named.
        Verb::RunExport => export_verb(&invocation.rest, &registry, &home, format),
        // Spec 131: a draft returned with findings bound to its bytes.
        Verb::SpecReturn => spec_return_verb(&invocation.rest, &registry, &home, format),
        // Spec 130: the owner's ratification of a draft's bytes, recorded.
        Verb::SpecRatify => spec_ratify_verb(&invocation.rest, &registry, &home, format),
        // Spec 130: the record in force, delivered as one pull request.
        Verb::LandRatify => land_ratify_verb(&invocation.rest, &registry, &home, format),
        // Spec 006 section 3.11.7: the transfer verbs of 002 section 3.35. A
        // registered target, as for the environment verbs whose manifest they
        // change; usage is 3, everything else is the library's answer.
        Verb::TransferPlan | Verb::TransferApply | Verb::TransferRevert => {
            let request =
                match statecraft_cli::transfer::parse(invocation.verb, &invocation.rest, |p| {
                    absolute(p)
                }) {
                    Ok(r) => r,
                    Err(why) => {
                        return usage(format, why.to_string());
                    }
                };
            if registry.get(request.root()).is_none() {
                return emit(&bind::unregistered_answer(request.root()), format);
            }
            emit(&statecraft_cli::transfer::execute(&request, &home), format)
        }
        Verb::ReviewStatus
        | Verb::LandWait
        | Verb::LandArm
        | Verb::LandPush
        | Verb::LandRestack
        | Verb::LandCancelSuperseded
        | Verb::LandStatus
        | Verb::Version => {
            unreachable!("dispatched before product home reads")
        }
        // A help request is not an operation, so it consults nothing and
        // changes nothing. Exit 0: the question was asked and answered.
        Verb::Help => {
            print!("{}", statecraft_cli::commands::help_text(&invocation.rest));
            Exit::Ok.code()
        }
        Verb::TrustRootGenerate | Verb::TrustIssuerSign | Verb::TrustIssuerVerify => {
            trust_verb(invocation.verb, &invocation.rest, format)
        }
        Verb::ProviderCompare | Verb::ProviderCapture | Verb::ProviderQualify => {
            unreachable!("dispatched before product home reads")
        }
        Verb::HostKeyInit
        | Verb::HostKeyShow
        | Verb::HostKeyRequest
        | Verb::HostKeyRotate
        | Verb::HostCommitKeyInit
        | Verb::HostCommitKeyShow
        | Verb::HostCommitKeyRequest
        | Verb::DelegateIdentityInit
        | Verb::DelegateIdentityShow
        | Verb::DelegateIdentityRemove => host_key_verb(invocation.verb, &invocation.rest, format),
        // Routed before the product home is opened (spec 121 section 3.2);
        // the arm exists only to keep this match exhaustive, and reaching it
        // would mean that early return was removed.
        Verb::HostLogin
        | Verb::HostLogout
        | Verb::HostStatus
        | Verb::HostNotify
        | Verb::HostRun
        | Verb::HostServiceEnable
        | Verb::HostServiceStatus
        | Verb::HostServiceDisable => {
            unreachable!("host mode verbs are routed before the product home opens")
        }
        // Spec 127 section 3.6: one chain on this host, read under the
        // spelling its records are keyed by.
        Verb::HostKeyVerify => {
            let [path] = invocation.rest.as_slice() else {
                return usage(format, statecraft_cli::host_key::VERIFY_USAGE.to_string());
            };
            let path = absolute(path);
            let target = registry.get(&path).map_or(path.clone(), |r| r.root.clone());
            emit(&statecraft_cli::host_key::verify(&home, &target), format)
        }
        // Dispatched above, before the product home is read (spec 049
        // section 3.3); the match stays exhaustive without a second route.
        Verb::AdmissionDryRun => unreachable!("admission dry-run returns before the home is read"),
        Verb::ActVerify => unreachable!("act verify returns before the home is read"),
        Verb::ProviderAccountAdd
        | Verb::ProviderAccountList
        | Verb::ProviderAccountSet
        | Verb::ProviderAccountRemove
        | Verb::ProviderPoolRule
        | Verb::ProviderTokenSet
        | Verb::ProviderTokenClear
        | Verb::ProviderTokenShow => {
            let outcome = match invocation.verb {
                Verb::ProviderAccountAdd => {
                    statecraft_cli::provider::account_add(&home, &invocation.rest)
                }
                Verb::ProviderAccountList => {
                    statecraft_cli::provider::account_list(&home, &invocation.rest)
                }
                Verb::ProviderAccountSet => {
                    statecraft_cli::provider::account_set(&home, &invocation.rest)
                }
                Verb::ProviderAccountRemove => {
                    statecraft_cli::provider::account_remove(&home, &invocation.rest)
                }
                Verb::ProviderPoolRule => {
                    statecraft_cli::provider::pool_rule(&home, &invocation.rest)
                }
                Verb::ProviderTokenSet => {
                    statecraft_cli::provider::token_set(&home, &invocation.rest)
                }
                Verb::ProviderTokenClear => {
                    statecraft_cli::provider::token_clear(&home, &invocation.rest)
                }
                _ => statecraft_cli::provider::token_show(&home, &invocation.rest),
            };
            match outcome {
                Ok(answer) => emit(&answer, format),
                Err(message) => usage(format, message),
            }
        }
        // Spec 123: the one caller of run-record submission, reached only by
        // the operator's explicit invocation (section 3.1 item 4) or a timer
        // that the person set up (spec 225 section 3.1).
        Verb::HostedSubmitRecords => {
            match statecraft_cli::hosted::submit_records(
                &home,
                &registry,
                &invocation.rest,
                absolute,
            ) {
                Ok(answer) => emit(&answer, format),
                Err(message) => usage(format, message),
            }
        }
        Verb::EventsLogin | Verb::EventsLogout | Verb::EventsShow => {
            events_verb(invocation.verb, &home, &registry, &invocation.rest, format)
        }
        Verb::HostedLogin | Verb::HostedLogout | Verb::HostedSubmit | Verb::HostedDecision => {
            use statecraft_cli::hosted;
            let outcome = match invocation.verb {
                Verb::HostedLogin => hosted::login(&home, &invocation.rest),
                Verb::HostedLogout => hosted::logout(&home, &invocation.rest),
                Verb::HostedSubmit => hosted::submit(&home, &registry, &invocation.rest, absolute),
                _ => hosted::decision(&home, &invocation.rest),
            };
            match outcome {
                Ok(answer) => emit(&answer, format),
                Err(message) => usage(format, message),
            }
        }
        // Spec 027 section 3.9: one library operation each.
        Verb::Observe
        | Verb::ObserveShow
        | Verb::ProposalList
        | Verb::ProposalShow
        | Verb::ProposalDismiss
        | Verb::ProposalAcknowledge
        | Verb::ProposalAdmit => {
            use statecraft_cli::observe as o;
            let clock = statecraft_cli::application::process_clock();
            let (home, registry, rest) = (&home, &registry, &invocation.rest);
            let outcome = match invocation.verb {
                Verb::Observe => o::observe(home, registry, clock.as_ref(), rest),
                Verb::ObserveShow => o::show(home, registry, rest),
                Verb::ProposalList => o::proposal_list(home, registry, rest),
                Verb::ProposalShow => o::proposal_show(home, registry, rest),
                Verb::ProposalDismiss => {
                    o::proposal_close(home, registry, clock.as_ref(), rest, false)
                }
                Verb::ProposalAcknowledge => {
                    o::proposal_close(home, registry, clock.as_ref(), rest, true)
                }
                Verb::ProposalAdmit => o::proposal_admit(home, registry, clock.as_ref(), rest),
                _ => unreachable!("the outer arm admits only the observe and proposal verbs"),
            };
            match outcome {
                Ok(answer) => emit(&answer, format),
                Err(message) => usage(format, message),
            }
        }
    }
}

/// One spec 194 verb: a tool in the person's own `tmux` session.
#[cfg(unix)]
fn pane_verb(verb: Verb, rest: &[String], registry: &Registry, format: Format) -> i32 {
    let project = |path: &str| registered(registry, &absolute(path)).map_err(|a| a.erase());
    let json = matches!(format, Format::Json(_));
    match statecraft_cli::pane::run(verb, rest, json, &project) {
        Ok(answer) => emit(&answer, format),
        Err(message) => usage(format, message),
    }
}

/// `tmux` runs on unix only, so each pane verb refuses elsewhere.
#[cfg(not(unix))]
fn pane_verb(_verb: Verb, _rest: &[String], _registry: &Registry, format: Format) -> i32 {
    emit(&statecraft_cli::host_key::refuse_unsupported(), format)
}

/// One spec 121 or spec 175 host verb, which reads the host directory and no product
/// home.
#[cfg(unix)]
fn host_mode_verb(verb: Verb, rest: &[String], format: Format) -> i32 {
    use statecraft_cli::host_mode;
    let outcome = match verb {
        Verb::HostLogin => host_mode::login(rest, &product_home()),
        Verb::HostLogout => host_mode::logout(rest),
        Verb::HostStatus => host_mode::status(rest),
        Verb::HostNotify => host_mode::notify(rest),
        Verb::HostRun => host_mode::run(
            rest,
            &host_mode::System {
                listen: host_signals::listen,
                terminate: host_signals::terminate,
                idle: host_idle::idle,
            },
        ),
        Verb::HostServiceEnable | Verb::HostServiceStatus | Verb::HostServiceDisable => {
            use statecraft_cli::host_service::{self, Machine};
            let Some(machine) = Machine::this() else {
                return emit(&host_service::refuse_unsupported(), format);
            };
            match verb {
                Verb::HostServiceEnable => host_service::enable(
                    rest,
                    &machine,
                    &mut std::io::stdin().lock(),
                    &mut std::io::stdout().lock(),
                ),
                Verb::HostServiceStatus => host_service::status(rest, &machine),
                _ => host_service::disable(rest, &machine),
            }
        }
        _ => unreachable!("only the spec 121 and 175 host verbs reach here"),
    };
    match outcome {
        Ok(answer) => emit(&answer, format),
        Err(message) => usage(format, message),
    }
}

/// One spec 182 verb: the sign-in for session events, or what would be sent.
#[cfg(unix)]
fn events_verb(
    verb: Verb,
    home: &std::path::Path,
    registry: &Registry,
    rest: &[String],
    format: Format,
) -> i32 {
    use statecraft_cli::session_events;
    let outcome = match verb {
        Verb::EventsLogin => session_events::login(home, rest),
        Verb::EventsLogout => session_events::logout(home, rest),
        _ => session_events::show(home, registry, rest, absolute),
    };
    match outcome {
        Ok(answer) => emit(&answer, format),
        Err(message) => usage(format, message),
    }
}

/// The credential and the log are owner-only files, which only unix provides
/// here, so these verbs refuse elsewhere.
#[cfg(not(unix))]
fn events_verb(
    _verb: Verb,
    _home: &std::path::Path,
    _registry: &Registry,
    _rest: &[String],
    format: Format,
) -> i32 {
    emit(&statecraft_cli::host_key::refuse_unsupported(), format)
}

/// Host mode keeps owner-only files and an exclusive lock, which only unix
/// provides here, so each host verb refuses elsewhere.
#[cfg(not(unix))]
fn host_mode_verb(_verb: Verb, _rest: &[String], format: Format) -> i32 {
    emit(&statecraft_cli::host_key::refuse_unsupported(), format)
}

/// One spec 127 host key verb, spec 150 commit-key verb or spec 224 identity
/// verb, that reads the host directory and no product home.
fn host_key_verb(verb: Verb, rest: &[String], format: Format) -> i32 {
    use statecraft_cli::host_key;
    let outcome = match verb {
        Verb::HostKeyInit => host_key::init(rest),
        Verb::HostKeyShow => host_key::show(rest),
        Verb::HostKeyRequest => host_key::request(rest),
        Verb::HostKeyRotate => host_key::rotate(rest),
        // Spec 150: the commit-signing key's verbs read the host directory
        // and no product home either.
        Verb::HostCommitKeyInit => statecraft_cli::commit_key::init(rest),
        Verb::HostCommitKeyShow => statecraft_cli::commit_key::show(rest),
        Verb::HostCommitKeyRequest => statecraft_cli::commit_key::request(rest),
        // Spec 224: so do those of the machine that is to decide.
        Verb::DelegateIdentityInit => statecraft_cli::delegate_identity::init(rest),
        Verb::DelegateIdentityShow => statecraft_cli::delegate_identity::show(rest),
        Verb::DelegateIdentityRemove => statecraft_cli::delegate_identity::remove(rest),
        _ => unreachable!("only the host key verbs that read no home are dispatched here"),
    };
    match outcome {
        Ok(answer) => emit(&answer, format),
        Err(message) => usage(format, message),
    }
}

/// One spec 036 offline trust verb: parse its explicit options, call its one
/// operation, render the answer. It never reads the product home.
fn trust_verb(verb: Verb, rest: &[String], format: Format) -> i32 {
    use statecraft_cli::trust;
    let outcome = match verb {
        Verb::TrustRootGenerate => trust::root_generate(rest),
        Verb::TrustIssuerSign => trust::issuer_sign(rest),
        _ => trust::issuer_verify(rest),
    };
    match outcome {
        Ok(answer) => emit(&answer, format),
        Err(message) => usage(format, message),
    }
}

/// One spec 010 verb, against one product home.
///
/// The whole binding: name the operation, call the one boundary, render what
/// it returned. The operation's severity is decided there (spec 010 section
/// 3.10), so nothing here decides what a partial initialization means.
fn manage_verb(
    verb: Verb,
    rest: &[String],
    root: Option<&std::path::Path>,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    if let Some(message) = statecraft_cli::manage::setup_usage(verb, rest) {
        return usage(format, message);
    }
    let Some(operation) = statecraft_cli::manage::operation(verb, rest, root) else {
        return usage(
            format,
            format!(
                "usage: {}{}",
                verb.spelling(),
                statecraft_cli::manage::usage(verb)
            ),
        );
    };
    emit(&statecraft_cli::manage::execute(home, operation), format)
}

/// What each work, run and accept verb needs after the target path.
fn argument_hint(verb: Verb) -> &'static str {
    match verb {
        Verb::WorkShow => " <spec-id>",
        Verb::Run => " <spec-id>",
        Verb::RunShow | Verb::Accept => " <run-id>",
        _ => "",
    }
}

/// One `work`, `run` or `accept` verb against one registered target.
///
/// Each arm calls entry points the owning crates expose and maps what they
/// return. Spec 006 section 3.11: nothing here derives an answer an owning crate
/// could have returned.
fn slice_verb(
    verb: Verb,
    root: &std::path::Path,
    home: &std::path::Path,
    rest: &[String],
    format: Format,
) -> i32 {
    // Discovery is the join spec 003 section 3.1.1 prescribes, performed by the
    // crate that owns it. Both halves come from spec-spine's structured output.
    // `run` reads the same join under its lock, inside its operation.
    let needs_report = matches!(verb, Verb::WorkList | Verb::WorkShow);
    // Spec 131 section 3.6: the returns in force, read once for either verb.
    let returned = if needs_report {
        match statecraft_cli::spec_return::shown(home, root) {
            Ok(shown) => Some(shown),
            Err(e) => return fail(&e, format),
        }
    } else {
        None
    };
    let work = if needs_report {
        match statecraft_cli::judge::report_source(root).and_then(|cli| cli.corpus_report(root)) {
            Ok(report) => {
                let (policy, disagreement) =
                    statecraft_run::policy::resolve(root, &NoDeclarationFiled, None);
                // Spec 003 section 3.1.4 rule 3 and 3.1.5 rule 3: a journal
                // that does not read or verify, or disagrees with its state
                // authority, is a failure, never an empty set of overrides; a
                // pending line or a write in progress is a refusal.
                let overrides = match statecraft_run::overrides::read(home, root) {
                    Ok(journal) => journal.overrides(),
                    Err(e) => return emit(&slice::journal_error_answer(&e), format),
                };
                Some(statecraft_run::work::select(
                    &report,
                    &policy,
                    &overrides,
                    disagreement,
                ))
            }
            Err(e) => return emit(&slice::report_error_answer(&e), format),
        }
    } else {
        None
    };

    match verb {
        Verb::WorkList => emit(
            &slice::work_list_answer_with(
                work.expect("read above"),
                &returned.expect("read above"),
            ),
            format,
        ),
        Verb::WorkShow => {
            let Some(id) = rest.first() else {
                return usage(format, "usage: work show <path> <spec-id>".to_string());
            };
            emit(
                &slice::work_show_answer_with(
                    work.expect("read above").eligibility_of(id),
                    id,
                    &returned.expect("read above"),
                ),
                format,
            )
        }
        // Spec 125 section 3.6. Writes nothing.
        Verb::RunSupervision if !rest.is_empty() => {
            usage(format, "usage: run supervision <path>".to_string())
        }
        Verb::RunSupervision => match Chain::read(home, root) {
            Ok((chain, _)) => emit(&slice::run_supervision_answer(home, root, &chain), format),
            Err(e) => fail(&e.to_string(), format),
        },
        // Spec 125 section 3.2 rule 1: this read creates nothing.
        Verb::RunList => match Chain::read(home, root) {
            // Spec 050: the halt state is folded from the same record and
            // rendered beside the runs; a fold that fails closed is shown as
            // such rather than as "nothing halted".
            Ok((chain, _)) => emit(
                &slice::run_list_answer(
                    statecraft_run::session::runs(&chain),
                    statecraft_run::halt::fold(&chain),
                    // Spec 126 section 3.5: a queued request refused stale.
                    statecraft_run::halt::stale_requests(&chain),
                ),
                format,
            ),
            Err(e) => fail(&e.to_string(), format),
        },
        Verb::RunShow => {
            let Some(run_id) = rest.first() else {
                return usage(format, "usage: run show <path> <run-id>".to_string());
            };
            match Chain::open(home, root) {
                Ok((chain, _)) => {
                    let Some(run) = statecraft_run::session::runs(&chain)
                        .into_iter()
                        .find(|r| r.id == *run_id)
                    else {
                        return emit(&slice::no_such_run_answer(run_id), format);
                    };
                    // Spec 003 section 3.5.1: each attempt's evidence, from
                    // its accounting record and the audit file beside it.
                    let tamper = statecraft_run::tamper::read_audit(home, root).and_then(|audit| {
                        slice::AttemptTamperView::of_run(&chain.entries(), run_id, &audit)
                    });
                    let tamper = match tamper {
                        Ok(t) => t,
                        Err(e) => return fail(&e, format),
                    };
                    // Spec 080 section 3.1: each attempt's work order.
                    let work_orders = match slice::AttemptWorkOrderView::of_run(&chain, &run) {
                        Ok(orders) => orders,
                        Err(e) => return fail(&e, format),
                    };
                    // Spec 080 section 3.4: an open question, with its age.
                    let open = slice::OpenQuestionView::of_run(
                        &chain,
                        run_id,
                        statecraft_cli::application::process_clock().now_unix(),
                    );
                    // Spec 096 section 3.3: each attempt's socket census.
                    let census = slice::AttemptSocketCensusView::of_run(&chain.entries(), &run);
                    let shown = slice::with_socket_census(
                        slice::with_open_questions(
                            slice::run_show_with_admissions(
                                statecraft_acceptance::suite::fold(run_id, &chain.entries()),
                                &run,
                                slice::ReconciliationView::of_run(
                                    &chain.positioned_entries(),
                                    run_id,
                                ),
                                tamper,
                                slice::WireEvidenceView::of_run(&chain, run_id),
                                statecraft_cli::context::of_run(&chain, &run),
                                statecraft_cli::documentation::of_run(&chain, &run),
                                work_orders,
                            ),
                            open,
                        ),
                        census,
                    );
                    emit(&shown, format)
                }
                Err(e) => fail(&e.to_string(), format),
            }
        }
        _ => Exit::Usage.code(),
    }
}

/// `halt <path> [--scope <scope>]... [--expect-halt <head|none>] <operator> <reason...>`
/// and `resume`, the same (spec 050, spec 126).
///
/// No scope halts or lifts all three. The entry is appended to the
/// repository's run record under its lock (section 3.1); the library decides
/// what it records, including the live attempt a halt asks to stop (section
/// 3.4). A record that cannot be read is a refusal, never an empty state.
fn halt_verb(
    verb: Verb,
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_run::halt::{self, Scope};
    let show_usage = || {
        usage(
            format,
            format!(
                "usage: {} <path> [--scope <run-admission|tool-effects|dispatch>]... \
                 [--expect-halt <record-hash|none>] <operator> <reason...>",
                verb.spelling()
            ),
        )
    };
    let Some(path) = rest.first() else {
        return show_usage();
    };
    let mut scopes = Vec::new();
    let mut words = Vec::new();
    // Spec 126 section 3.1: at most once, with a value.
    let mut expect_halt: Option<String> = None;
    let mut operands = rest[1..].iter();
    while let Some(arg) = operands.next() {
        let expected = if let Some(value) = arg.strip_prefix("--expect-halt=") {
            Some(Some(value.to_string()))
        } else if arg == "--expect-halt" {
            Some(operands.next().cloned())
        } else {
            None
        };
        if let Some(value) = expected {
            match value {
                Some(v) if expect_halt.is_none() && !v.is_empty() && !v.starts_with("--") => {
                    expect_halt = Some(v);
                }
                _ => return show_usage(),
            }
            continue;
        }
        let word = if let Some(word) = arg.strip_prefix("--scope=") {
            Some(word.to_string())
        } else if arg == "--scope" {
            operands.next().cloned()
        } else {
            words.push(arg.clone());
            continue;
        };
        match word.as_deref().and_then(Scope::parse) {
            Some(scope) => scopes.push(scope),
            None => return show_usage(),
        }
    }
    let (Some(operator), Some(_)) = (words.first(), words.get(1)) else {
        return show_usage();
    };
    let reason = words[1..].join(" ");
    let root = match registered(registry, &absolute(path)) {
        Ok(root) => root,
        Err(answer) => return emit(&answer, format),
    };
    let at =
        statecraft_environment::time::rfc3339_utc(statecraft_environment::time::Clock::now_unix(
            statecraft_cli::application::process_clock().as_ref(),
        ));
    let request = halt::Request {
        scopes: &scopes,
        operator: operator.as_str(),
        reason: &reason,
        at: &at,
    };
    let change = if verb == Verb::Halt {
        halt::HALT_SUBJECT
    } else {
        halt::RESUME_SUBJECT
    };
    // Spec 003 section 3.1.4 rule 7: every write to the run record takes the
    // repository lock and refuses while another process holds it. Spec 050
    // section 5, 2026-11-01: a run holding it is supervising an attempt, so
    // the change is queued for that supervisor, which appends it under its
    // own lock at its next poll, rather than refused.
    let expect_halt = expect_halt.as_deref();
    let _held = match statecraft_run::lock::try_acquire(home, &root) {
        Ok(held) => held,
        Err(statecraft_run::lock::LockError::Busy { .. }) => {
            // Spec 126 section 3.4: an expectation is compared first against
            // the record as read without the lock, and a stale one queues
            // nothing. The applier compares it again under its own lock.
            if let Some(expected) = expect_halt {
                let read = Chain::read(home, &root)
                    .map_err(|e| halt::HaltError::Unreadable(halt::Refusal::from(e)))
                    .and_then(|(chain, _)| halt::expect(&chain, expected));
                if let Err(e) = read {
                    return emit(
                        &slice::halt_change_answer(&Default::default(), Err(e)),
                        format,
                    );
                }
            }
            return emit(
                &slice::halt_queued_answer(
                    change,
                    halt::queue_expecting(home, &root, change, &request, expect_halt),
                    expect_halt,
                ),
                format,
            );
        }
        Err(e) => return fail(&e.to_string(), format),
    };
    let (mut chain, _) = match Chain::open(home, &root) {
        Ok(c) => c,
        Err(e) => {
            return emit(
                &slice::halt_refused_answer(&statecraft_run::halt::Refusal::from(e)),
                format,
            );
        }
    };
    // A request a supervisor did not live to apply is appended first, in the
    // order it was made, and reported (section 5, 2026-11-01).
    let earlier = match halt::drain(&mut chain, home, &root) {
        Ok(earlier) => earlier,
        Err(e) => {
            return emit(
                &slice::halt_change_answer(&Default::default(), Err(e)),
                format,
            );
        }
    };
    // Spec 126 section 3.3: compared after the queued requests are applied,
    // before the entry is appended.
    if let Some(expected) = expect_halt
        && let Err(e) = halt::expect(&chain, expected)
    {
        return emit(&slice::halt_change_answer(&earlier, Err(e)), format);
    }
    let result = if verb == Verb::Halt {
        halt::halt(&mut chain, &request)
    } else {
        halt::resume(&mut chain, &request)
    };
    emit(&slice::halt_change_answer(&earlier, result), format)
}

/// `override recover <path> [<choice> <journal-digest> <authority-digest> <operator> <reason...>]`
///
/// Spec 006 section 3.11.8 and spec 003 section 3.1.5 rule 5. Without a
/// choice it reports both files and writes nothing; with one it records that
/// choice against the state the digests name, and never picks one itself.
fn recover_verb(
    rest: &[String],
    registry: &statecraft_environment::registry::Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, RecoverChoice, override_recover};
    use statecraft_run::overrides::Choice;
    let show_usage = || {
        usage(
            format,
            "usage: override recover <path> [<complete-pending|discard-pending|adopt-as-read|\
             adopt-prefix|adopt-empty> <journal-digest|absent> <authority-digest|absent> \
             <operator> <reason...>]"
                .to_string(),
        )
    };
    let Some(path) = rest.first() else {
        return show_usage();
    };
    let choice = match rest.get(1) {
        None => None,
        Some(word) => match Choice::parse(word) {
            Some(c) if rest.len() >= 5 => Some(c),
            _ => return show_usage(),
        },
    };
    let reason = rest.get(5..).unwrap_or_default().join(" ");
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    emit(
        &override_recover(
            &ctx,
            &absolute(path),
            choice.map(|choice| RecoverChoice {
                choice,
                journal: &rest[2],
                authority: &rest[3],
                operator: &rest[4],
                reason: &reason,
            }),
        ),
        format,
    )
}

/// `run reconcile <path> <run-id> <attempt> <finding> <launch-state> <operator> <reason...>`
///
/// Spec 006 section 3.11.6 and spec 003 section 3.6.1, through spec 040's
/// callable operation.
fn reconcile_verb(
    rest: &[String],
    registry: &statecraft_environment::registry::Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, ReconcileOperands, run_reconcile};
    let show_usage = || {
        usage(
            format,
            "usage: run reconcile <path> <run-id> <attempt> <confirmed|absent|unknown> \
             <launch-state> <operator> <reason...> [--evidence <file>]... \
             [--not-the-provider]"
                .to_string(),
        )
    };
    let mut positional: Vec<&String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    let mut not_the_provider = false;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if arg == statecraft_run::reconcile::NOT_THE_PROVIDER {
            not_the_provider = true;
        } else if arg == "--evidence" {
            match args.next() {
                Some(p) => evidence.push(p.clone()),
                None => return show_usage(),
            }
        } else {
            positional.push(arg);
        }
    }
    if positional.len() < 7 {
        return show_usage();
    }
    let reason = positional[6..]
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let path = absolute(positional[0]);
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    match run_reconcile(
        &ctx,
        &ReconcileOperands {
            path: &path,
            run_id: positional[1],
            attempt: positional[2],
            finding: positional[3],
            inspected: positional[4],
            operator: positional[5],
            reason: &reason,
            evidence: &evidence,
            not_the_provider,
        },
    ) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `run lease`, `run op` and `run events` (spec 048), through spec 040's
/// callable operations. A controller's process, for a lease, is the process
/// that invoked this verb: its parent.
fn run_operation_verb(
    verb: Verb,
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{
        Context, LeaseOperands, OperationOperands, run_events, run_lease, run_operation,
    };
    let shape = match verb {
        Verb::RunLease => {
            "usage: run lease <path> <run-id> (acquire <controller> | release <controller> \
             <lease> | break <operator> <reason...>)"
        }
        Verb::RunOp => {
            "usage: run op <path> <run-id> <retry|continue|abort> <controller> <lease> <key> \
             <version> [<reason...>]"
        }
        _ => "usage: run events <path> <run-id> [--after <cursor>]",
    };
    let (Some(path), Some(run_id)) = (rest.first(), rest.get(1)) else {
        return usage(format, shape.to_string());
    };
    let path = absolute(path);
    let words = &rest[2..];
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let answer = match verb {
        Verb::RunLease => match controller_pid() {
            Some(pid) => run_lease(
                &ctx,
                &LeaseOperands {
                    path: &path,
                    run_id,
                    words,
                    pid,
                },
            ),
            None => Ok(Answer::new(
                serde_json::Value::Null,
                Exit::Refused,
                "refused: run lease names its controller by the parent process, which this \
                 platform does not expose\n",
            )
            .with_kind(statecraft_cli::render::ErrorKind::Refused)
            .erase()),
        },
        Verb::RunOp => match words {
            [operation, controller, lease, key, version, reason @ ..] => run_operation(
                &ctx,
                &OperationOperands {
                    path: &path,
                    run_id,
                    operation,
                    controller,
                    lease,
                    key,
                    version,
                    reason: &reason.join(" "),
                },
            ),
            _ => return usage(format, shape.to_string()),
        },
        _ => match words {
            [] => run_events(&ctx, &path, run_id, None),
            [flag, cursor] if flag == "--after" => {
                run_events(&ctx, &path, run_id, Some(cursor.as_str()))
            }
            _ => return usage(format, shape.to_string()),
        },
    };
    match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `record events` (spec 125 section 3.5), through spec 040's callable
/// operation.
fn record_events_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, RECORD_EVENTS_USAGE, record_events};
    let shape = || usage(format, RECORD_EVENTS_USAGE.to_string());
    let (mut path, mut after, mut limit) = (None, None, None);
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        let (slot, value) = match word.as_str() {
            "--after" => (&mut after, words.next()),
            "--limit" => (&mut limit, words.next()),
            flag if flag.starts_with('-') => return shape(),
            _ => (&mut path, Some(word)),
        };
        match value {
            Some(value) if slot.is_none() => *slot = Some(value.as_str()),
            _ => return shape(),
        }
    }
    let Some(path) = path else {
        return shape();
    };
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    match record_events(&ctx, &absolute(path), after, limit) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `input note` and `input command` (spec 053), through spec 040's callable
/// operation.
fn input_verb(
    verb: Verb,
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, InputOperands, input_submit};
    use statecraft_run::input::{InputKind, Origin};
    let (kind, shape) = if verb == Verb::InputNote {
        (
            InputKind::Note,
            "usage: input note <path> <run-id> <author> <reason> <expires-in-seconds> <body...>",
        )
    } else {
        (
            InputKind::Command,
            "usage: input command <path> <run-id> <controller> <lease> <key> <version> <author> \
             <reason> <expires-in-seconds> <body...>",
        )
    };
    let (operation, tail) = match (kind, rest) {
        (InputKind::Note, [_, _, tail @ ..]) => (None, tail),
        (InputKind::Command, [_, _, controller, lease, key, version, tail @ ..]) => (
            Some([
                controller.as_str(),
                lease.as_str(),
                key.as_str(),
                version.as_str(),
            ]),
            tail,
        ),
        _ => return usage(format, shape.to_string()),
    };
    let [author, reason, expires_in, body @ ..] = tail else {
        return usage(format, shape.to_string());
    };
    if body.is_empty() {
        return usage(format, shape.to_string());
    }
    let path = absolute(&rest[0]);
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let body = body.join(" ");
    let answer = input_submit(
        &ctx,
        &InputOperands {
            path: &path,
            run_id: &rest[1],
            kind,
            author,
            reason,
            expires_in,
            body: &body,
            operation,
            origin: Origin::Cli,
        },
    );
    match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `run answer <path> <run-id> <question-id> <allow|deny> <operator>
/// <reason...> [--expect-attempt <n>] [--expect-question <record-hash>]
/// [--expect-input <digest>] [--note <text>]` (spec 080 section 3.5, spec 188
/// section 3.1). `--note` takes one argument and comes last; each expectation
/// stands anywhere before it, at most once; the reason is every other word.
fn answer_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::{ANSWER_USAGE, AnswerOperands, Context, run_answer};
    let (words, note) = match rest.iter().position(|w| w == "--note") {
        None => (rest, None),
        Some(at) if at + 2 == rest.len() => (&rest[..at], Some(rest[at + 1].as_str())),
        Some(_) => return usage(format, ANSWER_USAGE.to_string()),
    };
    let mut expected = statecraft_run::question::Expected::default();
    let mut plain: Vec<&str> = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let (name, inline) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (word.as_str(), None),
        };
        let slot = match name {
            "--expect-attempt" => &mut expected.attempt,
            "--expect-question" => &mut expected.question,
            "--expect-input" => &mut expected.input,
            _ => {
                plain.push(word);
                continue;
            }
        };
        match inline.or_else(|| words.next().cloned()) {
            Some(v) if slot.is_none() && !v.is_empty() && !v.starts_with("--") => *slot = Some(v),
            _ => return usage(format, ANSWER_USAGE.to_string()),
        }
    }
    let [path, run_id, question_id, decision, operator, reason @ ..] = plain.as_slice() else {
        return usage(format, ANSWER_USAGE.to_string());
    };
    if reason.is_empty() {
        return usage(format, ANSWER_USAGE.to_string());
    }
    let path = absolute(path);
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let reason = reason.join(" ");
    let answer = run_answer(
        &ctx,
        &AnswerOperands {
            path: &path,
            run_id,
            question_id,
            decision,
            operator,
            reason: &reason,
            note,
            origin: statecraft_run::input::Origin::Cli,
            expected,
        },
    );
    match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `run export --trajectory <path> <run-id> --attempt <n> --out <file>
/// [--include-unaccepted]` (spec 102 section 3.3): one attempt as an ATIF
/// trajectory. Reads the record and the retained stream, writes only `--out`.
fn export_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::Context;
    if rest.iter().any(|s| s == "--attestation") {
        let operands = match statecraft_cli::attestation::parse(rest, absolute) {
            Ok(operands) => operands,
            Err(u) => return usage(format, u.0),
        };
        let clock = statecraft_cli::application::process_clock();
        let ctx = Context {
            home,
            registry,
            clock: clock.as_ref(),
        };
        return emit(
            &statecraft_cli::attestation::export(&ctx, &operands),
            format,
        );
    }
    let operands = match statecraft_cli::trajectory::parse(rest, absolute) {
        Ok(operands) => operands,
        Err(u) => return usage(format, u.0),
    };
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    emit(&statecraft_cli::trajectory::export(&ctx, &operands), format)
}

/// `spec return <path> <spec-id> <operator> <reason...> --expect-digest
/// <sha256> --finding <severity>:<anchor>:<summary>...` (spec 131 section
/// 3.1). The library decides every refusal; this reads the operands.
fn spec_return_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::Context;
    use statecraft_cli::spec_return::{Operands, USAGE, execute};
    let mut words: Vec<&str> = Vec::new();
    let mut expect = None;
    let mut findings = Vec::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--expect-digest" if expect.is_none() => match args.next() {
                Some(value) => expect = Some(value.as_str()),
                None => return usage(format, USAGE.to_string()),
            },
            "--finding" => match args.next() {
                Some(value) => findings.push(value.clone()),
                None => return usage(format, USAGE.to_string()),
            },
            flag if flag.starts_with("--") => {
                return usage(format, format!("{USAGE}; unknown {flag}"));
            }
            word => words.push(word),
        }
    }
    let Some(path) = words.first() else {
        return usage(format, USAGE.to_string());
    };
    let path = absolute(path);
    let reason = words.get(3..).unwrap_or_default().join(" ");
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let operands = Operands {
        path: &path,
        spec_id: words.get(1).copied(),
        operator: words.get(2).copied(),
        reason: &reason,
        expect_digest: expect,
        findings: &findings,
    };
    match execute(&ctx, &operands) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `spec ratify <path> <spec-id> --head <commit> [--expect-digest <sha256>]
/// [--act <file>] <operator> <reason...>` (spec 130 section 3.1). The library decides every
/// refusal; this reads the operands.
fn spec_ratify_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::Context;
    use statecraft_cli::spec_ratify::{Operands, USAGE, execute};
    let mut words: Vec<&str> = Vec::new();
    let (mut head, mut expect, mut act) = (None, None, None);
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let flag = match arg.as_str() {
            "--head" if head.is_none() => &mut head,
            "--expect-digest" if expect.is_none() => &mut expect,
            "--act" if act.is_none() => &mut act,
            flag if flag.starts_with("--") => {
                return usage(format, format!("{USAGE}; unknown or repeated {flag}"));
            }
            word => {
                words.push(word);
                continue;
            }
        };
        match args.next() {
            Some(value) => *flag = Some(value.as_str()),
            None => return usage(format, USAGE.to_string()),
        }
    }
    let Some(path) = words.first() else {
        return usage(format, USAGE.to_string());
    };
    let path = absolute(path);
    let reason = words.get(3..).unwrap_or_default().join(" ");
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let operands = Operands {
        path: &path,
        spec_id: words.get(1).copied(),
        head,
        expect_digest: expect,
        act: act.map(std::path::Path::new),
        operator: words.get(2).copied(),
        reason: &reason,
    };
    match execute(&ctx, &operands) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `land ratify <path> <spec-id>` (spec 130 section 3.1). The library
/// decides every refusal; this reads the operands.
fn land_ratify_verb(
    rest: &[String],
    registry: &Registry,
    home: &std::path::Path,
    format: Format,
) -> i32 {
    use statecraft_cli::application::Context;
    use statecraft_cli::land_ratify::{USAGE, execute};
    if rest.len() > 2 || rest.iter().any(|a| a.starts_with("--")) {
        return usage(format, USAGE.to_string());
    }
    let Some(path) = rest.first() else {
        return usage(format, USAGE.to_string());
    };
    let path = absolute(path);
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    match execute(&ctx, &path, rest.get(1).map(String::as_str)) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// The controller a lease names is the process that ran this one (spec 048
/// section 3.2): its parent, which only unix exposes.
#[cfg(unix)]
fn controller_pid() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

/// Not exposed here, so `run lease` refuses rather than naming the wrong
/// process.
#[cfg(not(unix))]
fn controller_pid() -> Option<u32> {
    None
}

/// `run <path> <spec-id> [--witness | --require-witness] [--context <file>]`
/// `[--dry-run]` and the six work-order flags of spec 080 section 3.1, through spec 040's
/// callable operation, which performs the admission and launches the
/// attempt. Spec 013 section 7, 2026-10-17: `--witness` requests capture and
/// `--require-witness` also requires it.
fn run_verb(
    path: &std::path::Path,
    home: &std::path::Path,
    registry: &Registry,
    rest: &[String],
    format: Format,
) -> i32 {
    use statecraft_adapter::witness::posture::Requirement;
    use statecraft_cli::application::{Context, RUN_USAGE, Start, WorkOrderChoices, run_ordered};
    use statecraft_run::work_order::{Mode, parse_duration};
    let mut spec_id = None;
    let mut witness = Requirement::DEFAULT;
    let mut context = None;
    let mut choices = WorkOrderChoices::default();
    // Spec 082 section 3.8: `--rework <run-id>` starts the rework attempt,
    // which copies the run's work order, so it takes no other flag.
    let mut rework = None;
    // Spec 131 section 3.7: `--revise <return-id>` dispatches one revision of
    // a returned draft; the work-order flags of spec 080 still apply.
    let mut revise = None;
    // Spec 094: form what `run` would form and write, spawn and bind nothing.
    let mut dry_run = false;
    // Spec 214: discard finished work that no candidate holds.
    let mut discard = false;
    // Spec 154: the delegation the run is started under.
    let mut delegation = None;
    // Spec 097 section 3.7: each `--session-metadata <key>=<value>`.
    let mut metadata: Vec<String> = Vec::new();
    let mut flags = 0;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if arg.starts_with("--") {
            flags += 1;
        }
        // A flag that takes a value, and the value it was given.
        let mut value = |flag: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{RUN_USAGE}; {flag} needs a value"))
        };
        let parsed: Result<(), String> = match arg.as_str() {
            // Spec 019: the task file naming the context packets to bind.
            "--context" => value("--context").map(|file| context = Some(absolute(&file))),
            "--witness" => {
                witness.requested = true;
                Ok(())
            }
            "--require-witness" => {
                witness.requested = true;
                witness.required = true;
                Ok(())
            }
            // Spec 080 section 3.1: the work order's six choices. A value
            // that cannot be read is usage; one the order's rules refuse is
            // refused by the operation, under the lock.
            "--adapter" => value("--adapter").map(|name| choices.adapter = Some(name)),
            "--account" => value("--account").map(|label| choices.account = Some(label)),
            "--mode" => value("--mode").and_then(|word| {
                Mode::parse(&word)
                    .map(|mode| choices.mode = Some(mode))
                    .ok_or_else(|| {
                        format!("{RUN_USAGE}; --mode is `worktree` or `ask`, not `{word}`")
                    })
            }),
            "--budget" => value("--budget").and_then(|text| {
                parse_duration(&text)
                    .map(|seconds| choices.budget_seconds = Some(seconds))
                    .map_err(|why| format!("{RUN_USAGE}; --budget: {why}"))
            }),
            "--question-expiry" => value("--question-expiry").and_then(|text| {
                parse_duration(&text)
                    .map(|seconds| choices.question_expiry_seconds = Some(seconds))
                    .map_err(|why| format!("{RUN_USAGE}; --question-expiry: {why}"))
            }),
            // Spec 095 section 3.4: a value that is not a whole number or an
            // amount is usage; one outside its range is the work order's.
            "--budget-tokens" => value("--budget-tokens").and_then(|n| {
                n.parse::<u64>()
                    .map(|n| choices.budget_tokens = Some(n))
                    .map_err(|_| format!("{RUN_USAGE}; --budget-tokens is a count, not `{n}`"))
            }),
            "--budget-cost" => value("--budget-cost").and_then(|text| {
                statecraft_run::work_order::parse_usd(&text)
                    .map(|micro| choices.budget_cost_micro_usd = Some(micro))
                    .map_err(|why| format!("{RUN_USAGE}; --budget-cost: {why}"))
            }),
            "--check" => value("--check").map(|name| choices.checks.push(name)),
            "--operator" => value("--operator").map(|name| choices.operator = Some(name)),
            // Spec 082 section 3.2: a count that is not a number is usage;
            // one outside 1 to 3 is the work order's refusal.
            "--judges" => value("--judges").and_then(|n| {
                n.parse::<u8>()
                    .map(|n| choices.judges = Some(n))
                    .map_err(|_| format!("{RUN_USAGE}; --judges is a count, not `{n}`"))
            }),
            "--rework" if rework.is_none() => value("--rework").map(|run| rework = Some(run)),
            "--revise" if revise.is_none() => value("--revise").map(|id| revise = Some(id)),
            "--dry-run" if !dry_run => {
                dry_run = true;
                Ok(())
            }
            // Spec 214 section 3.2.
            "--discard-work" => {
                discard = true;
                Ok(())
            }
            "--session-metadata" => value("--session-metadata").map(|pair| metadata.push(pair)),
            "--delegation" if delegation.is_none() => value("--delegation").and_then(|id| {
                if statecraft_cli::delegated::is_delegation_id(&id) {
                    delegation = Some(id);
                    Ok(())
                } else {
                    Err(format!(
                        "{RUN_USAGE}; --delegation is a delegation's id, 64 lowercase hexadecimal digits"
                    ))
                }
            }),
            flag if flag.starts_with("--") => Err(format!("{RUN_USAGE}; unknown {flag}")),
            operand if spec_id.is_none() => {
                spec_id = Some(operand);
                Ok(())
            }
            _ => Err(RUN_USAGE.to_string()),
        };
        if let Err(detail) = parsed {
            return usage(format, detail);
        }
    }
    match statecraft_trace::metadata::parse(&metadata) {
        Ok(pairs) => choices.session_metadata = pairs,
        Err(refusal) => return usage(format, format!("{RUN_USAGE}; {refusal}")),
    }
    if rework.is_some() && flags > 1 {
        return usage(
            format,
            format!("{RUN_USAGE}; --rework copies the run's work order and takes no other flag"),
        );
    }
    if revise.is_some() && (rework.is_some() || dry_run || discard) {
        return usage(
            format,
            format!("{RUN_USAGE}; --revise takes none of --rework, --dry-run and --discard-work"),
        );
    }
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    // Spec 097 section 3.2: the spans the records this verb appends close
    // are sent once, after it returns; nothing about the send changes its
    // answer (section 3.8).
    let watch = statecraft_cli::trace::watch_typed(home, registry, path, &mut std::io::stderr());
    let context = context.as_deref();
    let start = Start {
        discard_work: discard,
        delegation: delegation.as_deref(),
    };
    let answer = match &rework {
        Some(run_id) => statecraft_cli::application::run_rework(&ctx, path, spec_id, run_id),
        None if revise.is_some() => statecraft_cli::application::run_revise(
            &ctx,
            path,
            spec_id,
            revise.as_deref().unwrap_or_default(),
            witness,
            context,
            &choices,
            delegation.as_deref(),
        ),
        None if dry_run => statecraft_cli::dry_run::dry_run(
            &ctx,
            &statecraft_cli::dry_run::Asked {
                path,
                spec_id,
                witness,
                context,
                choices: &choices,
                discard_work: discard,
                delegation: delegation.as_deref(),
            },
        ),
        None => run_ordered(&ctx, path, spec_id, witness, context, &choices, &start),
    };
    let code = match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    };
    watch.send(&mut std::io::stderr());
    code
}

/// `startup trial <path> (--provider-session | --synthetic) [--deadline <s>]`
///
/// Spec 006 section 3.11.4, through spec 040's callable operation. The
/// adapter reads the flags; operands it cannot read are passed as `None`, and
/// the operation answers usage after its admission, as the verb ordered them.
fn trial_verb(
    path: &std::path::Path,
    home: &std::path::Path,
    registry: &Registry,
    rest: &[String],
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, TrialOperands, startup_trial};
    use statecraft_home::trial;
    let operands = (|| {
        let mut stated = Vec::new();
        let mut deadline = trial::DEFAULT_DEADLINE_SECONDS;
        let mut args = rest.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--provider-session" => stated.push(trial::Origin::ProviderSession),
                "--synthetic" => stated.push(trial::Origin::Synthetic),
                "--deadline" => deadline = args.next()?.parse::<u64>().ok()?,
                _ => return None,
            }
        }
        Some(TrialOperands { stated, deadline })
    })();
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    match startup_trial(&ctx, path, operands) {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// `review show|decide <path> <run-id>`,
/// `review land|hold <path> <run-id> <operator> <reason...>` and
/// `land open|record <path> <run-id>` (spec 082).
fn review_verb(
    verb: Verb,
    home: &std::path::Path,
    registry: &Registry,
    rest: &[String],
    format: Format,
) -> i32 {
    use statecraft_cli::application::Context;
    use statecraft_cli::decision;
    let hint = match verb {
        Verb::ReviewHold => {
            " <operator> <reason...> [--finding <id>]... [--expect-attempt <n>] \
             [--expect-acceptance <digest|none>] [--expect-decision <digest|none>]"
        }
        Verb::ReviewLand => {
            " <operator> <reason...> [--expect-attempt <n>] [--expect-head <commit>] \
             [--expect-acceptance <digest|none>] [--expect-verdicts <digest|none>] \
             [--expect-decision <digest|none>]"
        }
        _ => "",
    };
    let wrong = |what: &str| {
        usage(
            format,
            format!("usage: {} <path> <run-id>{hint}{what}", verb.spelling()),
        )
    };
    let mut findings = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    let mut output: Option<String> = None;
    let decides = matches!(verb, Verb::ReviewLand | Verb::ReviewHold);
    // Spec 126 section 3.1: each `--expect-*` operand as given, at most once.
    let mut expects: [(&str, Option<&str>); 5] = [
        ("--expect-attempt", None),
        ("--expect-acceptance", None),
        ("--expect-decision", None),
        ("--expect-head", None),
        ("--expect-verdicts", None),
    ];
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if decides
            && let Some((name, given)) = expects.iter_mut().find(|(name, _)| {
                (verb == Verb::ReviewLand
                    || !matches!(*name, "--expect-head" | "--expect-verdicts"))
                    && (arg == name || arg.strip_prefix(name).is_some_and(|r| r.starts_with('=')))
            })
        {
            if given.is_some() {
                return wrong(&format!("; {name} is given at most once"));
            }
            let value = match arg.strip_prefix(&format!("{name}=")) {
                Some(value) => Some(value),
                None => args.next().map(String::as_str),
            };
            match value {
                Some(value) if !value.is_empty() && !value.starts_with("--") => {
                    *given = Some(value);
                }
                _ => return wrong(&format!("; {name} needs a value")),
            }
            continue;
        }
        match arg.as_str() {
            "--finding" if verb == Verb::ReviewHold => match args.next() {
                Some(id) => findings.push(id.clone()),
                None => return wrong(""),
            },
            "--output" if verb == Verb::ReviewShow => match args.next() {
                Some(operand) => output = Some(operand.clone()),
                None => return wrong("; --output needs an entry"),
            },
            flag if flag.starts_with("--") => return wrong(&format!("; unknown {flag}")),
            word => words.push(word),
        }
    }
    let Some(path) = words.first() else {
        return wrong("");
    };
    if !decides && words.len() > 2 {
        return wrong("");
    }
    let path = absolute(path);
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let run_id = words.get(1).copied();
    let operands = decision::Operands {
        path: &path,
        run_id,
        operator: words.get(2).copied(),
        reason: &words.get(3..).unwrap_or_default().join(" "),
        findings: &findings,
        expect: decision::Expect {
            attempt: expects[0].1,
            acceptance: expects[1].1,
            decision: expects[2].1,
            head: expects[3].1,
            verdicts: expects[4].1,
        },
    };
    // Spec 097 section 3.2: a delivery outside a loop closes land spans,
    // sent once after the answer.
    let watch = matches!(verb, Verb::LandOpen | Verb::LandRecord)
        .then(|| statecraft_cli::trace::watch_typed(home, registry, &path, &mut std::io::stderr()));
    let answer = match verb {
        Verb::ReviewShow => match &output {
            Some(operand) => decision::show_output(
                &ctx,
                &path,
                run_id,
                operand,
                matches!(format, Format::Json(_)),
            ),
            None => decision::show(&ctx, &path, run_id),
        },
        Verb::ReviewDecide => decision::decide(&ctx, &path, run_id),
        Verb::ReviewLand => decision::land(&ctx, &operands),
        Verb::LandOpen => statecraft_cli::delivery::open(&ctx, &path, run_id),
        Verb::LandRecord => statecraft_cli::delivery::record(&ctx, &path, run_id),
        _ => decision::hold(&ctx, &operands),
    };
    let code = match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    };
    if let Some(watch) = watch {
        watch.send(&mut std::io::stderr());
    }
    code
}

/// `accept <path> <run-id>`
fn accept_verb(
    path: &std::path::Path,
    home: &std::path::Path,
    registry: &Registry,
    rest: &[String],
    format: Format,
) -> i32 {
    use statecraft_cli::application::{Context, accept, accept_with_context};
    // Spec 019 section 3.9: `--context <file>` names the current checkouts,
    // claimed citations and evidence admissions the context checks read.
    let mut run_id = None;
    let mut context = None;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--context" => match args.next() {
                Some(file) => context = Some(absolute(file)),
                None => {
                    return usage(
                        format,
                        "usage: accept <path> <run-id> [--context <file>]".to_string(),
                    );
                }
            },
            flag if flag.starts_with("--") => {
                return usage(
                    format,
                    format!("usage: accept <path> <run-id> [--context <file>]; unknown {flag}"),
                );
            }
            operand if run_id.is_none() => run_id = Some(operand),
            _ => {
                return usage(
                    format,
                    "usage: accept <path> <run-id> [--context <file>]".to_string(),
                );
            }
        }
    }
    let clock = statecraft_cli::application::process_clock();
    let ctx = Context {
        home,
        registry,
        clock: clock.as_ref(),
    };
    let answer = match context.as_deref() {
        None => accept(&ctx, path, run_id),
        Some(file) => accept_with_context(&ctx, path, run_id, Some(file)),
    };
    match answer {
        Ok(answer) => emit(&answer, format),
        Err(u) => usage(format, u.0),
    }
}

/// One environment verb against one registered target.
///
/// Each arm calls exactly one library operation and maps what it returns, which
/// is spec 006 section 3.2. The adapter set and the probe come from
/// [`statecraft_cli::adapters`]; nothing here decides what an adapter declares.
fn environment_verb(
    verb: Verb,
    root: &std::path::Path,
    home: &std::path::Path,
    named: &[statecraft_environment::replace::Consent],
    remote: Option<bind::RemoteAsk>,
    upgrade_plan: Option<&str>,
    format: Format,
) -> i32 {
    let declarations = adapters::declarations_for(root);
    // Spec 094 section 3.5: `doctor` reads its run-path section from the same
    // confined version observation, and a boundary that is not admitted is
    // that section's `boundarySelfTest` finding rather than a refusal of the
    // whole diagnostic.
    let mut run_path = None;
    let probe = if verb == Verb::Doctor {
        let probed = adapters::run_path(home, root);
        let probe = probed.probe.clone();
        run_path = Some(statecraft_cli::run_path::facts(home, &probed));
        probe
    } else {
        match adapters::probe(home, root) {
            Ok(probe) => probe,
            Err(detail) => return boundary_refused(&detail, format),
        }
    };
    // No second installer is left to claim a path (spec 002 sections 3.21 and
    // 3.22), so no package identity exists to name. An occupied path is still
    // named with its owner: the library classes a file no manifest records as
    // the user's (section 3.2) and says so in every `foreign` finding.
    let foreign = ForeignClaims::none();
    let clock = SystemClock;

    // `env remove` reads the manifest itself and refuses when there is none, so
    // it is the one verb that does not need one read here.
    if verb == Verb::EnvRemove {
        // Spec 002 section 3.13 rule 4: the root bridge is taken back by its
        // record, and a bridge line with no record is reported, not removed.
        let sites = [statecraft_environment::apply::BridgeSite {
            path: statecraft_home::project::ROOT_INSTRUCTIONS.to_string(),
            kind: statecraft_environment::manifest::ModificationKind::ImportBridge,
            line: statecraft_home::bridge::IMPORT_LINE.to_string(),
        }];
        return match statecraft_environment::apply::remove_with(root, &clock, &sites) {
            Ok(removal) => emit(&bind::removal_answer(removal), format),
            Err(e) => emit(&bind::apply_error_answer(&e), format),
        };
    }

    let manifest = match Manifest::read(root) {
        Ok(m) => m,
        // An unreadable manifest is a failure (4), never a refusal: spec 006
        // section 3.3 names this case explicitly.
        Err(e) => return fail(&e.to_string(), format),
    };

    match verb {
        Verb::EnvPlan => match statecraft_environment::plan::plan_naming(
            root,
            manifest.as_ref(),
            &declarations,
            &probe,
            &foreign,
            &named.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
        ) {
            Ok(plan) => emit(&bind::plan_answer(plan), format),
            Err(e) => emit(&bind::plan_error_answer(root, &e), format),
        },
        // `env upgrade` is `env apply` against the current declarations, which
        // is spec 002 section 3.6's own position: the two verbs are separated
        // for the operator, not for the machine, and giving them different code
        // paths is how their conflict rules would drift.
        Verb::EnvApply | Verb::EnvUpgrade => {
            // Spec 143 section 3.4: `env upgrade` gains the setup profile.
            // The profile half is planned, or with `--plan` applied, before
            // the adapter half, so that a stale or unknown identity refuses
            // before any write of either half.
            let profile = (verb == Verb::EnvUpgrade).then(|| {
                let recorded = manifest.as_ref().and_then(|m| m.project.setup.as_ref());
                let state = statecraft_home::setup::upgrade_state(recorded);
                let report = matches!(state, statecraft_home::setup::UpgradeState::Due { .. })
                    .then(|| {
                        let answer = statecraft_cli::manage::execute(
                            home,
                            statecraft_home::service::Operation::InitWithSetup {
                                root: root.to_path_buf(),
                                mode: if upgrade_plan.is_some() {
                                    statecraft_home::flow::Mode::Apply
                                } else {
                                    statecraft_home::flow::Mode::Plan
                                },
                                setup: statecraft_home::flow::SetupRequest {
                                    plan: upgrade_plan.map(str::to_string),
                                    upgrade: true,
                                    ..Default::default()
                                },
                            },
                        );
                        let exit = answer.exit;
                        (
                            exit,
                            match answer.value {
                                statecraft_home::service::Answer::Init(report) => Ok(*report),
                                _ => Err(answer.summary),
                            },
                        )
                    });
                bind::profile_upgrade(root, recorded, &state, report, upgrade_plan)
            });
            if let Some(profile) = profile.as_ref().filter(|p| p.stops()) {
                return emit(&bind::upgrade_answer(None, profile.clone()), format);
            }
            // Read again, planned and written by one library operation, so the
            // manifest it writes is the one it planned against.
            let _ = manifest;
            match statecraft_environment::apply::apply_consented_current(
                root,
                &declarations,
                &probe,
                &foreign,
                &clock,
                || adapters::pins(root),
                named,
            ) {
                Ok(consented) => match profile {
                    Some(profile) => emit(
                        &bind::upgrade_answer(Some(bind::consented_answer(consented)), profile),
                        format,
                    ),
                    None => emit(&bind::consented_answer(consented), format),
                },
                // The profile half was planned or applied before the adapter
                // half stopped: the answer keeps `setup` (section 3.4).
                Err(e) => match profile {
                    Some(profile) => emit(&bind::upgrade_error_answer(&e, profile), format),
                    None => emit(&bind::apply_error_answer(&e), format),
                },
            }
        }
        Verb::Doctor => {
            let manifest = manifest.unwrap_or_else(|| Manifest::new(adapters::pins(root)));
            match statecraft_environment::doctor::doctor(
                root,
                &manifest,
                &declarations,
                &probe,
                &foreign,
                &UnobservedShadows,
                &adapters::observed(root),
                // Spec 112: an adopted file on the closed authored-input list
                // is the project's to edit, so an edit is information.
                &statecraft_home::producer::is_authored_input,
            ) {
                Ok(mut report) => {
                    report.run_path = run_path;
                    // Spec 029 section 3.3: the judge this project resolves,
                    // never a separately probed PATH binary.
                    report
                        .notes
                        .extend(statecraft_cli::judge::doctor_notes(root));
                    // Spec 116 section 3.2: the question policy, read as
                    // `run` reads it, as information.
                    report
                        .notes
                        .extend(statecraft_cli::question_policy::doctor_note(root));
                    // Spec 002 section 3.25 names `doctor` as one of the four
                    // things that stay possible while managed execution is
                    // refused. The comparison needs a product home, which the
                    // crate that owns `doctor` cannot see, so it is made here
                    // and reported beside everything else the diagnostic found.
                    let standing = statecraft_home::required::evaluate(
                        &statecraft_home::home::Layout::new(home),
                        &manifest,
                        None,
                    );
                    if let Some(finding) = statecraft_home::required::doctor_finding(&standing) {
                        report.findings.push(finding);
                    }
                    // Spec 026: recorded, journaled and rendered ownership,
                    // compared. The rendering is `init plan`'s preflight and
                    // the declarations `env plan` reads; both write nothing.
                    let mut rendering = statecraft_cli::manage::rendering(home, root);
                    if let statecraft_environment::ownership::RenderingFact::Computed(r) =
                        &mut rendering
                    {
                        r.name_declarations(&declarations);
                    }
                    statecraft_environment::ownership::report(
                        root,
                        &manifest,
                        &rendering,
                        &mut report,
                    );
                    match remote {
                        None => emit(&bind::doctor_answer(report), format),
                        Some(ask) => {
                            // Spec 012: the six results and the per-field
                            // desired-state comparison, read-only.
                            let (results, comparison) = statecraft_home::setup::remote_report(
                                root,
                                &manifest,
                                &statecraft_home::setup::GhHost::default(),
                                ask.head.as_deref(),
                            );
                            emit(
                                &bind::doctor_remote_answer(report, results, comparison),
                                format,
                            )
                        }
                    }
                }
                Err(e) => emit(&bind::plan_error_answer(root, &e), format),
            }
        }
        // Handled above, and by the four `project` verbs in `run`.
        _ => Exit::Usage.code(),
    }
}

fn emit<T: serde::Serialize>(answer: &Answer<T>, format: Format) -> i32 {
    print!("{}", answer.render(format));
    answer.exit.code()
}

/// A failure no request asked for: a product store (registry, journal, lock,
/// record) that could not be read or written. Its kind is the exit's default,
/// `io` (spec 007 section 3.2).
fn fail(detail: &str, format: Format) -> i32 {
    let answer = Answer::new(detail.to_string(), Exit::Failed, detail);
    print!("{}", answer.render(format));
    Exit::Failed.code()
}

/// A usage error: text on stderr, or under `--json` the envelope on stdout
/// with `error.kind` `usage` (spec 007 section 3.3). Exit 3 either way.
fn usage(format: Format, message: String) -> i32 {
    match format {
        Format::Human => eprintln!("{message}"),
        Format::Json(verb) => print!("{}", usage_envelope(&verb.dotted(), &message)),
    }
    Exit::Usage.code()
}

/// The registration a typed path names, as the root it was stored under.
///
/// Spec 003 section 3.1.4 rule 7 and section 5 (2026-09-23): the register
/// compares paths component-wise, so `<root>/` and `<root>/.` name the same
/// registration, and every record this product keeps per repository is keyed
/// by the stored root rather than by what was typed. Passing the typed path on
/// would give one repository a second lock, run record and journal.
fn registered(registry: &Registry, typed: &std::path::Path) -> Result<PathBuf, Answer<String>> {
    use statecraft_run::repository::{Unresolved, resolve};
    match resolve(registry, typed) {
        Ok(registration) => Ok(registration.root.clone()),
        Err(Unresolved::NotRegistered) => Err(bind::unregistered_answer(typed)),
        Err(Unresolved::SameDirectory(roots)) => Err(bind::same_directory_answer(typed, &roots)),
    }
}

/// As [`registered`], for a verb that does not require registration: an
/// unregistered path is used as typed, and a registered one as stored.
fn stored_or_typed(
    registry: &Registry,
    typed: &std::path::Path,
) -> Result<PathBuf, Answer<String>> {
    use statecraft_run::repository::{Unresolved, resolve};
    match resolve(registry, typed) {
        Ok(registration) => Ok(registration.root.clone()),
        Err(Unresolved::NotRegistered) => Ok(typed.to_path_buf()),
        Err(Unresolved::SameDirectory(roots)) => Err(bind::same_directory_answer(typed, &roots)),
    }
}

/// Make a path absolute without touching the filesystem's opinion of it.
///
/// Spec 002 refuses a relative path outright, so this exists only to turn what
/// an operator typed into what the register stores. It does not canonicalize:
/// resolving symlinks would record a path the operator did not name.
fn absolute(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() {
        return p;
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(p),
        Err(_) => p,
    }
}

fn boundary_refused(detail: &str, format: Format) -> i32 {
    emit(
        &Answer::new(
            serde_json::json!({ "outcome": "refused", "reason": "boundary-unavailable", "detail": detail, "platform": std::env::consts::OS }),
            Exit::Refused,
            format!("statecraft: boundary unavailable: {detail}"),
        ),
        format,
    )
}
