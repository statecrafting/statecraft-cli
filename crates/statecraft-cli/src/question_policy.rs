//! The committed question policy at dispatch, and the judge a live attempt's
//! desk runs (spec 100).
//!
//! `run` reads `project.questions` from the committed declaration at the
//! run's base and nowhere else (R-1): a malformed policy refuses the run
//! naming the entry, and a policy that reads is handed to the attempt's
//! question desk with the authority set as the desk reads it and a runner
//! that launches the policy's judge as spec 082 section 3.3 launches a review
//! judge.
//!
//! Spec 116: the policy is read through [`policy`] wherever it is read, by
//! `run`, `run --dry-run`, `loop run` and `doctor`, and its judge must name
//! an adapter a question judge of this build runs through ([`judges`]).

use crate::adapters;
use crate::application::Response;
use crate::exit::Exit;
use crate::render::Answer;
use statecraft_adapter::capabilities::ToolClasses;
use statecraft_home::question_policy::{
    AuthorityPaths, JudgeEnded, JudgeRequest, MEMBER, PolicyRefusal, QuestionJudge, QuestionPolicy,
};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// The `project.questions` member of a declaration file's bytes, as written;
/// `None` when there is no file, no `project` or no member.
///
/// # Errors
///
/// A file that does not parse, named.
pub fn member(file: Option<&[u8]>) -> Result<Option<serde_json::Value>, String> {
    let path = statecraft_adapter::coverage::DECLARATION_PATH;
    let Some(bytes) = file else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("{path} does not parse as JSON: {e}"))?;
    Ok(value
        .get("project")
        .and_then(|p| p.get("questions"))
        .cloned())
}

/// The adapters a question judge of this build runs through (spec 116
/// section 3.1): the adapter of the one manifest [`Runner`] launches a judge
/// through, where it is ratified. A policy naming any other is refused when
/// it is read.
#[must_use]
pub fn judges() -> Vec<String> {
    let launched = statecraft_adapter_claude_code::manifest().adapter;
    adapters::declarations()
        .into_iter()
        .map(|d| d.name)
        .filter(|name| *name == launched)
        .collect()
}

/// The committed `project.questions` member, as written, validated against
/// [`judges`]; `None` when the project declares none. The one reading every
/// verb that reads the policy goes through (spec 116 section 3.2).
///
/// # Errors
///
/// The [`PolicyRefusal`], naming the entry.
pub fn policy(value: Option<&serde_json::Value>) -> Result<Option<QuestionPolicy>, PolicyRefusal> {
    value
        .map(|v| QuestionPolicy::parse(v, &judges()))
        .transpose()
}

/// The refusal `run` gives for a policy that does not read: its reason,
/// [`MEMBER`], the detail naming the entry, and for a judge no runner of this
/// build runs through, the adapter it names and the ones a judge runs
/// through. Nothing is appended.
#[must_use]
pub fn refused(refusal: &PolicyRefusal) -> Response {
    let mut value = serde_json::json!({
        "outcome": "refused",
        "reason": refusal.reason(),
        "member": MEMBER,
        "detail": refusal.detail(),
    });
    if let PolicyRefusal::JudgeUnavailable { adapter, .. } = refusal {
        value["adapter"] = serde_json::json!(adapter);
        value["judges"] = serde_json::json!(judges());
    }
    Answer::new(
        value,
        Exit::Refused,
        format!("statecraft: question policy refused: {}", refusal.detail()),
    )
    .with_kind(crate::render::ErrorKind::Refused)
}

/// The committed policy in a declaration file's bytes, validated; `None`
/// when the project declares none.
///
/// # Errors
///
/// [`refused`]: a file that does not parse is malformed. Nothing is
/// appended.
pub fn admit(file: Option<&[u8]>) -> Result<Option<QuestionPolicy>, Response> {
    let value = member(file).map_err(|detail| refused(&PolicyRefusal::Malformed(detail)))?;
    policy(value.as_ref()).map_err(|refusal| refused(&refusal))
}

