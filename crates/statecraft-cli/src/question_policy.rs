//! The committed question policy at dispatch, and the judge a live attempt's
//! desk runs (spec 100).
//!
//! `run` reads `project.questions` from the committed declaration at the
//! run's base and nowhere else (R-1): a malformed policy refuses the run
//! naming the entry, and a policy that reads is handed to the attempt's
//! question desk with the authority set as the desk reads it and a runner
//! that launches the policy's judge as spec 082 section 3.3 launches a review
//! judge.

use crate::adapters;
use crate::application::Response;
use crate::exit::Exit;
use crate::render::Answer;
use statecraft_adapter::capabilities::ToolClasses;
use statecraft_home::question_policy::{
    AuthorityPaths, JudgeEnded, JudgeRequest, MALFORMED, MEMBER, QuestionJudge, QuestionPolicy,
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

/// The committed policy, validated against the ratified adapters; `None`
/// when the project declares none.
///
/// # Errors
///
/// The refusal `run` gives, [`MALFORMED`], naming the entry. Nothing is
/// appended.
pub fn admit(file: Option<&[u8]>) -> Result<Option<QuestionPolicy>, Response> {
    let ratified: Vec<String> = adapters::declarations()
        .into_iter()
        .map(|d| d.name)
        .collect();
    let policy = member(file).and_then(|value| {
        value
            .map(|v| QuestionPolicy::parse(&v, &ratified))
            .transpose()
    });
    policy.map_err(|detail| {
        Answer::new(
            serde_json::json!({
                "outcome": "refused",
                "reason": MALFORMED,
                "member": MEMBER,
                "detail": detail,
            }),
            Exit::Refused,
            format!("statecraft: question policy refused: {detail}"),
        )
        .with_kind(crate::render::ErrorKind::Refused)
    })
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
            // through (`judging.rs`): the adapter the policy names is
            // recorded with the answer and does not yet choose the session
            // (spec 100 section 5).
            manifest: &statecraft_adapter_claude_code::manifest(),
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
                serde_json::json!({ "questions": { "judge": { "adapter": "nobody" } } }),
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
