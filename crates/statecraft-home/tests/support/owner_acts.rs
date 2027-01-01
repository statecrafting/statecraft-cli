//! Spec 215: the review is told which owner acts the gate requires, and the
//! gate asks for the same acts as before. The list is worked out by the gate's
//! own copy at the base; the reviewer is a stand-in that records its input.

use super::*;

const GUIDE_LINE: &str = "REQUIRED OWNER ACTS (trusted) lists changes";
const SECTION: &str =
    "===== REQUIRED OWNER ACTS (worked out by the gate at the base; trusted) =====\n";
const SECTION_END: &str = "===== END REQUIRED OWNER ACTS =====";
const UNKNOWN: &str = "Required owner acts: the list could not be worked out";

/// What one review shows of the list.
struct Told {
    /// The lines the reviewer received; none where it got no section.
    lines: Vec<String>,
    record: serde_json::Value,
    comment: String,
    args: String,
    input: String,
}

/// The review of `repo`, answering `mode`, by `script` where one is given.
fn review(repo: &Repo, mode: &str, script: Option<&Path>) -> Told {
    let wf = workflow(repo.root(), "statecraft-ai-review.yml");
    let (mut run, env) = step(&wf, "review", "Review");
    if let Some(script) = script {
        let read = "git show \"${BASE_SHA}:scripts/statecraft/ai-review.sh\"";
        assert_eq!(run.matches(read).count(), 1);
        run = run.replace(read, &format!("cat '{}'", script.display()));
    }
    let ran = run_step(repo.root(), &run, &env, &review_ctx(repo), &[], |stubs| {
        for (name, text) in [
            ("claude-mode", mode.to_string()),
            ("gh-comment-exit", "0".into()),
            ("npm-exit", "0".into()),
            ("gh-head", format!("{}\n", repo.head)),
        ] {
            std::fs::write(stubs.join(name), text).unwrap();
        }
    });
    assert_eq!(ran.exit, 0, "{}", ran.text);
    assert_eq!(ran.output("result"), mode, "{}", ran.text);
    let input = ran.stub_file("claude-input").unwrap();
    let args = ran.stub_file("claude-args").unwrap();
    let lines: Vec<String> = if input.contains(SECTION) {
        let at = between(&input, SECTION, SECTION_END);
        assert!(!at.is_empty());
        at.lines().map(String::from).collect()
    } else {
        Vec::new()
    };
    assert_eq!(args.contains(GUIDE_LINE), !lines.is_empty(), "{args}");
    let record = review_record(&ran)["ownerActs"].clone();
    let held: Vec<String> = record["acts"]
        .as_array()
        .map(|acts| {
            acts.iter()
                .map(|a| {
                    format!(
                        "{} {}",
                        a["kind"].as_str().unwrap(),
                        a["path"].as_str().unwrap()
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(held, lines, "the record holds what the reviewer was told");
    Told {
        lines,
        record,
        comment: ran.stub_file("gh-comments").unwrap_or_default(),
        args,
        input,
    }
}

fn told(repo: &Repo) -> Told {
    review(repo, "no-findings", None)
}

/// The gate on a pull request the review found nothing in and no owner signed,
/// by the script at the base or, where one is given, by `script`.
fn asks(repo: &Repo, script: Option<&Path>) -> (i32, String) {
    let wf = workflow(repo.root(), "statecraft-ci.yml");
    let (mut run, env) = step(&wf, "ci-gate", "Aggregate");
    if let Some(script) = script {
        let read = "git show \"${BASE_SHA}:scripts/statecraft/ci-gate.sh\"";
        assert_eq!(run.matches(read).count(), 1);
        run = run.replace(read, &format!("cat '{}'", script.display()));
    }
    let ran = run_step(
        repo.root(),
        &run,
        &env,
        &gate_ctx(repo, "pull_request", &unreviewed(), "topic"),
        &[("GITHUB_REF", PR_REF), ("GITHUB_BASE_REF", "main")],
        |_| {},
    );
    (ran.exit, ran.text)
}

/// The script at `rel` as revision 54 held it, in a file of its own.
fn earlier(repo: &Repo, rel: &str) -> tempfile::NamedTempFile {
    let now = std::fs::read_to_string(repo.root().join(rel)).unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), profile_r54::undone(rel, &now)).unwrap();
    file
}

fn with_head(base: &[(&str, &str)], head: &[(&str, &str)]) -> Repo {
    let mut repo = repo_with_base(base);
    if !head.is_empty() {
        commit_as(&mut repo, head, "the change");
    }
    repo
}

/// Spec 215 R-1, R-4, R-5 and I-1: each kind is told with its path and no
/// other text, a case the commits alone do not settle is not, and the gate asks
/// for the owner exactly where revision 54's did.
#[test]
fn owner_acts_are_told_by_kind_and_path_and_the_gate_asks_as_before() {
    const OTHER: &str = "specs/008-y/spec.md";
    let two = [(SPEC_PATH, COMPLETE_SPEC), (OTHER, COMPLETE_SPEC)];
    let changed = text_with("It must do one thing.", "It must do another thing.");
    let cases: Vec<(&str, Repo, Vec<String>, bool)> = vec![
        (
            "a draft becomes approved",
            with_head(&[(SPEC_PATH, DRAFT_SPEC)], &[(SPEC_PATH, PENDING_SPEC)]),
            vec![format!("ratification {SPEC_PATH}")],
            true,
        ),
        (
            "an approved requirement changes",
            with_head(&[(SPEC_PATH, TEXT_SPEC)], &[(SPEC_PATH, &changed)]),
            vec![format!("approved-text {SPEC_PATH}")],
            true,
        ),
        (
            "an approved spec is removed",
            {
                let mut repo = repo_with_base(&[(SPEC_PATH, TEXT_SPEC)]);
                git(repo.root(), &["rm", "--quiet", SPEC_PATH]);
                commit_as(&mut repo, &[], "gone");
                repo
            },
            vec![format!("approved-text {SPEC_PATH}")],
            true,
        ),
        (
            "a managed script and a workflow change",
            with_head(
                &[],
                &[
                    (".github/workflows/other.yml", "on: push\n"),
                    ("scripts/statecraft/gate.sh", "exit 0\n"),
                ],
            ),
            vec![
                "authority .github/workflows/other.yml".into(),
                "authority scripts/statecraft/gate.sh".into(),
            ],
            true,
        ),
        (
            "complete under owner",
            with_head(&[(SPEC_PATH, PENDING_SPEC)], &[(SPEC_PATH, COMPLETE_SPEC)]),
            vec![format!("completion {SPEC_PATH}")],
            true,
        ),
        (
            "two complete under delivery",
            {
                let mut repo = delivery_repo(&[(OTHER, PENDING_SPEC)]);
                commit_as(&mut repo, &two, "two at once");
                repo
            },
            vec![
                format!("completion {SPEC_PATH}"),
                format!("completion {OTHER}"),
            ],
            true,
        ),
        // Without its line in the body the gate asks, and the list does not
        // hold it: the two commits do not say that.
        ("the delivery's shape", completed_repo(), vec![], true),
        ("complete under review", review_flip(), vec![], false),
        (
            "a looser completion policy",
            with_head(&[], &[(DECLARATION, DELIVERY)]),
            vec![format!("completion-policy {DECLARATION}")],
            true,
        ),
        ("no owner act", with_head(&[], &[]), vec![], false),
    ];
    for (what, repo, want, asked) in &cases {
        let seen = told(repo);
        assert_eq!(&seen.lines, want, "{what}");
        assert_eq!(seen.record["determined"], true, "{what}");
        assert_eq!(seen.record["leftOff"], 0, "{what}");
        assert!(
            !seen.comment.contains("Required owner acts"),
            "{what}: {}",
            seen.comment
        );
        let now = asks(repo, None);
        assert_eq!(now.0 != 0, *asked, "{what}: {}", now.1);
        let was = asks(repo, Some(earlier(repo, CI_GATE).path()));
        assert_eq!(now, was, "{what}");
    }
}

/// Spec 215 R-4: with nothing on the list, the prompt, the input and the
/// comment are byte for byte revision 54's.
#[test]
fn owner_acts_leave_every_other_review_as_it_was() {
    let repo = with_head(&[], &[]);
    let now = told(&repo);
    let was = review(
        &repo,
        "no-findings",
        Some(earlier(&repo, AI_REVIEW_SCRIPT).path()),
    );
    assert!(was.record.is_null());
    assert_eq!(now.args, was.args);
    assert_eq!(now.input, was.input);
    assert_eq!(now.comment, was.comment);
}

/// Spec 215 R-2: the base's copy answers, whatever the candidate's says; one
/// that is older, absent or broken gives no section, and the comment and the
/// record say so.
#[test]
fn owner_acts_are_asked_of_the_gate_at_the_base_alone() {
    let planted = "#!/bin/sh\necho 'ratification specs/007-x/spec.md'\n";
    let repo = with_head(&[], &[(CI_GATE, planted)]);
    assert_eq!(told(&repo).lines, [format!("authority {CI_GATE}")]);

    let older = {
        let repo = repo_with_base(&[]);
        std::fs::read_to_string(earlier(&repo, CI_GATE).path()).unwrap()
    };
    let flip = [(SPEC_PATH, PENDING_SPEC)];
    let mut cases = vec![];
    for (what, script, why) in [
        ("older", older.as_str(), "does not know the command"),
        (
            "broken",
            "echo 'ratification specs/007-x/spec.md'\nexit 4\n",
            "exited 4",
        ),
    ] {
        let base = [(SPEC_PATH, DRAFT_SPEC), (CI_GATE, script)];
        cases.push((what, with_head(&base, &flip), why));
    }
    for (what, at_base, why) in [
        ("no script", POLICY, "the base has no ci-gate.sh"),
        ("no policy", CI_GATE, "the base has no policy"),
    ] {
        let mut repo = Repo::new(&[at_base], &[]);
        commit_as(&mut repo, &flip, "approved");
        cases.push((what, repo, why));
    }
    for (what, repo, why) in &cases {
        let seen = told(repo);
        assert!(seen.lines.is_empty(), "{what}");
        assert_eq!(seen.record["determined"], false, "{what}");
        let said = seen.record["why"].as_str().unwrap();
        assert!(said.contains(why), "{what}: {said}");
        assert!(
            seen.comment.contains(&format!("{UNKNOWN} ({said})")),
            "{what}: {}",
            seen.comment
        );
    }
}

/// Spec 215 R-3: a path that is not plain, and every line after the hundredth,
/// is left off and counted.
#[test]
fn owner_acts_leave_off_odd_paths_and_what_is_over_a_hundred() {
    let odd = [
        ("specs/a b/spec.md", PENDING_SPEC),
        ("specs/a: b/spec.md", PENDING_SPEC),
        (".github/workflows/a\"b.yml", "on: push\n"),
        (".github/workflows/a\nratification b.yml", "on: push\n"),
        (".github/workflows/plain.yml", "on: push\n"),
    ];
    let seen = told(&with_head(&[], &odd));
    assert_eq!(seen.lines, ["authority .github/workflows/plain.yml"]);
    assert_eq!(seen.record["leftOff"], 4);
    assert!(
        seen.comment
            .contains("Required owner acts: 4 line(s) were left off"),
        "{}",
        seen.comment
    );

    // An approved text under a name that only begins like a plain one.
    let changed = text_with("It must do one thing.", "It must do another thing.");
    let name = "specs: x/spec.md";
    let seen = told(&with_head(&[(name, TEXT_SPEC)], &[(name, &changed)]));
    assert!(seen.lines.is_empty(), "{:?}", seen.lines);
    assert_eq!(seen.record["leftOff"], 1);

    let many: Vec<String> = (0..101)
        .map(|n| format!(".github/workflows/w{n:03}.yml"))
        .collect();
    let files: Vec<(&str, &str)> = many.iter().map(|p| (p.as_str(), "on: push\n")).collect();
    let seen = told(&with_head(&[], &files));
    assert_eq!(seen.lines.len(), 100);
    assert_eq!(seen.record["leftOff"], 1);
}

/// Spec 215 section 3.4: a finding the reviewer returns stands with a list
/// present, and the gate never reads the list.
#[test]
fn owner_acts_remove_no_finding() {
    let repo = with_head(&[(SPEC_PATH, DRAFT_SPEC)], &[(SPEC_PATH, PENDING_SPEC)]);
    let seen = review(&repo, "findings", None);
    assert_eq!(seen.lines, [format!("ratification {SPEC_PATH}")]);
    let gate = std::fs::read_to_string(repo.root().join(CI_GATE)).unwrap();
    assert!(!gate.contains("ownerActs"), "the gate reads the record");
}

/// Spec 215 R-5: every group of a change larger than one call receives the
/// list, and it counts as fixed input.
#[test]
fn owner_acts_are_fixed_input_of_every_call() {
    let big = "a line of text that fills the budget of a call\n".repeat(700);
    let head: Vec<(&str, &str)> = vec![
        (SPEC_PATH, PENDING_SPEC),
        ("a.txt", &big),
        ("b.txt", &big),
        ("c.txt", &big),
    ];
    let repo = with_head(&[(SPEC_PATH, DRAFT_SPEC)], &head);
    let case = budget_case("no-findings", &[("CONTEXT_TOKENS", "40000")]);
    let ran = run_review(&repo, &case);
    assert_eq!(ran.exit, 0, "{}", ran.text);
    let calls = ran.stub_file("claude-calls").unwrap().lines().count();
    assert!(calls > 1, "{calls}");
    let input = ran.stub_file("claude-input").unwrap();
    assert_eq!(input.matches(SECTION).count(), calls);
    let with = review_record(&ran)["context"]["fixedTokens"]
        .as_u64()
        .unwrap();
    let wf = workflow(repo.root(), "statecraft-ai-review.yml");
    let (run, _) = step(&wf, "review", "Review");
    assert!(!run.contains("owner-acts"), "the script asks, no other job");
    let mut plain = repo_with_base(&[(SPEC_PATH, PENDING_SPEC)]);
    commit_as(&mut plain, &head[1..], "the same without the act");
    let ran = run_review(&plain, &case);
    let without = review_record(&ran)["context"]["fixedTokens"]
        .as_u64()
        .unwrap();
    assert!(with > without, "{with} {without}");
}