/// What `doctor` says of the policy committed at `HEAD` (spec 116 section
/// 3.2), as information: the same reading `run` makes, so a policy `run`
/// would refuse is named with the reason it would give. `None` when the
/// project declares none.
#[must_use]
pub fn doctor_note(root: &std::path::Path) -> Option<String> {
    match crate::coverage::declaration_at(root, "HEAD") {
        Ok(file) => note(file.as_deref()),
        Err(why) => Some(format!("question policy: not read at HEAD: {why}")),
    }
}

fn note(file: Option<&[u8]>) -> Option<String> {
    match admit(file) {
        Ok(None) => None,
        Ok(Some(policy)) => Some(match policy.judge {
            Some(judge) => format!(
                "question policy: reads; its judge runs through {}",
                judge.adapter
            ),
            None => "question policy: reads; it names no judge".to_string(),
        }),
        Err(refusal) => Some(format!(
            "question policy: run refuses it, {}: {}",
            refusal.value["reason"].as_str().unwrap_or_default(),
            refusal.value["detail"].as_str().unwrap_or_default()
        )),
    }
}

/// The authority set as the desk reads it at question time (spec 100
/// section 3.2 rule 2; section 5, 2026-12-06): the repository-artifact
/// members this repository declares (spec 005 section 3.3 case 2), all of
/// `.statecraft/`, which holds the environment manifest and so the policy
/// itself, and the spec root, whose texts are corpus-side members.
#[must_use]
pub fn authority() -> AuthorityPaths {
    let declared = crate::accept::declared_authority_set();
    let mut prefixes: Vec<&str> = declared
        .members
        .iter()
        .map(|m| m.path_prefix.as_str())
        .collect();
    prefixes.push(".statecraft/");
    prefixes.push(statecraft_acceptance::authority::SPEC_TEXT_ROOT);
    AuthorityPaths::new(&prefixes)
}

/// What a question judge session is launched with: everything of the live
/// attempt it is part of, owned, so the desk may run it on a thread of its
/// own.
pub struct Runner {
    /// The product home.
    pub home: PathBuf,
    /// The operator's checkout.
    pub target: PathBuf,
    /// The attempt's workspace, readable and not writable to the judge.
    pub workspace: PathBuf,
    /// The run's base revision.
    pub base_commit: String,
    /// The attempt's exchange directory.
    pub exchange: PathBuf,
    /// The protected launch records directory.
    pub records: PathBuf,
    /// The spec's text at the base, or why it could not be read.
    pub spec: Result<Vec<u8>, String>,
    /// The managed binding the child environment is constructed with.
    pub binding: Vec<(String, String)>,
    /// The provider program, resolved.
    pub program: PathBuf,
    /// The child's `PATH`.
    pub path: String,
    /// The executable the confinement's self-test runs.
    pub probe_executable: PathBuf,
    /// The adapter's tool classes, or why it declares none.
    pub classes: Result<ToolClasses, String>,
    /// The run.
    pub run_id: String,
    /// The attempt.
    pub attempt: u32,
}

