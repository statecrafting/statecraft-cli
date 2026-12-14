//! Spec 130 through the built binary: `land ratify` (sections 3.5 to 3.8;
//! R-4, R-5, R-6, R-7, the delivery half of V-1 and V-2).
//!
//! The repository is the ratify fixture's (`support/ratify_fixture.rs`): a
//! draft on the `main` of a local bare `origin`, a producer stub that
//! answers for the scratch tree of the confined refresh, a `git` wrapper
//! that records each push, and the shared scripted `gh`
//! (`support/delivery_gh.rs`). Nothing reaches the network. Every refusal is
//! asserted by its exit code and its reason word, and by `origin` holding no
//! new branch.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

#[path = "support/delivery_gh.rs"]
mod delivery_gh;

#[path = "support/ratify_fixture.rs"]
mod ratify_fixture;

use ratify_fixture::{SPEC, sha256, text};
use review_fixture::{Fixture, git};
use serde_json::{Value, json};

const BRANCH: &str = "refs/heads/statecraft/ratify/107-x";

/// A draft ratified at the published head, with the operator's tools.
fn ratified() -> (Fixture, String, Value) {
    let (f, text) = Fixture::ratifiable();
    let (code, record) = f.ratify(&f.head(), &[]);
    assert_eq!(code, 0, "{record}");
    f.with_operator_tools();
    (f, text, record)
}

