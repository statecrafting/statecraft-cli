//! `accept`: the sequence, and nothing but the sequence.
//!
//! Added by spec `006`'s additive `extends` edge. Every judgement here comes
//! from `statecraft_acceptance`; what this module contributes is the order, the
//! three observations only the caller can make (what the candidate is, what
//! changed, and what the base's authority-set bytes are), and the invocation
//! spec 005 section 3.3.1 deliberately keeps out of the library.
//!
//! # Why the invocations are here and not there
//!
//! Spec 005 section 3.3.1 rule 3: the acceptance library reads the delta
//! report's bytes and does not run it, because spec 001 section 3.5 requires
//! every authority-set member to be read at the **trusted base** and a candidate
//! that chose its own classifier would classify itself. Rule 2 adds that the
//! binary is resolved independently of the candidate. So `spec-spine delta` is
//! run here, in the **target** rather than in the prepared workspace, with the
//! base and the candidate named explicitly.
//!
//! This is the caller side the decision record assigns to the `accept` binding: the reader
//! landed in #20, and the verb that obtains a report is this one.

use statecraft_acceptance::absence::{Absence, Recorded};
use statecraft_acceptance::authority::{self, Declared, DeltaReport, NoDeltaReport};
use statecraft_acceptance::delivery::{self, DeliveryCheck};
use statecraft_acceptance::delta::SpecSpineDeltaReport;
use statecraft_acceptance::independence::Check;
use statecraft_acceptance::independence::SuiteResult;
use statecraft_acceptance::judged::{Base, Candidate, Judged, NoAcceptance, Policy};
use statecraft_acceptance::outcome::Acceptance;
use statecraft_acceptance::receipt::{MintContext, mint};
use std::path::Path;

/// How long one suite process, and the delivery check, may run (spec 005
/// section 3.19; spec 107 section 3.2).
const SUITE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(600);

/// The authority set this repository declares, by path.
///
/// Spec 005 section 3.3 case 2: the repository-artifact members are declared
/// **here, by path**, and the delta report's class for such a path is detail
/// rather than a membership answer. These are the four this repository has:
/// the check suite, the verifier, the hooks, and the acceptance instructions
/// that live outside a `spec.md`.
pub fn declared_authority_set() -> Declared {
    Declared::none()
        .declaring("Makefile", "check-suite")
        .declaring(".github/workflows/", "check-suite")
        .declaring("scripts/", "verifier")
        .declaring(".claude/", "hooks")
        .declaring("spec-spine.toml", "acceptance-instructions")
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = statecraft_run::trusted_git::output(dir, args).ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Identify the candidate in a prepared workspace.
///
/// Three facts, each observed rather than assumed: the sha, whether the work
/// tree was clean, and which paths were dirty when it was not. `head_stable` is
/// the caller's to decide from the run record, so it is a parameter.
#[cfg(test)]
fn identify_candidate(workspace: &Path, head_stable: bool) -> Result<Candidate, NoAcceptance> {
    let sha = git(workspace, &["rev-parse", "HEAD"]).ok_or_else(|| {
        NoAcceptance::CandidateUnidentified {
            detail: format!("HEAD does not resolve in {}", workspace.display()),
        }
    })?;
    let status = git(workspace, &["status", "--porcelain"]).ok_or_else(|| {
        NoAcceptance::CandidateUnidentified {
            detail: format!("the work tree in {} cannot be read", workspace.display()),
        }
    })?;
    let dirty_paths: Vec<String> = status
        .lines()
        .filter_map(|l| l.get(3..).map(str::to_string))
        .collect();
    Ok(Candidate {
        sha,
        work_tree_clean: dirty_paths.is_empty(),
        head_stable,
        dirty_paths,
    })
}

/// The policy digest, computed over the authority set's bytes **at the base**.
///
/// Read with `git show <base>:<path>`, so the bytes are the base's and not the
/// candidate's. A member the base does not carry contributes nothing rather
/// than an error: a repository that has not yet written a hooks directory has
/// no hooks to digest. What cannot be computed at all is a **refusal** (spec
/// 006 section 3.10), because a digest nobody can compute identifies no policy.
pub fn policy_digest(
    target: &Path,
    base: &str,
    declared: &Declared,
) -> Result<Policy, NoAcceptance> {
    let mut material = Vec::new();
    let mut any = false;
    for member in &declared.members {
        // `git ls-tree -r --name-only <base> -- <prefix>` names every path the
        // base carries under the prefix, so a prefix and a file are handled the
        // same way and neither needs a special case.
        let listed = git(
            target,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                base,
                "--",
                &member.path_prefix,
            ],
        )
        .ok_or_else(|| NoAcceptance::PolicyDigestUncomputable {
            detail: format!("{base} does not resolve in {}", target.display()),
        })?;
        for path in listed.lines().filter(|l| !l.is_empty()) {
            let Some(bytes) = git(target, &["show", &format!("{base}:{path}")]) else {
                continue;
            };
            any = true;
            material.extend_from_slice(member.member.as_bytes());
            material.push(0);
            material.extend_from_slice(path.as_bytes());
            material.push(0);
            material.extend_from_slice(bytes.as_bytes());
            material.push(0);
        }
    }
    if !any {
        return Err(NoAcceptance::PolicyDigestUncomputable {
            detail: format!(
                "no declared authority-set path exists at {base}, so there is no policy to digest"
            ),
        });
    }
    Ok(Policy {
        digest: statecraft_environment::digest::digest_bytes(&material),
    })
}