impl QuestionJudge for Runner {
    fn judge(&self, request: &JudgeRequest, cancel: &AtomicBool) -> JudgeEnded {
        let failed = |why: String| JudgeEnded {
            failure: Some(why),
            ..JudgeEnded::default()
        };
        let spec = match &self.spec {
            Ok(spec) => spec,
            Err(why) => return failed(format!("the spec's text at the base: {why}")),
        };
        let classes = match &self.classes {
            Ok(classes) => classes,
            Err(why) => return failed(why.clone()),
        };
        // Spec 116 I-1: the policy was refused when read unless its judge is
        // this runner's adapter; a request naming another launches nothing
        // and is no answer, so no record says that adapter's judge answered.
        let manifest = statecraft_adapter_claude_code::manifest();
        if request.adapter != manifest.adapter {
            return failed(format!(
                "no question judge of this build runs through {:?}; this runner launches \
                 through {}",
                request.adapter, manifest.adapter
            ));
        }
        let name = format!("question.{}", request.question_id);
        let directory = statecraft_home::judge::session_directory(&self.exchange, &name);
        let launched = statecraft_home::judge::launch(statecraft_home::judge::Judge {
            home: &self.home,
            target: &self.target,
            workspace: &self.workspace,
            base_commit: &self.base_commit,
            attempt_exchange: &self.exchange,
            records: &self.records,
            name: &name,
            inputs: &request.inputs(spec),
            prompt: JudgeRequest::prompt(&directory.display().to_string()),
            // The builder's gate is holding the question this judge answers;
            // the judge's reading calls do not pass through it.
            hooks: None,
            gate: None,
            environment: adapters::child_environment_with(&self.binding, None),
            program: &self.program,
            path: &self.path,
            probe_executable: &self.probe_executable,
            // The one manifest the review judge of spec 082 launches
            // through (`judging.rs`), which is the adapter the policy names:
            // a policy naming another was refused when read (spec 116).
            manifest: &manifest,
            classes,
            per_run_config_dir: adapters::capabilities().per_run_config_dir,
            deadline_seconds: request.budget_seconds,
            run_id: &self.run_id,
            attempt: self.attempt,
            cancel: Some(cancel),
        });
        match launched {
            Ok(ended) => JudgeEnded {
                session: ended.session,
                model: ended.model,
                completed: ended.completed,
                timed_out: ended.timed_out,
                refused: ended.refused,
                final_message: ended.final_message,
                failure: ended.failure,
            },
            Err(not) => failed(format!("{}: {}", not.reason, not.detail)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_home::question_policy::{JUDGE_UNAVAILABLE, MALFORMED};

    fn declaration(project: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "project": project })).unwrap()
    }

    #[test]
    fn no_policy_declares_nothing_and_a_valid_one_is_admitted() {
        assert!(admit(None).unwrap().is_none());
        assert!(
            admit(Some(&declaration(serde_json::json!({}))))
                .unwrap()
                .is_none()
        );
        let policy = admit(Some(&declaration(serde_json::json!({
            "questions": { "rules": [{ "tool": "write", "path": "Cargo.lock", "answer": "allow" }] }
        }))))
        .unwrap()
        .unwrap();
        assert_eq!(policy.rules.len(), 1);
    }

    /// R-1: a malformed policy refuses the run at dispatch naming the entry.
    #[test]
    fn a_malformed_policy_refuses_the_run_naming_the_entry() {
        for (project, named) in [
            (
                serde_json::json!({ "questions": { "rules": [{ "tool": "execute", "answer": "allow" }] } }),
                "rules[0]",
            ),
            (
                serde_json::json!({ "questions": { "judge": { "adapter": 3 } } }),
                "judge.adapter",
            ),
        ] {
            let refused = admit(Some(&declaration(project))).unwrap_err();
            assert_eq!(refused.value["reason"], MALFORMED);
            assert_eq!(refused.value["member"], MEMBER);
            let detail = refused.value["detail"].as_str().unwrap();
            assert!(detail.contains(named), "{detail}");
        }
        let unparsed = admit(Some(b"{ not json")).unwrap_err();
        assert_eq!(unparsed.value["reason"], MALFORMED);
    }

    /// Spec 116 R-1: a judge naming an adapter no judge of this build runs
    /// through, `codex` above all, refuses the run under its own reason,
    /// naming the entry, the adapter and the one a judge runs through.
    #[test]
    fn a_judge_this_build_cannot_run_refuses_the_run_naming_the_adapter() {
        assert_eq!(judges(), vec!["claude-code".to_string()]);
        for adapter in ["codex", "nobody"] {
            let refused = admit(Some(&declaration(serde_json::json!({ "questions": {
                "rules": [{ "tool": "write", "path": "**/Cargo.toml", "answer": "judge" }],
                "judge": { "adapter": adapter, "budgetSeconds": 120 }
            } }))))
            .unwrap_err();
            assert_eq!(refused.exit, Exit::Refused);
            assert_eq!(refused.value["reason"], JUDGE_UNAVAILABLE);
            assert_eq!(refused.value["member"], MEMBER);
            assert_eq!(refused.value["adapter"], adapter);
            assert_eq!(refused.value["judges"], serde_json::json!(["claude-code"]));
            let detail = refused.value["detail"].as_str().unwrap();
            assert!(detail.contains("judge.adapter"), "{detail}");
        }
        let admitted = admit(Some(&declaration(serde_json::json!({ "questions": {
            "judge": { "adapter": "claude-code" }
        } }))))
        .unwrap()
        .unwrap();
        assert_eq!(admitted.judge.unwrap().adapter, "claude-code");
    }