/// Nothing was committed to a branch or pushed: `origin` holds `main` only,
/// where it was, and no push and no pull request was asked for.
fn nothing_published(f: &Fixture, main: &str) {
    assert_eq!(
        f.remote(&["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );
    assert_eq!(f.remote(&["rev-parse", "refs/heads/main"]), main);
    let calls = f.calls();
    assert!(!calls.contains("git push"), "{calls}");
    assert!(!calls.contains("POST"), "{calls}");
}

/// A refusal: exit 2, the reason word, and nothing published.
fn refuses(f: &Fixture, answer: &(i32, Value), reason: &str, main: &str) {
    assert_eq!(answer.0, 2, "{}", answer.1);
    assert_eq!(answer.1["outcome"], "refused", "{}", answer.1);
    assert_eq!(answer.1["reason"], reason, "{}", answer.1);
    nothing_published(f, main);
}

/// The state of every `ratification-delivery` record of one effect.
fn states(f: &Fixture, effect: &str) -> Vec<String> {
    f.stored("ratification-delivery")
        .iter()
        .filter(|d| d["effect"] == effect)
        .map(|d| d["state"].as_str().unwrap().to_string())
        .collect()
}

/// The lines a commit adds to and removes from one path.
fn changed(f: &Fixture, commit: &str, path: &str) -> (Vec<String>, Vec<String>) {
    let diff = f.remote(&["diff", "-U0", &format!("{commit}^"), commit, "--", path]);
    let pick = |sign: char, header: &str| {
        diff.lines()
            .filter(|l| l.starts_with(sign) && !l.starts_with(header))
            .map(|l| l[1..].to_string())
            .collect::<Vec<_>>()
    };
    (pick('+', "+++ "), pick('-', "--- "))
}

#[test]
fn land_ratify_on_an_unchanged_tip_opens_one_pull_request_of_exactly_the_ratification_change() {
    let (f, text, record) = ratified();
    let tip = f.head();
    let digest = record["digest"].as_str().unwrap();
    let (code, opened) = f.land_ratify();
    assert_eq!(code, 0, "{opened}");
    assert_eq!(opened["outcome"], "opened");
    assert_eq!(opened["pullRequest"], 7);
    assert_eq!(opened["branch"], "statecraft/ratify/107-x");
    assert_eq!(opened["record"], digest);
    let commit = opened["commit"].as_str().unwrap();

    // R-6: one branch, pushed once, and the default branch untouched.
    assert_eq!(f.remote(&["rev-parse", BRANCH]), commit);
    assert_eq!(f.remote(&["rev-parse", "refs/heads/main"]), tip);
    assert_eq!(f.calls().matches("git push").count(), 1);
    assert!(
        f.calls()
            .contains(&format!("git push origin {commit}:{BRANCH}")),
        "{}",
        f.calls()
    );
    assert!(!f.calls().contains("--force"), "{}", f.calls());

    // R-5: the commit's parent is the tip, and its tree differs from the
    // parent's only in the spec and the derived directory.
    assert_eq!(
        f.remote(&["rev-list", "--parents", "-1", commit]),
        format!("{commit} {tip}")
    );
    assert_eq!(
        f.remote(&["diff", "--name-only", &tip, commit]),
        ".statecraft/derived/index.txt\n.statecraft/derived/registry.txt\nspecs/107-x/spec.md"
    );
    // The spec's only changes: the status line, and the one fixed entry.
    let head = record["head"].as_str().unwrap();
    let entry = [
        format!(
            "**{}: ratification.** This change flips the spec from `draft` to",
            &record["at"].as_str().unwrap()[..10]
        ),
        format!(
            "`approved` for the text with sha256 `{}` at `{head}` (ratification",
            sha256(&text)
        ),
        format!("record `{digest}`). The flip takes effect only through the owner's"),
        "approval of the `review-exception` Environment on this pull request's".to_string(),
        "run, which the gate enforces and which is the ratification of record.".to_string(),
        "This entry records that mechanism; it is not itself evidence of the".to_string(),
        "approval.".to_string(),
    ];
    let (added, removed) = changed(&f, commit, "specs/107-x/spec.md");
    assert_eq!(removed, ["status: draft"]);
    let mut expected = vec!["status: approved".to_string()];
    expected.extend(entry.iter().cloned());
    // One blank line separates the entry from its neighbours; which side of
    // the paragraph a diff shows it on is the diff's choice.
    assert_eq!(
        added.iter().filter(|l| l.is_empty()).count(),
        1,
        "{added:?}"
    );
    let written: Vec<String> = added.into_iter().filter(|l| !l.is_empty()).collect();
    assert_eq!(written, expected);
    let landed = f.remote(&["show", &format!("{commit}:specs/{SPEC}/spec.md")]);
    assert!(landed.contains("implementation: pending"), "{landed}");
    assert!(
        landed.contains("**2026-12-01: a choice.** Made.\n\n**")
            && landed.contains("approval.\n\n## 6. Open"),
        "the entry is the last paragraph of the decisions section: {landed}"
    );
    // The producer, run over the edited tree, reported the spec approved
    // and the tree fresh: the shard it wrote holds the edited text.
    assert_eq!(
        f.remote(&[
            "show",
            &format!("{commit}:.statecraft/derived/registry.txt")
        ]),
        landed
    );

    // The commit's message and identity.
    assert_eq!(
        f.remote(&["log", "-1", "--format=%B", commit]),
        "spec(107): ratification by the owner's review-exception approval"
    );
    assert_eq!(
        f.remote(&["log", "-1", "--format=%an <%ae> %cn <%ce>", commit]),
        "fixture <fixture@example.com> fixture <fixture@example.com>"
    );

    // R-6: the pull request, against the default branch, titled as the
    // commit, with a body of the three fixed lines and nothing typed.
    let read = |name: &str| std::fs::read_to_string(f.bin.path().join(name)).unwrap();
    assert_eq!(read("base"), "main");
    assert_eq!(
        read("title"),
        "spec(107): ratification by the owner's review-exception approval"
    );
    let body = read("body");
    assert_eq!(
        body,
        format!(
            "Statecraft-Ratification: 107-x sha256 {} blob {} head {head}\n\
             Statecraft-Ratification-Record: {digest}\n\
             Statecraft-Ratification-Act: not-recorded\n",
            sha256(&text),
            record["blob"].as_str().unwrap()
        )
    );
    // The operator's name and reason are in the record and nowhere else.
    for typed in ["bart", "read and agreed"] {
        assert!(!body.contains(typed), "{body}");
        assert!(!landed.contains(typed), "{landed}");
        assert!(
            !f.remote(&["log", "-1", "--format=%B%an%cn", commit])
                .contains(typed)
        );
    }
    assert_eq!(opened["body"], body.as_str());

    // R-6: it never arms, merges or approves: one read, one creation.
    let calls = f.calls();
    assert_eq!(calls.matches("gh ").count(), 2, "{calls}");
    assert!(
        !calls.contains("pr merge") && !calls.contains("graphql"),
        "{calls}"
    );
    assert!(!calls.contains("deployments"), "{calls}");

    // Each effect is bracketed by an intent and an outcome.
    for effect in ["commit", "push", "pull-request"] {
        assert_eq!(states(&f, effect), ["intent", "done"], "{effect}");
    }
    // Nothing changed in the operator's checkout.
    assert_eq!(f.head(), tip);
    assert_eq!(
        ratify_fixture::out(f.target.path(), &["status", "--porcelain"]),
        ""
    );
}

#[test]
fn land_ratify_after_the_tip_changed_the_specs_bytes_refuses_stale_draft_and_pushes_nothing() {
    let (f, text, _) = ratified();
    let moved = f.commit_spec(&ratify_fixture::text(" Changed after the ratification."));
    f.publish();
    let main = f.head();
    let (code, envelope) = f.envelope(&["land", "ratify", &f.root(), SPEC]);
    assert_eq!(code, 2, "{envelope}");
    // R-4: error kind `stale`, reason `stale-draft`, naming both digests.
    assert_eq!(envelope["error"]["kind"], "stale", "{envelope}");
    let details = &envelope["error"]["details"];
    assert_eq!(details["reason"], "stale-draft", "{envelope}");
    let detail = details["detail"].as_str().unwrap();
    assert!(
        detail.contains(&sha256(&text)) && detail.contains(&sha256(&moved)),
        "{detail}"
    );
    nothing_published(&f, &main);
    assert!(f.stored("ratification-delivery").is_empty());
}

#[test]
fn land_ratify_on_a_tip_that_advanced_without_changing_the_spec_is_not_refused() {
    let (f, _, _) = ratified();
    f.commit_elsewhere("unrelated.txt");
    f.publish();
    let tip = f.head();
    let (code, opened) = f.land_ratify();
    assert_eq!(code, 0, "{opened}");
    let commit = opened["commit"].as_str().unwrap();
    // The parent is the tip as it is now, not the head ratified.
    assert_eq!(opened["parent"], tip.as_str());
    assert_eq!(
        f.remote(&["rev-list", "--parents", "-1", commit]),
        format!("{commit} {tip}")
    );
    assert!(
        f.remote(&["show", &format!("{commit}:unrelated.txt")])
            .contains("unrelated")
    );
}

#[test]
fn land_ratify_refuses_not_ratified_and_an_unsupplied_default_branch() {
    let (f, _) = Fixture::ratifiable();
    f.with_operator_tools();
    let main = f.head();
    let answer = f.land_ratify();
    refuses(&f, &answer, "not-ratified", &main);

    // No layer supplies `landing.default_branch`: refused naming the key.
    let g = Fixture::new(None);
    g.commit_spec(&text(""));
    let answer = g.land_ratify();
    assert_eq!(answer.0, 2, "{}", answer.1);
    assert!(
        answer.1.to_string().contains("landing.default_branch"),
        "{}",
        answer.1
    );
    assert!(g.stored("ratification-delivery").is_empty());
}

#[test]
fn land_ratify_refuses_not_draft_when_the_recorded_bytes_do_not_read_draft_at_the_tip() {
    // A record whose bytes are the tip's, of a text that is not a draft: no
    // `spec ratify` appends one, so it is appended as the fold reads it.
    let approved = text("").replace("status: draft", "status: approved");
    let (f, _) =
        Fixture::ratifiable_with(json!({"landing": {"default_branch": "main"}}), &approved);
    f.with_operator_tools();
    let main = f.head();
    let mut chain = f.chain();
    statecraft_run::ratification::append(
        &mut chain,
        &statecraft_run::ratification::Ratification {
            spec: SPEC.into(),
            head: main.clone(),
            sha256: sha256(&approved),
            blob: "0".repeat(40),
            operator: "bart".into(),
            reason: "why".into(),
            act: statecraft_run::ratification::Act::not_recorded(),
            at: "2026-12-10T00:00:00Z".into(),
        },
    )
    .unwrap();
    drop(chain);
    let answer = f.land_ratify();
    refuses(&f, &answer, "not-draft", &main);
    assert!(
        answer.1["detail"].as_str().unwrap().contains("approved"),
        "{}",
        answer.1
    );
}

#[test]
fn land_ratify_refuses_producer_unresolved_when_no_producer_resolves() {
    let (f, _, _) = ratified();
    std::fs::remove_file(f.bin.path().join("spec-spine")).unwrap();
    let main = f.head();
    let answer = f.land_ratify();
    refuses(&f, &answer, "producer-unresolved", &main);
    assert!(f.stored("ratification-delivery").is_empty());
}

#[test]
fn land_ratify_refuses_a_text_without_one_status_line_or_one_decisions_section() {
    for (text, reason) in [
        // The front matter reads `draft`, and no line of it begins `status:`.
        (
            text("").replace("status: draft", "\"status\": draft"),
            "spec-not-draft",
        ),
        (
            text("").replace("## 5. Resolved decisions", "## 5. Choices"),
            "no-decisions-section",
        ),
        (
            text("").replace("## 6. Open", "## 6. Decisions"),
            "no-decisions-section",
        ),
    ] {
        let (f, _) =
            Fixture::ratifiable_with(json!({"landing": {"default_branch": "main"}}), &text);
        let (code, record) = f.ratify(&f.head(), &[]);
        assert_eq!(code, 0, "{record}");
        f.with_operator_tools();
        let main = f.head();
        let answer = f.land_ratify();
        refuses(&f, &answer, reason, &main);
        assert!(f.stored("ratification-delivery").is_empty(), "{reason}");
    }
}

#[test]
fn land_ratify_fails_refresh_failed_with_exit_4_and_pushes_nothing() {
    for flag in ["compile-fails", "check-stale"] {
        let (f, _, _) = ratified();
        std::fs::write(f.bin.path().join(flag), "").unwrap();
        let main = f.head();
        let (code, answer) = f.land_ratify();
        assert_eq!(code, 4, "{flag}: {answer}");
        assert!(answer.to_string().contains("refresh-failed"), "{answer}");
        nothing_published(&f, &main);
        // The effect's outcome is recorded.
        assert_eq!(states(&f, "commit"), ["intent", "failed"], "{flag}");
        let failed = &f.stored("ratification-delivery")[1];
        assert_eq!(failed["facts"]["failure"], "refresh-failed");
    }
}

#[test]
fn land_ratify_refuses_out_of_bounds_naming_the_first_path_outside_the_bound() {
    let (f, _, _) = ratified();
    std::fs::write(f.bin.path().join("compile-strays"), "").unwrap();
    let main = f.head();
    let answer = f.land_ratify();
    refuses(&f, &answer, "out-of-bounds", &main);
    assert!(
        answer.1["detail"].as_str().unwrap().contains("stray.txt"),
        "{}",
        answer.1
    );
    assert_eq!(states(&f, "commit"), ["intent", "failed"]);
}

#[test]
fn land_ratify_refuses_unsigned_when_signing_is_required_and_no_signature_can_be_made() {
    let project = json!({
        "landing": {"default_branch": "main"},
        "setup": {"profile": "github-actions-rust", "revision": 12, "identity": "fixture",
                  "parameters": {"governance.require_signed_commits": true}}
    });
    let (f, _) = Fixture::ratifiable_with(project, &text(""));
    let (code, record) = f.ratify(&f.head(), &[]);
    assert_eq!(code, 0, "{record}");
    f.with_operator_tools();
    // A signing program that signs nothing.
    git(
        f.target.path(),
        &["config", "gpg.program", "/usr/bin/false"],
    );
    let main = f.head();
    let answer = f.land_ratify();
    refuses(&f, &answer, "unsigned", &main);
    assert_eq!(states(&f, "commit"), ["intent", "failed"]);
}

#[test]
fn land_ratify_refuses_branch_exists_when_origin_holds_the_branch_at_another_head() {
    let (f, _, _) = ratified();
    let main = f.head();
    git(
        f.target.path(),
        &["push", "--quiet", "origin", &format!("{main}:{BRANCH}")],
    );
    std::fs::remove_file(f.bin.path().join("calls")).ok();
    let (code, answer) = f.land_ratify();
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["reason"], "branch-exists", "{answer}");
    // Never forced: the branch is where it was, and nothing was pushed.
    assert_eq!(f.remote(&["rev-parse", BRANCH]), main);
    assert_eq!(f.remote(&["rev-parse", "refs/heads/main"]), main);
    assert!(!f.calls().contains("git push"), "{}", f.calls());
    assert!(!f.calls().contains("POST"), "{}", f.calls());
}

#[test]
fn land_ratify_resumes_after_a_failed_push_without_a_second_commit_then_answers_already_delivered()
{
    let (f, _, record) = ratified();
    let main = f.head();
    std::fs::write(f.bin.path().join("push-failure"), "").unwrap();
    let (code, answer) = f.envelope(&["land", "ratify", &f.root(), SPEC]);
    // Section 3.7: a failed push is exit 4, recorded as the effect's outcome.
    assert_eq!(code, 4, "{answer}");
    assert_eq!(states(&f, "commit"), ["intent", "done"]);
    assert_eq!(states(&f, "push"), ["intent", "failed"]);
    assert_eq!(
        f.remote(&["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );
    let committed = f
        .stored("ratification-delivery")
        .iter()
        .find(|d| d["effect"] == "commit" && d["state"] == "done")
        .map(|d| d["facts"]["commit"].as_str().unwrap().to_string())
        .unwrap();

    // V-2: run again, the push is made and no second commit is.
    std::fs::remove_file(f.bin.path().join("push-failure")).unwrap();
    let (code, opened) = f.land_ratify();
    assert_eq!(code, 0, "{opened}");
    assert_eq!(opened["outcome"], "opened");
    assert_eq!(opened["commit"], committed.as_str());
    assert_eq!(states(&f, "commit"), ["intent", "done"]);
    assert_eq!(states(&f, "push"), ["intent", "failed", "intent", "done"]);
    assert_eq!(f.remote(&["rev-parse", BRANCH]), committed);
    assert_eq!(f.remote(&["rev-parse", "refs/heads/main"]), main);

    // V-2: a delivered record answers `already-delivered`, naming the pull
    // request, and repeats no effect and no remote read.
    let records = f.chain_lines();
    let calls = f.calls();
    let (code, again) = f.land_ratify();
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["outcome"], "already-delivered");
    assert_eq!(again["pullRequest"], 7);
    assert_eq!(again["url"], "https://github.com/o/r/pull/7");
    assert_eq!(again["record"], record["digest"]);
    assert_eq!(f.chain_lines(), records);
    assert_eq!(f.calls(), calls);
}

#[test]
fn land_ratify_resumes_after_a_failed_pull_request_without_a_second_push() {
    let (f, _, _) = ratified();
    std::fs::write(f.bin.path().join("create-failure"), "").unwrap();
    let (code, answer) = f.envelope(&["land", "ratify", &f.root(), SPEC]);
    assert_eq!(code, 4, "{answer}");
    assert_eq!(states(&f, "push"), ["intent", "done"]);
    assert_eq!(states(&f, "pull-request"), ["intent", "failed"]);
    let pushed = f.remote(&["rev-parse", BRANCH]);

    std::fs::remove_file(f.bin.path().join("create-failure")).unwrap();
    let (code, opened) = f.land_ratify();
    assert_eq!(code, 0, "{opened}");
    assert_eq!(opened["commit"], pushed.as_str());
    assert_eq!(f.calls().matches("git push").count(), 1, "{}", f.calls());
    assert_eq!(states(&f, "commit"), ["intent", "done"]);
    assert_eq!(states(&f, "push"), ["intent", "done"]);
    assert_eq!(
        states(&f, "pull-request"),
        ["intent", "failed", "intent", "done"]
    );
}

#[test]
fn land_ratify_inside_a_run_attempt_refuses_before_usage_and_writes_nothing() {
    let (f, _, _) = ratified();
    let main = f.head();
    let records = f.chain_lines();
    let root = f.root();
    for key in ["STATECRAFT_RUN_ID", "STATECRAFT_ATTEMPT"] {
        for args in [
            vec!["land", "ratify", &root, SPEC, "--json"],
            vec!["land", "ratify", "--json"],
        ] {
            // Present, even empty, is inside an attempt.
            let out = f.command(&args).env(key, "").output().unwrap();
            assert_eq!(out.status.code(), Some(2), "{key} {args:?}");
            let v = json_naming::from_output(&out.stdout).unwrap();
            assert_eq!(
                json_naming::payload(&v)["reason"],
                "inside-run-attempt",
                "{v}"
            );
        }
    }
    assert_eq!(f.chain_lines(), records);
    nothing_published(&f, &main);
    // Outside an attempt, usage is usage.
    for args in [
        vec!["land", "ratify", &root],
        vec!["land", "ratify", &root, SPEC, "extra"],
        vec!["land", "ratify", &root, SPEC, "--force"],
    ] {
        assert_eq!(f.cli(&args).status.code(), Some(3), "{args:?}");
    }
    nothing_published(&f, &main);
}

/// R-7: no other verb of this product invokes either ratify verb. `loop
/// run`'s step set is closed (spec 083) and names neither.
#[test]
fn no_other_verb_invokes_a_ratify_verb() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".rs")
            || ["main.rs", "land_ratify.rs", "spec_ratify.rs"].contains(&name.as_str())
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for module in ["land_ratify::", "spec_ratify::"] {
            assert!(!text.contains(module), "{name} reaches {module}");
        }
    }
    // `main.rs` reaches them only from the two verbs' own dispatch.
    let main = std::fs::read_to_string(src.join("main.rs")).unwrap();
    assert_eq!(main.matches("land_ratify::").count(), 1, "one dispatch");
    let steps = std::fs::read_to_string(src.join("../../statecraft-loop/src/table.rs")).unwrap();
    assert!(!steps.to_lowercase().contains("ratify"));
}