/// Every path the candidate changed relative to the base.
pub fn changed_paths(workspace: &Path, base: &str, candidate: &str) -> Vec<String> {
    git(
        workspace,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--name-only",
            &format!("{base}..{candidate}"),
        ],
    )
    .map(|t| {
        t.lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// Spec 105 section 3.1 rule 1: every path the base carries that the
/// candidate modified or removed, with rename detection off, so a moved file
/// is its removal plus an addition and an added file is not listed.
fn modified_or_removed(target: &Path, base: &str, candidate: &str) -> Vec<String> {
    git(
        target,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--name-only",
            "--diff-filter=a",
            &format!("{base}..{candidate}"),
        ],
    )
    .map(|t| {
        t.lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// Whether a suite command runs spec-spine with `--json`, judged by its words
/// rather than substrings: a word whose last path segment is `spec-spine`, and
/// a `--json` word. A path such as `out/spec-spine-report.json` is neither.
fn invokes_spec_spine_json(command: &str) -> bool {
    let words = || command.split_whitespace();
    words().any(|word| word.rsplit('/').next() == Some("spec-spine"))
        && words().any(|word| word == "--json")
}

/// Obtain spec-spine's change classification for this candidate.
///
/// Run in the **target**, against the base and the candidate by name. A report
/// that cannot be obtained or cannot be read becomes [`NoDeltaReport`], whose
/// reason spec 005 section 3.3.3 constrains: it says what was asked for and what
/// came back, names the installed version, and asserts nothing about what a
/// release carries.
pub fn obtain_delta_report(
    target: &Path,
    base: &str,
    candidate: &str,
    spec_spine_version: &str,
) -> Box<dyn DeltaReport> {
    match read_delta_report(target, base, candidate) {
        Some(report) => Box::new(report),
        None => Box::new(NoDeltaReport {
            spec_spine_version: spec_spine_version.to_string(),
        }),
    }
}

/// The report itself, when one was obtained and read.
fn read_delta_report(target: &Path, base: &str, candidate: &str) -> Option<SpecSpineDeltaReport> {
    let program = crate::judge::program(target).ok()?;
    let output = std::process::Command::new(program)
        .args(["delta", "--base", base, "--head", candidate, "--json"])
        .current_dir(target)
        .output()
        .ok()?;
    SpecSpineDeltaReport::from_envelope_json(&output.stdout).ok()
}

/// The authority-set paths a candidate touched (spec 082 section 3.5): each
/// changed path a declared member covers, the environment manifest, and each
/// path whose class in the delta report witnesses a corpus-side member. The
/// membership answers are spec 005 section 3.3's; this lists the paths behind
/// them and decides nothing.
fn authority_paths(
    changed: &[String],
    declared: &Declared,
    report: Option<&SpecSpineDeltaReport>,
) -> Vec<String> {
    use statecraft_acceptance::delta::{ClassReading, reading_of};
    let mut paths: Vec<String> = changed
        .iter()
        .filter(|p| !declared.touched_by(p).is_empty() || *p == authority::ENVIRONMENT_MANIFEST)
        .cloned()
        .collect();
    for change in report.iter().flat_map(|r| &r.report().changes) {
        if change
            .classes
            .iter()
            .any(|class| matches!(reading_of(class, &change.path), ClassReading::Member(_)))
        {
            paths.push(change.path.clone());
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

/// What `accept` identified on the way to its answer, for the acceptance
/// record of spec 082 section 3.5. Each member is set when it is known and
/// left as it was otherwise, so an acceptance that stopped early records
/// what it had.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Formed {
    /// The candidate identity: the commit of the attempt's branch.
    pub candidate: Option<String>,
    /// The policy digest at the base.
    pub policy_digest: Option<String>,
    /// The authority-set paths the candidate touched.
    pub authority_paths: Vec<String>,
    /// Spec 081 section 3.5: what identification left unread. Set when the
    /// workspace was read to its end.
    pub exclusions: Option<statecraft_run::candidate::Exclusions>,
    /// Spec 107 section 3.4: the declared delivery check's outcome, when one
    /// was declared and the spec's Verification passed.
    pub delivery_check: Option<DeliveryCheck>,
    /// Spec 138 section 3.1: the suite's checks, tails included, set when the
    /// declared suite was run to its end.
    pub suite: Option<Vec<Check>>,
    /// Spec 128 section 3.6: whether the candidate stayed in its spec's
    /// territory, set when the suite was run and the candidate classed.
    pub scope: Option<statecraft_run::review::Scope>,
}

/// Everything `accept` needs that is not read from the record.
#[derive(Debug, Clone)]
pub struct Context {
    /// Which repository.
    pub repository: String,
    /// The spec-spine version, so a reason can name what answered.
    pub spec_spine_version: String,
    /// The adapter's version.
    pub adapter_version: String,
    /// The attempt identity.
    pub attempt: String,
    /// The spec whose declared acceptance is the suite.
    pub spec_id: String,
    /// Spec 131 section 3.8: the return this attempt revises a draft for.
    /// Its acceptance replaces the declared suite with the revision checks.
    pub revise: Option<Result<statecraft_run::spec_return::Entry, String>>,
}

/// Judge one completed attempt.
///
/// Every decision is an owning crate's: [`authority::evaluate`] for the
/// authority-set rule, [`SuiteSource::run_suite`] for the suite, [`mint`] for
/// the receipt. What is here is the order they run in.
pub fn judge(
    target: &Path,
    home: &Path,
    workspace: &Path,
    base_commit: &str,
    head_stable: bool,
    context: &Context,
) -> (Acceptance, Option<SuiteResult>, Recorded<String>) {
    let (acceptance, suite, freshness, _) = judge_with_diagnostic(
        target,
        home,
        workspace,
        base_commit,
        head_stable,
        context,
        None,
        &mut Formed::default(),
    );
    (acceptance, suite, freshness)
}

/// A failed boundary preparation step, carried beside the not-attempted answer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundaryDiagnostic {
    /// Platform that refused launch.
    pub platform: String,
    /// Preparation step that failed.
    pub step: String,
    /// Concrete failure detail.
    pub detail: String,
}

/// Why a candidate could not be prepared for judging.
enum Unprepared {
    /// The boundary could not be established: the step and its detail.
    Boundary(&'static str, String),
    /// The boundary held and the candidate could not be identified.
    Unidentified(NoAcceptance),
}

/// The admitted boundary and the candidate identified inside it.
struct Prepared {
    executable: std::path::PathBuf,
    path: String,
    admitted: statecraft_home::confinement::Admission,
    variables: std::collections::BTreeMap<String, String>,
    base_export: crate::coverage::Export,
    candidate: Candidate,
    /// The reference that names the candidate: the one the attempt recorded
    /// (spec 084 section 3.7), or its branch.
    reference: String,
    /// Spec 081 section 3.5: what identification left unread.
    excluded: statecraft_run::candidate::Exclusions,
}

/// Admit the suite boundary, import the attempt's objects and identify the
/// candidate (spec 005 section 3.19 rules 1 and 2). `attempt` is
/// `<run-id>/<number>`.
fn prepare(
    target: &Path,
    home: &Path,
    workspace: &Path,
    base_commit: &str,
    head_stable: bool,
    attempt: &str,
    recorded: Option<&statecraft_run::candidate::Record>,
) -> Result<Prepared, Unprepared> {
    let boundary =
        |step: &'static str, detail: &dyn ToString| Unprepared::Boundary(step, detail.to_string());
    let (run_id, number) = match attempt.rsplit_once('/') {
        Some((run, number)) => match number.parse::<u32>() {
            Ok(number) => (run, number),
            Err(error) => return Err(boundary("attempt-identity", &error)),
        },
        None => return Err(boundary("attempt-identity", &"preparation refused")),
    };
    let places = statecraft_home::launch::Places::of(home, target);
    let identity = statecraft_home::launch::AttemptIdentity {
        run_id: run_id.into(),
        attempt: number,
    };
    let exchange = identity.exchange_dir(&places);
    let executable = statecraft_adapter::boundary::own_program()
        .map_err(|error| boundary("current-executable", &error))?;
    let path = std::env::var("PATH").unwrap_or_default();
    let admitted = statecraft_home::confinement::admit(
        statecraft_home::confinement::Roots {
            home,
            target,
            workspace,
            exchange: &exchange,
            records: &places.records,
            gate: None,
            questions: None,
            git_writes: vec![],
            provider: false,
            authenticated: false,
            credential: None,
            witness: false,
        },
        &executable,
        &path,
    )
    .map_err(|error| boundary("admission", &error))?;
    let mut variables = std::collections::BTreeMap::from([("PATH".into(), path.clone())]);
    variables.extend(admitted.variables.clone());
    let Some(scratch) = variables.get("TMPDIR") else {
        return Err(boundary("cache-root", &"admission supplied no TMPDIR"));
    };
    let cache = Path::new(scratch).join("suite-cache");
    std::fs::create_dir(&cache)
        .map_err(|error| boundary("cache-root", &format!("{}: {error}", cache.display())))?;
    for name in [
        "HOME",
        "CARGO_HOME",
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "npm_config_cache",
        "PIP_CACHE_DIR",
        "GOCACHE",
        "GOMODCACHE",
        "NUGET_PACKAGES",
    ] {
        let directory = cache.join(name);
        std::fs::create_dir(&directory).map_err(|error| {
            boundary(
                "cache-directory",
                &format!("{}: {error}", directory.display()),
            )
        })?;
        variables.insert(name.into(), directory.display().to_string());
    }
    if let Some(operator_home) = std::env::var_os("HOME") {
        variables.insert(
            "RUSTUP_HOME".into(),
            Path::new(&operator_home)
                .join(".rustup")
                .display()
                .to_string(),
        );
    }
    variables.insert(
        "GIT_OBJECT_DIRECTORY".into(),
        exchange.join("objects").display().to_string(),
    );
    let common = statecraft_run::trusted_git::common(target)
        .map_err(|error| boundary("trusted-git", &error))?;
    variables.insert(
        "GIT_ALTERNATE_OBJECT_DIRECTORIES".into(),
        common.join("objects").display().to_string(),
    );
    // Spec 084 section 3.7: a recorded candidate is the commit the
    // supervisor built, named by a reference no session can write, and
    // nothing is imported or read from the attempt's own object directory.
    // An attempt that records none is identified from its branch, as before.
    let (reference, verified_head) = match recorded {
        Some(record) => match (&record.reference, &record.commit) {
            (Some(reference), Some(commit)) => (reference.clone(), commit.clone()),
            _ => {
                return Err(Unprepared::Unidentified(
                    NoAcceptance::CandidateUnidentified {
                        detail: "the recorded candidate names no commit".into(),
                    },
                ));
            }
        },
        None => {
            let imported = statecraft_home::confinement::import_objects(
                &admitted, target, workspace, run_id, &variables,
            )
            .map_err(|error| boundary("object-import", &error))?;
            let Some(head) = imported["head"].as_str() else {
                return Err(boundary("imported-head", &"preparation refused"));
            };
            (
                format!("refs/heads/statecraft/{run_id}/work"),
                head.to_string(),
            )
        }
    };
    variables.remove("GIT_OBJECT_DIRECTORY");
    variables.remove("GIT_ALTERNATE_OBJECT_DIRECTORIES");
    let held_workspace = statecraft_adapter::boundary::DataRoot::open(workspace)
        .map_err(|error| boundary("workspace-handle", &error))?;
    let base_export = crate::coverage::export(target, base_commit)
        .map_err(|error| boundary("base-export", &error))?;
    let (candidate, excluded) = identify_private_candidate(
        target,
        &held_workspace,
        &base_export.tree(),
        &reference,
        &verified_head,
        head_stable,
    )
    .map_err(Unprepared::Unidentified)?;
    Ok(Prepared {
        executable,
        path,
        admitted,
        variables,
        base_export,
        candidate,
        reference,
        excluded,
    })
}

/// The candidate identity, recomputed now by the rule acceptance used (spec
/// 082 section 3.3 condition 3): the commit the attempt recorded as its
/// candidate (spec 084 section 3.7), or for an attempt that recorded none the
/// commit of its branch after a verified import, with the workspace compared
/// to it as data. `attempt` is `<run-id>/<number>`.
///
/// # Errors
///
/// Why no candidate could be identified, in words.
pub fn candidate_now(
    target: &Path,
    home: &Path,
    workspace: &Path,
    base_commit: &str,
    attempt: &str,
    recorded: Option<&statecraft_run::candidate::Record>,
) -> Result<Candidate, String> {
    match prepare(
        target,
        home,
        workspace,
        base_commit,
        true,
        attempt,
        recorded,
    ) {
        Ok(prepared) => Ok(prepared.candidate),
        Err(Unprepared::Boundary(step, detail)) => Err(format!("boundary {step}: {detail}")),
        Err(Unprepared::Unidentified(reason)) => Err(format!("{reason:?}")),
    }
}

/// Judge with a structured platform and failed-step diagnostic on refusal.
///
/// `formed` receives the exclusions when the workspace was read to its end
/// (spec 081 section 3.5), and beside them what was
/// identified on the way, for the acceptance record (spec 082 section 3.5).
#[allow(clippy::too_many_arguments)]
pub fn judge_with_diagnostic(
    target: &Path,
    home: &Path,
    workspace: &Path,
    base_commit: &str,
    head_stable: bool,
    context: &Context,
    recorded: Option<&statecraft_run::candidate::Record>,
    formed: &mut Formed,
) -> (
    Acceptance,
    Option<SuiteResult>,
    Recorded<String>,
    Option<BoundaryDiagnostic>,
) {
    let Prepared {
        executable,
        path,
        admitted,
        variables,
        base_export,
        candidate,
        reference,
        excluded,
    } = match prepare(
        target,
        home,
        workspace,
        base_commit,
        head_stable,
        &context.attempt,
        recorded,
    ) {
        Ok(prepared) => prepared,
        Err(Unprepared::Boundary(step, detail)) => return boundary_unavailable(step, detail),
        Err(Unprepared::Unidentified(reason)) => {
            return (Acceptance::None { reason }, None, absent(), None);
        }
    };
    formed.exclusions = Some(excluded);
    formed.candidate = Some(candidate.sha.clone());
    let declared = declared_authority_set();
    let policy = match policy_digest(target, base_commit, &declared) {
        Ok(p) => p,
        Err(reason) => return (Acceptance::None { reason }, None, absent(), None),
    };
    formed.policy_digest = Some(policy.digest.clone());

    let mut checks = Vec::new();
    // Spec 131 section 3.8: a revision of a returned draft is judged by its
    // own checks, in place of the declared suite.
    if let Some(entry) = &context.revise {
        let judged = entry
            .as_ref()
            .map_err(|detail| statecraft_run::spec_return::NotAccepted {
                word: "unknown-return".to_string(),
                detail: detail.clone(),
            });
        match judged
            .and_then(|entry| crate::spec_return::judge_revision(target, &candidate.sha, entry))
        {
            Ok(ran) => checks = ran,
            Err(refused) => {
                return (
                    Acceptance::Failed {
                        reason: statecraft_acceptance::receipt::NoReceipt::ReviseNotAccepted {
                            revise_word: refused.word,
                            detail: refused.detail,
                        },
                    },
                    None,
                    absent(),
                    None,
                );
            }
        }
    }
    let program = match crate::judge::program(target) {
        Ok(program) => program,
        Err(error) => return boundary_unavailable("judge-program", error.to_string()),
    };
    if let Err(error) = admitted.boundary.resolve(Path::new(&program), &path) {
        return boundary_unavailable("judge-resolution", error.to_string());
    }
    let commands = if context.revise.is_some() {
        Vec::new()
    } else {
        match statecraft_adapter::coverage::read_plan(
            &program,
            &base_export.tree(),
            &context.spec_id,
        ) {
            Ok(plan) => plan.commands,
            Err(error) => return boundary_unavailable("suite-plan", error.to_string()),
        }
    };
    for command in &commands {
        // Re-test before every suite process, not once: each command is a new
        // process under the same policy. The probe removes its workspace file
        // and fails the self-test (`workspaceCleanup`) if it cannot, so no
        // command sees a probe artifact.
        if let Err(error) = admitted.retest(&executable) {
            return boundary_unavailable("self-test", error.to_string());
        }
        let shell = match admitted.boundary.resolve(Path::new("/bin/sh"), &path) {
            Ok(shell) => shell,
            Err(error) => return boundary_unavailable("shell-resolution", error.to_string()),
        };
        match statecraft_adapter::supervisor::capture_confined(
            &shell,
            &["-c", command],
            workspace,
            &variables,
            b"",
            SUITE_DEADLINE,
            &admitted.boundary,
        ) {
            Ok(output) if !output.timed_out && output.surviving_processes.is_none() => {
                let text = String::from_utf8_lossy(&output.stdout);
                let report: Option<serde_json::Value> =
                    serde_json::from_slice(&output.stdout).ok().or_else(|| {
                        let start = text.find("{\n  \"exitCode\"")?;
                        serde_json::from_str(&text[start..]).ok()
                    });
                let structured = report.as_ref().and_then(|report| {
                    report
                        .get("ok")
                        .and_then(serde_json::Value::as_bool)
                        .or_else(|| {
                            report
                                .get("outcome")
                                .or_else(|| report.pointer("/report/outcome"))
                                .and_then(serde_json::Value::as_str)
                                .map(|word| matches!(word, "ok" | "passed"))
                        })
                });
                let code = output.code.unwrap_or(-1);
                let check = if invokes_spec_spine_json(command) && structured.is_none() {
                    Check::missing_report(command, code)
                } else {
                    Check::ran(command, code, structured)
                };
                checks.push(check.with_streams(&output.stdout, &output.stderr));
            }
            Ok(_) => checks.push(Check::did_not_run(
                command,
                "suite deadline or surviving process",
            )),
            Err(error) => return boundary_unavailable("suite-launch", error.to_string()),
        }
    }
    if context.revise.is_none() {
        formed.suite = Some(checks.clone());
    }
    let mut suite = SuiteResult::new(checks, None);
    suite.confinement = Some(admitted.boundary.record().clone());
    // Spec 107 section 3.2: the repository's declared delivery check, once,
    // after every Verification command passed and before the head is read
    // again.
    if suite.passed() {
        let run = Runner {
            admitted: &admitted,
            executable: &executable,
            path: &path,
            workspace,
            variables: &variables,
        };
        match run.delivery_check(target, base_commit) {
            Ok(check) => suite.delivery_check = check,
            Err(error) => return boundary_unavailable("self-test", error),
        }
        formed.delivery_check = suite.delivery_check.clone();
    }
    // Generated suite files are not part of the candidate. Re-read only the
    // candidate's reference from the trusted common directory after execution.
    let after_head = statecraft_run::trusted_git::private_reference(target, &reference).ok();
    let mut after = candidate.clone();
    after.head_stable &= after_head.as_deref() == Some(candidate.sha.as_str());
    let judged = Judged {
        candidate: after,
        base: Base {
            sha: base_commit.into(),
        },
        policy,
    };
    if !suite.ran() {
        return (
            Acceptance::None {
                reason: NoAcceptance::SuiteDidNotRun {
                    unrun_checks: suite.unrun_count(),
                },
            },
            Some(suite),
            absent(),
            None,
        );
    }

    // Spec 131 section 3.8 check 1 confined a revision to the subject's own
    // spec.md and the shards a refresh writes, so there is no authority-set
    // path to classify: the plan's authority effect (check 3) is its verdict.
    let (authority_change, touched) = if context.revise.is_some() {
        (None, Vec::new())
    } else {
        let paths = changed_paths(target, base_commit, &candidate.sha);
        let read = read_delta_report(target, base_commit, &candidate.sha);
        // Spec 105: another spec's text is an authority-set path, listed in the
        // record and held whatever the evaluation below concluded.
        let other_specs = authority::other_spec_texts(
            &modified_or_removed(target, base_commit, &candidate.sha),
            &context.spec_id,
        );
        // Spec 128: a path outside the spec's territory is held the same way.
        let scope = crate::scope::of(crate::scope::Asked {
            target,
            base: base_commit,
            base_tree: &base_export.tree(),
            candidate: &candidate.sha,
            attempt: &context.attempt,
            spec: &context.spec_id,
            program: &program,
            version: &context.spec_spine_version,
        });
        formed.authority_paths = authority_paths(&paths, &declared, read.as_ref());
        formed.authority_paths.extend(other_specs.iter().cloned());
        let strayed = scope.paths.iter().filter(|p| p.held());
        formed
            .authority_paths
            .extend(strayed.map(|p| p.path.clone()));
        formed.authority_paths.sort();
        formed.authority_paths.dedup();
        let report: Box<dyn DeltaReport> = match read {
            Some(report) => Box::new(report),
            None => Box::new(NoDeltaReport {
                spec_spine_version: context.spec_spine_version.clone(),
            }),
        };
        let verdict = authority::holding_other_spec_texts(
            authority::evaluate(&paths, &declared, report.as_ref()),
            &other_specs,
        );
        let verdict = statecraft_acceptance::scope::holding(verdict, &scope);
        formed.scope = Some(scope);

        let authority_change = if verdict.may_accept_on_own_suite {
            None
        } else {
            Some(verdict.note.clone())
        };
        (authority_change, verdict.repository_members_touched.clone())
    };

    let mint_context = MintContext {
        repository: context.repository.clone(),
        product_version: env!("CARGO_PKG_VERSION").to_string(),
        spec_spine_version: context.spec_spine_version.clone(),
        adapter_version: context.adapter_version.clone(),
        attempt: context.attempt.clone(),
        authority_paths_touched: touched,
        // Spec 029 section 3.3: the receipt names the judge the suite ran.
        judge: crate::judge::selection(target).record(),
    };

    match mint(&judged, &suite, &mint_context, authority_change) {
        Ok(receipt) => {
            let freshness = Recorded::Present("current".to_string());
            (
                Acceptance::Accepted {
                    receipt: Box::new(receipt),
                },
                Some(suite),
                freshness,
                None,
            )
        }
        Err(reason) => (Acceptance::Failed { reason }, Some(suite), absent(), None),
    }
}

/// The boundary and environment a suite process runs with.
struct Runner<'a> {
    admitted: &'a statecraft_home::confinement::Admission,
    executable: &'a Path,
    path: &'a str,
    workspace: &'a Path,
    variables: &'a std::collections::BTreeMap<String, String>,
}

impl Runner<'_> {
    /// Spec 107 sections 3.2 and 3.3: run the check the base declares, if it
    /// declares one. A boundary that fails its re-test is the error; every
    /// other way the check does not run to an answer is its `unknown` state.
    fn delivery_check(&self, target: &Path, base: &str) -> Result<Option<DeliveryCheck>, String> {
        let command = match declared_check_at(target, base) {
            Ok(None) => return Ok(None),
            Ok(Some(command)) => command,
            Err(malformed) => return Ok(Some(DeliveryCheck::did_not_run(&[], &malformed))),
        };
        self.admitted
            .retest(self.executable)
            .map_err(|error| error.to_string())?;
        let unknown = |reason: String| Ok(Some(DeliveryCheck::did_not_run(&command, &reason)));
        let program = match self
            .admitted
            .boundary
            .resolve(Path::new(&command[0]), self.path)
        {
            Ok(program) => program,
            Err(error) => return unknown(format!("{} does not resolve: {error}", command[0])),
        };
        let args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
        match statecraft_adapter::supervisor::capture_confined(
            &program,
            &args,
            self.workspace,
            self.variables,
            b"",
            SUITE_DEADLINE,
            &self.admitted.boundary,
        ) {
            Ok(output) if !output.timed_out && output.surviving_processes.is_none() => Ok(Some(
                DeliveryCheck::ran(&command, output.code.unwrap_or(-1))
                    .with_streams(&output.stdout, &output.stderr),
            )),
            Ok(_) => unknown("deadline or surviving process".into()),
            Err(error) => unknown(format!("could not be started: {error}")),
        }
    }
}

/// The delivery check declared at the base (spec 107 section 3.1), read
/// through the trusted Git and never from the candidate.
fn declared_check_at(target: &Path, base: &str) -> Result<Option<Vec<String>>, String> {
    const PATH: &str = delivery::DECLARATION_PATH;
    let git = |args: &[&str]| match statecraft_run::trusted_git::output(target, args) {
        Ok(out) if out.status.success() => Ok(out.stdout),
        Ok(out) => Err(format!(
            "{PATH} at {base} cannot be read: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Err(e) => Err(format!("{PATH} at {base} cannot be read: {e}")),
    };
    let listed = git(&["ls-tree", "--name-only", base, "--", PATH])?;
    if listed.iter().all(u8::is_ascii_whitespace) {
        return delivery::declared(None);
    }
    delivery::declared(Some(&git(&["show", &format!("{base}:{PATH}")])?))
}

fn boundary_unavailable(
    step: &str,
    detail: impl ToString,
) -> (
    Acceptance,
    Option<SuiteResult>,
    Recorded<String>,
    Option<BoundaryDiagnostic>,
) {
    (
        Acceptance::NotAttempted {
            reason: statecraft_acceptance::judged::NotAttemptedReason::BoundaryUnavailable,
            refusal_count: None,
        },
        None,
        absent(),
        Some(BoundaryDiagnostic {
            platform: std::env::consts::OS.into(),
            step: step.into(),
            detail: detail.to_string(),
        }),
    )
}

fn identify_private_candidate(
    target: &Path,
    workspace: &statecraft_adapter::boundary::DataRoot,
    base_tree: &Path,
    reference: &str,
    verified_head: &str,
    head_stable: bool,
) -> Result<(Candidate, statecraft_run::candidate::Exclusions), NoAcceptance> {
    let identify = |detail: String| NoAcceptance::CandidateUnidentified { detail };
    let held = statecraft_run::trusted_git::private_reference(target, reference)
        .ok()
        .ok_or_else(|| identify(format!("{reference} has no object identity")))?;
    if held != verified_head {
        return Err(identify(format!(
            "{reference} holds {held}, not the candidate {verified_head}"
        )));
    }
    let sha = verified_head.to_string();
    // Spec 081 section 3.1: tracked is what the commit's tree holds. The
    // export is that tree and nothing else, so it is read whole.
    let export = crate::coverage::export(target, &sha).map_err(identify)?;
    let expected = statecraft_adapter::boundary::DataRoot::open(&export.tree())
        .and_then(|root| root.snapshot())
        .map_err(|e| identify(e.to_string()))?;
    let tracked = expected.keys().cloned().collect();
    // The one reading the build made too (spec 084 section 3.2).
    let (actual, excluded) =
        crate::candidate::read(workspace, &tracked, &Default::default(), base_tree)
            .map_err(identify)?;
    let mut dirty = Vec::new();
    for (path, entry) in &expected {
        if actual.get(path) != Some(entry) {
            dirty.push(path.display().to_string());
        }
    }
    // What was read and is not tracked is an untracked path the base does
    // not ignore: it is in the candidate, and it is dirty.
    dirty.extend(
        actual
            .keys()
            .filter(|path| !expected.contains_key(*path))
            .map(|path| path.display().to_string()),
    );
    dirty.sort();
    Ok((
        Candidate {
            sha,
            work_tree_clean: dirty.is_empty(),
            head_stable,
            dirty_paths: dirty,
        },
        crate::candidate::exclusions(&excluded),
    ))
}

/// The stem of the tail files of the delivery check (spec 138 section 3.3).
pub const DELIVERY_STEM: &str = "delivery-check";

/// Write each check's tails to its files, flushed, replacing the attempt's
/// earlier files (spec 138 section 3.2). `files` pairs a stem (`<n>` or
/// [`DELIVERY_STEM`]) with the tails to keep. Nothing is written when there
/// is nothing to keep.
///
/// # Errors
///
/// What could not be written, in words: the caller appends no record.
pub fn write_tails(
    dir: &Path,
    files: &[(String, &statecraft_run::review::Streams)],
) -> Result<(), String> {
    use std::io::Write as _;
    let fail = |what: &Path, error: std::io::Error| {
        format!(
            "the output tail {} could not be kept: {error}",
            what.display()
        )
    };
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(fail(dir, error)),
    }
    if files.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| fail(dir, e))?;
    for (stem, streams) in files {
        for (stream, tail) in [("stdout", &streams.stdout), ("stderr", &streams.stderr)] {
            let path = dir.join(format!("{stem}.{stream}"));
            let mut file = std::fs::File::create(&path).map_err(|e| fail(&path, e))?;
            file.write_all(tail.kept()).map_err(|e| fail(&path, e))?;
            file.sync_all().map_err(|e| fail(&path, e))?;
        }
    }
    Ok(())
}

/// What a tail file holds, against what the record says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailFile {
    /// The file exists and its bytes hash to the recorded digest.
    Matches(Vec<u8>),
    /// There is no such file.
    Missing,
    /// The file exists and its bytes do not hash to the recorded digest.
    Mismatch,
}

/// Read one tail file and compare it with the record (spec 138 section 3.4).
#[must_use]
pub fn read_tail(path: &Path, recorded: &statecraft_run::review::OutputTail) -> TailFile {
    match std::fs::read(path) {
        Err(_) => TailFile::Missing,
        Ok(bytes)
            if bytes.len() as u64 == recorded.kept
                && statecraft_environment::digest::digest_bytes(&bytes) == recorded.sha256 =>
        {
            TailFile::Matches(bytes)
        }
        Ok(_) => TailFile::Mismatch,
    }
}

/// The lines naming the first check that did not pass (spec 138 section
/// 3.4): the suite's entry, or failing that the delivery check. `dir` is the
/// attempt's directory of tail files. `None` when everything recorded passed.
#[must_use]
pub fn unpassed_lines(
    dir: &Path,
    acceptance: &statecraft_run::review::Acceptance,
) -> Option<String> {
    use statecraft_run::review::{DeliveryCheckState as State, Output};
    let state = |s: State| match s {
        State::Passed => "passed",
        State::Failed => "failed",
        State::Unknown => "unknown",
    };
    let tails = |stem: &str, output: Option<&Output>| -> String {
        let Some(output) = output else {
            return String::new();
        };
        let mut lines = String::new();
        for (stream, recorded) in [("stdout", &output.stdout), ("stderr", &output.stderr)] {
            let path = dir.join(format!("{stem}.{stream}"));
            let shown = match read_tail(&path, recorded) {
                TailFile::Matches(_) => format!(
                    "{} ({} of {} bytes)",
                    path.display(),
                    recorded.kept,
                    recorded.bytes
                ),
                TailFile::Missing => "tail missing".to_string(),
                TailFile::Mismatch => "tail does not match the record".to_string(),
            };
            lines.push_str(&format!("  {stream} tail: {shown}\n"));
        }
        lines
    };
    let suite = acceptance.suite.as_deref().unwrap_or_default();
    if let Some((index, entry)) = suite
        .iter()
        .enumerate()
        .find(|(_, e)| e.state != State::Passed)
    {
        let exit = entry
            .exit_code
            .map_or(String::new(), |c| format!(", exit {c}"));
        let why = entry
            .reason
            .as_ref()
            .map_or(String::new(), |r| format!(" ({r})"));
        return Some(format!(
            "Suite: {} of {} did not pass: `{}` {}{exit}{why}\n{}",
            index + 1,
            suite.len(),
            entry.command,
            state(entry.state),
            tails(&(index + 1).to_string(), entry.output.as_ref()),
        ));
    }
    let check = acceptance.delivery_check.as_ref().filter(|c| !c.passed())?;
    let exit = check
        .exit_code
        .map_or(String::new(), |c| format!(", exit {c}"));
    let why = check
        .reason
        .as_ref()
        .map_or(String::new(), |r| format!(" ({r})"));
    Some(format!(
        "Delivery check: `{}` {}{exit}{why}\n{}",
        check.command.join(" "),
        state(check.state),
        tails(DELIVERY_STEM, check.output.as_deref()),
    ))
}

fn absent() -> Recorded<String> {
    Recorded::Absent(Absence::NotRecorded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed_acceptance(checks: &[Check]) -> statecraft_run::review::Acceptance {
        statecraft_run::review::Acceptance {
            word: "failed".into(),
            reason: Some("suite-did-not-pass".into()),
            candidate: None,
            tree: None,
            base: "b".into(),
            policy_digest: None,
            receipt_digest: None,
            authority_paths: Vec::new(),
            contract: serde_json::Value::Null,
            delivery_check: None,
            suite: Some(checks.iter().map(Check::entry).collect()),
            scope: None,
        }
    }

    #[test]
    fn suite_detail_tails_are_written_shown_and_checked_against_the_record() {
        let long: Vec<u8> = (0..30_000u32).map(|n| b'a' + (n % 26) as u8).collect();
        let checks = [
            Check::ran("one", 0, None),
            Check::ran("two", 101, None).with_streams(&long, b"error: boom\n"),
            Check::ran("three", 0, None),
        ];
        let dir = tempfile::tempdir().unwrap();
        let attempt = dir.path().join("run").join("1");
        let streams = checks[1].streams.as_ref().unwrap();
        write_tails(&attempt, &[("2".to_string(), streams)]).unwrap();
        assert_eq!(
            std::fs::read(attempt.join("2.stdout")).unwrap(),
            &long[long.len() - 16_384..]
        );
        assert_eq!(
            std::fs::read(attempt.join("2.stderr")).unwrap(),
            b"error: boom\n"
        );

        let acceptance = failed_acceptance(&checks);
        let lines = unpassed_lines(&attempt, &acceptance).unwrap();
        assert!(lines.starts_with("Suite: 2 of 3 did not pass: `two` failed, exit 101\n"));
        assert!(lines.contains("stdout tail:") && lines.contains("(16384 of 30000 bytes)"));
        assert!(lines.contains("(12 of 12 bytes)"));

        // A file altered after the record was written is reported and not shown.
        std::fs::write(attempt.join("2.stderr"), b"error: forged\n").unwrap();
        let lines = unpassed_lines(&attempt, &acceptance).unwrap();
        assert!(lines.contains("stderr tail: tail does not match the record"));
        let recorded = acceptance.suite.as_ref().unwrap()[1]
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            read_tail(&attempt.join("2.stderr"), &recorded.stderr),
            TailFile::Mismatch
        );
        std::fs::remove_file(attempt.join("2.stdout")).unwrap();
        let lines = unpassed_lines(&attempt, &acceptance).unwrap();
        assert!(lines.contains("stdout tail: tail missing"));
    }

    #[test]
    fn suite_detail_a_command_past_the_deadline_is_unknown_with_a_reason_and_no_output() {
        let checks = [Check::did_not_run(
            "slow",
            "suite deadline or surviving process",
        )];
        let acceptance = failed_acceptance(&checks);
        let entry = &acceptance.suite.as_ref().unwrap()[0];
        assert!(entry.output.is_none() && entry.exit_code.is_none());
        let lines = unpassed_lines(Path::new("/nonexistent"), &acceptance).unwrap();
        assert!(lines.contains("`slow` unknown (suite deadline or surviving process)"));
        let json = serde_json::to_string(&acceptance).unwrap();
        assert!(!json.contains("stdoutBytes"));
    }

    #[test]
    fn spec_spine_json_is_recognised_by_words_not_substrings() {
        assert!(invokes_spec_spine_json(".bin/spec-spine verify 004 --json"));
        assert!(invokes_spec_spine_json("spec-spine gate --json"));
        assert!(!invokes_spec_spine_json(
            "tool --json --out /results/spec-spine-report.json"
        ));
        assert!(!invokes_spec_spine_json("spec-spine verify 004"));
        assert!(!invokes_spec_spine_json("cargo test --json-spec-spine"));
    }

    fn git_run(dir: &Path, args: &[&str]) {
        let out = crate::hermetic_git::command()
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git_run(dir.path(), &["init", "--quiet"]);
        git_run(dir.path(), &["config", "user.email", "t@example.com"]);
        git_run(dir.path(), &["config", "user.name", "t"]);
        std::fs::write(dir.path().join("Makefile"), b"gate:\n\ttrue\n").unwrap();
        git_run(dir.path(), &["add", "."]);
        git_run(dir.path(), &["commit", "--quiet", "-m", "one"]);
        dir
    }

    #[test]
    fn the_declared_authority_set_names_the_four_member_kinds() {
        let d = declared_authority_set();
        let members: Vec<&str> = d.members.iter().map(|m| m.member.as_str()).collect();
        for kind in [
            "check-suite",
            "verifier",
            "hooks",
            "acceptance-instructions",
        ] {
            assert!(members.contains(&kind), "{kind} is not declared");
        }
    }

    #[test]
    fn a_policy_digest_is_computed_over_the_bases_bytes_and_is_stable() {
        let target = repo();
        let base = git(target.path(), &["rev-parse", "HEAD"]).unwrap();
        let first = policy_digest(target.path(), &base, &declared_authority_set()).unwrap();

        // Change the candidate's copy. The digest is the BASE's, so it moves not
        // at all: a candidate that could change the policy it is judged under
        // would be judging itself.
        std::fs::write(target.path().join("Makefile"), b"gate:\n\tfalse\n").unwrap();
        let second = policy_digest(target.path(), &base, &declared_authority_set()).unwrap();
        assert_eq!(first.digest, second.digest);
    }

    #[test]
    fn a_base_that_carries_no_declared_path_cannot_be_digested_and_refuses() {
        let dir = tempfile::tempdir().unwrap();
        git_run(dir.path(), &["init", "--quiet"]);
        git_run(dir.path(), &["config", "user.email", "t@example.com"]);
        git_run(dir.path(), &["config", "user.name", "t"]);
        std::fs::write(dir.path().join("unrelated.txt"), b"x").unwrap();
        git_run(dir.path(), &["add", "."]);
        git_run(dir.path(), &["commit", "--quiet", "-m", "one"]);
        let base = git(dir.path(), &["rev-parse", "HEAD"]).unwrap();

        match policy_digest(dir.path(), &base, &declared_authority_set()) {
            Err(NoAcceptance::PolicyDigestUncomputable { detail }) => {
                assert!(detail.contains("no policy to digest"));
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_dirty_work_tree_is_identified_and_its_paths_are_named() {
        let target = repo();
        std::fs::write(target.path().join("dirty.txt"), b"x").unwrap();
        let candidate = identify_candidate(target.path(), true).unwrap();
        assert!(!candidate.work_tree_clean);
        assert!(
            candidate
                .dirty_paths
                .iter()
                .any(|p| p.contains("dirty.txt"))
        );
    }

    #[test]
    fn an_unobtainable_delta_report_names_this_products_gap_and_not_a_release() {
        let target = repo();
        let report = obtain_delta_report(target.path(), "nope", "also-nope", "0.20.0");
        let answer = report.corpus_answer(&[]);
        assert_eq!(report.version(), "0.20.0");
        match answer {
            statecraft_acceptance::authority::CorpusAnswer::Unavailable { reason } => {
                assert!(reason.contains("this product"));
                // Never a claim about what a release carries (005 section 3.3.3).
                assert!(!reason.contains("release"));
            }
            other => panic!("expected unavailable, got {other:?}"),
        }
    }

    #[test]
    fn a_candidate_whose_head_moved_gets_no_receipt() {
        let target = repo();
        let base = git(target.path(), &["rev-parse", "HEAD"]).unwrap();
        let context = Context {
            repository: target.path().display().to_string(),
            spec_spine_version: "0.20.0".into(),
            adapter_version: "0.0.0".into(),
            attempt: "r1/1".into(),
            spec_id: "000".into(),
            revise: None,
        };
        // `head_stable: false` is the observation spec 003 section 3.8 makes.
        let (acceptance, _, freshness) = judge(
            target.path(),
            target.path(),
            target.path(),
            &base,
            false,
            &context,
        );
        assert!(acceptance.receipt().is_none());
        assert_eq!(freshness, absent());
    }
}