    /// Spec 116 section 3.2: `doctor` says what `run` would make of the
    /// policy, and says nothing where there is none.
    #[test]
    fn doctor_names_the_refusal_run_would_give() {
        assert_eq!(note(None), None);
        assert_eq!(note(Some(&declaration(serde_json::json!({})))), None);
        let codex = note(Some(&declaration(serde_json::json!({ "questions": {
            "judge": { "adapter": "codex" }
        } }))))
        .unwrap();
        assert!(codex.contains(JUDGE_UNAVAILABLE), "{codex}");
        assert!(codex.contains("codex"), "{codex}");
        let malformed = note(Some(b"{ not json")).unwrap();
        assert!(malformed.contains(MALFORMED), "{malformed}");
        let reads = note(Some(&declaration(serde_json::json!({ "questions": {
            "judge": { "adapter": "claude-code" }
        } }))))
        .unwrap();
        assert!(reads.contains("runs through claude-code"), "{reads}");
    }

    /// Spec 116 I-1: a request whose adapter is not this runner's launches
    /// nothing and ends as a failure the desk reads as no answer.
    #[test]
    fn a_request_for_another_adapters_judge_launches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let runner = Runner {
            home: dir.path().join("home"),
            target: dir.path().join("target"),
            workspace: dir.path().join("workspace"),
            base_commit: "abc".into(),
            exchange: dir.path().join("exchange"),
            records: dir.path().join("records"),
            spec: Ok(b"spec".to_vec()),
            binding: Vec::new(),
            program: dir.path().join("no-such-provider"),
            path: String::new(),
            probe_executable: dir.path().join("no-such-probe"),
            classes: Ok(ToolClasses {
                writing: vec!["Write".into()],
                executing: vec!["Bash".into()],
                reading: vec!["Read".into()],
            }),
            run_id: "run-1".into(),
            attempt: 1,
        };
        let request = JudgeRequest {
            question_id: "question-000001".into(),
            call: statecraft_run::question::HeldCall {
                call: "c".into(),
                call_digest: "d".into(),
                tool_name: "Write".into(),
                tool_use_id: "toolu_1".into(),
                input_digest: "i".into(),
                input: "{}".into(),
                input_truncated: false,
            },
            adapter: "codex".into(),
            budget_seconds: 10,
        };
        let ended = runner.judge(&request, &AtomicBool::new(false));
        let failure = ended.failure.clone().unwrap();
        assert!(failure.contains("codex"), "{failure}");
        assert!(!ended.completed && ended.final_message.is_none() && ended.session.is_none());
        // Nothing was written: no session directory, no launch record.
        assert!(!dir.path().join("exchange").exists());
        assert!(!dir.path().join("records").exists());
    }

    /// Section 3.1: the policy is a member of the authority set, because
    /// the environment manifest that holds it is; section 3.2 rule 2 reads
    /// the set by path at question time.
    #[test]
    fn the_policy_and_the_specs_are_in_the_authority_set_the_desk_reads() {
        let set = authority();
        let path = |p: &str| p.split('/').map(str::to_string).collect::<Vec<_>>();
        for member in [
            statecraft_acceptance::authority::ENVIRONMENT_MANIFEST,
            "specs/100-policy-answers-held-calls/spec.md",
            "Makefile",
            ".github/workflows/ci.yml",
            "scripts/check.sh",
            ".claude/settings.json",
            "spec-spine.toml",
        ] {
            assert!(set.contains(&path(member)), "{member}");
        }
        assert!(!set.contains(&path("crates/a/Cargo.toml")));
        let verdict = statecraft_acceptance::authority::evaluate(
            &[statecraft_acceptance::authority::ENVIRONMENT_MANIFEST.to_string()],
            &crate::accept::declared_authority_set(),
            &statecraft_acceptance::authority::NoDeltaReport {
                spec_spine_version: "0".into(),
            },
        );
        assert!(verdict.environment_manifest_touched);
    }
}
